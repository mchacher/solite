//! The home of Solite: its devices, zones and equipments together, behind the one lock the
//! host takes. The rules that touch more than one of them live here (a zone deleted frees its
//! devices, a device deleted frees the bindings made on it); each file has its change flag, so the
//! radio loop, the only writer, knows what to write. No I/O, no clock and no random source of its
//! own: the caller gives them.

mod auth_ops;
mod cursor;
mod dashboard_ops;
mod energy_ops;
mod equipment_ops;
pub mod events;
mod fault_ops;
mod history_ops;
mod impact_ops;
mod install_ops;
mod modes_ops;
pub mod pairing;
mod proposals;
mod recipe_ops;
mod release_ops;
#[cfg(feature = "script-recipes")]
mod script_install;
mod settings_ops;
mod trend_ops;
mod users_ops;

pub use cursor::{CHUNK_ITEMS, ListCursor};
pub use impact_ops::ImpactFiles;
pub use pairing::{CLOSE_GRACE_MS, PairingWindow, Phase};
pub use users_ops::{LoginTarget, NewUser, UserPatch};

use std::cell::{Cell, RefCell};
use std::io::{self, Write};
use std::sync::Arc;

use serde::{Serialize, Serializer};

use crate::auth::{Account, Attempts, PairingCode, Sessions, SowelLink};
use crate::backup::BackupState;
use crate::devices::{Device, DeviceData, Devices, Id, Random, ValueType, format_iso};
use crate::energy::{Meters, emit_group};
use crate::equipments::{
    Alias, EquipmentType, Equipments, MAX_BINDINGS, MAX_EQUIPMENTS, StatusTracker, StoredEquipment,
    gate_state,
};
use crate::failure::{Failure, Outcome};
use crate::history::History;
use crate::live::{EngineEvent, LiveHandle, LiveHub, Topic};
use crate::modes::Modes;
use crate::orders::OrderQueue;
use crate::radio::MeasureEvent;
use crate::recipes::{Level, RecipeEngine, Settle};
use crate::settings::Settings;
use crate::settings::sun::Sunlight;
use crate::supervisor::{Mode, Status};
use crate::update::UpdateStatus;
use crate::update::release::Releases;
use crate::zones::aggregate::{ZoneAggregatedData, active as motion_active, compute};
use crate::zones::{NewZone, Zone, ZoneUpdate, Zones};
use events::{Event, EventQueue, EventValue, Interest};

pub use equipment_ops::{EquipmentUpdate, NewEquipment};
pub use release_ops::AutoCheck;

/// A UUID v4 from the caller's random bytes.
pub(crate) fn new_id(random: Random) -> Outcome<Id> {
    let mut bytes = [0u8; 16];
    random(&mut bytes).map_err(|e| {
        log::error!("no random bytes: {e}");
        Failure::new(500, "Internal error")
    })?;
    Ok(Id::from_random(bytes))
}

/// A wall-clock time before 2020-01-01 is a clock that was never set (the box starts at 1970).
pub const CLOCK_SET_AFTER_MS: u64 = 1_577_836_800_000;

/// What the home remembers of the last aggregate it computed for a zone: its motion and
/// luminosity (what recipes read), `motionSince`, and a fingerprint of the rest to tell whether
/// the next aggregate differs (Sowel's `aggregatedDataEqual`, `motionSince` left out).
#[derive(Debug, Clone, Copy)]
struct Motion {
    zone: Id,
    motion: bool,
    luminosity: Option<i64>,
    since: Option<u64>,
    fingerprint: u64,
}

/// A 64-bit FNV-1a hash over what is written to it.
struct Fnv(u64);

