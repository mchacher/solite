//! The supervisor (spec 036, D58): why the box restarted, kept across the restart in a record of
//! 32 words that the firmware puts in RTC memory (no flash write); the boot-loop guard that turns
//! too many restarts into a safe mode; the last rung of the engine's restart ladder; the figures
//! of the engine's watchdog. The hardware (the RTC words, the watchdog, the restart) is behind
//! `SupervisorAdapter`; nothing here touches it. The watch of the other permanent threads (spec
//! 081) is in `watch`.

mod watch;

pub use watch::{
    API_LIMIT, HealthFigures, LIVE_DOUBT_LIMIT, LIVE_LIMIT, RECIPE_LIMIT, SCRIPT_LIMIT,
    SERVER_FAILURES, SERVER_SILENT_LIMIT, Snapshot, Stuck, Turn, WORKERS_ALL_TAKEN, WORKERS_LIMIT,
    Watch, Watched,
};

use std::collections::VecDeque;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use serde::{Serialize, Serializer};

use crate::devices::lock;
use crate::radio::serial::ResetReason;

/// Words of the record kept across a restart (128 bytes): the 24 of the record as 0.14 reads and
/// writes it, unchanged since spec 036 (a box may go back one version), then the later ones, with
/// a checksum of their own.
pub const RECORD_WORDS: usize = FIRST_WORDS + LATER_WORDS;
const FIRST_WORDS: usize = 24;
const LATER_WORDS: usize = 8;
/// At most this many restart times are kept in the record (bound).
pub const MAX_KEPT: usize = 6;
/// Counted restarts within `HOUR_MS` that enter the safe mode.
pub const RESTARTS_PER_HOUR: usize = 3;
/// Counted restarts within `DAY_MS` that enter the safe mode.
pub const RESTARTS_PER_DAY: usize = 6;
pub const HOUR_MS: u64 = 60 * 60 * 1000;
pub const DAY_MS: u64 = 24 * HOUR_MS;
/// How long the safe mode lasts before its retry: the first entry since the power-on (or since
/// `CALM_MS` of normal running), the second, the third and the later ones (supervisor clock,
/// milliseconds).
pub const SAFE_RETRIES_MS: [u64; 3] = [HOUR_MS, 4 * HOUR_MS, DAY_MS];
/// The box ran this long in normal mode without a counted restart: the next safe mode is a first
/// one again (its retry after an hour).
pub const CALM_MS: u64 = DAY_MS;
/// The shortest time between two restarts for a server or workers held from the network
/// (`Reason::from_the_network`), after the first, the second, the third and each later one of a day.
/// They are not counted toward the safe mode, so this is what bounds them: 8 in 24 hours of an
/// attack that never ends. In a safe mode every wait is the first one (`Supervisor::stuck_wait`).
pub const STUCK_WAITS_MS: [u64; 3] = [10 * 60 * 1000, HOUR_MS, 4 * HOUR_MS];
/// The shortest time between two restarts that try the cable again (`network::WifiWatch`), after
/// the first, the second, the third and each later one of a day.
pub const CABLE_RETRY_WAITS_MS: [u64; 3] = [HOUR_MS, 2 * HOUR_MS, 4 * HOUR_MS];
/// Counted restarts since the safe mode began that make it the bare safe mode.
pub const BARE_AFTER: usize = 3;
/// The clock goes to the record at most this often, in milliseconds (a crash loses at most this).
pub const TICK_STORE_MS: u64 = 10_000;
/// The engine's task watchdog timeout, in milliseconds (`CONFIG_ESP_TASK_WDT_TIMEOUT_S` = 20).
pub const WATCHDOG_TIMEOUT_MS: u64 = 20_000;
/// The longest time the engine thread blocks without feeding: the flash save of a 98 KB
/// `devices.json` (specs 020, 025), in milliseconds.
pub const LONGEST_STALL_MS: u64 = 3_800;

