//! A zone's modes (spec 071): Sowel's impact routes and JSON, the bounds, the file
//! `mode-impacts.json` (read on demand, never held), and the running of the actions when a mode
//! turns on.

mod support;

use std::sync::Arc;

use serde_json::{Value, json};
use solite_core::engine::MODE_IMPACTS_FILE;
use solite_core::home::Home;
use solite_core::modes::{MAX_IMPACT_ACTIONS, MAX_IMPACTS, MAX_IMPACTS_FILE_BYTES};
use solite_core::radio::zcl::Command;
use support::{Garage, Rig, SharedFiles};

const MODES: &str = "/api/v1/modes";

/// A rig whose home reads and writes its impacts in `files`.
fn rig() -> (Rig, SharedFiles) {
    let files = SharedFiles::default();
    let mut rig = Rig::new();
    rig.home.set_impact_storage(Arc::new(files.clone()));
    (rig, files)
}

fn mode(rig: &mut Rig, name: &str) -> String {
    let (status, body) = rig.post(MODES, json!({ "name": name }));
    assert_eq!(status, 201, "{body}");
    body["id"].as_str().unwrap().to_string()
}

fn put(rig: &mut Rig, mode: &str, zone: &str, actions: Value) -> (u16, Value) {
    rig.put(
        &format!("{MODES}/{mode}/impacts/{zone}"),
        json!({ "actions": actions }),
    )
}

fn activate(rig: &mut Rig, mode: &str) {
    assert_eq!(
        rig.post(&format!("{MODES}/{mode}/activate"), json!({})).0,
        200
    );
}

/// An order action on the garage light.
fn off(garage: &Garage) -> Value {
    json!({"type": "order", "equipmentId": garage.light, "orderAlias": "state", "value": false})
}

/// The commands of the orders queued since the last call.
fn queued(rig: &mut Rig) -> Vec<Command> {
    let mut commands = Vec::new();
    while let Some(order) = rig.home.orders().take(rig.now) {
        rig.home.orders().done();
        commands.extend(order.request.commands.iter().map(|c| c.command));
    }
    commands
}

/// The file's impacts, as written.
fn file(files: &SharedFiles) -> Value {
    serde_json::from_str(&files.text(MODE_IMPACTS_FILE).expect("the file")).unwrap()
}

#[test]
fn an_impact_of_each_action_type_has_sowels_field_names() {
    let (mut rig, files) = rig();
    let g = rig.garage();
    let night = mode(&mut rig, "Night");
    let instance = rig.garage_instance(&g, json!({}));
    let actions = json!([
        off(&g),
        {"type": "recipe_toggle", "instanceId": instance, "enabled": false},
        {"type": "recipe_params", "instanceId": instance, "params": {"timeout": "1h"}},
    ]);
    let (status, impact) = put(&mut rig, &night, &g.zone, actions.clone());
    assert_eq!(status, 200, "{impact}");
    assert_eq!(impact["modeId"], night.as_str());
    assert_eq!(impact["zoneId"], g.zone.as_str());
    assert_eq!(impact["actions"], actions);
    assert_eq!(impact["id"].as_str().unwrap().len(), 36);
    assert_eq!(
        impact.as_object().unwrap().len(),
        4,
        "id, modeId, zoneId, actions"
    );
    assert_eq!(file(&files), json!([impact]));
}

#[test]
fn a_new_pair_gives_its_impact_and_writes_the_file() {
    let (mut rig, files) = rig();
    let g = rig.garage();
    let night = mode(&mut rig, "Night");
    assert!(files.text(MODE_IMPACTS_FILE).is_none());
    let (status, impact) = put(&mut rig, &night, &g.zone, json!([off(&g)]));
    assert_eq!(status, 200);
    assert_eq!(files.inner().writes, 1);
    assert_eq!(file(&files), json!([impact]));
}

#[test]
fn the_same_pair_again_replaces_its_actions_and_keeps_its_id() {
    let (mut rig, files) = rig();
    let g = rig.garage();
    let night = mode(&mut rig, "Night");
    let (_, first) = put(&mut rig, &night, &g.zone, json!([off(&g)]));
    let (status, second) = put(&mut rig, &night, &g.zone, json!([]));
    assert_eq!(status, 200);
    assert_eq!(second["id"], first["id"]);
    assert_eq!(second["actions"], json!([]));
    assert_eq!(file(&files).as_array().unwrap().len(), 1, "one per pair");
}

#[test]
fn an_unknown_mode_or_zone_is_a_404() {
    let (mut rig, _files) = rig();
    let g = rig.garage();
    let night = mode(&mut rig, "Night");
    let ghost = "11111111-2222-4333-8444-555555555555";
    assert_eq!(
        put(&mut rig, ghost, &g.zone, json!([])).0,
        404,
        "unknown mode"
    );
    assert_eq!(
        put(&mut rig, &night, ghost, json!([])).0,
        404,
        "unknown zone"
    );
}

