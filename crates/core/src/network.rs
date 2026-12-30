//! The box's network link (spec 015 R5): one link, Wi-Fi or Ethernet, chosen once at boot from
//! the setting and the cable. The core makes the choice; the firmware starts the link.

use std::net::{IpAddr, Ipv4Addr};

use serde_json::Value;

/// The IPv4 address of the box on the home network, from the raw local address of a request's
/// socket (spec 103, R1): an IPv4 address is kept, an IPv4-mapped IPv6 address (`::ffff:a.b.c.d`,
/// lwIP's dual-stack sockets) is read as IPv4; the unspecified address and a true IPv6 address
/// give `None`.
pub fn lan_address(address: IpAddr) -> Option<Ipv4Addr> {
    let v4 = match address {
        IpAddr::V4(v4) => v4,
        IpAddr::V6(v6) => v6.to_ipv4_mapped()?,
    };
    (!v4.is_unspecified()).then_some(v4)
}

/// The longest setting text read; a longer one is not parsed. Bounds the memory of the read.
pub const MAX_SETTING_BYTES: usize = 256;

/// The setting `{"link": "auto" | "wifi" | "ethernet"}`; values are case-sensitive, as Sowel's
/// enums are.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NetworkSetting {
    /// Ethernet when a cable is detected at boot, Wi-Fi otherwise. The default.
    Auto,
    Wifi,
    Ethernet,
}

/// The link started at boot.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Link {
    Wifi,
    Ethernet,
}

/// Why a setting fell back to `auto`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Fallback {
    /// No text, or an object without `link`.
    Missing,
    /// An empty or blank text.
    Empty,
    /// More than `MAX_SETTING_BYTES`.
    TooLong,
    /// Not JSON, not an object, or `link` not a string.
    Invalid,
    /// A string other than `auto`, `wifi`, `ethernet`.
    Unknown(String),
}

impl Fallback {
    /// The one-line text for the log.
    pub fn message(&self) -> String {
        match self {
            Fallback::Missing => "network: no setting, auto".into(),
            Fallback::Empty => "network: setting empty, auto".into(),
            Fallback::TooLong => {
                format!("network: setting over {MAX_SETTING_BYTES} bytes, auto")
            }
            Fallback::Invalid => "network: setting invalid, auto".into(),
            Fallback::Unknown(value) => format!("network: setting unknown {value:?}, auto"),
        }
    }
}

/// Reads the setting from its JSON text. Anything but a valid value gives `Auto` and the reason.
pub fn parse(text: Option<&str>) -> (NetworkSetting, Option<Fallback>) {
    let fallback = |reason| (NetworkSetting::Auto, Some(reason));
    let Some(text) = text else {
        return fallback(Fallback::Missing);
    };
    if text.len() > MAX_SETTING_BYTES {
        return fallback(Fallback::TooLong);
    }
    if text.trim().is_empty() {
        return fallback(Fallback::Empty);
    }
    let Ok(Value::Object(object)) = serde_json::from_str::<Value>(text) else {
        return fallback(Fallback::Invalid);
    };
    match object.get("link") {
        None => fallback(Fallback::Missing),
        Some(Value::String(value)) => match value.as_str() {
            "auto" => (NetworkSetting::Auto, None),
            "wifi" => (NetworkSetting::Wifi, None),
            "ethernet" => (NetworkSetting::Ethernet, None),
            other => fallback(Fallback::Unknown(other.into())),
        },
        Some(_) => fallback(Fallback::Invalid),
    }
}

/// The link to start: `wifi` and `ethernet` as asked, `auto` follows the cable. Chosen once;
/// nothing switches while running.
pub fn choose(setting: NetworkSetting, cable: bool) -> Link {
    match setting {
        NetworkSetting::Wifi => Link::Wifi,
        NetworkSetting::Ethernet => Link::Ethernet,
        NetworkSetting::Auto if cable => Link::Ethernet,
        NetworkSetting::Auto => Link::Wifi,
    }
}

impl NetworkSetting {
    /// The setting's value as it is written in the file.
    pub fn as_str(self) -> &'static str {
        match self {
            NetworkSetting::Auto => "auto",
            NetworkSetting::Wifi => "wifi",
            NetworkSetting::Ethernet => "ethernet",
        }
    }
}