const MAGIC: u32 = 0x5353_5631; // "SSV1"
const VERSION: u32 = 1;
const NONE_WORD: u32 = u32::MAX;
const POWER_ON: &str = "power-on";
/// The lost cable's mark in word 8, above the count of restart times (at most `MAX_KEPT`): a
/// record written before spec 109 reads without it.
const CABLE_LOST_BIT: u32 = 1 << 31;
/// Word 26: the count of the restarts for a held server in its low half, the count of the cable's
/// retries in the 15 bits above it, and the retry asked in the last bit.
const CABLE_RETRY_BIT: u32 = 1 << 31;
const MAX_PACED: u32 = 0x7FFF;

/// Why the box restarted (spec 036 R1): a stable code and a text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reason {
    RadioStopped = 1,
    RadioSilent = 2,
    RadioStart = 3,
    EngineError = 4,
    Panic = 5,
    Watchdog = 6,
    BrownOut = 7,
    Unexpected = 8,
    Asked = 9,
    SafeModeRetry = 10,
    /// A watched thread made no progress with work waiting (spec 081), one reason per thread.
    ScriptStuck = 11,
    RecipeStuck = 12,
    LiveStuck = 13,
    WorkersStuck = 14,
    ServerStuck = 15,
    /// The `api` thread (spec 099): the API's requests that change something.
    ApiStuck = 16,
    /// The Ethernet cable lost for a minute on the choice `auto` with Wi-Fi settings stored (spec
    /// 109 R4): the box restarts on Wi-Fi; or that Wi-Fi without an address for 10 minutes: it
    /// restarts to try the cable again. Not counted; the record's mark and the waits between two
    /// tries (`CABLE_RETRY_WAITS_MS`) bound them.
    CableLost = 17,
}

impl Reason {
    /// The stable number kept in the record.
    pub fn code(self) -> u32 {
        self as u32
    }

    /// The reason of a code; `None` for an unknown one (and for 0, which means none).
    pub fn from_code(code: u32) -> Option<Reason> {
        Some(match code {
            1 => Reason::RadioStopped,
            2 => Reason::RadioSilent,
            3 => Reason::RadioStart,
            4 => Reason::EngineError,
            5 => Reason::Panic,
            6 => Reason::Watchdog,
            7 => Reason::BrownOut,
            8 => Reason::Unexpected,
            9 => Reason::Asked,
            10 => Reason::SafeModeRetry,
            11 => Reason::ScriptStuck,
            12 => Reason::RecipeStuck,
            13 => Reason::LiveStuck,
            14 => Reason::WorkersStuck,
            15 => Reason::ServerStuck,
            16 => Reason::ApiStuck,
            17 => Reason::CableLost,
            _ => return None,
        })
    }

    /// The text of the log and the API.
    pub fn text(self) -> &'static str {
        match self {
            Reason::RadioStopped => "radio-stopped",
            Reason::RadioSilent => "radio-silent",
            Reason::RadioStart => "radio-start",
            Reason::EngineError => "engine-error",
            Reason::Panic => "panic",
            Reason::Watchdog => "watchdog",
            Reason::BrownOut => "brown-out",
            Reason::Unexpected => "unexpected",
            Reason::Asked => "asked",
            Reason::SafeModeRetry => "safe-mode-retry",
            Reason::ScriptStuck => "script-stuck",
            Reason::RecipeStuck => "recipe-stuck",
            Reason::LiveStuck => "live-stuck",
            Reason::WorkersStuck => "workers-stuck",
            Reason::ServerStuck => "server-stuck",
            Reason::ApiStuck => "api-stuck",
            Reason::CableLost => "cable-lost",
        }
    }

    /// True when the restart counts toward the safe mode: a brown-out, a restart asked, the
    /// safe mode's retry and a lost cable do not, nor does a server or workers held from the
    /// network (`from_the_network`): the engine is sound, and stopping it would let any device of
    /// the network stop the automations.
    pub fn counts(self) -> bool {
        !matches!(
            self,
            Reason::BrownOut | Reason::Asked | Reason::SafeModeRetry | Reason::CableLost
        ) && !self.from_the_network()
    }

    /// True for the two reasons a client of the network can cause without a password, by sending
    /// its request a byte at a time: restarts bounded by `STUCK_WAITS_MS` instead of counted.
    pub fn from_the_network(self) -> bool {
        matches!(self, Reason::WorkersStuck | Reason::ServerStuck)
    }

    /// The reason a reset gives when nothing of Solite wrote one; `None` for a power-on.
    fn of_reset(reset: ResetReason) -> Option<Reason> {
        match reset {
            ResetReason::PowerOn => None,
            ResetReason::Panic => Some(Reason::Panic),
            ResetReason::Watchdog => Some(Reason::Watchdog),
            ResetReason::BrownOut => Some(Reason::BrownOut),
            ResetReason::Software | ResetReason::Other => Some(Reason::Unexpected),
        }
    }
}