impl Write for Fnv {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        for byte in bytes {
            self.0 ^= u64::from(*byte);
            self.0 = self.0.wrapping_mul(0x0100_0000_01b3);
        }
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// The fingerprint of an aggregate: its JSON, hashed. `motionSince` must still be empty.
fn fingerprint(data: &ZoneAggregatedData) -> u64 {
    let mut hash = Fnv(0xcbf2_9ce4_8422_2325);
    // Writing to a hash cannot fail; a failure would only make two aggregates look different.
    let _ = serde_json::to_writer(&mut hash, data);
    hash.0
}

/// Devices, zones and equipments.
#[derive(Debug)]
pub struct Home {
    /// Public: the radio loop feeds it, and it keeps its own change flags.
    pub devices: Devices,
    /// Failed saves and files set aside (bounds in `fault_ops.rs`).
    faults: fault_ops::Faults,
    zones: Zones,
    equipments: Equipments,
    /// The last motion state of each zone, at most one per zone (so at most `MAX_ZONES`).
    motion: Vec<Motion>,
    zones_changed: bool,
    equipments_changed: bool,
    /// The modes (spec 061), at most `MAX_MODES`.
    modes: Modes,
    modes_changed: bool,
    /// Where `mode-impacts.json` is read and written (spec 071); the impacts themselves are never
    /// held. `None` where no storage was given (some tests): no mode has an impact then.
    impact_files: Option<impact_ops::ImpactFiles>,
    /// A file of impacts that cannot be read was logged: said once, until a write mends it.
    impacts_warned: Cell<bool>,
    /// The same for `dashboard-widgets.json` (spec 075), read through the same storage handle.
    widgets_warned: Cell<bool>,
    /// The same for `users.json` (spec 077), read through the same storage handle.
    users_warned: Cell<bool>,
    /// The orders waiting for the radio (spec 011): at most `MAX_ORDERS` of the API, and
    /// `MAX_UNATTENDED` of the core's own.
    orders: OrderQueue,
    /// The recipe instances (spec 012), with their logs.
    recipes: RecipeEngine,
    recipes_changed: bool,
    /// What the running instances listen to, and the events that match, waiting for the engine
    /// (at most `MAX_EVENTS`).
    interest: Interest,
    events: EventQueue,
    /// The history (spec 116): the places of at most `MAX_HISTORY_SERIES` series with the hour in
    /// progress, the closed hour; the rest is in `history.ring`.
    history: History,
    /// The clients of the WebSocket (spec 013): events are built for them only when one listens.
    live: LiveHandle,
    /// When this home was built: the uptime of `GET /health` (spec 065).
    started: std::time::Instant,
    /// The last status of each equipment, for `equipment.status.changed`.
    tracker: StatusTracker,
    /// The gates a successful press left with an `unknown` state until one of their data bindings
    /// updates (spec 091): one id per equipment, at most `MAX_EQUIPMENTS`; in RAM only.
    gate_pending: Vec<Id>,
    /// When the zones and statuses were last recomputed, for the periodic check (`tick`).
    recomputed_at: u64,
    /// The pairing window (spec 017): what the API asked, what the radio loop did.
    pairing: PairingWindow,
    /// The home's settings (spec 026): nine values at most.
    settings: Settings,
    settings_changed: bool,
    /// The sun data and the wall-clock minute it was computed for: one value, cleared by any
    /// settings change (spec 026 R2.3).
    sun_cache: RefCell<Option<(u64, Sunlight)>>,
    /// How many times the sun data was computed (a count that stops at its maximum).
    sun_computations: Cell<u32>,
    /// The last sun data the aggregation saw, for `sunlight.changed`: one value.
    sun_seen: Sunlight,
    /// The last wall time the home was given (`observe_wall`), kept here so that it survives the
    /// radio restarts that call `engine::run` again.
    last_wall: Option<u64>,
    /// The home's first account, always an administrator (spec 029, 076), `None` until the setup.
    account: Option<Account>,
    /// The open sessions, in RAM only: at most `MAX_SESSIONS`.
    sessions: Sessions,
    /// The last setup and login attempts, at most `MAX_ATTEMPTS`.
    attempts: Attempts,
    /// The Sowel the box is attached to (spec 064): one at most, in `sowel.json`.
    sowel: Option<SowelLink>,
    /// The pairing code asked for, in RAM only: one at most, a new one replaces it.
    pairing_code: Option<PairingCode>,
    /// The last attempts at a pairing code, at most `MAX_ATTEMPTS`, apart from the login's.
    code_attempts: Attempts,
    /// The last login of each account since the start (Sowel's `lastLoginAt`), never written
    /// (D47): at most `MAX_ACCOUNTS`, 8 times an id and a date.
    last_logins: Vec<(Id, u64)>,
    /// Who confirms that a person is at the box.
    presence: auth_ops::PresenceSlot,
    auth_changed: bool,
    sowel_changed: bool,
    /// The backup in progress (spec 035): shared with its ticket and with the saver.
    backup: Arc<BackupState>,
    /// The releases found by the box and the check or pull in progress (spec 039): one cache
    /// entry, shared with the tickets.
    releases: Arc<Releases>,
    /// What the supervisor decided at boot, for `GET /system/supervisor` (spec 036): one value.
    supervision: Status,
    /// The updates' installation and probation, for the restart route (spec 043): the program's
    /// `Updates` shares its own; idle until it does.
    update_status: Arc<UpdateStatus>,
    /// The recipe installs (spec 042): the key, the catalogue held, the files refused, the storage
    /// figures, the files to remove.
    install: crate::recipes::install::InstallState,
    /// The energy meters tracked and their counters (spec 096): at most `MAX_ENERGY_METERS`.
    energy: Meters,
    /// The box's active link for `GET /system/resources` (spec 109 R6): one value, `None` on the
    /// Mac.
    network: Option<crate::NetworkResources>,
    /// The box's health over time (spec 112): 48 half hours and at most `MAX_HEALTH_DAYS` days,
    /// fixed records.
    trends: crate::trends::HealthTrends,
    /// The box's flash writes and RSSI for the samples; `None` on the Mac.
    health_feed: Option<Arc<dyn crate::trends::HealthFeed>>,
    /// The witness that a home exists, kept outside the data partition; `None` on the Mac.
    witness: Option<Arc<dyn crate::flags::Flags>>,
    /// The witness was set and the home's files were gone at the start; false once set up.
    lost: bool,
}

/// The statuses are looked at again after this long with no recompute (a reading goes stale
/// with time alone), in milliseconds: Sowel's tracker ticks every minute.
pub const STATUS_CHECK_MS: u64 = 60_000;

impl Home {
    /// A first start: no device, no equipment, the root zone (to be written).
    pub fn new(now: u64) -> Self {
        Home::from_parts(Devices::new(), Vec::new(), Vec::new(), now)
    }