impl Link {
    pub fn as_str(self) -> &'static str {
        match self {
            Link::Wifi => "wifi",
            Link::Ethernet => "ethernet",
        }
    }
}

/// The lines the firmware logs at boot for the setting's text: the fallback reason when the
/// setting fell back to `auto`, then the choice, for example `network: wifi (setting auto), no
/// link started`: for the images without a link (the box's, QEMU's and the measuring one, which
/// detect no cable: `cable` is what they pass). The radio image uses `boot_lines_radio`.
pub fn boot_lines(text: Option<&str>, cable: bool) -> Vec<String> {
    let (setting, fallback) = parse(text);
    let mut lines = Vec::new();
    if let Some(reason) = fallback {
        lines.push(reason.message());
    }
    lines.push(format!(
        "network: {} (setting {}), no link started",
        choose(setting, cable).as_str(),
        setting.as_str()
    ));
    lines
}

/// What the cable test found at boot (spec 109 R1, R8), for the radio image's choice and its line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cable {
    /// No test ran: the choice `wifi` (the PHY stays off) or `ethernet` (started without waiting).
    Untested,
    /// `auto`: the link came up within `CABLE_WAIT_MS`.
    Present,
    /// `auto`: no link within `CABLE_WAIT_MS` (a link up later is taken at the next start).
    Absent,
    /// `auto` on an installed box with no Wi-Fi settings (`cable_only`): the Ethernet is started
    /// and waits for the cable and its address, however late they come.
    Only,
    /// `auto` after a lost-cable restart since the power-on: no test, Wi-Fi until the next
    /// power-on, or the next try of the cable (`WifiWatch`).
    LostEarlier,
}

impl Cable {
    /// True when `auto` runs on the Ethernet.
    pub fn present(self) -> bool {
        matches!(self, Cable::Present | Cable::Only)
    }
}

/// What the radio image does with the Ethernet PHY at boot.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CableTest {
    /// The PHY is never powered: the choice `wifi`, or `auto` after a lost-cable restart.
    Off,
    /// `auto`: the PHY powered, the EMAC started, the link waited for up to `CABLE_WAIT_MS`.
    Wait,
    /// `ethernet`, or `auto` with only the cable (`cable_only`): the PHY powered and the link
    /// started without waiting.
    Start,
}

/// The longest wait for the link at boot, for the choice `auto`, in milliseconds.
pub const CABLE_WAIT_MS: u64 = 5_000;

/// True for the box that has only the cable: the choice `auto`, an account (`installed`) and no
/// `wifi.json` (`wifi_file`, as the storage read it). A file that is there but damaged or
/// unreadable says that the box lived on Wi-Fi: it keeps the cable test, then the Wi-Fi with the
/// hotspot of a power-on, which repairs it. The box that has only the cable never leaves the Ethernet: after a general power cut the router is
/// often slower than the box, and the Wi-Fi has nothing to join. The first install (no account)
/// keeps the cable test and its hotspot.
pub fn cable_only(
    setting: NetworkSetting,
    installed: bool,
    wifi_file: &Result<Option<String>, String>,
) -> bool {
    setting == NetworkSetting::Auto && installed && matches!(wifi_file, Ok(None))
}

/// The cable test for the setting: only `auto` waits for the link, and not after a lost-cable
/// restart since the power-on (`cable_lost_earlier`, the supervisor's mark). With only the cable
/// (`cable_only`), `auto` starts the Ethernet as `ethernet` does. The engine's mode is not an
/// input: the safe mode keeps the cable test.
pub fn cable_test(
    setting: NetworkSetting,
    cable_lost_earlier: bool,
    cable_only: bool,
) -> CableTest {
    match setting {
        NetworkSetting::Wifi => CableTest::Off,
        NetworkSetting::Ethernet => CableTest::Start,
        NetworkSetting::Auto if cable_only => CableTest::Start,
        NetworkSetting::Auto if cable_lost_earlier => CableTest::Off,
        NetworkSetting::Auto => CableTest::Wait,
    }
}