/// How the box runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Normal,
    /// The engine is stopped; the home is loaded and served.
    Safe,
    /// The engine is stopped and the home's files are not even read.
    SafeBare,
}

impl Mode {
    pub fn text(self) -> &'static str {
        match self {
            Mode::Normal => "normal",
            Mode::Safe => "safe",
            Mode::SafeBare => "safe-bare",
        }
    }
}

impl Serialize for Mode {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.text())
    }
}

/// What `GET /system/supervisor` answers (spec 036 R9).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    pub mode: Mode,
    /// A reason's text, or `power-on`.
    pub boot_cause: &'static str,
    /// The last reason but `asked`, `safe-mode-retry` and `cable-lost` since the power-on.
    pub last_incident: Option<&'static str>,
    pub restarts_last_hour: usize,
    pub restarts_last_day: usize,
}

impl Default for Status {
    fn default() -> Self {
        Status {
            mode: Mode::Normal,
            boot_cause: POWER_ON,
            last_incident: None,
            restarts_last_hour: 0,
            restarts_last_day: 0,
        }
    }
}

/// What is kept across a restart.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Record {
    /// Milliseconds the box ran since the last power-on, across restarts (the supervisor clock).
    pub clock_ms: u64,
    /// The clock when the safe mode began; `None` outside it.
    pub safe_since: Option<u64>,
    /// The reason written before a restart, read at the next boot.
    pub pending: Option<Reason>,
    /// The last incident since the power-on.
    pub last: Option<Reason>,
    /// The clock at the last counted restarts, oldest first; bound `MAX_KEPT`.
    pub restarts: VecDeque<u64>,
    /// Boots since the power-on.
    pub boots: u32,
    /// Safe-mode entries since the power-on, or since the last `CALM_MS` of normal running.
    pub safe_entries: u32,
    /// The box restarted for a lost cable since the power-on (spec 109 R8): the choice `auto`
    /// stays on Wi-Fi until the next power-on or the next try of the cable. Kept in the high bit of
    /// the count's word.
    pub cable_lost: bool,
    /// The clock when the normal running without a counted restart began.
    pub calm_since: u64,
    /// The restarts for a server or workers held from the network.
    pub stuck: Paced,
    /// The restarts that tried the cable again.
    pub cable_retries: Paced,
    /// The pending `cable-lost` is one of them: the next boot clears the mark and tests the cable.
    pub cable_retry: bool,
}

/// Restarts that are spaced out instead of counted toward the safe mode: how many, and the clock
/// at the last one. A day without one starts the count again.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Paced {
    pub count: u32,
    pub at: u64,
}

impl Paced {
    /// One more at `clock`.
    fn note(&mut self, clock: u64) {
        if clock.saturating_sub(self.at) >= DAY_MS {
            self.count = 0;
        }
        self.count = self.count.saturating_add(1).min(MAX_PACED);
        self.at = clock;
    }

    /// How long the next one must still wait at `clock`; 0 when it may come now.
    fn wait(&self, clock: u64, waits: &[u64; 3]) -> u64 {
        let since = clock.saturating_sub(self.at);
        if self.count == 0 || since >= DAY_MS {
            return 0;
        }
        nth(waits, self.count).saturating_sub(since)
    }

    /// Read back from words that may be older than `clock`'s power-on: a time ahead of the clock
    /// is not of this run.
    fn known_at(self, clock: u64) -> Paced {
        if self.at > clock {
            Paced::default()
        } else {
            self
        }
    }
}

/// The value for the `n`-th time (from 1), the last one for every later time.
fn nth(waits: &[u64; 3], n: u32) -> u64 {
    let index = usize::try_from(n.max(1) - 1)
        .unwrap_or(usize::MAX)
        .min(waits.len() - 1);
    waits[index]
}