#[test]
fn eight_actions_and_a_256_byte_value_pass_nine_actions_a_257_byte_value_or_a_malformed_action_do_not()
 {
    let (mut rig, _files) = rig();
    let g = rig.garage();
    let night = mode(&mut rig, "Night");
    let toggle = json!({"type": "recipe_toggle", "instanceId": "x", "enabled": true});
    let eight = vec![toggle.clone(); MAX_IMPACT_ACTIONS];
    assert_eq!(put(&mut rig, &night, &g.zone, json!(eight)).0, 200);
    let nine = vec![toggle.clone(); MAX_IMPACT_ACTIONS + 1];
    assert_eq!(put(&mut rig, &night, &g.zone, json!(nine)).0, 400);

    // A value is 256 bytes of JSON: the string with its two quotes.
    let order = |text: String| json!([{"type": "order", "equipmentId": g.light, "orderAlias": "state", "value": text}]);
    assert_eq!(
        put(&mut rig, &night, &g.zone, order("v".repeat(254))).0,
        200
    );
    assert_eq!(
        put(&mut rig, &night, &g.zone, order("v".repeat(255))).0,
        400
    );
    let params =
        |text: String| json!([{"type": "recipe_params", "instanceId": "x", "params": {"k": text}}]);
    // `{"k":"` and `"}` are 8 bytes: 248 characters make 256.
    assert_eq!(
        put(&mut rig, &night, &g.zone, params("p".repeat(248))).0,
        200
    );
    assert_eq!(
        put(&mut rig, &night, &g.zone, params("p".repeat(249))).0,
        400
    );

    for bad in [
        json!([{"type": "nothing"}]),
        json!([{"type": "order", "orderAlias": "state"}]),
        json!([{"type": "order", "equipmentId": g.light}]),
        json!([{"type": "recipe_toggle", "instanceId": "x"}]),
        json!([{"type": "recipe_toggle", "enabled": true}]),
        json!([{"type": "recipe_params", "instanceId": "x", "params": [1]}]),
        json!([{"type": "recipe_params", "instanceId": "x"}]),
        json!([3]),
    ] {
        assert_eq!(put(&mut rig, &night, &g.zone, bad.clone()).0, 400, "{bad}");
    }
    let (status, text) = rig.refused(
        "PUT",
        &format!("{MODES}/{night}/impacts/{}", g.zone),
        r#"{"actions":"x"}"#,
    );
    assert_eq!(status, 400, "{text}");
    assert_eq!(
        rig.refused("PUT", &format!("{MODES}/{night}/impacts/{}", g.zone), "{}")
            .0,
        400
    );
}

#[test]
fn a_change_that_would_pass_8_kib_is_a_409_and_the_file_stays() {
    let (mut rig, files) = rig();
    let g = rig.garage();
    let night = mode(&mut rig, "Night");
    let big = |c: &str| {
        let value = c.repeat(252);
        vec![
            json!({"type": "order", "equipmentId": g.light, "orderAlias": "state", "value": value});
            6
        ]
    };
    // An impact of six 256-byte values is about 2.3 KB: three pairs fit, the fourth does not.
    let zones: Vec<String> = (0..4).map(|n| rig.zone(&format!("Zone {n}"))).collect();
    for zone in &zones[..3] {
        assert_eq!(put(&mut rig, &night, zone, json!(big("a"))).0, 200);
    }
    let before = files.text(MODE_IMPACTS_FILE).unwrap();
    assert!(before.len() <= MAX_IMPACTS_FILE_BYTES);
    let (status, body) = put(&mut rig, &night, &zones[3], json!(big("b")));
    assert_eq!(
        (status, body["error"].as_str()),
        (409, Some("Mode impacts are full"))
    );
    assert_eq!(files.text(MODE_IMPACTS_FILE).unwrap(), before);
    // Growing a pair past the cap is refused too, and it keeps its old actions.
    let small = json!([off(&g)]);
    assert_eq!(put(&mut rig, &night, &zones[3], small).0, 200);
    let after_small = files.text(MODE_IMPACTS_FILE).unwrap();
    assert_eq!(put(&mut rig, &night, &zones[3], json!(big("c"))).0, 409);
    assert_eq!(files.text(MODE_IMPACTS_FILE).unwrap(), after_small);
}

#[test]
fn a_failed_write_is_a_500_and_the_file_stays() {
    let (mut rig, files) = rig();
    let g = rig.garage();
    let night = mode(&mut rig, "Night");
    put(&mut rig, &night, &g.zone, json!([off(&g)]));
    let before = files.text(MODE_IMPACTS_FILE).unwrap();
    files.inner().fail_writes = true;
    let (status, _) = put(&mut rig, &night, &g.zone, json!([]));
    assert_eq!(status, 500);
    assert_eq!(files.text(MODE_IMPACTS_FILE).unwrap(), before);
    files.inner().fail_writes = false;
    assert_eq!(put(&mut rig, &night, &g.zone, json!([])).0, 200);
}

