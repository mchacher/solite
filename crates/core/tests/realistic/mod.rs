//! The realistic home of decision D20, built once for the tests that need it: 50 devices with 6
//! data and 1 order each, 10 zones, 50 equipments of 6 bindings (16 of them lights of the first
//! zone), and 3 instances of `motion-light` (the script, loaded). Devices 10, 20 and 30 are the motion sensors of the
//! first zone (occupancy instead of pressure: still 6 data). `memory_ceiling.rs` measures it, `fixtures.rs`
//! writes it to `firmware/fixtures/`.
#![allow(dead_code)]

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use solite_core::api::{Reach, Reply, Request, drain, handle, handle_stream};
use solite_core::devices::Devices;
use solite_core::home::Home;
use solite_core::recipes::locked_host::Exclusive;
use solite_core::recipes::runners::RecipeRunners;
use solite_core::recipes::task::{RecipeTask, TaskClocks};

pub const T0: u64 = 1_795_252_323_120;

/// The motion sensors of the first zone, which the `motion-light` instances listen to.
pub fn is_motion(i: u8) -> bool {
    matches!(i, 10 | 20 | 30)
}

pub fn request<'a>(method: &'a str, path: &'a str, body: &'a [u8]) -> Request<'a> {
    Request {
        method,
        path,
        host: Some("127.0.0.1:8080"),
        port: 8080,
        reach: Reach::Loopback,
        content_type: Some("application/json"),
        authorization: None,
        content_length: None,
        body,
    }
}

/// The recipes' task of a test that owns its home: it reads `clock` for both clocks.
pub fn task_for(home: &Home, clock: &Arc<AtomicU64>) -> RecipeTask {
    let (wall, mono) = (Arc::clone(clock), Arc::clone(clock));
    RecipeTask::new(
        RecipeRunners::for_engine(home.recipes()),
        TaskClocks {
            wall: Arc::new(move || wall.load(Ordering::SeqCst)),
            mono: Arc::new(move || mono.load(Ordering::SeqCst)),
        },
        None,
    )
}

/// One run of the recipes' units at `now`, on this thread (what a turn of the radio loop did).
pub fn run_recipes(task: &mut RecipeTask, clock: &AtomicU64, home: &mut Home, now: u64) {
    clock.store(now, Ordering::SeqCst);
    task.step_all(&Exclusive::new(home));
}

/// The home's own writes (a mode's action on an instance) run at `now`, one at a time, before
/// anything else: the events waiting in the home's queue and the settles waiting are left where
/// they are.
pub fn run_waiting(task: &mut RecipeTask, clock: &AtomicU64, home: &mut Home, now: u64) {
    clock.store(now, Ordering::SeqCst);
    for _ in 0..16 {
        if home.recipes().writes_waiting() == 0 {
            return;
        }
        task.step(&Exclusive::new(home));
    }
}

/// A request answered as the program answers it, the recipes' task running a write of an instance
/// on this thread.
pub fn answer(
    home: &mut Home,
    task: &mut RecipeTask,
    request: &Request<'_>,
    now: u64,
    random: &mut dyn FnMut(&mut [u8]) -> Result<(), String>,
) -> solite_core::api::Response {
    match handle_stream(home, request, now, random) {
        Reply::RecipeWrite(ticket) => task.serve_write(&Exclusive::new(home), ticket),
        other => drain(home, other),
    }
}

/// The home and the ids the callers need.
pub struct Realistic {
    pub home: Home,
    /// The recipes' task: the runners hold `motion-light` (spec 099).
    pub task: RecipeTask,
    pub clock: Arc<AtomicU64>,
    pub zone_ids: Vec<String>,
    pub lights: Vec<String>,
    pub button: String,
    pub instance_ids: Vec<String>,
}

/// Distinct ids: a counter in the first bytes, the rest filled. The same on every call.
pub fn random() -> impl FnMut(&mut [u8]) -> Result<(), String> {
    let mut calls = 0u32;
    move |buffer: &mut [u8]| -> Result<(), String> {
        calls += 1;
        buffer.fill(0x5A);
        buffer[..4].copy_from_slice(&calls.to_be_bytes());
        Ok(())
    }
}

