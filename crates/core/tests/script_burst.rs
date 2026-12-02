//! The time of a burst of events on the Mac (spec 088 R9, spec 098's acceptance): 16 instances
//! (8 recipes, 2 each) listen to the zone's motion; one change of motion is a batch of 16 calls. The
//! test prints the mean time of a batch over 5 runs and their median (`script burst: ...`, read with
//! `--nocapture`); it asserts only that no batch passes 200 ms, since the figure is noisy and is
//! compared by hand with main's.

mod support;

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Instant;

use serde_json::json;
use solite_core::recipes::script::SystemRuntimes;
use solite_core::recipes::{MAX_SCRIPT_RECIPES, ScriptClock};
use support::*;

const CASES: &str = include_str!("fixtures/scripts/cases.js");
const BATCHES: usize = 40;

#[test]
fn a_burst_of_events_on_sixteen_instances_takes_the_same_time_as_before() {
    let mut rig = Rig::new();
    let g = rig.garage();
    let reads = Arc::new(AtomicU64::new(0));
    let clock: ScriptClock = Arc::new(move || reads.fetch_add(1, Ordering::SeqCst) / 1000);
    for n in 1..=MAX_SCRIPT_RECIPES {
        let source = CASES.replace(
            r#"id: "cases","#,
            &format!(r#"id: "cases-{n}", version: "1.0.0","#),
        );
        rig.home
            .load_script_recipe(&source, Arc::new(SystemRuntimes), Arc::clone(&clock))
            .unwrap();
        for _ in 0..2 {
            let (status, body) = rig.post(
                "/api/v1/recipe-instances",
                json!({"recipeId": format!("cases-{n}"), "params": {"zone": g.zone, "lights": [g.light], "case": "listen-motion"}}),
            );
            assert_eq!(status, 201, "{body}");
        }
    }
    let mut on = false;
    let mut means = Vec::new();
    for _ in 0..5 {
        let mut worst = 0u128;
        let started = Instant::now();
        for _ in 0..BATCHES {
            on = !on;
            let one = Instant::now();
            rig.report(&motion(PIR, on));
            worst = worst.max(one.elapsed().as_micros());
        }
        means.push(started.elapsed().as_micros() / BATCHES as u128);
        assert!(worst < 200_000, "a batch took {worst} us");
    }
    let mut sorted = means.clone();
    sorted.sort_unstable();
    println!(
        "script burst: median {} us a batch of 16 calls (runs {means:?})",
        sorted[2]
    );
}