#[test]
fn an_unknown_equipment_or_instance_is_accepted_and_skipped_when_the_mode_turns_on() {
    let (mut rig, _files) = rig();
    let g = rig.garage();
    let night = mode(&mut rig, "Night");
    let ghost = "11111111-2222-4333-8444-555555555555";
    let actions = json!([
        {"type": "order", "equipmentId": ghost, "orderAlias": "state", "value": false},
        {"type": "recipe_toggle", "instanceId": ghost, "enabled": true},
        {"type": "recipe_params", "instanceId": ghost, "params": {"a": 1}},
        off(&g),
    ]);
    assert_eq!(put(&mut rig, &night, &g.zone, actions).0, 200);
    activate(&mut rig, &night);
    assert_eq!(
        queued(&mut rig),
        [Command::Off],
        "the last action still ran"
    );
}

#[test]
fn the_32_pairs_are_accepted_and_the_33rd_is_a_409() {
    let (mut rig, files) = rig();
    let toggle = json!([{"type": "recipe_toggle", "instanceId": "x", "enabled": true}]);
    let modes: Vec<String> = (0..8)
        .map(|n| mode(&mut rig, &format!("Mode {n}")))
        .collect();
    let zones: Vec<String> = (0..5).map(|n| rig.zone(&format!("Zone {n}"))).collect();
    let pairs: Vec<(&String, &String)> = modes
        .iter()
        .flat_map(|m| zones.iter().map(move |z| (m, z)))
        .collect();
    for (m, z) in &pairs[..MAX_IMPACTS] {
        assert_eq!(put(&mut rig, m, z, toggle.clone()).0, 200);
    }
    let (m, z) = pairs[MAX_IMPACTS];
    let (status, body) = put(&mut rig, m, z, toggle.clone());
    assert_eq!(
        (status, body["error"].as_str()),
        (409, Some("Mode impacts are full"))
    );
    assert_eq!(file(&files).as_array().unwrap().len(), MAX_IMPACTS);
    // A pair that has its impact can still change.
    let (m, z) = pairs[0];
    assert_eq!(put(&mut rig, m, z, json!([])).0, 200);
}

#[test]
fn an_impact_is_deleted_204_and_one_that_is_not_there_is_a_404() {
    let (mut rig, files) = rig();
    let g = rig.garage();
    let night = mode(&mut rig, "Night");
    put(&mut rig, &night, &g.zone, json!([off(&g)]));
    let path = format!("{MODES}/{night}/impacts/{}", g.zone);
    assert_eq!(rig.delete(&path).0, 204);
    assert_eq!(file(&files), json!([]));
    assert_eq!(rig.delete(&path).0, 404);
}

#[test]
fn a_zones_impacts_are_listed_empty_for_a_zone_with_none_and_404_for_an_unknown_zone() {
    let (mut rig, _files) = rig();
    let g = rig.garage();
    let other = rig.zone("Cellar");
    let (night, day) = (mode(&mut rig, "Night"), mode(&mut rig, "Day"));
    put(&mut rig, &night, &g.zone, json!([off(&g)]));
    put(&mut rig, &day, &g.zone, json!([]));
    put(&mut rig, &day, &other, json!([]));
    let (status, list) = rig.get(&format!("/api/v1/zones/{}/mode-impacts", g.zone));
    assert_eq!(status, 200);
    let mut modes: Vec<&str> = list
        .as_array()
        .unwrap()
        .iter()
        .map(|i| i["modeId"].as_str().unwrap())
        .collect();
    modes.sort_unstable();
    let mut expected = vec![night.as_str(), day.as_str()];
    expected.sort_unstable();
    assert_eq!(modes, expected);
    let empty = rig.zone("Attic");
    assert_eq!(
        rig.get(&format!("/api/v1/zones/{empty}/mode-impacts")),
        (200, json!([]))
    );
    let ghost = "11111111-2222-4333-8444-555555555555";
    assert_eq!(
        rig.get(&format!("/api/v1/zones/{ghost}/mode-impacts")).0,
        404
    );
}

#[test]
fn a_mode_is_served_with_its_impacts() {
    let (mut rig, _files) = rig();
    let g = rig.garage();
    let night = mode(&mut rig, "Night");
    let day = mode(&mut rig, "Day");
    let (_, impact) = put(&mut rig, &night, &g.zone, json!([off(&g)]));
    let (_, one) = rig.get(&format!("{MODES}/{night}"));
    assert_eq!(one["impacts"], json!([impact]));
    let (_, list) = rig.get(MODES);
    let by_id = |id: &str| {
        list.as_array()
            .unwrap()
            .iter()
            .find(|m| m["id"] == id)
            .unwrap()
            .clone()
    };
    assert_eq!(by_id(&night)["impacts"], json!([impact]));
    assert_eq!(by_id(&day)["impacts"], json!([]));
}