pub fn build(random: &mut impl FnMut(&mut [u8]) -> Result<(), String>) -> Realistic {
    let mut devices = Devices::new();
    for i in 0..50u8 {
        let eui = [0x00, 0x12, 0x4B, 0x00, 0x12, 0x34, 0x56, i];
        devices
            .identified(eui, Some("Manufacturer"), Some("Model"), T0, random)
            .unwrap();
        // Temperature, humidity, pressure (occupancy for a motion sensor), battery and voltage (5),
        // and the on/off state (1) with its order: 6 data and 1 order.
        let third = if is_motion(i) { 0x0406 } else { 0x0403 };
        devices
            .reporting_configured(eui, &[0x0402, 0x0405, third, 0x0001, 0x0006], T0, random)
            .unwrap();
        assert_eq!(devices.list()[usize::from(i)].data.len(), 6);
        assert_eq!(devices.list()[usize::from(i)].orders.len(), 1);
    }
    let device_ids: Vec<String> = devices
        .list()
        .iter()
        .map(|d| d.device.id.to_string())
        .collect();
    let mut home = Home::from_devices(devices, T0);
    let mut zone_ids = Vec::new();
    for i in 0..10 {
        let body = format!(r#"{{"name":"Zone number {i}"}}"#);
        let created = handle(
            &mut home,
            &request("POST", "/api/v1/zones", body.as_bytes()),
            T0,
            random,
        );
        assert_eq!(created.status, 201);
        let zone: serde_json::Value = serde_json::from_str(&created.body.unwrap()).unwrap();
        zone_ids.push(zone["id"].as_str().unwrap().to_string());
    }
    for (i, device) in device_ids.iter().enumerate() {
        // The last 16 are lights of the first zone, for the recipes below.
        // The first one is the button of the instances below (the script's slot wants a button).
        let (kind, zone) = if i >= 34 {
            ("light_onoff", &zone_ids[0])
        } else if i == 0 {
            ("button", &zone_ids[0])
        } else {
            ("sensor", &zone_ids[i % 10])
        };
        let body = format!(
            r#"{{"name":"Equipment number {i}","type":"{kind}","zoneId":"{zone}","deviceIds":["{device}"]}}"#
        );
        let created = handle(
            &mut home,
            &request("POST", "/api/v1/equipments", body.as_bytes()),
            T0,
            random,
        );
        assert_eq!(created.status, 201, "{created:?}");
    }
    // 6 data bindings and 1 order binding each.
    assert_eq!(home.equipments().list().len(), 50);
    assert!(
        home.equipments()
            .list()
            .iter()
            .all(|e| e.data_bindings.len() == 6 && e.order_bindings.len() == 1)
    );

    // Spec 012: 3 instances of `motion-light`, each on the same 16 lights and the first zone,
    // with the first equipment as the button (its voltage rebound as `action`).
    let lights: Vec<String> = home
        .equipments()
        .list()
        .iter()
        .filter(|e| e.equipment.kind.is_light())
        .map(|e| e.equipment.id.to_string())
        .collect();
    assert_eq!(lights.len(), 16);
    let button = home.equipments().list()[0].equipment.id.to_string();
    let (voltage_binding, voltage_data) = {
        let item = home.equipments().get(&button).unwrap();
        let binding = item
            .data_bindings
            .iter()
            .find(|b| b.alias == "voltage")
            .unwrap();
        (binding.id.to_string(), binding.device_data_id.to_string())
    };
    let path = format!("/api/v1/equipments/{button}/data-bindings/{voltage_binding}");
    assert_eq!(
        handle(&mut home, &request("DELETE", &path, b""), T0, random).status,
        204
    );
    let path = format!("/api/v1/equipments/{button}/data-bindings");
    let body = format!(r#"{{"deviceDataId":"{voltage_data}","alias":"action"}}"#);
    assert_eq!(
        handle(
            &mut home,
            &request("POST", &path, body.as_bytes()),
            T0,
            random
        )
        .status,
        201
    );
    // `motion-light` is a script recipe (spec 046): loaded as the boot loads an installed file.
    let clock: solite_core::recipes::ScriptClock = std::sync::Arc::new(|| 0);
    let shared_clock = Arc::new(AtomicU64::new(T0));
    let mut task = task_for(&home, &shared_clock);
    home.load_script_recipe(
        task.runners_mut(),
        include_str!("../../../../recipes/scripts/motion-light.js"),
        std::sync::Arc::new(solite_core::recipes::script::SystemRuntimes),
        clock,
    )
    .unwrap();
    let mut instance_ids = Vec::new();
    for _ in 0..3 {
        let body = serde_json::json!({
            "recipeId": "motion-light",
            "params": {"zone": zone_ids[0], "lights": lights, "buttons": [button],
                       "timeout": "20s", "maxOnDuration": "5m"}
        })
        .to_string();
        let created = answer(
            &mut home,
            &mut task,
            &request("POST", "/api/v1/recipe-instances", body.as_bytes()),
            T0,
            random,
        );
        assert_eq!(created.status, 201, "{created:?}");
        let instance: serde_json::Value = serde_json::from_str(&created.body.unwrap()).unwrap();
        instance_ids.push(instance["id"].as_str().unwrap().to_string());
    }
    Realistic {
        home,
        task,
        clock: shared_clock,
        zone_ids,
        lights,
        button,
        instance_ids,
    }
}

/// Installs a copy of the `motion-light` script under another id, as the box installs a recipe:
/// the id replaced in the text, the source not kept (spec 058). A `description_pad` above 0 adds
/// a description of that many bytes (a definition padded towards its bound).
pub fn install_motion_light_as(
    home: &mut Home,
    runners: &mut RecipeRunners,
    id: &str,
    description_pad: usize,
) {
    let motion_light = include_str!("../../../../recipes/scripts/motion-light.js");
    let mut text = motion_light.replace("id: \"motion-light\"", &format!("id: \"{id}\""));
    if description_pad > 0 {
        let pad = "d".repeat(description_pad);
        // The later key wins in the object literal.
        text = text.replace(
            "icon: \"Lightbulb\",",
            &format!("icon: \"Lightbulb\", description: \"{pad}\","),
        );
    }
    let clock: solite_core::recipes::ScriptClock = std::sync::Arc::new(|| 0);
    home.load_installed_script_recipe(
        runners,
        &text,
        solite_core::update::Version::new(1, 1, 2),
        std::sync::Arc::new(solite_core::recipes::script::SystemRuntimes),
        clock,
    )
    .unwrap();
}
