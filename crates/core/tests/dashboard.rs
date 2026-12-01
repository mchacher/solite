//! The dashboard's widgets (spec 075): Sowel's routes and JSON, the bounds, the file
//! `dashboard-widgets.json` (read on demand, never held), the cascades and the factory reset.

mod support;

use std::sync::Arc;

use serde_json::{Value, json};
use solite_core::auth::{Account, Language, PasswordHash, SowelLink};
use solite_core::dashboard::{MAX_WIDGETS, MAX_WIDGETS_FILE_BYTES};
use solite_core::devices::Id;
use solite_core::engine::DASHBOARD_FILE;
use solite_core::home::Home;
use support::{Rig, SharedFiles, T0};

const WIDGETS: &str = "/api/v1/dashboard/widgets";
const ORDER: &str = "/api/v1/dashboard/widgets/order";

/// A rig whose home reads and writes its widgets in `files`.
fn rig() -> (Rig, SharedFiles) {
    let files = SharedFiles::default();
    let mut rig = Rig::new();
    rig.home.set_impact_storage(Arc::new(files.clone()));
    (rig, files)
}

/// The file's widgets, as written.
fn file(files: &SharedFiles) -> Value {
    serde_json::from_str(&files.text(DASHBOARD_FILE).expect("the file")).unwrap()
}

fn ids(list: &Value) -> Vec<String> {
    list.as_array()
        .unwrap()
        .iter()
        .map(|w| w["id"].as_str().unwrap().to_string())
        .collect()
}

fn equipment_widget(rig: &mut Rig, equipment: &str) -> (u16, Value) {
    rig.post(
        WIDGETS,
        json!({"type": "equipment", "equipmentId": equipment}),
    )
}

/// A widget of the garage light; its id.
fn pinned(rig: &mut Rig, light: &str) -> String {
    let (status, body) = equipment_widget(rig, light);
    assert_eq!(status, 201, "{body}");
    body["id"].as_str().unwrap().to_string()
}

#[test]
fn no_file_is_no_widget() {
    let (mut rig, files) = rig();
    assert_eq!(rig.get(WIDGETS), (200, json!([])));
    assert!(
        files.text(DASHBOARD_FILE).is_none(),
        "a read writes nothing"
    );
}

#[test]
fn an_equipment_then_a_zone_widget_are_listed_in_order_with_sowels_fields() {
    let (mut rig, files) = rig();
    let g = rig.garage();
    let (status, first) = rig.post(
        WIDGETS,
        json!({"type": "equipment", "equipmentId": g.light, "label": "Lamp", "icon": "sun"}),
    );
    assert_eq!(status, 201, "{first}");
    assert_eq!(first["type"], "equipment");
    assert_eq!(first["equipmentId"], g.light.as_str());
    assert_eq!(first["label"], "Lamp");
    assert_eq!(first["icon"], "sun");
    assert_eq!(first["displayOrder"], 0);
    assert!(first["createdAt"].as_str().unwrap().ends_with('Z'));
    for absent in ["zoneId", "family", "config", "recipeInstanceId"] {
        assert!(first.get(absent).is_none(), "{absent} is omitted");
    }
    let (status, second) = rig.post(
        WIDGETS,
        json!({"type": "zone", "zoneId": g.zone, "family": "lights"}),
    );
    assert_eq!(status, 201, "{second}");
    assert_eq!(second["displayOrder"], 1);
    assert_eq!(second["zoneId"], g.zone.as_str());
    assert_eq!(second["family"], "lights");
    assert!(second.get("equipmentId").is_none());
    let (status, list) = rig.get(WIDGETS);
    assert_eq!(status, 200);
    assert_eq!(list, json!([first, second]));
    assert_eq!(file(&files), list, "the file holds the same");
}