#[test]
fn turning_a_mode_on_sends_its_order_as_the_equipment_route_does() {
    let (mut rig, _files) = rig();
    let g = rig.garage();
    let night = mode(&mut rig, "Night");
    put(&mut rig, &night, &g.zone, json!([off(&g)]));
    assert!(queued(&mut rig).is_empty());
    activate(&mut rig, &night);
    assert_eq!(queued(&mut rig), [Command::Off]);
}

#[test]
fn turning_a_mode_on_disables_an_instance_and_replaces_its_params_keeping_the_others() {
    let (mut rig, _files) = rig();
    let g = rig.garage();
    let instance = rig.garage_instance(&g, json!({}));
    let night = mode(&mut rig, "Night");
    let actions = json!([
        {"type": "recipe_toggle", "instanceId": instance, "enabled": false},
        {"type": "recipe_params", "instanceId": instance, "params": {"timeout": "1h"}},
    ]);
    put(&mut rig, &night, &g.zone, actions);
    activate(&mut rig, &night);
    // The actions on an instance are the recipes' task's: they run a moment after the request.
    rig.settle();
    let (_, list) = rig.get("/api/v1/recipe-instances");
    let found = list
        .as_array()
        .unwrap()
        .iter()
        .find(|i| i["id"] == instance.as_str())
        .unwrap();
    assert_eq!(found["enabled"], false);
    assert_eq!(found["params"]["timeout"], "1h");
    assert_eq!(found["params"]["zone"], g.zone.as_str(), "the others kept");
    assert_eq!(found["params"]["lights"], json!([g.light]));
}

#[test]
fn an_action_whose_equipment_is_gone_is_skipped_and_the_next_one_runs() {
    let (mut rig, _files) = rig();
    let g = rig.garage();
    let instance = rig.garage_instance(&g, json!({}));
    let second = {
        let relay = rig.relay(0x7B);
        rig.equipment("Second", "light_onoff", &g.zone, &[&relay])
    };
    let night = mode(&mut rig, "Night");
    let on = |id: &str| json!({"type": "order", "equipmentId": id, "orderAlias": "state", "value": true});
    let actions = json!([
        on(&second),
        {"type": "recipe_toggle", "instanceId": instance, "enabled": false},
        off(&g),
    ]);
    put(&mut rig, &night, &g.zone, actions);
    assert_eq!(rig.delete(&format!("/api/v1/equipments/{second}")).0, 204);
    activate(&mut rig, &night);
    // The actions on an instance are the recipes' task's: they run a moment after the request.
    rig.settle();
    // The toggle stops the instance, which switches its light off; then the last action's Off.
    let commands = queued(&mut rig);
    assert!(
        !commands.contains(&Command::On),
        "the gone equipment's order was skipped"
    );
    assert_eq!(commands.last(), Some(&Command::Off), "the last action ran");
    let (_, list) = rig.get("/api/v1/recipe-instances");
    assert_eq!(
        list[0]["enabled"], false,
        "the action after the skipped one ran"
    );
}

