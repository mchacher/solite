//! How long the engine holds the home lock for one batch of measures (spec 027, R5), and, since spec
//! 099, how long the recipes' task works for it apart: the realistic home of decision D20, one
//! WebSocket client listening to everything, one turn of the engine's loop under the lock
//! (`measures`, `recompute`, `tick`, as `engine::run` does) for a temperature report and for a
//! motion report, and then the recipes' units the turn left (`step_all`: the calls, run with no
//! lock held, the lock taken for each plan, read and apply). Before spec 099 the engine's hold
//! included the recipes' calls: the figures in `docs/memory-budget.md` of that time are the
//! baseline. A measurement, not a gate: run it in release on the Mac and copy the figures into
//! `docs/memory-budget.md`.
//!
//! ```text
//! cargo test --release -p solite-core --features script-recipes --test lock_time -- --ignored --nocapture
//! ```

use std::time::Instant;

use solite_core::radio::measures::{Measure, Value as MeasureValue};
use solite_core::radio::{MeasureEvent, Sender};

mod realistic;

use realistic::T0;

const TURNS: usize = 500;

fn report(device: u8, kind: &'static str, value: MeasureValue, unit: &'static str) -> MeasureEvent {
    MeasureEvent {
        sender: Sender::Eui64([0x00, 0x12, 0x4B, 0x00, 0x12, 0x34, 0x56, device]),
        endpoint: 1,
        measures: vec![Measure {
            kind,
            value,
            unit,
            device_value: None,
        }],
    }
}

/// The time of one turn under the lock (the engine's hold) and of the recipes' units that follow it
/// (the task's work, the lock never held for a call), in microseconds: the mean and the longest of
/// `TURNS`, for each.
struct Figures {
    engine: (f64, f64),
    recipes: (f64, f64),
}

/// What the host's thread does for a page: the batch of what waits, taken event by event.
fn drain(hub: &solite_core::live::LiveHub, client: solite_core::live::ClientId) {
    for _ in 0..hub.begin_batch(client) {
        assert!(hub.pop(client).is_some());
    }
}

fn time_turns(
    built: &mut realistic::Realistic,
    client: solite_core::live::ClientId,
    make: impl Fn(usize) -> MeasureEvent,
    now: &mut u64,
) -> Figures {
    let mut random = realistic::random();
    let hub = built.home.live();
    let (mut total, mut longest) = (0f64, 0f64);
    let (mut recipes_total, mut recipes_longest) = (0f64, 0f64);
    for turn in 0..TURNS {
        *now += 1000;
        let event = make(turn);
        let start = Instant::now();
        built.home.measures(&event, *now, &mut random).unwrap();
        built.home.recompute(*now);
        built.home.tick(*now);
        let spent = start.elapsed().as_secs_f64() * 1e6;
        total += spent;
        longest = longest.max(spent);
        // The page's thread writes what waits (outside the lock, outside the measure).
        drain(&hub, client);
        let start = Instant::now();
        realistic::run_recipes(&mut built.task, &built.clock, &mut built.home, *now);
        let spent = start.elapsed().as_secs_f64() * 1e6;
        recipes_total += spent;
        recipes_longest = recipes_longest.max(spent);
        drain(&hub, client);
        // A page closed for being slow costs no event any more: the figures would be of a home
        // nobody watches.
        assert_eq!(
            hub.close_request(client),
            None,
            "the page was closed, turn {turn}"
        );
    }
    Figures {
        engine: (total / TURNS as f64, longest),
        recipes: (recipes_total / TURNS as f64, recipes_longest),
    }
}

fn print(what: &str, figures: &Figures) {
    println!(
        "{what}: engine's turn mean {:.1} us, longest {:.1} us; recipes' units mean {:.1} us, longest {:.1} us",
        figures.engine.0, figures.engine.1, figures.recipes.0, figures.recipes.1
    );
}

#[test]
#[ignore = "slow: a measurement, run in release with --nocapture; figures in docs/memory-budget.md"]
fn one_batch_of_measures_holds_the_home_lock() {
    let mut random = realistic::random();
    let mut built = realistic::build(&mut random);
    let hub = built.home.live();
    let client = hub.connect().expect("a free slot");
    assert!(hub.subscribe(
        client,
        r#"{"type":"subscribe","topics":["devices","equipments","zones","recipes"]}"#
    ));
    let mut now = T0;
    let figures = time_turns(
        &mut built,
        client,
        |turn| {
            report(
                (turn % 50) as u8,
                "temperature",
                MeasureValue::Number(19.0 + (turn % 10) as f64 / 10.0),
                "°C",
            )
        },
        &mut now,
    );
    print("per temperature batch", &figures);
    let figures = time_turns(
        &mut built,
        client,
        |turn| {
            let sensor = [10u8, 20, 30][turn % 3];
            report(sensor, "motion", MeasureValue::Bool(turn % 2 == 0), "")
        },
        &mut now,
    );
    print("per motion batch", &figures);
}

// ---- Script instances (spec 041, R6.1; spec 046) ----