#[test]
fn a_create_for_something_that_does_not_exist_or_is_not_served_is_400() {
    let (mut rig, _) = rig();
    let g = rig.garage();
    let ghost = "11111111-2222-4333-8444-555555555555";
    let (status, body) = equipment_widget(&mut rig, ghost);
    assert_eq!(
        (status, &body["error"]),
        (400, &json!("Equipment not found"))
    );
    let (status, body) = equipment_widget(&mut rig, "not-an-id");
    assert_eq!(
        (status, &body["error"]),
        (400, &json!("Equipment not found"))
    );
    let (status, body) = rig.post(
        WIDGETS,
        json!({"type": "zone", "zoneId": ghost, "family": "lights"}),
    );
    assert_eq!((status, &body["error"]), (400, &json!("Zone not found")));
    let (status, body) = rig.post(
        WIDGETS,
        json!({"type": "recipe", "recipeInstanceId": ghost}),
    );
    assert_eq!(
        (status, &body["error"]),
        (400, &json!("Recipe instance not found"))
    );
    let screen = rig.equipment("Screen", "display", &g.zone, &[]);
    let (status, body) = equipment_widget(&mut rig, &screen);
    assert_eq!(
        (status, &body["error"]),
        (400, &json!("Equipment type not supported on the dashboard"))
    );
    assert_eq!(rig.get(WIDGETS), (200, json!([])));
}

#[test]
fn a_water_heater_a_heater_and_a_water_valve_can_be_pinned() {
    // Spec 084: the three types have rules, so the dashboard accepts them (D104's rule).
    let (mut rig, _) = rig();
    let g = rig.garage();
    for (name, kind) in [
        ("Boiler", "water_heater"),
        ("Radiator", "heater"),
        ("Tap", "water_valve"),
    ] {
        let id = rig.equipment(name, kind, &g.zone, &[]);
        let (status, body) = equipment_widget(&mut rig, &id);
        assert_eq!(status, 201, "{kind}: {body}");
    }
}

#[test]
fn an_awning_a_door_a_gate_a_pool_pump_and_a_pool_cover_can_be_pinned() {
    // Spec 091 (blocks B and D): the five types have rules, so the dashboard accepts them.
    let (mut rig, _) = rig();
    let g = rig.garage();
    for (name, kind) in [
        ("Awning", "awning"),
        ("Door", "door"),
        ("Gate", "gate"),
        ("Pump", "pool_pump"),
        ("Cover", "pool_cover"),
    ] {
        let id = rig.equipment(name, kind, &g.zone, &[]);
        let (status, body) = equipment_widget(&mut rig, &id);
        assert_eq!(status, 201, "{kind}: {body}");
    }
}

#[test]
fn a_vmc_can_be_pinned_and_exactly_twenty_one_types_are_accepted() {
    // Spec 094: the ventilation has rules, so the dashboard accepts it; the ten others stay refused.
    let (mut rig, _) = rig();
    let g = rig.garage();
    let mut accepted = Vec::new();
    for kind in solite_core::equipments::EquipmentType::ALL {
        let id = rig.equipment(kind.as_str(), kind.as_str(), &g.zone, &[]);
        let (status, body) = equipment_widget(&mut rig, &id);
        if status == 201 {
            accepted.push(kind.as_str());
            // The page holds at most 16 widgets: take this one off.
            let widget = body["id"].as_str().unwrap().to_string();
            assert_eq!(rig.delete(&format!("{WIDGETS}/{widget}")).0, 204);
        }
    }
    assert_eq!(accepted.len(), 21, "{accepted:?}");
    assert!(accepted.contains(&"vmc"));
}

#[test]
fn the_energy_meters_and_the_appliance_can_be_pinned_and_a_weather_or_a_camera_cannot() {
    // Spec 091 (block A): the four types have rules; the types with none stay refused.
    let (mut rig, _) = rig();
    let g = rig.garage();
    for (name, kind) in [
        ("Sub-meter", "energy_meter"),
        ("Main", "main_energy_meter"),
        ("Solar", "energy_production_meter"),
        ("Washer", "appliance"),
    ] {
        let id = rig.equipment(name, kind, &g.zone, &[]);
        let (status, body) = equipment_widget(&mut rig, &id);
        assert_eq!(status, 201, "{kind}: {body}");
    }
    for (name, kind) in [
        ("Sky", "weather"),
        ("Cam", "camera"),
        ("Pac", "pool_heat_pump"),
    ] {
        let id = rig.equipment(name, kind, &g.zone, &[]);
        let (status, body) = equipment_widget(&mut rig, &id);
        assert_eq!(
            (status, &body["error"]),
            (400, &json!("Equipment type not supported on the dashboard")),
            "{kind}"
        );
    }
}

#[cfg(feature = "script-recipes")]
#[test]
fn a_recipe_widget_of_a_known_instance_is_refused_for_declaring_no_tile() {
    let (mut rig, _) = rig();
    let g = rig.garage();
    let instance = rig.garage_instance(&g, json!({}));
    let (status, body) = rig.post(
        WIDGETS,
        json!({"type": "recipe", "recipeInstanceId": instance}),
    );
    assert_eq!(
        (status, &body["error"]),
        (400, &json!("Recipe declares no tile"))
    );
}