/// The radio image's `network:` lines (specs 022, 109): the fallback reason when the setting fell
/// back to `auto`, then the link the image starts, with what the cable test said for `auto`:
/// `network: ethernet (setting auto, cable)`, `network: wifi (setting auto, no cable)`,
/// `network: wifi (setting wifi)`, `network: ethernet (setting ethernet)`.
pub fn boot_lines_radio(text: Option<&str>, cable: Cable) -> Vec<String> {
    let (setting, fallback) = parse(text);
    let mut lines = Vec::new();
    if let Some(reason) = fallback {
        lines.push(reason.message());
    }
    let link = choose(setting, cable.present());
    let why = match (setting, cable) {
        (NetworkSetting::Auto, Cable::Present) => ", cable",
        (NetworkSetting::Auto, Cable::Only) => ", no Wi-Fi settings: the cable is waited for",
        (NetworkSetting::Auto, Cable::LostEarlier) => ", cable lost since the power-on",
        (NetworkSetting::Auto, _) => ", no cable",
        _ => "",
    };
    lines.push(format!(
        "network: {} (setting {}{why})",
        link.as_str(),
        setting.as_str()
    ));
    lines
}

/// The box's name, `solite-<6 hex>`: the last three bytes of the Wi-Fi station's MAC address,
/// read from the eFuse on both links (spec 109 R8), so the box keeps one name (DHCP host name,
/// mDNS host name, setup hotspot) whether it runs on Wi-Fi or Ethernet. The Ethernet MAC (the
/// station's plus 3 on the ESP32) is never used for it.
pub fn host_name(station_mac: [u8; 6]) -> String {
    format!(
        "solite-{:02x}{:02x}{:02x}",
        station_mac[3], station_mac[4], station_mac[5]
    )
}

/// Whether the saver's clock gate opens at once at boot (spec 109 R8): only for Wi-Fi without
/// settings (a box with the hotspot only has the clock once a phone's choice is joined), or when
/// no link could be started; never on Ethernet, where SNTP runs and the gate waits for it or for
/// the clock wait.
pub fn clock_set_at_once(link: Link, wifi_settings: bool, link_started: bool) -> bool {
    !link_started || (link == Link::Wifi && !wifi_settings)
}

// ---------------------------------------------------------------------------------------------
// The Ethernet link (spec 109)
// ---------------------------------------------------------------------------------------------

/// The link down this long in a row restarts the box on Wi-Fi (R4), in milliseconds.
pub const CABLE_LOST_MS: u64 = 60_000;
/// No address this long after the Ethernet's start opens the Wi-Fi setup at a first install (R8),
/// in milliseconds.
pub const NO_ADDRESS_MS: u64 = 60_000;

/// What the Ethernet's watch asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EthernetStep {
    /// Nothing to do.
    Stay,
    /// Restart the box with the reason `cable-lost` (`CABLE_LOST_LINE`): `auto` will pick Wi-Fi.
    RestartOnWifi,
    /// Restart the box with the reason `cable-lost` (`NO_ADDRESS_RESTART_LINE`): a cable that gives
    /// no address counts as lost, with the same once-per-power-on mark.
    RestartNoAddress,
    /// Stop the Ethernet and open the setup hotspot on Wi-Fi.
    OpenWifiSetup,
    /// Log `NO_ADDRESS_YET_LINE` once: no address yet, DHCP goes on.
    NoAddressYet,
}

/// The Ethernet's rules, fed with the link's state, the address and the monotonic time
/// (milliseconds since the boot). On `auto` with Wi-Fi settings stored, the box restarts onto
/// Wi-Fi, once (the caller's mark, which only a new try of the cable clears), when the link is down for
/// `CABLE_LOST_MS` in a row (R4; a link back before that resets the count; the count is the
/// link's, not the address's) or when no first address came `NO_ADDRESS_MS` after the start. On
/// `auto`, at a power-on, with no usable Wi-Fi settings on a box not known to have only its cable
/// (`cable_only`: a first install, a damaged file), no first address after
/// `NO_ADDRESS_MS` and inside the first account's window opens the Wi-Fi setup, once (R8).
/// Otherwise (the choice `ethernet`, a box that has only its cable, or outside that window) the box waits for the cable and DHCP, and says once that no address came.
#[derive(Debug, Clone)]
pub struct EthernetWatch {
    may_restart: bool,
    may_open_setup: bool,
    started_ms: u64,
    down_since: Option<u64>,
    had_address: bool,
    told_no_address: bool,
    done: bool,
}

