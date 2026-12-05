//! The watch of the permanent threads (spec 081 R1, R3): limits in ticks, idle threads, latch,
//! the order of the check, the server rule.

use solite_core::supervisor::{
    API_LIMIT, HealthFigures, LIVE_LIMIT, RECIPE_LIMIT, Reason, SCRIPT_LIMIT, Snapshot, Stuck,
    WORKERS_LIMIT, Watch, Watched,
};

const IDLE: Snapshot = Snapshot {
    beats: 7,
    waiting: 0,
};

fn waiting(beats: u32, waiting: u32) -> Snapshot {
    Snapshot { beats, waiting }
}

/// The five snapshots with one thread changed (index in the order of `Watched`).
fn with(i: usize, snap: Snapshot) -> [Snapshot; 5] {
    let mut all = [IDLE; 5];
    all[i] = snap;
    all
}

/// The server rule is off (no success yet): the thread tests do not depend on it.
const OK: HealthFigures = HealthFigures {
    succeeded_once: false,
    failures: 0,
    ended: 0,
};

fn health(succeeded_once: bool, failures: u32, ended: u32) -> HealthFigures {
    HealthFigures {
        succeeded_once,
        failures,
        ended,
    }
}

/// Feeds `ticks` identical ticks; the result of the last one, none of the earlier ones stuck.
fn still(watch: &mut Watch, snaps: [Snapshot; 5], ticks: u32) -> Option<Stuck> {
    for _ in 0..ticks - 1 {
        assert_eq!(watch.check(snaps, OK), None);
    }
    watch.check(snaps, OK)
}

/// A thread stuck from the first tick: one baseline tick, then `limit - 1` still ticks, none
/// stuck, then the limit's tick.
fn limit_is_exact(i: usize, limit: u32, waiting_count: u32, thread: Watched, reason: Reason) {
    let mut watch = Watch::new();
    let snaps = with(i, waiting(1, waiting_count));
    assert_eq!(watch.check(snaps, OK), None, "baseline");
    assert_eq!(still(&mut watch, snaps, limit - 1), None, "{limit} - 1");
    let stuck = watch.check(snaps, OK).expect("stuck at the limit");
    assert_eq!(stuck.watched, thread);
    assert_eq!(stuck.reason, reason);
    assert_eq!(stuck.still_ticks, limit);
    assert_eq!(stuck.waiting, waiting_count);
}

#[test]
fn script_is_stuck_at_300_still_ticks_with_work_waiting_and_not_at_299() {
    limit_is_exact(0, SCRIPT_LIMIT, 1, Watched::Script, Reason::ScriptStuck);
    assert_eq!(SCRIPT_LIMIT, 300);
}

#[test]
fn api_is_stuck_at_300_still_ticks_with_work_waiting_and_gives_its_reason() {
    limit_is_exact(1, API_LIMIT, 1, Watched::Api, Reason::ApiStuck);
    assert_eq!(API_LIMIT, 300);
    assert_eq!(Reason::ApiStuck.code(), 16);
    assert_eq!(Reason::ApiStuck.text(), "api-stuck");
    assert!(Reason::ApiStuck.counts(), "counted toward the safe mode");
}

#[test]
fn slots_filling_behind_a_hung_api_thread_read_api_stuck() {
    // The api thread waits and is still from tick 1; the four slots fill at tick 100 and never beat
    // again: the root cause (limit 300) wins over Workers (limit 120, from tick 220).
    let mut watch = Watch::new();
    let mut tick = 0u32;
    let mut result = None;
    while result.is_none() && tick < 400 {
        tick += 1;
        let taken = if tick < 100 { 0 } else { 4 };
        let snaps = [IDLE, waiting(1, 1), IDLE, IDLE, waiting(7, taken)];
        result = watch.check(snaps, OK);
    }
    let stuck = result.expect("stuck");
    assert_eq!(tick, 301);
    assert_eq!(stuck.watched, Watched::Api);
    assert_eq!(stuck.reason, Reason::ApiStuck);
}