#[test]
fn a_create_with_a_bad_shape_or_past_a_bound_is_400() {
    let (mut rig, _) = rig();
    let g = rig.garage();
    let id = g.light.as_str();
    let long = "x".repeat(65);
    let many: Vec<String> = (0..9).map(|n| format!("b{n}")).collect();
    for body in [
        json!({}),
        json!({"type": "banana"}),
        json!({"type": "equipment"}),
        json!({"type": "zone", "zoneId": g.zone}),
        json!({"type": "zone", "family": "lights"}),
        json!({"type": "zone", "zoneId": g.zone, "family": "awnings"}),
        json!({"type": "recipe"}),
        json!({"type": "equipment", "equipmentId": id, "label": long}),
        json!({"type": "equipment", "equipmentId": id, "icon": "x".repeat(33)}),
        json!({"type": "equipment", "equipmentId": id, "config": {"visibleBindings": many}}),
        json!({"type": "equipment", "equipmentId": id, "config": 3}),
    ] {
        assert_eq!(rig.post(WIDGETS, body.clone()).0, 400, "{body}");
    }
    assert_eq!(rig.call("POST", WIDGETS, "{nope").0, 400);
    assert_eq!(rig.get(WIDGETS), (200, json!([])));
}

#[test]
fn one_widget_past_the_cap_is_409_and_the_file_is_unchanged() {
    let (mut rig, files) = rig();
    let g = rig.garage();
    for _ in 0..MAX_WIDGETS {
        pinned(&mut rig, &g.light);
    }
    let before = files.text(DASHBOARD_FILE).unwrap();
    let (status, body) = equipment_widget(&mut rig, &g.light);
    assert_eq!((status, &body["error"]), (409, &json!("Dashboard is full")));
    assert_eq!(files.text(DASHBOARD_FILE).unwrap(), before);
    assert_eq!(rig.get(WIDGETS).1.as_array().unwrap().len(), MAX_WIDGETS);
}

#[test]
fn long_labels_fill_the_file_and_the_widget_past_it_is_409() {
    let (mut rig, files) = rig();
    let g = rig.garage();
    let bindings: Vec<String> = (0..8).map(|_| "y".repeat(32)).collect();
    let mut refused = false;
    for _ in 0..MAX_WIDGETS {
        let (status, body) = rig.post(
            WIDGETS,
            json!({
                "type": "equipment", "equipmentId": g.light, "label": "x".repeat(64),
                "icon": "i".repeat(32), "config": {"visibleBindings": bindings},
            }),
        );
        if status == 409 {
            assert_eq!(body["error"], "Dashboard is full");
            refused = true;
            break;
        }
        assert_eq!(status, 201, "{body}");
    }
    assert!(refused, "the file cap comes before the widget count");
    let text = files.text(DASHBOARD_FILE).unwrap();
    assert!(text.len() <= MAX_WIDGETS_FILE_BYTES, "{}", text.len());
}