impl EthernetWatch {
    /// The watch of an Ethernet started at `now_ms` (since the boot). `cable_only`: the box has only
    /// its cable (the function of that name).
    pub fn new(
        setting: NetworkSetting,
        wifi_settings: bool,
        cable_only: bool,
        power_on: bool,
        now_ms: u64,
    ) -> EthernetWatch {
        let auto = setting == NetworkSetting::Auto;
        EthernetWatch {
            may_restart: auto && wifi_settings,
            may_open_setup: auto && power_on && !wifi_settings && !cable_only,
            started_ms: now_ms,
            down_since: None,
            had_address: false,
            told_no_address: false,
            done: false,
        }
    }

    /// The link went up or down at `now_ms`.
    pub fn link(&mut self, up: bool, now_ms: u64) {
        if up {
            self.down_since = None;
        } else if self.down_since.is_none() {
            self.down_since = Some(now_ms);
        }
    }

    /// The link got an address.
    pub fn address(&mut self) {
        self.had_address = true;
    }

    /// When `step` has something to say next, if ever (for the loop's wait).
    pub fn next_at(&self) -> Option<u64> {
        if self.done {
            return None;
        }
        let restart = self
            .down_since
            .filter(|_| self.may_restart)
            .map(|since| since.saturating_add(CABLE_LOST_MS));
        let no_address = (!self.had_address && !self.told_no_address)
            .then(|| self.started_ms.saturating_add(NO_ADDRESS_MS));
        match (restart, no_address) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (a, b) => a.or(b),
        }
    }

    /// What to do at `now_ms`; a restart or the setup is given once and ends the watch.
    pub fn step(&mut self, now_ms: u64) -> EthernetStep {
        if self.done {
            return EthernetStep::Stay;
        }
        if self.may_restart
            && let Some(since) = self.down_since
            && now_ms.saturating_sub(since) >= CABLE_LOST_MS
        {
            self.done = true;
            return EthernetStep::RestartOnWifi;
        }
        if self.had_address
            || self.told_no_address
            || now_ms.saturating_sub(self.started_ms) < NO_ADDRESS_MS
        {
            return EthernetStep::Stay;
        }
        if self.may_restart {
            self.done = true;
            return EthernetStep::RestartNoAddress;
        }
        self.told_no_address = true;
        if self.may_open_setup && now_ms < crate::portal::SETUP_WINDOW_MS {
            self.done = true;
            return EthernetStep::OpenWifiSetup;
        }
        EthernetStep::NoAddressYet
    }
}

/// On Wi-Fi after a lost cable, no address this long restarts the box to try the cable again, in
/// milliseconds.
pub const WIFI_ALONE_MS: u64 = 600_000;

/// The way back to the cable: on `auto`, a box that a lost cable put on Wi-Fi and that has no
/// address there for `WIFI_ALONE_MS` in a row (its stored network is gone, as when the router is
/// replaced) restarts once with the cable test. A box whose cable was not lost since the power-on
/// is left alone: a router switched off must not restart a box that lives on Wi-Fi. The waits
/// between two of these restarts are the supervisor's (`CABLE_RETRY_WAITS_MS`). Times are in
/// milliseconds since the boot.
#[derive(Debug, Clone)]
pub struct WifiWatch {
    armed: bool,
    /// Since when the box has no address; `None` while it has one.
    alone_since: Option<u64>,
    not_before: u64,
}

impl WifiWatch {
    /// The watch of a Wi-Fi started at `now_ms`; `retry_wait` is the supervisor's
    /// `cable_retry_wait`: `None` when the cable was not lost since the power-on.
    pub fn new(setting: NetworkSetting, retry_wait: Option<u64>, now_ms: u64) -> WifiWatch {
        WifiWatch {
            armed: setting == NetworkSetting::Auto && retry_wait.is_some(),
            alone_since: Some(now_ms),
            not_before: now_ms.saturating_add(retry_wait.unwrap_or(0)),
        }
    }

    /// The box has an address.
    pub fn address(&mut self) {
        self.alone_since = None;
    }

    /// The link is down: the count starts, unless it runs already.
    pub fn lost(&mut self, now_ms: u64) {
        if self.alone_since.is_none() {
            self.alone_since = Some(now_ms);
        }
    }