#[test]
fn recipe_at_900_and_live_at_120_each_give_their_reason() {
    limit_is_exact(2, RECIPE_LIMIT, 1, Watched::Recipe, Reason::RecipeStuck);
    limit_is_exact(3, LIVE_LIMIT, 2, Watched::Live, Reason::LiveStuck);
    assert_eq!((RECIPE_LIMIT, LIVE_LIMIT), (900, 120));
}

#[test]
fn workers_are_stuck_when_all_four_slots_are_taken_and_none_finishes_for_120_ticks() {
    limit_is_exact(4, WORKERS_LIMIT, 4, Watched::Workers, Reason::WorkersStuck);
    assert_eq!(WORKERS_LIMIT, 120);
}

#[test]
fn three_workers_taken_for_ten_thousand_ticks_is_never_stuck() {
    let mut watch = Watch::new();
    let snaps = with(4, waiting(1, 3));
    assert_eq!(still(&mut watch, snaps, 10_000), None);
}

#[test]
fn an_idle_thread_is_never_stuck_however_long_its_beats_stay() {
    let mut watch = Watch::new();
    assert_eq!(still(&mut watch, [IDLE; 5], 10_000), None);
}

#[test]
fn a_thread_whose_beats_move_every_tick_is_never_stuck() {
    let mut watch = Watch::new();
    for beat in 0..2_000 {
        let snaps = [waiting(beat, 3); 5];
        assert_eq!(watch.check(snaps, OK), None, "tick {beat}");
    }
}

#[test]
fn one_tick_with_nothing_waiting_restarts_the_count() {
    let mut watch = Watch::new();
    let busy = with(0, waiting(1, 1));
    assert_eq!(watch.check(busy, OK), None);
    assert_eq!(still(&mut watch, busy, 299), None);
    assert_eq!(watch.check(with(0, waiting(1, 0)), OK), None);
    assert_eq!(still(&mut watch, busy, 299), None);
    // 598 still ticks in all, yet only 299 since the reset: the 300th since the reset is stuck.
    assert!(watch.check(busy, OK).is_some(), "300 since the reset");
}

#[test]
fn beats_wrapping_from_max_to_zero_count_as_a_change() {
    let mut watch = Watch::new();
    let before = with(3, waiting(u32::MAX, 1));
    assert_eq!(watch.check(before, OK), None);
    assert_eq!(still(&mut watch, before, 100), None);
    let after = with(3, waiting(0, 1));
    assert_eq!(watch.check(after, OK), None);
    // The count restarted at the wrap: 119 more still ticks are not enough.
    assert_eq!(still(&mut watch, after, 119), None);
    assert!(watch.check(after, OK).is_some(), "120 since the wrap");
}

#[test]
fn script_and_workers_at_the_same_tick_give_script_the_root_cause() {
    // Script is still from the first tick (limit 300); Workers' beats move until tick 181, so its
    // 120 still ticks end on the very tick Script's 300 do.
    let mut watch = Watch::new();
    let mut tick = 0u32;
    let mut result = None;
    while result.is_none() && tick < 400 {
        tick += 1;
        let workers_beats = tick.min(181);
        let snaps = [waiting(1, 1), IDLE, IDLE, IDLE, waiting(workers_beats, 4)];
        result = watch.check(snaps, OK);
    }
    let stuck = result.expect("stuck");
    assert_eq!(tick, 301);
    assert_eq!(stuck.watched, Watched::Script);
    assert_eq!(stuck.reason, Reason::ScriptStuck);
}

#[test]
fn slots_filling_behind_a_hung_script_thread_read_script_stuck() {
    // The script is waiting and still from tick 1; the four slots fill at tick 100 and never beat
    // again. Workers' own limit (120) would end at tick 220: the script, the root cause, wins at 301.
    let mut watch = Watch::new();
    let mut tick = 0u32;
    let mut result = None;
    while result.is_none() && tick < 400 {
        tick += 1;
        let taken = if tick < 100 { 0 } else { 4 };
        let snaps = [waiting(1, 1), IDLE, IDLE, IDLE, waiting(7, taken)];
        result = watch.check(snaps, OK);
    }
    let stuck = result.expect("stuck");
    assert_eq!(tick, 301);
    assert_eq!(stuck.watched, Watched::Script);
    assert_eq!(stuck.reason, Reason::ScriptStuck);
}