    /// A home with these devices, and the root zone.
    pub fn from_devices(devices: Devices, now: u64) -> Self {
        Home::from_parts(devices, Vec::new(), Vec::new(), now)
    }

    /// The home read from storage, made consistent (spec 010, R7.11): the root zone is created
    /// when missing and orphans go under it; a device in an unknown zone is in none; an equipment
    /// in an unknown zone goes under the root; a binding whose data or order is gone, or whose
    /// alias is already taken, is dropped. What was repaired is marked to be written.
    pub fn from_parts(
        mut devices: Devices,
        zones: Vec<Zone>,
        equipments: Vec<StoredEquipment>,
        now: u64,
    ) -> Self {
        let (zones, zones_repaired) = Zones::from_list(zones, now);
        devices.fix_zones(&|zone| zones.find(zone).is_some());
        let mut equipments = Equipments::from_list(equipments);
        let mut repaired = false;
        let mut seen: Vec<Id> = Vec::new();
        let before = equipments.list().len();
        equipments.list_mut().retain(|e| {
            if seen.contains(&e.equipment.id) {
                false
            } else {
                seen.push(e.equipment.id);
                true
            }
        });
        repaired |= equipments.list().len() != before;
        for item in equipments.list_mut() {
            if zones.get(&item.equipment.zone_id).is_none() {
                item.equipment.zone_id = Id::ROOT_ZONE;
                repaired = true;
            }
            let bindings = item.data_bindings.len() + item.order_bindings.len();
            let mut aliases: Vec<Alias> = Vec::new();
            item.retain_data_bindings(|b| {
                let keep =
                    devices.data_of(&b.device_data_id).is_some() && !aliases.contains(&b.alias);
                if keep {
                    aliases.push(b.alias.clone());
                }
                keep
            });
            let mut aliases: Vec<Alias> = Vec::new();
            item.order_bindings.retain(|b| {
                let keep =
                    devices.order_of(&b.device_order_id).is_some() && !aliases.contains(&b.alias);
                if keep {
                    aliases.push(b.alias.clone());
                }
                keep
            });
            // Then the first `MAX_BINDINGS` valid ones of each kind, in the file's order.
            let (data, orders) = (item.data_bindings.len(), item.order_bindings.len());
            if data > MAX_BINDINGS {
                log::warn!(
                    "equipments: {}: {data} data bindings, {} not kept (at most {MAX_BINDINGS})",
                    item.equipment.name,
                    data - MAX_BINDINGS
                );
                item.data_bindings.truncate(MAX_BINDINGS);
            }
            if orders > MAX_BINDINGS {
                log::warn!(
                    "equipments: {}: {orders} order bindings, {} not kept (at most {MAX_BINDINGS})",
                    item.equipment.name,
                    orders - MAX_BINDINGS
                );
                item.order_bindings.truncate(MAX_BINDINGS);
            }
            // Memory: what was read has no spare room.
            item.data_bindings.shrink_to_fit();
            item.order_bindings.shrink_to_fit();
            repaired |= bindings != item.data_bindings.len() + item.order_bindings.len();
        }
        let live = LiveHub::handle();
        devices.set_live(LiveHandle::clone(&live));
        let orders = OrderQueue::new();
        orders.set_live(LiveHandle::clone(&live));
        let mut recipes = RecipeEngine::new();
        recipes.set_live(LiveHandle::clone(&live));
        // The update path's events (spec 065) go to the same hub.
        let releases = Arc::new(Releases::default());
        releases.events().set_live(LiveHandle::clone(&live));
        let update_status = Arc::new(UpdateStatus::default());
        update_status.events().set_live(LiveHandle::clone(&live));
        Home {
            devices,
            zones,
            equipments,
            motion: Vec::new(),
            zones_changed: zones_repaired,
            equipments_changed: repaired,
            modes: Modes::new(),
            modes_changed: false,
            impact_files: None,
            impacts_warned: Cell::new(false),
            widgets_warned: Cell::new(false),
            users_warned: Cell::new(false),
            orders,
            recipes,
            recipes_changed: false,
            interest: Interest::new(),
            events: EventQueue::default(),
            history: History::new(),
            faults: Default::default(),
            started: std::time::Instant::now(),
            live,
            tracker: StatusTracker::new(),
            gate_pending: Vec::new(),
            recomputed_at: now,
            pairing: PairingWindow::new(),
            settings: Settings::default(),
            settings_changed: false,
            sun_cache: RefCell::new(None),
            sun_computations: Cell::new(0),
            sun_seen: Sunlight::default(),
            last_wall: None,
            account: None,
            sessions: Sessions::new(),
            attempts: Attempts::new(),
            sowel: None,
            pairing_code: None,
            code_attempts: Attempts::new(),
            last_logins: Vec::new(),
            presence: auth_ops::PresenceSlot::default(),
            auth_changed: false,
            sowel_changed: false,
            backup: Arc::new(BackupState::default()),
            releases,
            supervision: Status::default(),
            update_status,
            install: crate::recipes::install::InstallState::default(),
            energy: Meters::new(),
            network: None,
            trends: crate::trends::HealthTrends::new(),
            health_feed: None,
            witness: None,
            lost: false,
        }
    }