    /// When `step` asks for the restart, if nothing changes (for the loop's wait).
    pub fn next_at(&self) -> Option<u64> {
        let since = self.alone_since.filter(|_| self.armed)?;
        Some(since.saturating_add(WIFI_ALONE_MS).max(self.not_before))
    }

    /// True when the box must restart to try its cable again (`WIFI_ALONE_LINE`): given once.
    pub fn step(&mut self, now_ms: u64) -> bool {
        let due = self.next_at().is_some_and(|at| now_ms >= at);
        if due {
            self.armed = false;
        }
        due
    }
}

/// The Ethernet's link speed, as the driver reports it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Speed {
    Mbps10,
    Mbps100,
}

impl Speed {
    pub fn mbps(self) -> u32 {
        match self {
            Speed::Mbps10 => 10,
            Speed::Mbps100 => 100,
        }
    }
}

/// `ethernet: link up 100M full` (`half` for half duplex; `?` for what the driver did not say).
pub fn link_up_line(speed: Option<Speed>, full_duplex: Option<bool>) -> String {
    let speed = speed.map_or("?".to_string(), |s| s.mbps().to_string());
    let duplex = match full_duplex {
        Some(true) => "full",
        Some(false) => "half",
        None => "?",
    };
    format!("ethernet: link up {speed}M {duplex}")
}

/// `ethernet: address <ip>`.
pub fn ethernet_address_line(address: Ipv4Addr) -> String {
    format!("ethernet: address {address}")
}

pub const LINK_DOWN_LINE: &str = "ethernet: link down";
pub const CABLE_LOST_LINE: &str = "ethernet: no link for 60 s, restarting on Wi-Fi";
pub const NO_ADDRESS_LINE: &str = "ethernet: no address in 60 s, opening the Wi-Fi setup";
pub const NO_ADDRESS_RESTART_LINE: &str = "ethernet: no address in 60 s, restarting on Wi-Fi";
pub const NO_ADDRESS_YET_LINE: &str = "ethernet: no address yet after 60 s, DHCP retried";
pub const WIFI_ALONE_LINE: &str =
    "wifi: no address for 10 min since the cable was lost, restarting to try the cable again";

// ---------------------------------------------------------------------------------------------
// The `solite.local` alias (spec 109 R3)
// ---------------------------------------------------------------------------------------------

/// The alias's host name (`solite.local`).
pub const ALIAS: &str = "solite";
/// How long the box asks whether someone already answers the alias, in milliseconds.
pub const ALIAS_QUERY_MS: u32 = 2_000;

/// What the firmware does with the alias at a new address.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AliasStep {
    /// Ask whether `solite.local` answers (`ALIAS_QUERY_MS`), then `Alias::answered`.
    Query,
    /// The alias is the box's: move it to the new address.
    Move,
    /// Nothing: the same address, or the alias is someone else's.
    Keep,
}