#[test]
fn a_late_tick_counts_once_not_the_seconds_missed() {
    let mut watch = Watch::new();
    let snaps = with(3, waiting(1, 1));
    assert_eq!(watch.check(snaps, OK), None);
    // One call, ninety seconds later: the watch has no clock, it is one tick.
    assert_eq!(watch.check(snaps, OK), None);
    assert_eq!(still(&mut watch, snaps, LIVE_LIMIT - 2), None);
    assert!(watch.check(snaps, OK).is_some());
}

#[test]
fn once_a_thread_is_returned_the_watch_is_latched() {
    let mut watch = Watch::new();
    let snaps = with(3, waiting(1, 1));
    assert_eq!(watch.check(snaps, OK), None);
    assert!(still(&mut watch, snaps, LIVE_LIMIT).is_some());
    for _ in 0..500 {
        assert_eq!(watch.check(snaps, OK), None);
    }
    assert_eq!(watch.check(snaps, health(true, 99, 1)), None);
}

#[test]
fn the_server_is_not_checked_until_one_call_has_succeeded() {
    let mut watch = Watch::new();
    for ended in 0..100 {
        assert_eq!(
            watch.check([IDLE; 5], health(false, ended + 1, ended)),
            None
        );
    }
    // Nor by silence.
    for _ in 0..500 {
        assert_eq!(watch.check([IDLE; 5], health(false, 0, 100)), None);
    }
}

#[test]
fn three_failures_after_a_success_are_not_stuck_and_the_fourth_is() {
    let mut watch = Watch::new();
    assert_eq!(watch.check([IDLE; 5], health(true, 0, 1)), None);
    assert_eq!(watch.check([IDLE; 5], health(true, 3, 4)), None);
    let stuck = watch
        .check([IDLE; 5], health(true, 4, 5))
        .expect("4 failures");
    assert_eq!(stuck.watched, Watched::Server);
    assert_eq!(stuck.reason, Reason::ServerStuck);
}

#[test]
fn a_success_after_three_failures_resets_the_count() {
    let mut watch = Watch::new();
    assert_eq!(watch.check([IDLE; 5], health(true, 3, 4)), None);
    assert_eq!(watch.check([IDLE; 5], health(true, 0, 5)), None);
    assert_eq!(watch.check([IDLE; 5], health(true, 3, 8)), None);
}

#[test]
fn the_server_is_stuck_when_no_call_ended_for_120_ticks_and_not_for_119() {
    let mut watch = Watch::new();
    assert_eq!(watch.check([IDLE; 5], health(true, 0, 1)), None);
    for _ in 0..119 {
        assert_eq!(watch.check([IDLE; 5], health(true, 0, 1)), None);
    }
    let stuck = watch
        .check([IDLE; 5], health(true, 0, 1))
        .expect("silent 120");
    assert_eq!(stuck.watched, Watched::Server);
    assert_eq!(stuck.still_ticks, 120);
}

#[test]
fn a_call_that_made_no_socket_changes_no_failure_count_and_resets_the_silence() {
    let mut watch = Watch::new();
    assert_eq!(watch.check([IDLE; 5], health(true, 0, 1)), None);
    for _ in 0..119 {
        assert_eq!(watch.check([IDLE; 5], health(true, 0, 1)), None);
    }
    // "Neither": `ended` moves, failures stay 0.
    assert_eq!(watch.check([IDLE; 5], health(true, 0, 2)), None);
    for _ in 0..119 {
        assert_eq!(watch.check([IDLE; 5], health(true, 0, 2)), None);
    }
    assert!(watch.check([IDLE; 5], health(true, 0, 2)).is_some());
}

#[test]
fn watched_names_round_trip_and_follow_the_order_of_the_check() {
    let names: Vec<_> = Watched::ALL.iter().map(|w| w.name()).collect();
    assert_eq!(
        names,
        ["script", "api", "recipe", "live", "workers", "server"]
    );
    for w in Watched::ALL {
        assert_eq!(Watched::from_name(w.name()), Some(w));
    }
    assert_eq!(Watched::from_name("ota"), None);
}
