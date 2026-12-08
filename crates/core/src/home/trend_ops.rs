//! The box's health over time in the home (spec 112): the engine's loop gives one sample a minute,
//! read here from the home's memory probe, the box's feed (flash writes, Wi-Fi RSSI) and its
//! active link; the saver writes `health.json` when a day closes; the route serves the answer.

use std::sync::Arc;

use super::Home;
use crate::home::cursor::ListCursor;
use crate::recipes::install::SCRIPT_PSRAM_RESERVE;
use crate::trends::{BootRun, HealthFeed, HealthTrends, LinkSample, Sample};

impl Home {
    /// The box's own figures for the samples (the Mac gives none).
    pub fn set_health_feed(&mut self, feed: Arc<dyn HealthFeed>) {
        self.health_feed = Some(feed);
    }

    /// This start among the box's, from the supervisor's kept record (the box, at the engine's
    /// start); the supervisor's last incident is read from the status already set.
    pub fn set_boot_run(&mut self, run: BootRun) {
        let last = self.supervision.last_incident;
        self.trends.set_run(run, last);
    }

    /// The trends, for the tests and the answer.
    pub fn health_trends(&self) -> &HealthTrends {
        &self.trends
    }

    /// True when the engine's loop owes a sample at `mono`.
    pub fn health_sample_due(&self, mono: u64) -> bool {
        self.trends.sample_due(mono)
    }

    /// One sample at `wall` and `mono`: the free memories from the probe, `lock_wait_us` (the
    /// longest lock wait since the last sample), the feed's flash writes and RSSI, the link from
    /// the active one (Ethernet up while it has a speed); no memories while an update is installed.
    pub fn sample_health(&mut self, wall: u64, mono: u64, lock_wait_us: Option<u32>) {
        let reading = self.install.installs.probe().read();
        let feed = self.health_feed.as_ref();
        let link = match self.network {
            Some(network) if network.link == "wifi" => LinkSample::Wifi {
                rssi: feed.and_then(|f| f.rssi()),
            },
            Some(network) if network.link == "ethernet" => LinkSample::Ethernet {
                up: network.speed_mbps.is_some(),
            },
            _ => LinkSample::None,
        };
        // An update's download and install are left out of the memories' lows.
        let reading = reading.filter(|_| !self.update_status.installing());
        let sample = Sample {
            internal_free: reading.map(|r| r.stats.internal_free),
            psram_free: reading.and_then(|r| r.stats.psram.map(|p| p.free)),
            lock_wait_us,
            flash_writes: feed.and_then(|f| f.flash_writes()),
            link,
        };
        let zone = self.settings.time_zone();
        let cause = self.supervision.boot_cause;
        self.trends.record(&sample, wall, mono, &zone, cause);
    }

    /// `GET /api/v1/system/health` at `now`.
    pub fn health_answer(&self, now: u64) -> String {
        let reading = self.install.installs.probe().read();
        let psram = reading.and_then(|r| r.stats.psram.map(|p| p.total));
        let internal = reading.and_then(|r| r.internal_total);
        self.trends
            .answer(now, (psram, internal), SCRIPT_PSRAM_RESERVE)
    }

    /// True when `health.json` has a closed day to write; with `forced` (a stop, a flush) also
    /// today's so far.
    pub fn health_unsaved(&self, forced: bool) -> bool {
        self.trends.unsaved(forced)
    }

    /// `health.json` as a cursor (with today's day so far when `forced`), and the closed day
    /// marked written.
    pub fn take_health_cursor(&mut self, forced: bool) -> Option<ListCursor> {
        if !self.trends.unsaved(forced) {
            return None;
        }
        self.trends.take_unsaved();
        Some(ListCursor::saved_health(forced))
    }

    pub fn mark_health_unsaved(&mut self) {
        self.trends.mark_unsaved();
    }

    /// `health.json`'s text.
    pub fn health_file_json(&self, with_today: bool) -> String {
        self.trends.file_json(with_today)
    }

    /// The days read from `health.json` (`None`: no file). A file that cannot be used is logged and
    /// the history starts empty.
    pub fn load_health(&mut self, text: Option<&str>) {
        let Some(text) = text else {
            return;
        };
        let mut trends = HealthTrends::new();
        match trends.load(text) {
            Ok(()) => {
                trends.take_run_from(&self.trends);
                self.trends = trends;
            }
            Err(reason) => log::warn!("health: file ignored, an empty history: {reason}"),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use crate::recipes::install::RecipeInstalls;
    use crate::{MemoryProbe, MemoryReading, MemoryStats, PsramStats};

    use super::Home;

    const NOW: u64 = 1_796_000_000_000;
    const MINUTE: u64 = 60_000;

    #[derive(Debug)]
    struct Probe;

    impl MemoryProbe for Probe {
        fn read(&self) -> Option<MemoryReading> {
            Some(MemoryReading {
                stats: MemoryStats {
                    internal_free: 62 * 1024,
                    internal_largest: 30 * 1024,
                    psram: Some(PsramStats {
                        free: 1500 * 1024,
                        total: 2048 * 1024,
                    }),
                },
                internal_min: 62 * 1024,
                psram_min: 1500 * 1024,
                internal_total: Some(300 * 1024),
            })
        }
    }

    fn home() -> Home {
        let mut home = Home::new(NOW);
        let (installs, _) = RecipeInstalls::from_key_text(None, Arc::new(Probe));
        home.set_recipe_installs(installs);
        home
    }

    fn today_internal(home: &Home) -> Option<u16> {
        home.health_trends().today().and_then(|d| d.internal_min_kb)
    }

    #[test]
    fn an_update_in_progress_leaves_the_memories_out_of_the_lows() {
        let mut home = home();
        home.update_status.set_installing_for_test();
        home.sample_health(NOW, MINUTE, Some(500));
        assert_eq!(today_internal(&home), None);
        let body: serde_json::Value = serde_json::from_str(&home.health_answer(NOW)).unwrap();
        assert_eq!(body["series"]["internalKb"][47], serde_json::Value::Null);
        assert_eq!(body["series"]["psramKb"][47], serde_json::Value::Null);
        // The lock wait is still measured.
        assert!(!body["series"]["lockMs"][47].is_null());
    }

    #[test]
    fn without_an_update_the_memories_count() {
        let mut home = home();
        home.sample_health(NOW, MINUTE, Some(500));
        assert_eq!(today_internal(&home), Some(62));
    }
}