/// What an answer to the query decides.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AliasAnswer {
    /// Nobody (or the box itself) answers: add the alias for the address.
    Add,
    /// Another device holds it: dropped for the run, the line to log.
    Taken(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AliasState {
    Unknown,
    Held(Ipv4Addr),
    Taken,
}

/// The alias's state for the run: asked once, at the first address; moved with the address once
/// held; dropped for good when another device answers. Two boxes starting together may both take
/// it (accepted).
#[derive(Debug, Clone)]
pub struct Alias {
    state: AliasState,
}

impl Default for Alias {
    fn default() -> Self {
        Alias::new()
    }
}

impl Alias {
    pub fn new() -> Alias {
        Alias {
            state: AliasState::Unknown,
        }
    }

    /// The box got `address` (a lease, a new lease, the link back).
    pub fn on_address(&mut self, address: Ipv4Addr) -> AliasStep {
        match self.state {
            AliasState::Unknown => AliasStep::Query,
            AliasState::Held(held) if held == address => AliasStep::Keep,
            AliasState::Held(_) => {
                self.state = AliasState::Held(address);
                AliasStep::Move
            }
            AliasState::Taken => AliasStep::Keep,
        }
    }

    /// The query's answer (`None`: nobody answered) for the box at `own`, named `name`.
    pub fn answered(&mut self, answer: Option<Ipv4Addr>, own: Ipv4Addr, name: &str) -> AliasAnswer {
        match answer {
            Some(other) if other != own => {
                self.state = AliasState::Taken;
                AliasAnswer::Taken(format!("mdns: {ALIAS}.local taken, kept {name}.local"))
            }
            _ => {
                self.state = AliasState::Held(own);
                AliasAnswer::Add
            }
        }
    }

    /// The alias could not be added: asked again at the next address.
    pub fn failed(&mut self) {
        self.state = AliasState::Unknown;
    }
}

// ---------------------------------------------------------------------------------------------
// The Wi-Fi settings (spec 022 R1): `/data/wifi.json`
// ---------------------------------------------------------------------------------------------

/// The longest Wi-Fi settings text read; a longer one is refused, not parsed.
pub const MAX_WIFI_BYTES: usize = 256;
/// The longest SSID, in bytes (802.11).
const MAX_SSID_BYTES: usize = 32;

/// The Wi-Fi network to join. Neither the name nor the password is ever shown: not in `Debug`, not
/// in a log line (the name is personal data, the logs may be pasted into the repository).
#[derive(Clone, PartialEq, Eq)]
pub struct WifiSettings {
    ssid: String,
    password: String,
}

impl WifiSettings {
    /// The network's name, for the radio only.
    pub fn ssid(&self) -> &str {
        &self.ssid
    }

    /// The passphrase (empty for an open network), for the radio only.
    pub fn password(&self) -> &str {
        &self.password
    }

    /// The text the console writes to `/data/wifi.json` (spec 023 R6.2): `{"ssid":..,
    /// "password":..}`, which `wifi_settings` reads back to the same settings. Never logged.
    pub fn to_json(&self) -> String {
        #[derive(serde::Serialize)]
        struct Written<'a> {
            ssid: &'a str,
            password: &'a str,
        }
        serde_json::to_string(&Written {
            ssid: &self.ssid,
            password: &self.password,
        })
        // Two strings never fail to serialise.
        .unwrap_or_default()
    }

    /// What can be said about the password: `open network` or `password: <n> characters`.
    pub fn password_summary(&self) -> String {
        if self.password.is_empty() {
            "open network".to_string()
        } else {
            format!("password: {} characters", self.password.chars().count())
        }
    }
}

impl std::fmt::Debug for WifiSettings {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "WifiSettings {{ {} }}", self.password_summary())
    }
}

/// Why a Wi-Fi settings text is refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WifiRefusal {
    /// An empty or blank text.
    Empty,
    /// More than `MAX_WIFI_BYTES`.
    TooLong,
    /// Not a JSON object of `ssid` and `password` strings only.
    Invalid,
    InvalidSsid,
    InvalidPassword,
}

impl WifiRefusal {
    /// The reason, as the lines print it.
    pub fn message(self) -> &'static str {
        match self {
            WifiRefusal::Empty => "empty",
            WifiRefusal::TooLong => "too long",
            WifiRefusal::Invalid => "invalid",
            WifiRefusal::InvalidSsid => "invalid ssid",
            WifiRefusal::InvalidPassword => "invalid password",
        }
    }
}

fn password_valid(password: &str) -> bool {
    let printable = |c: char| (' '..='~').contains(&c);
    match password.len() {
        0 => true,
        8..=63 => password.chars().all(printable),
        64 => password.chars().all(|c| c.is_ascii_hexdigit()),
        _ => false,
    }
}

/// Reads `{"ssid": "<name>", "password": "<passphrase>"}`: at most `MAX_WIFI_BYTES`, an SSID of 1
/// to 32 bytes, a password empty, of 8 to 63 printable ASCII characters, or 64 hexadecimal digits,
/// and no other field.
pub fn wifi_settings(text: &str) -> Result<WifiSettings, WifiRefusal> {
    if text.len() > MAX_WIFI_BYTES {
        return Err(WifiRefusal::TooLong);
    }
    if text.trim().is_empty() {
        return Err(WifiRefusal::Empty);
    }
    let Ok(Value::Object(mut object)) = serde_json::from_str::<Value>(text) else {
        return Err(WifiRefusal::Invalid);
    };
    let (Some(Value::String(ssid)), Some(Value::String(password))) =
        (object.remove("ssid"), object.remove("password"))
    else {
        return Err(WifiRefusal::Invalid);
    };
    if !object.is_empty() {
        return Err(WifiRefusal::Invalid);
    }
    wifi_settings_from(ssid, password)
}

