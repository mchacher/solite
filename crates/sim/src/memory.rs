//! The simulated radio's flash: the network and the devices that joined, kept in a JSON file in
//! the host's data folder (or the box's data partition) so a second run finds them.

use std::fs;
use std::io::Write;
#[cfg(unix)]
use std::os::unix::fs::OpenOptionsExt;
use std::path::Path;

use serde::{Deserialize, Serialize};
use solite_core::engine::recover_interrupted_save;

use crate::devices::{DEFAULT_COLOR_TEMP, DEFAULT_COLOR_X, DEFAULT_COLOR_Y, SimDevice};
use crate::ncp::StoredNetwork;

/// Network key then trust-centre key.
pub type Keys = ([u8; 16], [u8; 16]);

/// The network as the file keeps it.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct NetworkMemory {
    /// 16 hexadecimal digits, as the radio receives it (little-endian).
    extended_pan_wire: String,
    pan_id: u16,
    channel: u8,
    node_type: u8,
    /// 32 hexadecimal digits each, when the radio received them.
    network_key: Option<String>,
    trust_center_key: Option<String>,
}

fn default_color_temp() -> u16 {
    DEFAULT_COLOR_TEMP
}

fn default_color_x() -> u16 {
    DEFAULT_COLOR_X
}

fn default_color_y() -> u16 {
    DEFAULT_COLOR_Y
}

/// One joined device as the file keeps it.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct DeviceMemory {
    /// 16 hexadecimal digits, as on the wire.
    eui64_wire: String,
    nwk: u16,
    joined: bool,
    bound: bool,
    configured: Vec<u16>,
    configured_attributes: Vec<(u16, u16)>,
    reports_sent: bool,
    relay_on: bool,
    cie_written: bool,
    enrolled: bool,
    /// 16 hexadecimal digits, as on the wire: the CIE address written to the IAS zone; absent
    /// (zeros) in a file written before it was kept.
    #[serde(default)]
    cie: String,
    /// The level of a dimmer; absent in a file written before spec 011.
    #[serde(default)]
    level: u8,
    /// The colour state of a colour light (spec 031); absent in a file written before, which
    /// reads the defaults.
    #[serde(default = "default_color_temp")]
    color_temp: u16,
    #[serde(default = "default_color_x")]
    color_x: u16,
    #[serde(default = "default_color_y")]
    color_y: u16,
    #[serde(default)]
    hue: u8,
    #[serde(default)]
    saturation: u8,
    /// The device answers no On/Off, Level Control or Color Control frame (a test switch,
    /// spec 011).
    #[serde(default)]
    silent: bool,
    /// The radio's address table does not know the device (a test switch).
    #[serde(default)]
    lookup_unknown: bool,
    /// The state of the endpoints beyond the first (spec 093); absent in a file written before,
    /// which reads them off and not configured.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    extra_endpoints: Vec<ExtraEndpointMemory>,
}

/// One extra endpoint of a device as the file keeps it.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct ExtraEndpointMemory {
    endpoint: u8,
    #[serde(default)]
    relay_on: bool,
    #[serde(default)]
    configured_attributes: Vec<(u16, u16)>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Memory {
    network: Option<NetworkMemory>,
    pub devices: Vec<DeviceMemory>,
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02X}")).collect()
}

fn unhex<const N: usize>(text: &str) -> Option<[u8; N]> {
    if text.len() != 2 * N || !text.is_ascii() {
        return None;
    }
    let mut out = [0u8; N];
    for (i, byte) in out.iter_mut().enumerate() {
        *byte = u8::from_str_radix(text.get(2 * i..2 * i + 2)?, 16).ok()?;
    }
    Some(out)
}

impl DeviceMemory {
    pub fn eui_wire(&self) -> [u8; 8] {
        unhex(&self.eui64_wire).unwrap_or([0; 8])
    }

    /// Puts the remembered state back into the device.
    pub fn apply_to(&self, device: &mut SimDevice) {
        device.nwk = self.nwk;
        device.joined = self.joined;
        device.bound = self.bound;
        device.configured = self.configured.clone();
        device.configured_attributes = self.configured_attributes.clone();
        device.reports_sent = self.reports_sent;
        device.relay_on = self.relay_on;
        device.cie_written = self.cie_written;
        device.enrolled = self.enrolled;
        device.cie = unhex(&self.cie).unwrap_or([0; 8]);
        device.level = self.level;
        device.color_temp = self.color_temp;
        device.color_x = self.color_x;
        device.color_y = self.color_y;
        device.hue = self.hue;
        device.saturation = self.saturation;
        device.silent = self.silent;
        device.lookup_unknown = self.lookup_unknown;
        for saved in &self.extra_endpoints {
            if let Some(extra) = device
                .extra_endpoints
                .iter_mut()
                .find(|x| x.endpoint == saved.endpoint)
            {
                extra.relay_on = saved.relay_on;
                extra.configured_attributes = saved.configured_attributes.clone();
            }
        }
    }
}

