//! `LockedHost` (spec 099, R4): the recipe SDK's `Host` over the home for one call into a recipe,
//! with no lock held while the recipe runs. Each read of the home and each order takes the home's
//! lock for itself, does what `NativeHost` does (the same code, run inside the lock), copies out
//! what it answers and lets go: the engine's loop and the API wait at most for one such read,
//! never for a call. The value is the home's at the moment of that host call, so two reads of one
//! call can see a change made between them. `sunlight` and `utc_offset_seconds` answer from the
//! call's context, copied when the call was planned, so they take no lock (and the script's book,
//! locked while a timer fires, never waits for the home: the lock order of D124).

use std::cell::RefCell;
use std::sync::Mutex;
use std::time::Instant;

use serde_json::Value;
use solite_recipe_sdk::{EquipmentView, EventValue, Host, Level, OrderStatus, Sunlight, ZoneData};

use super::native::{NativeHost, RecipeName};
use crate::devices::Id;
use crate::engine::LoadMeter;
use crate::home::Home;
use crate::settings::tz::TimeZone;

/// Where the recipes' task reaches the home: the mutex on the box and the Mac, a plain borrow in
/// the tests that run the task on their own thread.
pub trait HomeAccess {
    /// Runs `f` with the home, held for the length of `f` and no longer.
    fn with<R>(&self, f: impl FnOnce(&mut Home) -> R) -> R;
}

impl HomeAccess for Mutex<Home> {
    fn with<R>(&self, f: impl FnOnce(&mut Home) -> R) -> R {
        let mut guard = crate::devices::lock(self);
        f(&mut guard)
    }
}

/// A home borrowed for the task's units, for a test that owns it on one thread: no lock, the
/// borrow is checked at run time (a host call never nests in another section).
pub struct Exclusive<'a>(pub RefCell<&'a mut Home>);

impl<'a> Exclusive<'a> {
    pub fn new(home: &'a mut Home) -> Self {
        Exclusive(RefCell::new(home))
    }
}

impl HomeAccess for Exclusive<'_> {
    fn with<R>(&self, f: impl FnOnce(&mut Home) -> R) -> R {
        f(&mut self.0.borrow_mut())
    }
}

/// What a call needs of the home that must not be read during it (spec 099, R3): the two clocks,
/// the home's time zone rules and the sunlight of the moment, copied when the call is planned.
#[derive(Debug, Clone)]
pub struct CallContext {
    pub mono: u64,
    pub wall: u64,
    pub zone: TimeZone,
    pub sun: crate::settings::sun::Sunlight,
}

/// The host of one call: built for one instance with the call's context, and gone with the call.
pub struct LockedHost<'a, H: HomeAccess> {
    home: &'a H,
    instance: Id,
    names: &'a RecipeName,
    ctx: &'a CallContext,
    meter: Option<&'a LoadMeter>,
    /// The lines the recipe logged during the call, in order; the task takes them after it.
    /// Bounded by what one call logs (a few lines).
    lines: RefCell<Vec<(Level, String)>>,
}

impl<'a, H: HomeAccess> LockedHost<'a, H> {
    pub fn new(
        home: &'a H,
        instance: Id,
        names: &'a RecipeName,
        ctx: &'a CallContext,
        meter: Option<&'a LoadMeter>,
    ) -> Self {
        LockedHost {
            home,
            instance,
            names,
            ctx,
            meter,
            lines: RefCell::new(Vec::new()),
        }
    }

    /// The lines logged so far; the host is left with none.
    pub fn take_lines(&self) -> Vec<(Level, String)> {
        std::mem::take(&mut *self.lines.borrow_mut())
    }

    /// One short hold of the home's lock: `f` reads or orders through a `NativeHost`, the hold is
    /// measured, and the thread yields after the unlock so that a waiting engine takes the lock
    /// before this recipe takes it again (std's mutex is not fair, R4).
    fn short<R>(&self, f: impl FnOnce(&NativeHost<'_>) -> R) -> R {
        let out = self.home.with(|home| {
            let held = Instant::now();
            let host = NativeHost::new(
                home,
                self.instance,
                self.names,
                self.ctx.mono,
                self.ctx.wall,
            );
            let out = f(&host);
            if let Some(meter) = self.meter {
                meter.record_recipe_lock(held.elapsed());
            }
            out
        });
        std::thread::yield_now();
        out
    }
}

impl<H: HomeAccess> Host for LockedHost<'_, H> {
    fn equipment(&self, id: &str) -> Option<EquipmentView> {
        self.short(|host| host.equipment(id))
    }

    fn zone_equipment_ids(&self, zone: &str) -> Vec<String> {
        self.short(|host| host.zone_equipment_ids(zone))
    }

    fn zone_data(&self, zone: &str) -> Option<ZoneData> {
        self.short(|host| host.zone_data(zone))
    }

    fn sunlight(&self) -> Sunlight {
        Sunlight {
            is_daylight: self.ctx.sun.is_daylight,
            sunrise: self.ctx.sun.sunrise.clone(),
            sunset: self.ctx.sun.sunset.clone(),
        }
    }

    fn utc_offset_seconds(&self, utc_ms: u64) -> i64 {
        self.ctx
            .zone
            .offset_at(i64::try_from(utc_ms).unwrap_or(i64::MAX))
    }

    fn order(&self, equipment: &str, binding: &str, value: &Value) -> OrderStatus {
        self.short(|host| host.order(equipment, binding, value))
    }

    fn light_on(&self, equipment: &str) -> Option<EventValue> {
        self.short(|host| host.light_on(equipment))
    }

    fn light_sends(
        &self,
        equipment: &str,
        binding: &str,
        value: &Value,
    ) -> Option<Vec<(String, Value)>> {
        self.short(|host| host.light_sends(equipment, binding, value))
    }

    fn log(&self, level: Level, message: &str) {
        self.lines.borrow_mut().push((level, message.to_string()));
    }
}