/// The realistic home (its `motion-light` script loaded) with `count` instances, each on the first
/// zone and its 16 lights, with the safety auto-off (the three the builder made are deleted
/// first, and no button: the realistic home's button has no event of its own here).
fn with_instances(count: usize) -> realistic::Realistic {
    use realistic::request;

    let mut random = realistic::random();
    let mut built = realistic::build(&mut random);
    for id in built.instance_ids.drain(..) {
        let path = format!("/api/v1/recipe-instances/{id}");
        let gone = realistic::answer(
            &mut built.home,
            &mut built.task,
            &request("DELETE", &path, b""),
            T0,
            &mut random,
        );
        assert_eq!(gone.status, 204);
    }
    for _ in 0..count {
        let body = serde_json::json!({
            "recipeId": "motion-light",
            "params": {"zone": built.zone_ids[0], "lights": built.lights,
                       "timeout": "20s", "maxOnDuration": "5m"}
        })
        .to_string();
        let created = realistic::answer(
            &mut built.home,
            &mut built.task,
            &request("POST", "/api/v1/recipe-instances", body.as_bytes()),
            T0,
            &mut random,
        );
        assert_eq!(created.status, 201, "{created:?}");
    }
    built
}

fn motion_batches(built: &mut realistic::Realistic) -> Figures {
    let hub = built.home.live();
    let client = hub.connect().expect("a free slot");
    assert!(hub.subscribe(
        client,
        r#"{"type":"subscribe","topics":["devices","equipments","zones","recipes"]}"#
    ));
    let mut now = T0;
    time_turns(
        built,
        client,
        |turn| {
            let sensor = [10u8, 20, 30][turn % 3];
            report(sensor, "motion", MeasureValue::Bool(turn % 2 == 0), "")
        },
        &mut now,
    )
}

#[test]
#[ignore = "slow: a measurement, run in release with --nocapture; figures in docs/memory-budget.md"]
fn a_motion_event_through_the_script_with_three_instances() {
    let mut built = with_instances(3);
    let figures = motion_batches(&mut built);
    print("per motion batch, 3 instances of motion-light", &figures);
}

#[test]
#[ignore = "slow: a measurement, run in release with --nocapture; figures in docs/memory-budget.md"]
fn one_motion_event_to_the_most_instances() {
    // A script recipe holds at most `MAX_INSTANCES_PER_SCRIPT` instances (4).
    let count = solite_core::recipes::MAX_INSTANCES_PER_SCRIPT;
    let mut built = with_instances(count);
    let figures = motion_batches(&mut built);
    print(
        &format!("per motion batch, {count} instances of motion-light"),
        &figures,
    );
}

#[test]
#[ignore = "slow: a measurement, run in release with --nocapture; figures in docs/memory-budget.md"]
fn one_motion_event_wakes_the_sixteen_instances() {
    use realistic::request;

    let mut built = with_instances(0);
    // The 8 script recipes the home holds: `motion-light` (loaded by the builder) and seven copies
    // under other ids, as the box installs them.
    let ids = [
        "motion-light",
        "motion-light-b",
        "motion-light-c",
        "motion-light-d",
        "motion-light-e",
        "motion-light-f",
        "motion-light-g",
        "motion-light-h",
    ];
    assert_eq!(ids.len(), solite_core::recipes::MAX_SCRIPT_RECIPES);
    for id in &ids[1..] {
        realistic::install_motion_light_as(&mut built.home, built.task.runners_mut(), id, 0);
    }
    // 16 instances, 2 per recipe, all on the first zone and its lights.
    let mut random = realistic::random();
    for id in ids {
        for _ in 0..2 {
            let body = serde_json::json!({
                "recipeId": id,
                "params": {"zone": built.zone_ids[0], "lights": built.lights,
                           "timeout": "20s", "maxOnDuration": "5m"}
            })
            .to_string();
            let created = realistic::answer(
                &mut built.home,
                &mut built.task,
                &request("POST", "/api/v1/recipe-instances", body.as_bytes()),
                T0,
                &mut random,
            );
            assert_eq!(created.status, 201, "{created:?}");
        }
    }
    // One motion report wakes the 16 at once: the orders they queue are part of the measure. The
    // queue of the core's orders holds at most `MAX_UNATTENDED`; the rest is refused (a figure,
    // not a gate).
    let mut now = T0 + 1000;
    built
        .home
        .measures(
            &report(10, "motion", MeasureValue::Bool(true), ""),
            now,
            &mut random,
        )
        .unwrap();
    built.home.recompute(now);
    built.home.tick(now);
    realistic::run_recipes(&mut built.task, &built.clock, &mut built.home, now);
    let queued = built.home.orders().unattended_len();
    let cap = solite_core::orders::MAX_UNATTENDED;
    println!("orders queued by the first wake: {queued} of {cap} ({})", {
        if queued >= cap {
            "queue full, the rest refused"
        } else {
            "none refused"
        }
    });
    now += 1000;
    let figures = {
        let hub = built.home.live();
        let client = hub.connect().expect("a free slot");
        assert!(hub.subscribe(
            client,
            r#"{"type":"subscribe","topics":["devices","equipments","zones","recipes"]}"#
        ));
        time_turns(
            &mut built,
            client,
            |turn| {
                let sensor = [10u8, 20, 30][turn % 3];
                report(sensor, "motion", MeasureValue::Bool(turn % 2 == 0), "")
            },
            &mut now,
        )
    };
    print("per motion batch, 16 instances of 8 recipes", &figures);
}