impl Memory {
    pub fn new(
        network: Option<&StoredNetwork>,
        keys: Option<&Keys>,
        devices: &[SimDevice],
    ) -> Memory {
        Memory {
            network: network.map(|n| NetworkMemory {
                extended_pan_wire: hex(&n.extended_pan_wire),
                pan_id: n.pan_id,
                channel: n.channel,
                node_type: n.node_type,
                network_key: keys.map(|k| hex(&k.0)),
                trust_center_key: keys.map(|k| hex(&k.1)),
            }),
            devices: devices
                .iter()
                .filter(|d| d.joined)
                .map(|d| DeviceMemory {
                    eui64_wire: hex(&d.eui_wire),
                    nwk: d.nwk,
                    joined: d.joined,
                    bound: d.bound,
                    configured: d.configured.clone(),
                    configured_attributes: d.configured_attributes.clone(),
                    reports_sent: d.reports_sent,
                    relay_on: d.relay_on,
                    cie_written: d.cie_written,
                    enrolled: d.enrolled,
                    cie: hex(&d.cie),
                    level: d.level,
                    color_temp: d.color_temp,
                    color_x: d.color_x,
                    color_y: d.color_y,
                    hue: d.hue,
                    saturation: d.saturation,
                    silent: d.silent,
                    lookup_unknown: d.lookup_unknown,
                    extra_endpoints: d
                        .extra_endpoints
                        .iter()
                        .map(|x| ExtraEndpointMemory {
                            endpoint: x.endpoint,
                            relay_on: x.relay_on,
                            configured_attributes: x.configured_attributes.clone(),
                        })
                        .collect(),
                })
                .collect(),
        }
    }

    /// The network and the keys, when the file holds a well-formed network.
    pub fn network_and_keys(&self) -> (Option<StoredNetwork>, Option<Keys>) {
        let Some(n) = &self.network else {
            return (None, None);
        };
        let Some(extended_pan_wire) = unhex(&n.extended_pan_wire) else {
            return (None, None);
        };
        let network = StoredNetwork {
            extended_pan_wire,
            pan_id: n.pan_id,
            channel: n.channel,
            node_type: n.node_type,
        };
        let keys = match (&n.network_key, &n.trust_center_key) {
            (Some(nk), Some(tc)) => unhex(nk).zip(unhex(tc)),
            _ => None,
        };
        (Some(network), keys)
    }
}

/// The file a save is written to before it replaces `file`: the same name and `.tmp`. It may be
/// cut short, so it is never recovered.
fn temporary_path(file: &Path) -> std::path::PathBuf {
    suffixed(file, ".tmp")
}

/// The file a complete save waits under until it replaces `file`: the same name and `.new`.
fn complete_path(file: &Path) -> std::path::PathBuf {
    suffixed(file, ".new")
}

fn suffixed(file: &Path, suffix: &str) -> std::path::PathBuf {
    let mut name = file.as_os_str().to_owned();
    name.push(suffix);
    std::path::PathBuf::from(name)
}

/// Reads the memory file: `None` when there is none. A file that cannot be read or parsed is an
/// error naming it.
pub fn load(file: &Path) -> Result<Option<Memory>, String> {
    // A power cut between the delete and the rename of a save leaves only `<file>.new`.
    let complete = complete_path(file);
    let temporary = temporary_path(file);
    recover_interrupted_save(
        file,
        complete.as_path(),
        temporary.as_path(),
        Path::exists,
        |from, to| fs::rename(from, to),
        |stray| fs::remove_file(stray),
    )
    .map_err(|e| format!("sim memory: {}: cannot recover: {e}", file.display()))?;
    let text = match fs::read_to_string(file) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(format!("sim memory: {}: {e}", file.display())),
    };
    let memory: Memory =
        serde_json::from_str(&text).map_err(|e| format!("sim memory: {}: {e}", file.display()))?;
    // A file that names an address the format cannot hold is as broken as invalid JSON.
    if let Some(bad) = memory
        .devices
        .iter()
        .find(|d| unhex::<8>(&d.eui64_wire).is_none())
    {
        return Err(format!(
            "sim memory: {}: bad device address \"{}\"",
            file.display(),
            bad.eui64_wire
        ));
    }
    if let Some(n) = &memory.network
        && (unhex::<8>(&n.extended_pan_wire).is_none()
            || n.network_key
                .as_deref()
                .is_some_and(|k| unhex::<16>(k).is_none())
            || n.trust_center_key
                .as_deref()
                .is_some_and(|k| unhex::<16>(k).is_none()))
    {
        return Err(format!(
            "sim memory: {}: bad network identifiers",
            file.display()
        ));
    }
    Ok(Some(memory))
}