    /// The supervisor's status, as the API shows it: the default (normal, power-on) until the
    /// firmware sets it.
    pub fn supervision(&self) -> &Status {
        &self.supervision
    }

    /// Sets the supervisor's status (the box, at boot and after its changes). Out of the normal
    /// mode the radio is stopped: the devices read `offline`.
    pub fn set_supervision(&mut self, status: Status) {
        self.devices.set_unheard(status.mode != Mode::Normal);
        self.supervision = status;
    }

    /// True when the box serves an empty home in place of its own: a safe mode and no account (the
    /// bare safe mode, or a home that could not be read). It then says nothing of a token, right
    /// or wrong: a caller is told to come back, never that it is refused.
    pub fn not_loaded(&self) -> bool {
        self.supervision.mode != Mode::Normal && self.setup_required()
    }

    /// Sets the active link `GET /system/resources` shows (the box, as its link comes up).
    pub fn set_network(&mut self, network: crate::NetworkResources) {
        self.network = Some(network);
    }

    /// Records the wall time of this turn. When the clock was never set at the last call (before
    /// `CLOCK_SET_AFTER_MS`) and is now, every date of the devices taken meanwhile (still in 1970)
    /// moves forward by the jump (see `Devices::shift_before_clock`). The first call only records. Call it first in each turn, before anything reads or writes a date.
    pub fn observe_wall(&mut self, now: u64) {
        let last = self.last_wall.replace(now);
        if last.is_none() {
            // The radio's silence counts from the first turn (spec 114).
            self.devices.start_radio(now);
        }
        if let Some(last) = last
            && last < CLOCK_SET_AFTER_MS
            && now >= CLOCK_SET_AFTER_MS
        {
            // The statuses of this turn are computed after, with the shifted `lastSeen`: a device
            // heard during the wait stays online.
            self.devices.shift_before_clock(now - last);
            self.shift_auth_before_clock(now - last);
        }
        if now >= CLOCK_SET_AFTER_MS {
            self.recipes.clock_set(now);
        }
        self.sessions.drop_after(now);
        self.attempts.drop_after(now);
        self.code_attempts.drop_after(now);
    }

    /// Whether the clock was still unset at the last turn (no time server answered yet).
    pub fn clock_unset(&self) -> bool {
        self.last_wall.is_some_and(|now| now < CLOCK_SET_AFTER_MS)
    }

    /// The pairing window.
    pub fn pairing(&self) -> &PairingWindow {
        &self.pairing
    }

    pub fn pairing_mut(&mut self) -> &mut PairingWindow {
        &mut self.pairing
    }

    /// How long this home has run (the uptime of `GET /health`, spec 065).
    pub fn uptime(&self) -> std::time::Duration {
        self.started.elapsed()
    }

    /// The devices, as the registry holds them.
    pub fn devices_list(&self) -> &[crate::devices::DeviceWithDetails] {
        self.devices.list()
    }

    /// The hub the WebSocket's clients are connected to.
    pub fn live(&self) -> LiveHandle {
        LiveHandle::clone(&self.live)
    }

    pub fn history(&self) -> &History {
        &self.history
    }

    pub fn zones(&self) -> &Zones {
        &self.zones
    }

    pub fn equipments(&self) -> &Equipments {
        &self.equipments
    }