fn fnv1a(words: &[u32]) -> u32 {
    let mut hash: u32 = 0x811c_9dc5;
    for word in words {
        for byte in word.to_le_bytes() {
            hash ^= u32::from(byte);
            hash = hash.wrapping_mul(0x0100_0193);
        }
    }
    hash
}

/// A `u64` as (low, high) words.
fn split(value: u64) -> (u32, u32) {
    (value as u32, (value >> 32) as u32)
}

fn join(low: u32, high: u32) -> u64 {
    u64::from(low) | (u64::from(high) << 32)
}

impl Record {
    /// The words of the record: the first 24 as 0.14 knows them, their checksum last, then the
    /// later ones and theirs.
    pub fn encode(&self) -> [u32; RECORD_WORDS] {
        let mut words = [0u32; RECORD_WORDS];
        words[0] = MAGIC;
        words[1] = VERSION;
        words[2] = self.pending.map_or(0, Reason::code);
        words[3] = self.last.map_or(0, Reason::code);
        (words[4], words[5]) = split(self.clock_ms);
        (words[6], words[7]) = self.safe_since.map_or((NONE_WORD, NONE_WORD), split);
        // The newest `MAX_KEPT` times, whatever the caller put in.
        let skip = self.restarts.len().saturating_sub(MAX_KEPT);
        let mut kept = 0;
        for (i, time) in self.restarts.iter().skip(skip).enumerate() {
            (words[9 + 2 * i], words[10 + 2 * i]) = split(*time);
            kept += 1;
        }
        words[8] = kept | if self.cable_lost { CABLE_LOST_BIT } else { 0 };
        words[21] = self.boots;
        words[22] = self.safe_entries;
        words[23] = fnv1a(&words[..23]);
        (words[24], words[25]) = split(self.calm_since);
        words[26] = self.stuck.count.min(MAX_PACED)
            | (self.cable_retries.count.min(MAX_PACED) << 16)
            | if self.cable_retry { CABLE_RETRY_BIT } else { 0 };
        (words[27], words[28]) = split(self.stuck.at);
        (words[29], words[30]) = split(self.cable_retries.at);
        words[31] = fnv1a(&words[FIRST_WORDS..31]);
        words
    }

    /// The record of these words; `None` when the magic, the version, the checksum, a reason code
    /// or the count is wrong (the caller starts a fresh record). Later words that are not there (a
    /// record 0.14 wrote) or of another run give their defaults, the normal running counted from
    /// the record's clock.
    pub fn decode(words: &[u32; RECORD_WORDS]) -> Option<Record> {
        if words[0] != MAGIC || words[1] != VERSION || words[23] != fnv1a(&words[..23]) {
            return None;
        }
        let optional = |code: u32| match code {
            0 => Some(None),
            code => Reason::from_code(code).map(Some),
        };
        let pending = optional(words[2])?;
        let last = optional(words[3])?;
        let cable_lost = words[8] & CABLE_LOST_BIT != 0;
        let count = usize::try_from(words[8] & !CABLE_LOST_BIT)
            .ok()
            .filter(|n| *n <= MAX_KEPT)?;
        let safe_since = if words[6] == NONE_WORD && words[7] == NONE_WORD {
            None
        } else {
            Some(join(words[6], words[7]))
        };
        let clock_ms = join(words[4], words[5]);
        let later = words[31] == fnv1a(&words[FIRST_WORDS..31]);
        let paced = |count: u32, low: u32, high: u32| {
            let read = Paced {
                count: count & MAX_PACED,
                at: join(low, high),
            };
            if later {
                read.known_at(clock_ms)
            } else {
                Paced::default()
            }
        };
        Some(Record {
            clock_ms,
            safe_since,
            pending,
            last,
            restarts: (0..count)
                .map(|i| join(words[9 + 2 * i], words[10 + 2 * i]))
                .collect(),
            boots: words[21],
            safe_entries: words[22],
            cable_lost,
            calm_since: if later {
                join(words[24], words[25]).min(clock_ms)
            } else {
                clock_ms
            },
            stuck: paced(words[26], words[27], words[28]),
            cable_retries: paced(words[26] >> 16, words[29], words[30]),
            cable_retry: later && words[26] & CABLE_RETRY_BIT != 0,
        })
    }
}