/// Writes the memory file: a temporary file, then a rename, so a stop in the middle never leaves
/// half a file. Creates the folder if it is missing.
pub fn save(file: &Path, memory: &Memory) -> Result<(), String> {
    let cannot =
        |e: &dyn std::fmt::Display| format!("sim memory: {}: cannot write: {e}", file.display());
    if let Some(dir) = file.parent()
        && !dir.as_os_str().is_empty()
    {
        fs::create_dir_all(dir).map_err(|e| cannot(&e))?;
    }
    let temporary = temporary_path(file);
    let mut options = fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    // Owner only, like the host's own backup. The ESP32's FAT partition has no permissions: the
    // file is created with the default mode there.
    #[cfg(unix)]
    options.mode(0o600);
    let mut out = options.open(&temporary).map_err(|e| cannot(&e))?;
    // Written in a stream through a small buffer: `to_string_pretty` doubles its text as it grows,
    // and over 32 KB it held 32 + 64 KB at once, which broke the firmware run's memory ceiling.
    let mut buffered = std::io::BufWriter::with_capacity(4096, &mut out);
    serde_json::to_writer_pretty(&mut buffered, memory).map_err(|e| cannot(&e))?;
    buffered.flush().map_err(|e| cannot(&e))?;
    drop(buffered);
    out.sync_all().map_err(|e| cannot(&e))?;
    drop(out);
    // The content is complete: it takes the name `.new`. A rename onto an existing file is
    // refused on the ESP32's FAT partition: the old file goes first.
    let complete = complete_path(file);
    let _ = fs::remove_file(&complete);
    fs::rename(&temporary, &complete).map_err(|e| cannot(&e))?;
    let _ = fs::remove_file(file);
    fs::rename(&complete, file).map_err(|e| cannot(&e))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::devices::Kind;

    /// A file written before spec 031 has no colour fields: they read as the colour light's
    /// defaults, and the file is readable.
    #[test]
    fn a_memory_file_without_colour_fields_reads_with_the_defaults() {
        let text = r#"{ "network": null, "devices": [ { "eui64Wire": "00124B0000000003", "nwk": 8193,
            "joined": true, "bound": true, "configured": [], "configuredAttributes": [],
            "reportsSent": false, "relayOn": true, "cieWritten": false, "enrolled": false } ] }"#;
        let memory: Memory = serde_json::from_str(text).unwrap();
        let mut device =
            SimDevice::of_kind(Kind::ColorLight, memory.devices[0].eui_wire(), None, None);
        device.color_temp = 1;
        device.color_x = 1;
        device.color_y = 1;
        device.hue = 1;
        device.saturation = 1;
        memory.devices[0].apply_to(&mut device);
        assert_eq!(
            (
                device.color_temp,
                device.color_x,
                device.color_y,
                device.hue,
                device.saturation
            ),
            (DEFAULT_COLOR_TEMP, DEFAULT_COLOR_X, DEFAULT_COLOR_Y, 0, 0)
        );
        assert!(device.relay_on);
    }

    #[test]
    fn the_colour_state_is_kept_and_read_back() {
        let mut device = SimDevice::of_kind(Kind::ColorLight, [1; 8], None, None);
        device.joined = true;
        device.color_temp = 250;
        device.color_x = 13107;
        device.color_y = 39321;
        device.hue = 85;
        device.saturation = 254;
        let memory = Memory::new(None, None, &[device]);
        let text = serde_json::to_string(&memory).unwrap();
        let back: Memory = serde_json::from_str(&text).unwrap();
        let mut other = SimDevice::of_kind(Kind::ColorLight, [1; 8], None, None);
        back.devices[0].apply_to(&mut other);
        assert_eq!(
            (
                other.color_temp,
                other.color_x,
                other.color_y,
                other.hue,
                other.saturation
            ),
            (250, 13107, 39321, 85, 254)
        );
    }
}