#[test]
fn a_grouped_mode_switches_its_siblings_off_first_without_running_theirs() {
    let (mut rig, _files) = rig();
    let g = rig.garage();
    let hub = rig.home.live();
    let client = hub.connect().unwrap();
    assert!(hub.subscribe(client, r#"{"type":"subscribe","topics":["modes"]}"#));
    let make = |rig: &mut Rig, name: &str| {
        let (status, body) = rig.post(MODES, json!({"name": name, "group": "Presence"}));
        assert_eq!(status, 201);
        body["id"].as_str().unwrap().to_string()
    };
    let (home, away) = (make(&mut rig, "Home"), make(&mut rig, "Away"));
    let on = json!({"type": "order", "equipmentId": g.light, "orderAlias": "state", "value": true});
    put(&mut rig, &home, &g.zone, json!([on]));
    put(&mut rig, &away, &g.zone, json!([off(&g)]));
    activate(&mut rig, &home);
    assert_eq!(queued(&mut rig), [Command::On]);
    activate(&mut rig, &away);
    assert_eq!(
        queued(&mut rig),
        [Command::Off],
        "only the mode turned on ran its impacts"
    );
    let batch: Vec<Value> = serde_json::from_str(&hub.take_batch(client).unwrap()).unwrap();
    let seen: Vec<(String, String)> = batch
        .iter()
        .filter(|e| e["type"].as_str().is_some_and(|t| t.starts_with("mode.")))
        .map(|e| {
            (
                e["type"].as_str().unwrap().to_string(),
                e["modeName"].as_str().unwrap_or("").to_string(),
            )
        })
        .filter(|(t, _)| t.starts_with("mode.a") || t.starts_with("mode.d"))
        .collect();
    let tail: Vec<(&str, &str)> = seen
        .iter()
        .rev()
        .take(2)
        .rev()
        .map(|(t, n)| (t.as_str(), n.as_str()))
        .collect();
    assert_eq!(
        tail,
        [("mode.deactivated", "Home"), ("mode.activated", "Away")],
        "the sibling is off, then the mode is on"
    );
}

#[test]
fn a_mode_already_on_runs_nothing_and_sends_no_event() {
    let (mut rig, _files) = rig();
    let g = rig.garage();
    let night = mode(&mut rig, "Night");
    put(&mut rig, &night, &g.zone, json!([off(&g)]));
    activate(&mut rig, &night);
    assert_eq!(queued(&mut rig), [Command::Off]);
    let hub = rig.home.live();
    let client = hub.connect().unwrap();
    assert!(hub.subscribe(client, r#"{"type":"subscribe","topics":["modes"]}"#));
    activate(&mut rig, &night);
    assert!(queued(&mut rig).is_empty(), "nothing ran");
    assert!(hub.take_batch(client).is_none(), "no event");
}

#[test]
fn turning_a_mode_off_runs_nothing() {
    let (mut rig, _files) = rig();
    let g = rig.garage();
    let night = mode(&mut rig, "Night");
    put(&mut rig, &night, &g.zone, json!([off(&g)]));
    activate(&mut rig, &night);
    queued(&mut rig);
    assert_eq!(
        rig.post(&format!("{MODES}/{night}/deactivate"), json!({}))
            .0,
        200
    );
    assert!(queued(&mut rig).is_empty());
}

#[test]
fn mode_activated_keeps_sowels_shape_with_no_impact_count() {
    let (mut rig, _files) = rig();
    let g = rig.garage();
    let night = mode(&mut rig, "Night");
    put(&mut rig, &night, &g.zone, json!([off(&g)]));
    let hub = rig.home.live();
    let client = hub.connect().unwrap();
    assert!(hub.subscribe(client, r#"{"type":"subscribe","topics":["modes"]}"#));
    activate(&mut rig, &night);
    let batch: Vec<Value> = serde_json::from_str(&hub.take_batch(client).unwrap()).unwrap();
    assert_eq!(
        batch[0],
        json!({"type": "mode.activated", "modeId": night, "modeName": "Night"})
    );
}

#[test]
fn applying_a_mode_to_a_zone_runs_that_impact_even_when_the_mode_is_on_and_404_without_one() {
    let (mut rig, _files) = rig();
    let g = rig.garage();
    let cellar = rig.zone("Cellar");
    let night = mode(&mut rig, "Night");
    put(&mut rig, &night, &g.zone, json!([off(&g)]));
    activate(&mut rig, &night);
    queued(&mut rig);
    let path = format!("{MODES}/{night}/apply-to-zone");
    assert_eq!(
        rig.post(&format!("{path}/{}", g.zone), json!({})),
        (200, json!({"ok": true}))
    );
    assert_eq!(queued(&mut rig), [Command::Off], "run again");
    assert_eq!(rig.post(&format!("{path}/{cellar}"), json!({})).0, 404);
    let ghost = "11111111-2222-4333-8444-555555555555";
    assert_eq!(
        rig.post(
            &format!("{MODES}/{ghost}/apply-to-zone/{cellar}"),
            json!({})
        )
        .0,
        404
    );
}

#[test]
fn deleting_a_mode_a_zone_or_resetting_the_factory_drops_their_impacts() {
    let (mut rig, files) = rig();
    let (a, b) = (rig.zone("A"), rig.zone("B"));
    let (night, day) = (mode(&mut rig, "Night"), mode(&mut rig, "Day"));
    let toggle = json!([{"type": "recipe_toggle", "instanceId": "x", "enabled": true}]);
    for (m, z) in [(&night, &a), (&night, &b), (&day, &a), (&day, &b)] {
        put(&mut rig, m, z, toggle.clone());
    }
    assert_eq!(rig.delete(&format!("{MODES}/{night}")).0, 204);
    assert_eq!(
        file(&files).as_array().unwrap().len(),
        2,
        "Night's two gone"
    );
    assert_eq!(rig.delete(&format!("/api/v1/zones/{a}")).0, 204);
    let left = file(&files);
    assert_eq!(left.as_array().unwrap().len(), 1, "A's gone");
    assert_eq!(left[0]["modeId"], day.as_str());
    assert_eq!(left[0]["zoneId"], b.as_str());
    let now = rig.now;
    rig.home.factory_reset(now).unwrap();
    assert!(
        files.text(MODE_IMPACTS_FILE).is_none(),
        "the reset deletes the file"
    );
}

#[test]
fn an_impact_of_a_mode_or_a_zone_deleted_while_a_backup_reads_is_ignored_and_dropped_at_the_next_change()
 {
    let (mut rig, files) = rig();
    let (a, b) = (rig.zone("A"), rig.zone("B"));
    let (night, day) = (mode(&mut rig, "Night"), mode(&mut rig, "Day"));
    let toggle = json!([{"type": "recipe_toggle", "instanceId": "x", "enabled": true}]);
    for (m, z) in [(&night, &a), (&night, &b), (&day, &a), (&day, &b)] {
        put(&mut rig, m, z, toggle.clone());
    }
    // A backup reads the files: the file cannot be written, the deletions still go through.
    let ticket = rig.home.backup_state().begin(false).unwrap();
    assert!(ticket.hold_for_export());
    assert_eq!(rig.delete(&format!("{MODES}/{night}")).0, 204);
    assert_eq!(rig.delete(&format!("/api/v1/zones/{a}")).0, 204);
    assert_eq!(file(&files).as_array().unwrap().len(), 4, "not written");
    // Read as the one impact that is left, whatever the file says.
    let (_, list) = rig.get(MODES);
    let impacts: Vec<&Value> = list
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|m| m["impacts"].as_array().unwrap())
        .collect();
    assert_eq!(impacts.len(), 1);
    assert_eq!(rig.get(&format!("/api/v1/zones/{a}/mode-impacts")).0, 404);
    drop(ticket);
    // The next change writes the file without the orphans, which never counted toward the caps.
    put(&mut rig, &day, &b, json!([]));
    let left = file(&files);
    assert_eq!(left.as_array().unwrap().len(), 1);
    assert_eq!(left[0]["modeId"], day.as_str());
}

/// A storage that keeps what the box's wrapper runs on an internal stack: only `read_capped`,
/// `write` and `remove` reach it; any other call is refused as the PSRAM stack's guard refuses.
#[derive(Clone)]
struct OnlyJobCalls(SharedFiles);

impl solite_core::engine::Storage for OnlyJobCalls {
    fn read(&self, name: &str) -> Result<Option<String>, String> {
        Err(format!(
            "{name}: a read that does not go through read_capped"
        ))
    }

    fn read_capped(&self, name: &str, max: usize) -> Result<Option<String>, String> {
        Ok(self.0.read(name)?.filter(|text| text.len() <= max))
    }

    fn write(
        &self,
        name: &str,
        next: &mut dyn FnMut() -> std::io::Result<Option<String>>,
    ) -> Result<(), String> {
        self.0.write(name, next)
    }

    fn remove(&self, name: &str) -> Result<(), String> {
        self.0.remove(name)
    }

    fn locate(&self, name: &str) -> String {
        self.0.locate(name)
    }
}

#[test]
fn every_flash_access_of_the_impacts_is_a_read_capped_a_write_or_a_remove() {
    let files = SharedFiles::default();
    let mut rig = Rig::new();
    rig.home
        .set_impact_storage(Arc::new(OnlyJobCalls(files.clone())));
    let g = rig.garage();
    let night = mode(&mut rig, "Night");
    assert_eq!(put(&mut rig, &night, &g.zone, json!([off(&g)])).0, 200);
    assert_eq!(rig.get(MODES).0, 200);
    assert_eq!(rig.get(&format!("{MODES}/{night}")).0, 200);
    assert_eq!(
        rig.get(&format!("/api/v1/zones/{}/mode-impacts", g.zone)).0,
        200
    );
    activate(&mut rig, &night);
    assert_eq!(
        queued(&mut rig),
        [Command::Off],
        "the impact was read and run"
    );
    assert_eq!(
        rig.post(
            &format!("{MODES}/{night}/apply-to-zone/{}", g.zone),
            json!({})
        )
        .0,
        200
    );
    assert_eq!(queued(&mut rig), [Command::Off]);
    assert_eq!(
        rig.delete(&format!("{MODES}/{night}/impacts/{}", g.zone)).0,
        204
    );
    put(&mut rig, &night, &g.zone, json!([]));
    assert_eq!(rig.delete(&format!("{MODES}/{night}")).0, 204);
    assert_eq!(file(&files), json!([]));
    let now = rig.now;
    rig.home.factory_reset(now).unwrap();
    assert!(files.text(MODE_IMPACTS_FILE).is_none());
}

#[test]
fn a_missing_a_too_large_or_a_broken_file_is_no_impact_and_is_rewritten_at_the_next_change() {
    let (mut rig, files) = rig();
    let g = rig.garage();
    let night = mode(&mut rig, "Night");
    let list = |rig: &mut Rig| rig.get(&format!("/api/v1/zones/{}/mode-impacts", g.zone)).1;
    assert_eq!(list(&mut rig), json!([]), "missing");
    for text in [
        "x".repeat(MAX_IMPACTS_FILE_BYTES + 1),
        "{not json".to_string(),
    ] {
        files.put(MODE_IMPACTS_FILE, &text);
        assert_eq!(list(&mut rig), json!([]));
        assert_eq!(rig.get(MODES).0, 200, "the modes still work");
        activate(&mut rig, &night);
        assert_eq!(files.inner().writes, 0, "not rewritten when read");
        assert_eq!(files.text(MODE_IMPACTS_FILE).unwrap(), text);
        put(&mut rig, &night, &g.zone, json!([off(&g)]));
        assert_eq!(file(&files).as_array().unwrap().len(), 1, "rewritten");
        assert_eq!(
            rig.delete(&format!("{MODES}/{night}/impacts/{}", g.zone)).0,
            204
        );
        rig.post(&format!("{MODES}/{night}/deactivate"), json!({}));
        files.inner().writes = 0;
    }
}

#[test]
fn an_impact_is_still_there_when_the_home_is_loaded_again() {
    let (mut rig, files) = rig();
    let g = rig.garage();
    let night = mode(&mut rig, "Night");
    let (_, impact) = put(&mut rig, &night, &g.zone, json!([off(&g)]));
    // A restart: the home is built again over the same storage.
    let (zones, equipments, modes) = (
        rig.home.zones().list().to_vec(),
        rig.home.equipments().list().to_vec(),
        rig.home.modes().clone(),
    );
    let devices = rig.home.devices.snapshot();
    let mut home = Home::from_parts(
        solite_core::devices::Devices::from_list(devices),
        zones,
        equipments,
        rig.now,
    );
    home.load_modes(modes, false);
    home.set_impact_storage(Arc::new(files.clone()));
    rig.home = home;
    let (_, one) = rig.get(&format!("{MODES}/{night}"));
    assert_eq!(one["impacts"], json!([impact]));
    activate(&mut rig, &night);
    assert_eq!(queued(&mut rig), [Command::Off]);
}

// ---- Spec 094: a ventilation's speed in a mode ----

/// A ventilation of two relays (`low`, `high`) in the garage's zone.
fn ventilation(rig: &mut Rig, zone: &str) -> String {
    let low = rig.relay(0x7A);
    let high = rig.relay(0x7B);
    let id = rig.equipment("Ventilation", "vmc", zone, &[&low]);
    let (_, body) = rig.get(&format!("/api/v1/devices/{high}"));
    let order = body["orders"][0]["id"].as_str().unwrap().to_string();
    let (status, _) = rig.post(
        &format!("/api/v1/equipments/{id}/order-bindings"),
        json!({"deviceOrderId": order, "alias": "high"}),
    );
    assert_eq!(status, 201);
    id
}

#[test]
fn a_mode_whose_impact_orders_speed_v2_goes_through_prepare_break_first() {
    let (mut rig, _files) = rig();
    let g = rig.garage();
    let vmc = ventilation(&mut rig, &g.zone);
    let night = mode(&mut rig, "Night");
    let action = json!({"type": "order", "equipmentId": vmc, "orderAlias": "speed", "value": "v2"});
    put(&mut rig, &night, &g.zone, json!([action]));
    activate(&mut rig, &night);
    let order = rig.home.orders().take(rig.now).expect("queued");
    rig.home.orders().done();
    assert_eq!(order.request.alias, "speed");
    assert!(order.request.ordered.is_some(), "ordered");
    assert_eq!(
        order
            .request
            .commands
            .iter()
            .map(|c| c.command)
            .collect::<Vec<_>>(),
        [Command::Off, Command::On]
    );
    // The break step is the `low` relay's: its address comes first.
    assert_eq!(order.request.commands[0].eui64[7], 0x7A);
    assert_eq!(order.request.commands[1].eui64[7], 0x7B);
}

#[test]
fn impacts_on_low_and_high_both_on_are_ordinary_orders_and_energise_both_as_sowels() {
    let (mut rig, _files) = rig();
    let g = rig.garage();
    let vmc = ventilation(&mut rig, &g.zone);
    let night = mode(&mut rig, "Night");
    let on = |alias: &str| json!({"type": "order", "equipmentId": vmc, "orderAlias": alias, "value": true});
    put(&mut rig, &night, &g.zone, json!([on("low"), on("high")]));
    activate(&mut rig, &night);
    let mut requests = Vec::new();
    while let Some(order) = rig.home.orders().take(rig.now) {
        rig.home.orders().done();
        requests.push(order.request);
    }
    assert_eq!(requests.len(), 2);
    for request in &requests {
        assert_eq!(request.ordered, None, "{}", request.alias);
        assert_eq!(
            request
                .commands
                .iter()
                .map(|c| c.command)
                .collect::<Vec<_>>(),
            [Command::On]
        );
    }
    assert_eq!(
        requests
            .iter()
            .map(|r| r.alias.as_str())
            .collect::<Vec<_>>(),
        ["low", "high"],
        "no refusal: the interlock is in `speed` only"
    );
}

#[test]
fn a_mode_disables_sixteen_instances_none_is_dropped() {
    let (mut rig, _files) = rig();
    let g = rig.garage();
    // A script holds 4 instances at most: four copies of the script, four instances each.
    let clock: solite_core::recipes::ScriptClock = std::sync::Arc::new(|| 0);
    let mut ids: Vec<String> = Vec::new();
    for copy in 0..4 {
        let source = support::MOTION_LIGHT.replace(
            r#"id: "motion-light","#,
            &format!(r#"id: "motion-light-{copy}","#),
        );
        rig.load_script(
            &source,
            std::sync::Arc::new(solite_core::recipes::script::SystemRuntimes),
            clock.clone(),
        )
        .unwrap();
        for _ in 0..4 {
            let (status, body) = rig.post(
                "/api/v1/recipe-instances",
                json!({"recipeId": format!("motion-light-{copy}"),
                       "params": {"zone": g.zone, "lights": [g.light], "timeout": "20s"}}),
            );
            assert_eq!(status, 201, "{body}");
            ids.push(body["id"].as_str().unwrap().to_string());
        }
    }
    let other = rig.zone("Other");
    let away = mode(&mut rig, "Away");
    let toggles = |part: &[String]| -> Vec<Value> {
        part.iter()
            .map(|id| json!({"type": "recipe_toggle", "instanceId": id, "enabled": false}))
            .collect()
    };
    assert_eq!(
        put(&mut rig, &away, &g.zone, json!(toggles(&ids[..8]))).0,
        200
    );
    assert_eq!(
        put(&mut rig, &away, &other, json!(toggles(&ids[8..]))).0,
        200
    );
    activate(&mut rig, &away);
    rig.settle();
    let (_, list) = rig.get("/api/v1/recipe-instances");
    let list = list.as_array().unwrap();
    assert_eq!(list.len(), 16);
    assert!(
        list.iter().all(|i| i["enabled"] == false),
        "every instance was disabled by the one activation"
    );
}

#[test]
fn two_params_actions_on_one_instance_both_apply_in_order() {
    let (mut rig, _files) = rig();
    let g = rig.garage();
    let instance = rig.garage_instance(&g, json!({}));
    let other = rig.zone("Other");
    let night = mode(&mut rig, "Night");
    let params =
        |part: Value| json!([{"type": "recipe_params", "instanceId": instance, "params": part}]);
    put(
        &mut rig,
        &night,
        &g.zone,
        params(json!({"timeout": "1h", "luxThreshold": 10})),
    );
    put(
        &mut rig,
        &night,
        &other,
        params(json!({"luxThreshold": 50})),
    );
    activate(&mut rig, &night);
    rig.settle();
    let (_, list) = rig.get("/api/v1/recipe-instances");
    let found = &list.as_array().unwrap()[0];
    assert_eq!(
        found["params"]["timeout"], "1h",
        "the first action's key kept"
    );
    assert_eq!(
        found["params"]["luxThreshold"], 50,
        "the later action wins on a key"
    );
    assert_eq!(found["params"]["zone"], g.zone.as_str());
}

/// A mode whose impact on the garage zone turns the instance `enabled` or not.
fn toggling_mode(rig: &mut Rig, name: &str, g: &Garage, instance: &str, enabled: bool) -> String {
    let id = mode(rig, name);
    let actions = json!([{"type": "recipe_toggle", "instanceId": instance, "enabled": enabled}]);
    assert_eq!(put(rig, &id, &g.zone, actions).0, 200);
    id
}

fn enabled(rig: &mut Rig) -> bool {
    let (_, list) = rig.get("/api/v1/recipe-instances");
    list[0]["enabled"].as_bool().unwrap()
}

#[test]
fn away_then_home_then_away_again_while_the_task_is_behind_ends_in_away() {
    let (mut rig, _files) = rig();
    let g = rig.garage();
    let instance = rig.garage_instance(&g, json!({}));
    let away = toggling_mode(&mut rig, "Away", &g, &instance, false);
    let home = toggling_mode(&mut rig, "Home", &g, &instance, true);
    activate(&mut rig, &away);
    activate(&mut rig, &home);
    // Away again: off first (nothing runs), then on, the task still has not run anything.
    assert_eq!(
        rig.post(&format!("{MODES}/{away}/deactivate"), json!({})).0,
        200
    );
    activate(&mut rig, &away);
    rig.settle();
    assert!(!enabled(&mut rig), "the latest activation, Away, wins");
}

#[test]
fn a_zone_applied_after_another_modes_activation_is_the_last_word() {
    let (mut rig, _files) = rig();
    let g = rig.garage();
    let instance = rig.garage_instance(&g, json!({}));
    let away = toggling_mode(&mut rig, "Away", &g, &instance, false);
    let home = toggling_mode(&mut rig, "Home", &g, &instance, true);
    activate(&mut rig, &away);
    activate(&mut rig, &home);
    let path = format!("{MODES}/{away}/apply-to-zone/{}", g.zone);
    assert_eq!(rig.post(&path, json!({})).0, 200);
    rig.settle();
    assert!(
        !enabled(&mut rig),
        "Away's zone, applied last, is not covered by its older activation"
    );
}