    /// The queue of orders for the radio: the API gives it the orders it receives, and the core
    /// its own (a recipe) the same way; the radio loop takes them from a clone of this handle.
    pub fn orders(&self) -> &OrderQueue {
        &self.orders
    }

    // ---- What is to be written ----

    /// The zones as JSON if they changed since they were last taken, and the flag cleared. The
    /// caller writes it, and calls `mark_zones_changed` if the write failed.
    pub fn take_zones_json(&mut self) -> Option<String> {
        if !self.zones_changed {
            return None;
        }
        let json = self.zones.to_json().ok()?;
        self.zones_changed = false;
        Some(json)
    }

    /// The same for the equipments and their bindings.
    pub fn take_equipments_json(&mut self) -> Option<String> {
        if !self.equipments_changed {
            return None;
        }
        let json = self.equipments.to_json().ok()?;
        self.equipments_changed = false;
        Some(json)
    }

    /// Like `take_zones_json`, as a cursor that writes the file chunk by chunk.
    pub fn take_zones_cursor(&mut self) -> Option<ListCursor> {
        if !self.zones_changed {
            return None;
        }
        self.zones_changed = false;
        Some(ListCursor::saved_zones(self))
    }

    /// The same for the equipments.
    pub fn take_equipments_cursor(&mut self) -> Option<ListCursor> {
        if !self.equipments_changed {
            return None;
        }
        self.equipments_changed = false;
        Some(ListCursor::saved_equipments(self))
    }

    pub fn mark_zones_changed(&mut self) {
        self.zones_changed = true;
    }

    pub fn mark_equipments_changed(&mut self) {
        self.equipments_changed = true;
    }

    /// (zones changed, equipments changed) since they were last taken.
    pub fn changes(&self) -> (bool, bool) {
        (self.zones_changed, self.equipments_changed)
    }

    // ---- Zone aggregation ----

    /// The aggregated data of every zone as of `now` (the root zone with the sun data), with `motionSince`: the time of the first
    /// computation that saw `motion` change (after a restart, the first computation's time),
    /// unchanged while `motion` stays the same, `null` without motion sensors. Kept per zone, at
    /// most 32. A zone whose aggregate differs from the last one computed (every zone the first
    /// time) gives a `zone.data.changed` event when a running recipe listens to it.
    pub fn aggregate(&mut self, now: u64) -> Vec<(Id, ZoneAggregatedData)> {
        let mut all = compute(&self.zones, &self.equipments, &self.devices, now);
        // The sun data first: `sunlight.changed` comes before the root zone's `zone.data.changed`.
        self.note_sunlight(now);
        for (zone, data) in &mut all {
            self.inject_sunlight(zone, data, now);
        }
        let mut next: Vec<Motion> = Vec::with_capacity(all.len());
        for (zone, data) in &mut all {
            let previous = self.motion.iter().find(|m| m.zone == *zone);
            let print = fingerprint(data);
            let changed = previous.is_none_or(|p| p.fingerprint != print);
            if changed && self.interest.wants_zone(zone) {
                self.events.push(Event::Zone {
                    zone: *zone,
                    motion: data.motion,
                    luminosity: data.luminosity,
                });
            }
            // No time before the clock is set (a box that has not reached the time server yet counts
            // from 1970): the first computation after it gives the time.
            let since = if data.motion_sensors == 0 || now < CLOCK_SET_AFTER_MS {
                None
            } else {
                match previous {
                    Some(p) if p.since.is_some() && p.motion == data.motion => p.since,
                    _ => Some(now),
                }
            };
            data.motion_since = since;
            if changed {
                self.live
                    .emit(Topic::Zones, || EngineEvent::ZoneDataChanged {
                        zone_id: *zone,
                        aggregated_data: Box::new(data.clone()),
                    });
            }
            next.push(Motion {
                zone: *zone,
                motion: data.motion,
                luminosity: data.luminosity,
                since,
                fingerprint: print,
            });
        }
        self.motion = next;
        all
    }

    /// Brings the motion state up to date: called after each batch of measures, after the
    /// statuses were refreshed, and after each change made through the API.
    pub fn recompute(&mut self, now: u64) {
        let _ = self.aggregate(now);
        self.check_statuses(now);
        self.recomputed_at = now;
    }

    /// The gates with a press not followed by a reading yet (their virtual `state` is `unknown`).
    pub fn gate_pending(&self) -> &[Id] {
        &self.gate_pending
    }