#[test]
fn a_patch_sets_clears_or_leaves_the_label_and_an_empty_body_changes_nothing() {
    let (mut rig, files) = rig();
    let g = rig.garage();
    let id = pinned(&mut rig, &g.light);
    let url = format!("{WIDGETS}/{id}");
    let (status, body) = rig.call("PATCH", &url, r#"{"label":"Lamp","icon":"sun"}"#);
    assert_eq!(
        (status, &body["label"], &body["icon"]),
        (200, &json!("Lamp"), &json!("sun"))
    );
    let (_, body) = rig.call("PATCH", &url, r#"{"label":null}"#);
    assert!(body.get("label").is_none(), "cleared");
    assert_eq!(body["icon"], "sun", "left");
    let writes = files.inner().writes;
    let (status, same) = rig.call("PATCH", &url, "");
    assert_eq!((status, &same), (200, &body));
    assert_eq!(rig.call("PATCH", &url, "{}").1, body);
    assert_eq!(rig.call("PATCH", &url, "null").1, body);
    assert_eq!(
        files.inner().writes,
        writes,
        "an empty patch writes nothing"
    );
    let (_, body) = rig.call(
        "PATCH",
        &url,
        r#"{"config":{"visibleBindings":["temperature"]}}"#,
    );
    assert_eq!(body["config"], json!({"visibleBindings": ["temperature"]}));
    let (_, body) = rig.call("PATCH", &url, r#"{"config":null}"#);
    assert!(body.get("config").is_none());
    assert_eq!(rig.call("PATCH", &url, r#"{"label":"x"#).0, 400);
    assert_eq!(rig.call("PATCH", &url, r#"{"label":3}"#).0, 400);
    assert_eq!(
        rig.call("PATCH", &url, &json!({"label": "x".repeat(65)}).to_string())
            .0,
        400
    );
}

#[test]
fn a_patch_or_a_delete_of_an_unknown_id_is_404() {
    let (mut rig, _) = rig();
    let ghost = "11111111-2222-4333-8444-555555555555";
    for (method, id) in [
        ("PATCH", ghost),
        ("DELETE", ghost),
        ("PATCH", "nope"),
        ("DELETE", "order"),
    ] {
        let (status, body) = rig.call(method, &format!("{WIDGETS}/{id}"), r#"{"label":3}"#);
        assert_eq!(
            (status, &body["error"]),
            (404, &json!("Widget not found")),
            "{method} {id}"
        );
    }
}

#[test]
fn a_delete_is_204_and_the_widget_is_gone() {
    let (mut rig, files) = rig();
    let g = rig.garage();
    let (keep, gone) = (pinned(&mut rig, &g.light), pinned(&mut rig, &g.light));
    assert_eq!(rig.delete(&format!("{WIDGETS}/{gone}")).0, 204);
    assert_eq!(ids(&rig.get(WIDGETS).1), [keep.as_str()]);
    assert_eq!(ids(&file(&files)), [keep]);
    assert_eq!(rig.delete(&format!("{WIDGETS}/{gone}")).0, 404);
}

#[test]
fn an_order_gives_each_listed_id_its_index_and_ignores_the_unknown() {
    let (mut rig, _) = rig();
    let g = rig.garage();
    let (a, b, c) = (
        pinned(&mut rig, &g.light),
        pinned(&mut rig, &g.light),
        pinned(&mut rig, &g.light),
    );
    let ghost = "11111111-2222-4333-8444-555555555555";
    let (status, body) = rig.put(ORDER, json!({"order": [&c, ghost, &b, &a]}));
    assert_eq!((status, body), (200, json!({"ok": true})));
    // c 0, ghost 1 (ignored), b 2, a 3.
    assert_eq!(ids(&rig.get(WIDGETS).1), [c.clone(), b.clone(), a.clone()]);
    // A partial list: the others keep their value.
    rig.put(ORDER, json!({"order": [&a]}));
    assert_eq!(ids(&rig.get(WIDGETS).1), [a.clone(), c.clone(), b.clone()]);
    // An id listed twice takes its last index.
    rig.put(ORDER, json!({"order": [&b, &c, &b]}));
    let list = rig.get(WIDGETS).1;
    let order_of = |id: &str| {
        list.as_array()
            .unwrap()
            .iter()
            .find(|w| w["id"] == id)
            .unwrap()["displayOrder"]
            .clone()
    };
    assert_eq!((order_of(&c), order_of(&b)), (json!(1), json!(2)));
}

#[test]
fn a_bad_order_body_is_400() {
    let (mut rig, _) = rig();
    for body in [
        json!({}),
        json!({"order": "a"}),
        json!({"order": [1]}),
        json!({"order": [""]}),
        json!({"order": vec!["a"; MAX_WIDGETS + 1]}),
    ] {
        assert_eq!(rig.put(ORDER, body.clone()).0, 400, "{body}");
    }
    assert_eq!(
        rig.put(ORDER, json!({"order": vec!["a"; MAX_WIDGETS]})).0,
        200
    );
}

#[test]
fn deleting_the_equipment_or_the_zone_of_a_widget_drops_it() {
    let (mut rig, files) = rig();
    let g = rig.garage();
    let cellar = rig.zone("Cellar");
    let sensor = rig.equipment("Cellar motion", "sensor", &cellar, &[&g.motion_device]);
    let on_light = pinned(&mut rig, &g.light);
    let on_sensor = pinned(&mut rig, &sensor);
    let (_, zone) = rig.post(
        WIDGETS,
        json!({"type": "zone", "zoneId": cellar, "family": "sensors"}),
    );
    let on_zone = zone["id"].as_str().unwrap().to_string();
    assert_eq!(ids(&rig.get(WIDGETS).1).len(), 3);
    assert_eq!(rig.delete(&format!("/api/v1/equipments/{sensor}")).0, 204);
    assert_eq!(ids(&file(&files)), [on_light.clone(), on_zone.clone()]);
    assert_eq!(rig.delete(&format!("/api/v1/zones/{cellar}")).0, 204);
    assert_eq!(ids(&file(&files)), [on_light.as_str()]);
    assert_eq!(ids(&rig.get(WIDGETS).1), [on_light]);
    assert!(!ids(&file(&files)).contains(&on_sensor));
}

#[test]
fn a_widget_whose_target_is_gone_from_the_file_is_left_out_and_dropped_at_the_next_write() {
    let (mut rig, files) = rig();
    let g = rig.garage();
    let live = pinned(&mut rig, &g.light);
    let mut text = file(&files);
    let mut orphan = text[0].clone();
    orphan["id"] = json!("aaaaaaaa-2222-4333-8444-555555555555");
    orphan["equipmentId"] = json!("11111111-2222-4333-8444-555555555555");
    text.as_array_mut().unwrap().push(orphan);
    files.put(DASHBOARD_FILE, &text.to_string());
    assert_eq!(ids(&rig.get(WIDGETS).1), [live.as_str()], "left out");
    assert_eq!(
        file(&files).as_array().unwrap().len(),
        2,
        "a read writes nothing"
    );
    pinned(&mut rig, &g.light);
    assert_eq!(
        file(&files).as_array().unwrap().len(),
        2,
        "the orphan is dropped"
    );
    assert!(!ids(&file(&files)).contains(&"aaaaaaaa-2222-4333-8444-555555555555".to_string()));
}

#[test]
fn orphans_in_a_full_file_do_not_count_toward_the_cap() {
    let (mut rig, files) = rig();
    let g = rig.garage();
    pinned(&mut rig, &g.light);
    let mut list = file(&files).as_array().unwrap().clone();
    for n in 0..MAX_WIDGETS - 1 {
        let mut orphan = list[0].clone();
        orphan["id"] = json!(format!("aaaaaaaa-2222-4333-8444-{n:012}"));
        orphan["equipmentId"] = json!("11111111-2222-4333-8444-555555555555");
        orphan["displayOrder"] = json!(n + 1);
        list.push(orphan);
    }
    assert_eq!(list.len(), MAX_WIDGETS);
    let text = Value::Array(list).to_string();
    assert!(text.len() <= MAX_WIDGETS_FILE_BYTES, "{}", text.len());
    files.put(DASHBOARD_FILE, &text);
    assert_eq!(rig.get(WIDGETS).1.as_array().unwrap().len(), 1);
    let (status, body) = equipment_widget(&mut rig, &g.light);
    assert_eq!(status, 201, "{body}");
    assert_eq!(body["displayOrder"], 1, "after the live ones only");
    assert_eq!(
        file(&files).as_array().unwrap().len(),
        2,
        "the orphans are dropped"
    );
}

#[test]
fn a_full_dashboard_beside_orphans_still_refuse_the_next() {
    let (mut rig, files) = rig();
    let g = rig.garage();
    for _ in 0..MAX_WIDGETS {
        pinned(&mut rig, &g.light);
    }
    let mut list = file(&files).as_array().unwrap().clone();
    let mut orphan = list[0].clone();
    orphan["id"] = json!("aaaaaaaa-2222-4333-8444-555555555555");
    orphan["equipmentId"] = json!("11111111-2222-4333-8444-555555555555");
    list.push(orphan);
    files.put(DASHBOARD_FILE, &Value::Array(list).to_string());
    assert_eq!(rig.get(WIDGETS).1.as_array().unwrap().len(), MAX_WIDGETS);
    assert_eq!(equipment_widget(&mut rig, &g.light).0, 409);
}

#[test]
fn a_corrupt_or_oversized_file_is_no_widget_and_the_next_post_writes_a_good_one() {
    let (mut rig, files) = rig();
    let g = rig.garage();
    for text in [
        "{not json".to_string(),
        "[".to_string(),
        r#"[{"id":"x"}]"#.to_string(),
        "x".repeat(MAX_WIDGETS_FILE_BYTES + 1),
    ] {
        files.put(DASHBOARD_FILE, &text);
        assert_eq!(rig.get(WIDGETS), (200, json!([])), "{text:.20}");
        assert_eq!(
            files.text(DASHBOARD_FILE).unwrap(),
            text,
            "a read writes nothing"
        );
        assert_eq!(equipment_widget(&mut rig, &g.light).0, 201);
        assert_eq!(file(&files).as_array().unwrap().len(), 1, "mended");
    }
}

fn attached(mut home: Home) -> Home {
    let account = Account {
        id: Id::parse("11111111-1111-4111-8111-111111111111").unwrap(),
        username: "admin".into(),
        display_name: "Owner".into(),
        language: Language::En,
        created_at: T0,
        password: PasswordHash::new("correct horse battery", [7; 16]),
    };
    home.load_auth(Some(account.clone()));
    home.load_sowel_link(Some(SowelLink {
        token_hash: [9; 32],
        name: "Sowel".into(),
        url: None,
        attached_at: T0,
        account_id: account.id,
    }));
    assert!(home.sowel_link().is_some());
    home
}

#[test]
fn attached_to_sowel_the_api_still_accepts_the_writes() {
    let files = SharedFiles::default();
    let mut rig = Rig::new();
    rig.home = attached(std::mem::replace(&mut rig.home, Home::new(T0)));
    rig.home.set_impact_storage(Arc::new(files));
    let g = rig.garage();
    let id = pinned(&mut rig, &g.light);
    assert_eq!(
        rig.call("PATCH", &format!("{WIDGETS}/{id}"), r#"{"label":"a"}"#)
            .0,
        200
    );
    assert_eq!(rig.put(ORDER, json!({"order": [&id]})).0, 200);
    assert_eq!(rig.delete(&format!("{WIDGETS}/{id}")).0, 204);
}

#[test]
fn a_body_with_an_unknown_field_an_empty_label_and_an_empty_config_is_answered_as_sowels() {
    let (mut rig, files) = rig();
    let g = rig.garage();
    let (status, body) = rig.post(
        WIDGETS,
        json!({
            "type": "equipment", "equipmentId": g.light, "other": [1], "label": "", "config": {},
        }),
    );
    assert_eq!(status, 201, "{body}");
    assert!(body.get("label").is_none(), "an empty label is omitted");
    assert_eq!(body["config"], json!({}));
    assert!(body.get("other").is_none());
    assert_eq!(rig.get(WIDGETS).1[0], body);
    assert!(file(&files)[0].get("other").is_none());
    // `label: null` at create is no label; the unknown field of a patch is ignored.
    let (_, body) = rig.post(
        WIDGETS,
        json!({"type": "equipment", "equipmentId": g.light, "label": null, "config": null}),
    );
    assert!(body.get("label").is_none() && body.get("config").is_none());
    let id = body["id"].as_str().unwrap();
    let (status, same) = rig.call("PATCH", &format!("{WIDGETS}/{id}"), r#"{"other":1}"#);
    assert_eq!((status, same), (200, body));
}

#[test]
fn a_config_keeps_its_two_keys_and_a_binding_is_bounded_in_characters() {
    let (mut rig, _) = rig();
    let g = rig.garage();
    let post = |rig: &mut Rig, binding: String| {
        rig.post(
            WIDGETS,
            json!({
                "type": "equipment", "equipmentId": g.light,
                "config": {"visibleBindings": [binding], "timed": true, "x": 1},
            }),
        )
    };
    let (status, body) = post(&mut rig, "é".repeat(32));
    assert_eq!(status, 201, "{body}");
    assert_eq!(body["config"]["timed"], true);
    assert!(body["config"].get("x").is_none());
    assert_eq!(post(&mut rig, "é".repeat(33)).0, 400);
}

#[test]
fn a_body_past_4_kib_is_413() {
    let (mut rig, _) = rig();
    let g = rig.garage();
    let id = pinned(&mut rig, &g.light);
    let big = format!(
        r#"{{"type":"equipment","equipmentId":"{}","pad":"{}"}}"#,
        g.light,
        "x".repeat(MAX_WIDGETS_FILE_BYTES)
    );
    assert_eq!(rig.call("POST", WIDGETS, &big).0, 413);
    assert_eq!(rig.call("PATCH", &format!("{WIDGETS}/{id}"), &big).0, 413);
    assert_eq!(rig.call("PUT", ORDER, &big).0, 413);
}

#[test]
fn without_a_storage_the_list_is_empty_and_a_write_is_500() {
    let mut rig = Rig::new();
    let g = rig.garage();
    assert_eq!(rig.get(WIDGETS), (200, json!([])));
    assert_eq!(equipment_widget(&mut rig, &g.light).0, 500);
    assert_eq!(rig.put(ORDER, json!({"order": ["a"]})).0, 500);
    assert_eq!(rig.call("PATCH", &format!("{WIDGETS}/x"), "{}").0, 500);
    assert_eq!(rig.delete(&format!("{WIDGETS}/x")).0, 500);
}

#[test]
fn a_write_while_a_backup_reads_the_files_is_refused() {
    let (mut rig, files) = rig();
    let g = rig.garage();
    let id = pinned(&mut rig, &g.light);
    let before = files.text(DASHBOARD_FILE).unwrap();
    let ticket = rig.home.backup_state().begin(false).unwrap();
    assert!(ticket.hold_for_export());
    let (status, body) = equipment_widget(&mut rig, &g.light);
    assert_eq!(
        (status, &body["error"]),
        (409, &json!("A backup is running, try again"))
    );
    assert_eq!(
        rig.call("PATCH", &format!("{WIDGETS}/{id}"), r#"{"label":"a"}"#)
            .0,
        409
    );
    assert_eq!(rig.delete(&format!("{WIDGETS}/{id}")).0, 409);
    assert_eq!(rig.put(ORDER, json!({"order": ["b", &id]})).0, 409);
    assert_eq!(files.text(DASHBOARD_FILE).unwrap(), before);
    // Reads still work, and the cascade is logged, never undone.
    assert_eq!(rig.get(WIDGETS).1.as_array().unwrap().len(), 1);
    assert_eq!(
        rig.delete(&format!("/api/v1/equipments/{}", g.light)).0,
        204
    );
    assert_eq!(files.text(DASHBOARD_FILE).unwrap(), before, "not written");
    assert_eq!(rig.get(WIDGETS), (200, json!([])), "the orphan is left out");
    drop(ticket);
}

#[test]
fn a_patch_whose_result_would_pass_the_file_is_409_and_the_file_is_unchanged() {
    let (mut rig, files) = rig();
    let g = rig.garage();
    let mut made = Vec::new();
    // half the cap in small widgets, then grow them one by one with labels until a patch is refused.
    for _ in 0..MAX_WIDGETS / 2 {
        made.push(pinned(&mut rig, &g.light));
    }
    let mut refused = None;
    for id in &made {
        let before = files.text(DASHBOARD_FILE).unwrap();
        let (status, body) = rig.call(
            "PATCH",
            &format!("{WIDGETS}/{id}"),
            &json!({
                "label": "L".repeat(64), "icon": "I".repeat(32),
                "config": {"visibleBindings": vec!["B".repeat(32); 8]},
            })
            .to_string(),
        );
        if status == 409 {
            assert_eq!(body["error"], "Dashboard is full");
            assert_eq!(files.text(DASHBOARD_FILE).unwrap(), before, "unchanged");
            refused = Some(id.clone());
            break;
        }
        assert_eq!(status, 200, "{body}");
    }
    assert!(refused.is_some(), "the cap was reached by patches");
    assert!(files.text(DASHBOARD_FILE).unwrap().len() <= MAX_WIDGETS_FILE_BYTES);
}

#[test]
fn the_factory_reset_deletes_the_file() {
    let (mut rig, files) = rig();
    let g = rig.garage();
    // A zone widget on the root zone survives the zones' deletion: only the file's removal drops it.
    rig.post(
        WIDGETS,
        json!({"type": "zone", "zoneId": support::ROOT, "family": "lights"}),
    );
    pinned(&mut rig, &g.light);
    assert!(files.text(DASHBOARD_FILE).is_some());
    let now = rig.now;
    rig.home.factory_reset(now).unwrap();
    assert!(files.text(DASHBOARD_FILE).is_none());
    assert_eq!(rig.get(WIDGETS), (200, json!([])));
}

#[test]
fn the_routes_refuse_other_methods() {
    let (mut rig, _) = rig();
    assert_eq!(rig.call("PUT", WIDGETS, "{}").0, 405);
    assert_eq!(rig.call("GET", ORDER, "").0, 405);
    assert_eq!(rig.call("POST", &format!("{WIDGETS}/x"), "{}").0, 405);
    assert_eq!(rig.get("/api/v1/dashboard").0, 404);
}