/// What the firmware gives the supervisor (the Mac's tests use a fake).
pub trait SupervisorAdapter {
    /// The words kept across a restart (garbage after a power-on).
    fn load(&mut self) -> [u32; RECORD_WORDS];
    /// Writes them: RTC memory, never the flash.
    fn store(&mut self, words: &[u32; RECORD_WORDS]);
    /// Feeds the engine thread's watchdog.
    fn feed(&mut self);
    /// Restarts the whole box; never returns on the box.
    fn restart(&mut self);
}

/// The boot-loop guard and the record, for one run of the box.
#[derive(Debug)]
pub struct Supervisor {
    record: Record,
    /// The cause of this boot: `None` for a power-on.
    cause: Option<Reason>,
    mode: Mode,
    /// The clock at this boot, the clock now, and the clock last written to the record.
    base_ms: u64,
    clock_ms: u64,
    stored_ms: u64,
    /// The lines of the boot: two at most.
    lines: Vec<String>,
}

fn hours_text(ms: u64) -> String {
    format!("{} h", ms / HOUR_MS)
}

impl Supervisor {
    /// Reads the record and the reset reason, decides the boot cause and the mode, writes the
    /// record back (the cause is consumed). A power-on starts a fresh record.
    pub fn boot(adapter: &mut dyn SupervisorAdapter, reset: ResetReason) -> Supervisor {
        let words = adapter.load();
        let (mut record, cause) = if reset == ResetReason::PowerOn {
            (Record::default(), None)
        } else {
            let mut record = Record::decode(&words).unwrap_or_default();
            let cause = record.pending.take().or(Reason::of_reset(reset));
            (record, cause)
        };
        record.boots = record.boots.saturating_add(1);
        let retry = std::mem::take(&mut record.cable_retry);
        if let Some(reason) = cause {
            match reason {
                Reason::Asked | Reason::SafeModeRetry => {
                    record.restarts.clear();
                    if record.safe_since.take().is_some() {
                        record.calm_since = record.clock_ms;
                    }
                }
                // A restart that tries the cable again: the mark goes, `auto` tests the cable.
                Reason::CableLost if retry => {
                    record.cable_lost = false;
                    record.cable_retries.note(record.clock_ms);
                }
                // Not an incident and not counted: the mark keeps `auto` on Wi-Fi until the next
                // power-on or the next try, and the safe mode, if any, goes on.
                Reason::CableLost => record.cable_lost = true,
                _ => {
                    record.last = Some(reason);
                    if reason.from_the_network() {
                        record.stuck.note(record.clock_ms);
                    }
                    if reason.counts() {
                        // Strictly increasing times: two boots with the same stored clock stay
                        // two restarts, and "since the safe mode began" is exact.
                        if let Some(last) = record.restarts.back() {
                            record.clock_ms = record.clock_ms.max(last + 1);
                        }
                        if record.restarts.len() == MAX_KEPT {
                            record.restarts.pop_front();
                        }
                        record.restarts.push_back(record.clock_ms);
                        record.calm_since = record.clock_ms;
                    }
                }
            }
        }
        let clock = record.clock_ms;
        while let Some(&oldest) = record.restarts.front() {
            if clock.saturating_sub(oldest) >= DAY_MS {
                record.restarts.pop_front();
            } else {
                break;
            }
        }
        let mut entered = false;
        let mode = match record.safe_since {
            Some(since) => {
                let since_safe = record.restarts.iter().filter(|t| **t > since).count();
                if since_safe >= BARE_AFTER {
                    Mode::SafeBare
                } else {
                    Mode::Safe
                }
            }
            None => {
                let (hour, day) = counts_at(&record.restarts, clock);
                if hour >= RESTARTS_PER_HOUR || day >= RESTARTS_PER_DAY {
                    record.safe_since = Some(clock);
                    record.safe_entries = record.safe_entries.saturating_add(1);
                    entered = true;
                    Mode::Safe
                } else {
                    Mode::Normal
                }
            }
        };
        let (hour, day) = counts_at(&record.restarts, clock);
        let mut line = format!(
            "supervisor: boot after {}, {hour} restarts in the last hour, {day} in the last day",
            cause.map_or(POWER_ON, Reason::text)
        );
        match mode {
            Mode::Normal => {}
            Mode::Safe => line.push_str(", safe mode"),
            Mode::SafeBare => line.push_str(", bare safe mode"),
        }
        let mut lines = vec![line];
        if entered {
            lines.push(format!(
                "supervisor: safe mode: the engine stays stopped, the API and updates stay up; \
                 retried in {}",
                hours_text(retry_after(record.safe_entries))
            ));
        }
        let supervisor = Supervisor {
            cause,
            mode,
            base_ms: clock,
            clock_ms: clock,
            stored_ms: clock,
            lines,
            record,
        };
        adapter.store(&supervisor.record.encode());
        supervisor
    }