    /// Reads the orders on `command` the runner finished with success (`OrderQueue`), marks the
    /// equipments that are gates and tells the clients their state is `unknown`: Sowel's
    /// `trackGatePending`, which runs after the dispatch.
    fn mark_pressed_gates(&mut self) {
        for id in self.orders.take_finished_commands() {
            let is_gate = self
                .equipments
                .get_by_id(&id)
                .is_some_and(|item| item.equipment.kind == EquipmentType::Gate);
            if !is_gate {
                continue;
            }
            if !self.gate_pending.contains(&id) && self.gate_pending.len() < MAX_EQUIPMENTS {
                self.gate_pending.push(id);
            }
            log::debug!("gate {id}: pressed, state unknown until a reading");
            self.live
                .emit(Topic::Equipments, || EngineEvent::EquipmentDataChanged {
                    equipment_id: id,
                    alias: "state".to_string(),
                    value: serde_json::Value::String("unknown".to_string()),
                    previous: None,
                });
        }
    }

    /// Writes in the logs of the recipes the orders they gave that failed.
    fn log_failed_orders(&mut self, now: u64) {
        for note in self.orders.take_notes() {
            let name = self.equipments.get_by_id(&note.equipment).map_or_else(
                || note.equipment.to_string(),
                |i| i.equipment.name.to_string(),
            );
            self.recipes
                .log_line(&note.instance, now, Level::Warn, &note.line(&name));
        }
    }

    /// The periodic check: recomputes when `STATUS_CHECK_MS` passed since the last recompute, so
    /// that what goes stale with time alone is seen. The radio loop calls it on each turn.
    pub fn tick(&mut self, now: u64) {
        self.mark_pressed_gates();
        self.log_failed_orders(now);
        self.tick_energy(now);
        if now.saturating_sub(self.recomputed_at) >= STATUS_CHECK_MS {
            self.recompute(now);
        }
    }

    /// Compares the equipments' statuses with the last seen: each change is an
    /// `equipment.status.changed` event (an equipment seen for the first time is only noted).
    fn check_statuses(&mut self, now: u64) {
        let changes = self.tracker.check(&self.devices, &self.equipments, now);
        for change in changes {
            self.live
                .emit(Topic::Equipments, || EngineEvent::EquipmentStatusChanged {
                    equipment_id: change.equipment,
                    equipment_name: change.name,
                    old_status: change.old,
                    new_status: change.new,
                });
        }
        // A gate whose contact went silent, or answers again, has a new derived state with no
        // reading.
        for id in self.tracker.check_contacts(&self.devices, &self.equipments) {
            let Some(item) = self.equipments.get_by_id(&id) else {
                continue;
            };
            let state = gate_state(&self.devices, item, self.gate_pending.contains(&id));
            self.live
                .emit(Topic::Equipments, || EngineEvent::EquipmentDataChanged {
                    equipment_id: id,
                    alias: "state".to_string(),
                    value: serde_json::Value::String(state.to_string()),
                    previous: None,
                });
        }
    }

    /// The aggregate of one zone computed now, without remembering it.
    pub fn zone_aggregate(&self, zone: &Id, now: u64) -> Option<ZoneAggregatedData> {
        let mut data = compute(&self.zones, &self.equipments, &self.devices, now)
            .into_iter()
            .find(|(id, _)| id == zone)
            .map(|(_, data)| data)?;
        self.inject_sunlight(zone, &mut data, now);
        Some(data)
    }

    /// `(motion, luminosity)` of a zone as of the last aggregate (computed now when there is none
    /// yet); `None` for a zone that does not exist.
    pub fn zone_reading(&self, zone: &Id, now: u64) -> Option<(bool, Option<i64>)> {
        match self.motion.iter().find(|m| m.zone == *zone) {
            Some(m) => Some((m.motion, m.luminosity)),
            None => self
                .zone_aggregate(zone, now)
                .map(|d| (d.motion, d.luminosity)),
        }
    }

    /// The measures of a message, applied to the devices; each data that got a value, changed or
    /// not, gives the `device.data.updated` and `equipment.data.changed` events a running recipe
    /// listens to.
    pub fn measures(
        &mut self,
        event: &MeasureEvent,
        now: u64,
        random: Random,
    ) -> Result<(), String> {
        self.updating(now, |devices, updated| {
            devices.measures_with(event, now, random, updated)
        })
    }

    /// The motion sensors of the table whose "motion" ran out (spec 097, R7), told as a measure
    /// is: the same events. True when something changed.
    pub fn expire_motion(&mut self, now: u64) -> bool {
        self.updating(now, |devices, updated| devices.expire_motion(now, updated))
    }