/// The same checks on a name and a passphrase already read (the setup hotspot's body, spec 101):
/// an SSID of 1 to 32 bytes, a password empty, of 8 to 63 printable ASCII characters, or 64
/// hexadecimal digits.
pub fn wifi_settings_from(ssid: String, password: String) -> Result<WifiSettings, WifiRefusal> {
    if ssid.is_empty() || ssid.len() > MAX_SSID_BYTES {
        return Err(WifiRefusal::InvalidSsid);
    }
    if !password_valid(&password) {
        return Err(WifiRefusal::InvalidPassword);
    }
    Ok(WifiSettings { ssid, password })
}

// ---------------------------------------------------------------------------------------------
// The setup hotspot's join (spec 101)
// ---------------------------------------------------------------------------------------------

/// Why a join of the chosen network failed, in the four words the page speaks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JoinError {
    WrongPassword,
    NotFound,
    /// Associated, but no address from the network's DHCP.
    NoAddress,
    Failed,
}

impl JoinError {
    /// The word of the status JSON.
    pub fn as_str(self) -> &'static str {
        match self {
            JoinError::WrongPassword => "wrongPassword",
            JoinError::NotFound => "notFound",
            JoinError::NoAddress => "noAddress",
            JoinError::Failed => "failed",
        }
    }
}

/// ESP-IDF's disconnection reason, as a join's error: 15 (4-way handshake timeout), 202 (auth
/// fail) and 204 (handshake timeout) are a wrong password; 201 (no AP found) and 210 to 212
/// (no AP found by security, authmode or RSSI) a network that is not there; anything else (8,
/// the box's own leave, included) a failure.
pub fn join_error(code: u16) -> JoinError {
    match code {
        15 | 202 | 204 => JoinError::WrongPassword,
        201 | 210..=212 => JoinError::NotFound,
        _ => JoinError::Failed,
    }
}

/// The setup hotspot's name from the box's host name: `solite-ab12cd` gives `Solite-ab12cd`.
pub fn ap_ssid(host_name: &str) -> String {
    format!(
        "Solite-{}",
        host_name.strip_prefix("solite-").unwrap_or(host_name)
    )
}

// ---------------------------------------------------------------------------------------------
// The link's lines and retries (spec 022 R2)
// ---------------------------------------------------------------------------------------------

/// The longest wait between two connection attempts, in milliseconds.
pub const WIFI_RETRY_MAX_MS: u64 = 60_000;
/// The first wait, in milliseconds.
const WIFI_RETRY_FIRST_MS: u64 = 1_000;

/// The waits between connection attempts: 1, 2, 4... seconds, then 60 until `reset`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Backoff {
    next_ms: u64,
}

impl Default for Backoff {
    fn default() -> Self {
        Backoff::new()
    }
}

impl Backoff {
    pub fn new() -> Backoff {
        Backoff {
            next_ms: WIFI_RETRY_FIRST_MS,
        }
    }

    /// The wait before the next attempt, in milliseconds; the one after is doubled, up to
    /// `WIFI_RETRY_MAX_MS`.
    pub fn next_delay_ms(&mut self) -> u64 {
        let delay = self.next_ms;
        self.next_ms = (self.next_ms * 2).min(WIFI_RETRY_MAX_MS);
        delay
    }

    /// Back to the first wait (after a connection).
    pub fn reset(&mut self) {
        self.next_ms = WIFI_RETRY_FIRST_MS;
    }
}

/// ESP-IDF's disconnection code, in words.
pub fn wifi_reason(code: u16) -> String {
    match code {
        201 => "network not found".to_string(),
        15 | 202 | 204 | 2 => "wrong password or refused".to_string(),
        200 => "beacon lost".to_string(),
        other => format!("reason {other}"),
    }
}

/// The line when `/data/wifi.json` does not exist.
pub fn no_settings_line() -> String {
    "wifi: no settings (/data/wifi.json missing), no link started: sh scripts/box.sh wifi"
        .to_string()
}

/// The line when the settings are refused.
pub fn refused_line(refusal: WifiRefusal) -> String {
    format!(
        "wifi: settings refused ({}), no link started",
        refusal.message()
    )
}

/// The line when the settings are read: only what can be said about the password.
pub fn loaded_line(settings: &WifiSettings) -> String {
    format!("wifi: settings read, {}", settings.password_summary())
}