    /// The lines the boot logs.
    pub fn lines(&self) -> &[String] {
        &self.lines
    }

    pub fn mode(&self) -> Mode {
        self.mode
    }

    /// True when the box restarted for a lost cable since the power-on (spec 109 R8) and has not
    /// tried the cable again since: the choice `auto` runs no cable test and stays on Wi-Fi.
    pub fn cable_lost_earlier(&self) -> bool {
        self.record.cable_lost
    }

    /// On Wi-Fi after a cable lost since the power-on, how long the next try of the cable must still
    /// wait, in milliseconds (0: it may come now); `None` when the cable was not lost since the
    /// power-on.
    pub fn cable_retry_wait(&self) -> Option<u64> {
        let retries = &self.record.cable_retries;
        (self.record.cable_lost || retries.count > 0)
            .then(|| retries.wait(self.clock_ms, &CABLE_RETRY_WAITS_MS))
    }

    /// Restarts the box to try its cable again: the reason is `cable-lost` (not counted; a 0.14
    /// that would boot next reads it as any lost cable), and the next boot clears the mark, so
    /// `auto` tests the cable.
    pub fn cable_retry(
        &mut self,
        adapter: &mut dyn SupervisorAdapter,
        detail: &str,
        sink: &mut dyn FnMut(&str),
    ) {
        self.record.cable_retry = true;
        self.incident(adapter, Reason::CableLost, detail, sink);
    }

    /// How long a restart for this stuck thread must still wait, in milliseconds; `None` when the
    /// box may restart now. Only the reasons a client of the network can cause wait. The growing
    /// waits protect the automations: in a safe mode, where none run, each wait is the first one.
    pub fn stuck_wait(&self, reason: Reason) -> Option<u64> {
        let waits = match self.mode {
            Mode::Normal => STUCK_WAITS_MS,
            Mode::Safe | Mode::SafeBare => [STUCK_WAITS_MS[0]; 3],
        };
        let wait = self.record.stuck.wait(self.clock_ms, &waits);
        (reason.from_the_network() && wait > 0).then_some(wait)
    }

    /// What the API shows, the counts taken at the current clock.
    pub fn status(&self) -> Status {
        let (hour, day) = counts_at(&self.record.restarts, self.clock_ms);
        Status {
            mode: self.mode,
            boot_cause: self.cause.map_or(POWER_ON, Reason::text),
            last_incident: self.record.last.map(Reason::text),
            restarts_last_hour: hour,
            restarts_last_day: day,
        }
    }

    /// This start among the box's (spec 112): the boots since the power-on, this one included,
    /// and the supervisor clock at this boot. The health days count the starts that ended before
    /// their first sample from it.
    pub fn boot_run(&self) -> crate::trends::BootRun {
        crate::trends::BootRun {
            boots: self.record.boots,
            clock_ms: self.base_ms,
        }
    }

    /// The supervisor clock now, in milliseconds.
    pub fn clock_ms(&self) -> u64 {
        self.clock_ms
    }

