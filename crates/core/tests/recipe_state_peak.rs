//! The snapshot of `recipe-state.json` with several running instances (spec 098, R1): the engine
//! keeps no copy of a running instance's state, it asks the recipe for it, one instance at a time,
//! as it writes the entry. One test only in this file, so the counting allocator sees nothing
//! else. The file holds each instance's own state, as before; the peak of the write grows by the
//! text of the chunk it builds and one state, never by the states of all the instances at once.

mod support;

use std::sync::Arc;

use peak_alloc::PeakAlloc;
use serde_json::json;
use solite_core::home::ListCursor;
use solite_core::recipes::ScriptClock;
use solite_core::recipes::script::SystemRuntimes;
use support::*;

#[global_allocator]
static ALLOCATOR: PeakAlloc = PeakAlloc;

/// Keeps a state of about 480 bytes that differs from one instance to the next (its `tag`).
const KEEPER: &str = r#"
recipe({
  api: 1,
  id: "keeper",
  name: "Keeper",
  description: "Keeps a long state",
  icon: "Settings",
  slots: {
    zone: { type: "zone", name: "Zone", required: true },
    tag: { type: "text", name: "Tag", required: true },
  },
  start: function (api) {
    api.state.set("s", api.params.tag + "-" + "y".repeat(470));
  },
});
"#;

#[test]
fn the_snapshot_asks_each_instances_state_one_at_a_time_and_writes_each_as_it_is() {
    let mut rig = Rig::new();
    let g = rig.garage();
    let clock: ScriptClock = Arc::new(|| 0);
    rig.home
        .load_script_recipe(KEEPER, Arc::new(SystemRuntimes), clock)
        .unwrap();
    let tags = ["a1", "b2", "c3", "d4"];
    for tag in tags {
        let (status, body) = rig.post(
            "/api/v1/recipe-instances",
            json!({"recipeId": "keeper", "params": {"zone": g.zone, "tag": tag}}),
        );
        assert_eq!(status, 201, "{body}");
    }
    let base = ALLOCATOR.current_usage();
    ALLOCATOR.reset_peak_usage();
    let mut cursor = ListCursor::saved_recipe_state(&rig.home);
    let mut file = String::new();
    while let Some(chunk) = cursor.next_chunk(&rig.home).unwrap() {
        file.push_str(&chunk);
    }
    let growth = ALLOCATOR.peak_usage().saturating_sub(base);
    for tag in tags {
        assert!(
            file.contains(&format!("{tag}-yyyy")),
            "the file lacks the state of {tag}"
        );
    }
    let state = 480;
    println!(
        "recipe-state.json of {} instances: {} bytes, the peak of the write grew by {growth} bytes",
        tags.len(),
        file.len()
    );
    // The file (the chunk is built in one text, then appended: twice at most) and one state at a
    // time: not one state more for each instance.
    assert!(
        growth <= 2 * file.len() + state + 512,
        "the write grew the peak by {growth} bytes for a file of {} bytes",
        file.len()
    );
}