/// The line after a failed attempt: `not connected` before the first connection, `lost` after one.
pub fn retry_line(reason: &str, connected_before: bool, delay_ms: u64) -> String {
    let state = if connected_before {
        "lost"
    } else {
        "not connected"
    };
    format!(
        "wifi: {state} ({reason}), retry in {} s",
        delay_ms.div_ceil(1000)
    )
}

/// The line when the link is up.
pub fn connected_line(
    address: std::net::Ipv4Addr,
    name: &str,
    channel: u8,
    rssi_dbm: i8,
) -> String {
    format!(
        "wifi: connected, address {address}, name {name}, channel {channel}, rssi {rssi_dbm} dBm"
    )
}

// ---------------------------------------------------------------------------------------------
// The serial console's lines (spec 022 R3)
// ---------------------------------------------------------------------------------------------

/// The longest console line, in bytes, without its `\r` and `\n`; a longer one is never parsed.
pub const MAX_CONSOLE_LINE: usize = 512;

/// What one console line asks for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConsoleCommand {
    /// `wifi-set <JSON>`, accepted.
    WifiSet(WifiSettings),
    /// `wifi-set <JSON>`, refused for this reason.
    Refused(WifiRefusal),
    /// `wifi-forget`.
    WifiForget,
    /// `pair`: open the pairing window for `PAIR_AT_BOOT_SECONDS`, whatever the boot was.
    Pair,
    /// `saves hold`: nothing written until `saves flush` or a restart (spec 025 R1).
    SavesHold,
    /// `saves flush`: each file with unsaved changes written once, then the hold ended.
    SavesFlush,
    /// `saves probe`: writes in a loop for 60 seconds to the probe's slots (spec 089 R4).
    SavesProbe,
    /// `panic`: panics on purpose, the box check's fault (spec 036 R12).
    Panic,
    Empty,
    Unknown,
    /// More than `MAX_CONSOLE_LINE` bytes.
    TooLong,
}

/// Reads one console line (as many bytes as the reader kept, `\n` and one `\r` before it
/// dropped). The `Debug` form of the result holds neither the password nor the SSID.
pub fn parse_console_line(line: &[u8]) -> ConsoleCommand {
    let line = line.strip_suffix(b"\n").unwrap_or(line);
    let line = line.strip_suffix(b"\r").unwrap_or(line);
    if line.len() > MAX_CONSOLE_LINE {
        return ConsoleCommand::TooLong;
    }
    let Ok(text) = std::str::from_utf8(line) else {
        return ConsoleCommand::Unknown;
    };
    if text.is_empty() {
        return ConsoleCommand::Empty;
    }
    let (command, rest) = match text.split_once(' ') {
        Some((command, rest)) => (command, Some(rest)),
        None => (text, None),
    };
    match (command, rest) {
        ("wifi-set", rest) => match wifi_settings(rest.unwrap_or("")) {
            Ok(settings) => ConsoleCommand::WifiSet(settings),
            Err(refusal) => ConsoleCommand::Refused(refusal),
        },
        ("wifi-forget", None) => ConsoleCommand::WifiForget,
        ("pair", None) => ConsoleCommand::Pair,
        ("saves", Some("hold")) => ConsoleCommand::SavesHold,
        ("saves", Some("flush")) => ConsoleCommand::SavesFlush,
        ("saves", Some("probe")) => ConsoleCommand::SavesProbe,
        ("panic", None) => ConsoleCommand::Panic,
        _ => ConsoleCommand::Unknown,
    }
}

#[cfg(test)]
mod lan_address_tests {
    use super::*;

    fn read(text: &str) -> Option<Ipv4Addr> {
        lan_address(text.parse().unwrap())
    }

    #[test]
    fn keeps_ipv4_and_reads_mapped_ipv6_as_ipv4() {
        let expected = Some(Ipv4Addr::new(192, 168, 1, 20));
        assert_eq!(read("192.168.1.20"), expected);
        assert_eq!(read("::ffff:192.168.1.20"), expected);
    }

    #[test]
    fn refuses_unspecified_and_true_ipv6() {
        assert_eq!(read("0.0.0.0"), None);
        assert_eq!(read("::"), None);
        assert_eq!(read("fe80::1"), None);
    }
}