    /// Called about once a second with the milliseconds this boot has run: moves the clock,
    /// writes it to the record at most every `TICK_STORE_MS`, forgets the past safe modes after
    /// `CALM_MS` of normal running without a counted restart, and in safe mode restarts the box
    /// once when the retry is due (`safe-mode-retry`; its line goes to `sink` first). Returns
    /// true when it asked the restart.
    pub fn tick(
        &mut self,
        adapter: &mut dyn SupervisorAdapter,
        run_ms: u64,
        sink: &mut dyn FnMut(&str),
    ) -> bool {
        self.clock_ms = self.clock_ms.max(self.base_ms.saturating_add(run_ms));
        if let Some(since) = self.record.safe_since
            && self.clock_ms.saturating_sub(since) >= retry_after(self.record.safe_entries)
        {
            sink("supervisor: restarting the box to retry the engine after the safe mode");
            self.record.pending = Some(Reason::SafeModeRetry);
            self.store_now(adapter);
            adapter.restart();
            return true;
        }
        if self.record.safe_since.is_none()
            && self.clock_ms.saturating_sub(self.record.calm_since) >= CALM_MS
        {
            self.record.safe_entries = 0;
        }
        if self.clock_ms.saturating_sub(self.stored_ms) >= TICK_STORE_MS {
            self.store_now(adapter);
        }
        false
    }

    /// Writes `reason` as pending, with the clock, then restarts the box; the line goes to `sink`
    /// first (the restart never returns on the box).
    pub fn incident(
        &mut self,
        adapter: &mut dyn SupervisorAdapter,
        reason: Reason,
        detail: &str,
        sink: &mut dyn FnMut(&str),
    ) {
        sink(&format!(
            "supervisor: restarting the box after {}: {detail}",
            reason.text()
        ));
        self.record.pending = Some(reason);
        self.store_now(adapter);
        adapter.restart();
    }

    /// Writes `asked` as pending, with the clock: the caller restarts the box (the console's
    /// `restart`, an update, a restore, a rollback).
    pub fn asked(&mut self, adapter: &mut dyn SupervisorAdapter) {
        self.record.pending = Some(Reason::Asked);
        self.store_now(adapter);
    }

    /// Takes back an `asked` written for a restart that did not happen (a rollback refused): a
    /// later crash is then counted as such.
    pub fn cancel_asked(&mut self, adapter: &mut dyn SupervisorAdapter) {
        if self.record.pending == Some(Reason::Asked) {
            self.record.pending = None;
            self.store_now(adapter);
        }
    }

    fn store_now(&mut self, adapter: &mut dyn SupervisorAdapter) {
        self.record.clock_ms = self.clock_ms;
        self.stored_ms = self.clock_ms;
        adapter.store(&self.record.encode());
    }
}

/// Counted restarts within the last hour and the last day at `clock`.
fn counts_at(restarts: &VecDeque<u64>, clock: u64) -> (usize, usize) {
    let within = |window: u64| {
        restarts
            .iter()
            .filter(|t| clock.saturating_sub(**t) < window)
            .count()
    };
    (within(HOUR_MS), within(DAY_MS))
}

/// How long the safe mode lasts before its retry, at its `entries`-th entry.
fn retry_after(entries: u32) -> u64 {
    nth(&SAFE_RETRIES_MS, entries)
}

/// The last rung of the engine's restart ladder (spec 036 R2). When a stop was asked meanwhile
/// (`stop`) it does nothing and returns `false`: the asked restart wins. Otherwise `save` runs
/// once (an error goes to `sink` and does not stop the restart), then the reason is written, the
/// line goes to `sink` and the adapter restarts the box; returns `true`.
pub fn last_rung(
    supervisor: &Mutex<Supervisor>,
    adapter: &mut dyn SupervisorAdapter,
    reason: Reason,
    detail: &str,
    stop: &AtomicBool,
    save: &mut dyn FnMut() -> Result<(), String>,
    sink: &mut dyn FnMut(&str),
) -> bool {
    if stop.load(Ordering::SeqCst) {
        return false;
    }
    if let Err(error) = save() {
        sink(&error);
    }
    let mut guard = lock(supervisor);
    // A stop asked while the save ran wins too: its restart writes `asked`.
    if stop.load(Ordering::SeqCst) {
        return false;
    }
    guard.incident(adapter, reason, detail, sink);
    true
}