    /// Runs `run` on the devices with the callback that turns each data it updates into the
    /// events of the history, the clients and the recipes.
    fn updating<R>(
        &mut self,
        now: u64,
        run: impl FnOnce(&mut Devices, &mut dyn FnMut(&Device, &DeviceData, &serde_json::Value)) -> R,
    ) -> R {
        let Home {
            devices,
            equipments,
            interest,
            events,
            history,
            live,
            gate_pending,
            energy,
            settings,
            ..
        } = self;
        let zone = settings.time_zone();
        // A counter of a device none of whose data is a tracked meter's: its equipments are looked
        // at once the message is applied, the device may just have got its `energy_total` (a
        // device converted at this report, spec 096 R1.3).
        let mut first_total = false;
        // The gates one of whose data bindings got a value in this message, one entry per binding
        // (at most `MAX_EQUIPMENTS`): each gets its derived `state` event once the whole message
        // is applied.
        let mut gates: Vec<Id> = Vec::new();
        let result = run(devices, &mut |device, data, previous| {
            // The energy counters (spec 096): the counter of a tracked meter's device is credited.
            if data.key == "energy_total" {
                first_total |= !energy.list().iter().any(|m| m.device() == device.id);
                if let Some(kwh) = data.value.as_f64() {
                    energy.credit(&device.id, kwh, now, &zone, equipments, &mut |m| {
                        emit_group(live, m);
                    });
                }
            }
            // The history (spec 116): a number of a recorded category, once a clock is set.
            if now >= CLOCK_SET_AFTER_MS
                && data.value_type == ValueType::Number
                && let Some(number) = data.value.as_f64()
            {
                for item in equipments.list() {
                    for binding in &item.data_bindings {
                        // By what the device says or by what the binding measures: a water
                        // heater's water stays recorded, a probe moved out of the room too.
                        if binding.device_data_id == data.id
                            && (crate::history::recorded(&binding.alias, &data.category)
                                || crate::history::recorded(
                                    &binding.alias,
                                    item.category_of(binding, data),
                                ))
                        {
                            history.record(
                                &item.equipment.id,
                                &binding.alias,
                                number,
                                now,
                                &|hash, check| {
                                    equipments.list().iter().any(|s| {
                                        s.data_bindings.iter().any(|b| {
                                            crate::history::hash_series(&s.equipment.id, &b.alias)
                                                == (hash, check)
                                        })
                                    })
                                },
                            );
                        }
                    }
                }
            }
            // A gate: an update of any of its data bindings ends a press's `unknown` (Sowel's
            // propagation clears the mark on every binding update, then emits).
            for item in equipments.list() {
                if item.equipment.kind == EquipmentType::Gate
                    && item
                        .data_bindings
                        .iter()
                        .any(|b| b.device_data_id == data.id)
                {
                    if gate_pending.contains(&item.equipment.id) {
                        gate_pending.retain(|id| *id != item.equipment.id);
                        log::debug!(
                            "gate {}: reading received, press mark cleared",
                            item.equipment.id
                        );
                    }
                    if gates.len() < MAX_EQUIPMENTS {
                        gates.push(item.equipment.id);
                    }
                }
            }
            // The events of the clients (spec 013): built only when one listens.
            live.emit(Topic::Devices, || EngineEvent::DeviceDataUpdated {
                device_id: device.id,
                device_name: device.name.to_string(),
                data_id: data.id,
                key: data.key.to_string(),
                value: data.value.clone(),
                previous: previous.clone(),
                timestamp: format_iso(now),
            });
            if live.wants(Topic::Equipments) {
                for item in equipments.list() {
                    for binding in &item.data_bindings {
                        if binding.device_data_id == data.id {
                            live.emit(Topic::Equipments, || EngineEvent::EquipmentDataChanged {
                                equipment_id: item.equipment.id,
                                alias: binding.alias.to_string(),
                                value: data.value.clone(),
                                previous: Some(previous.clone()),
                            });
                        }
                    }
                }
            }
            // The events of the running recipes.
            if !interest.wants_data() {
                return;
            }
            let value = EventValue::from_json(&data.value);
            if let Some(key) = interest.wanted_device(&device.id, &data.key) {
                events.push(Event::Device {
                    device: device.id,
                    key: key.clone(),
                    value: value.clone(),
                    was_active: (!previous.is_null()).then(|| motion_active(previous)),
                });
            }
            for item in equipments.list() {
                for binding in &item.data_bindings {
                    if binding.device_data_id == data.id
                        && interest.wants_equipment(&item.equipment.id, &binding.alias)
                    {
                        events.push(Event::Equipment {
                            equipment: item.equipment.id,
                            alias: binding.alias.clone(),
                            value: value.clone(),
                        });
                    }
                }
            }
        });
        // The derived `state` of each gate that got a reading: after the raw events, with the
        // value the message left (no `previous`, as Sowel's).
        if live.wants(Topic::Equipments) {
            for id in gates {
                let Some(item) = self.equipments.get_by_id(&id) else {
                    continue;
                };
                let state = gate_state(&self.devices, item, self.gate_pending.contains(&id));
                self.live
                    .emit(Topic::Equipments, || EngineEvent::EquipmentDataChanged {
                        equipment_id: id,
                        alias: "state".to_string(),
                        value: serde_json::Value::String(state.to_string()),
                        previous: None,
                    });
            }
        }
        if first_total {
            self.reconcile_energy(now);
        }
        result
    }

    // ---- Zones ----

    pub fn create_zone(&mut self, input: NewZone, now: u64, random: Random) -> Outcome<Zone> {
        let id = new_id(random)?;
        let zone = self.zones.create(input, now, id)?;
        self.zones_changed = true;
        self.live.emit(Topic::Zones, || EngineEvent::ZoneCreated {
            zone: zone.clone(),
        });
        Ok(zone)
    }

    pub fn update_zone(&mut self, id: &str, input: ZoneUpdate, now: u64) -> Outcome<Zone> {
        let zone = self.zones.update(id, input, now)?;
        self.zones_changed = true;
        self.live.emit(Topic::Zones, || EngineEvent::ZoneUpdated {
            zone: zone.clone(),
        });
        // A zone moved under or out of an instance's zone changes its motion sources.
        self.settle_recipes(Settle::default(), now);
        Ok(zone)
    }

    /// Deletes a zone nothing is in but devices, which go to none.
    pub fn delete_zone(&mut self, id: &str, now: u64) -> Outcome<()> {
        let equipments = &self.equipments;
        let gone = self.zones.find(id).map(|z| (z.id, z.name.clone()));
        let gone_zone = gone.as_ref().map(|(zone, _)| *zone);
        self.zones
            .delete(id, |zone| equipments.count_in_zone(zone))?;
        self.zones_changed = true;
        if let Some((zone_id, zone_name)) = gone {
            self.drop_impacts(|i| i.zone_id == zone_id);
            self.drop_widgets(|w| w.zone_id == Some(zone_id));
            self.live.emit(Topic::Zones, || EngineEvent::ZoneRemoved {
                zone_id,
                zone_name,
            });
        }
        if let Some(id) = Id::parse(id) {
            self.devices.clear_zone(&id.to_string(), now);
        }
        if let Some(zone) = gone_zone {
            self.settle_recipes(
                Settle {
                    equipment: None,
                    zone: Some(zone),
                },
                now,
            );
        }
        Ok(())
    }

    // ---- Devices ----

    /// Puts a device in a zone, or in none (`None`).
    pub fn set_device_zone(&mut self, id: &str, zone: Option<&str>, now: u64) -> Outcome<Device> {
        if self.devices.get(id).is_none() {
            return Err(Failure::new(404, "Device not found"));
        }
        let zone = match zone {
            None => None,
            Some(text) => Some(
                self.zones
                    .find(text)
                    .map(|z| z.id)
                    .ok_or_else(|| Failure::new(404, "Zone not found"))?,
            ),
        };
        self.devices
            .set_zone(id, zone, now)
            .ok_or_else(|| Failure::new(404, "Device not found"))
    }

    /// Forgets a device and the bindings made on its data and orders (the equipments stay, each
    /// that lost a binding with its `equipment.updated`), then settles the recipes. False when
    /// there is no such device.
    pub fn remove_device(&mut self, id: &str, now: u64) -> bool {
        let Some(item) = self.devices.get(id) else {
            return false;
        };
        let data: Vec<Id> = item.data.iter().map(|d| d.id).collect();
        let orders: Vec<Id> = item.orders.iter().map(|o| o.id).collect();
        let gone = (item.device.id, item.device.name.to_string());
        if !self.devices.remove(id) {
            return false;
        }
        self.live
            .emit(Topic::Devices, || EngineEvent::DeviceRemoved {
                device_id: gone.0,
                device_name: gone.1,
            });
        let mut touched = Vec::new();
        for item in self.equipments.list_mut() {
            let before = item.data_bindings.len() + item.order_bindings.len();
            item.retain_data_bindings(|b| !data.contains(&b.device_data_id));
            item.order_bindings
                .retain(|b| !orders.contains(&b.device_order_id));
            if before != item.data_bindings.len() + item.order_bindings.len() {
                self.equipments_changed = true;
                touched.push(item.equipment.id.to_string());
            }
        }
        for equipment in &touched {
            self.announce_equipment_updated(equipment);
        }
        // The device's meters lose their place in the same call (spec 096 R1.3).
        self.reconcile_energy(now);
        if !touched.is_empty() {
            self.settle_recipes(Settle::default(), now);
        }
        true
    }
}

/// `GET /zones/aggregation`: every zone's data keyed by the zone id.
pub struct Aggregation(pub Vec<(Id, ZoneAggregatedData)>);

impl Serialize for Aggregation {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_map(self.0.iter().map(|(id, data)| (id.to_string(), data)))
    }
}
