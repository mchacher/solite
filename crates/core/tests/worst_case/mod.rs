//! What the tests of the worst case share: a request to the API, the devices at their largest,
//! the id a creation answers.
#![allow(dead_code)]

use std::borrow::Cow;

use serde_json::{Value, json};
use solite_core::api::{Reach, Request};
use solite_core::devices::{
    Device, DeviceData, DeviceOrder, DeviceStatus, DeviceWithDetails, Id, MAX_DATA, MAX_ORDERS,
    PowerSource, Route, ValueType,
};

pub const T0: u64 = 1_795_252_323_120;

/// The devices that are energy meters in the worst case (spec 096): the first device of each of
/// the first `MAX_ENERGY_METERS` groups of four that the equipments 32 and after bind.
pub fn is_meter_device(index: usize) -> bool {
    index >= 32
        && (index - 32).is_multiple_of(4)
        && (index - 32) / 4 < solite_core::energy::MAX_ENERGY_METERS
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

/// A key of exactly 32 characters, unique per device and rank.
pub fn key(prefix: &str, device: usize, rank: usize) -> String {
    format!("{:_<32}", format!("{prefix}{device:02}_{rank:02}"))
}

/// A UUID that no other call gives, for the devices built by hand.
pub fn id(counter: &mut u32) -> Id {
    *counter += 1;
    let mut bytes = [0x77u8; 16];
    bytes[..4].copy_from_slice(&counter.to_be_bytes());
    Id::from_random(bytes)
}

/// A device with `MAX_DATA` data (the last one of a light a four-field colour) and `MAX_ORDERS` orders. Devices 0 to 31 have `voltage` first
/// (the button's data and the live events'), devices 0 to 15 `state` as first order (the
/// lights'); the other keys are unique, so aliases never collide between the devices an
/// equipment binds.
pub fn device(index: usize, counter: &mut u32) -> DeviceWithDetails {
    let data = (0..MAX_DATA)
        .map(|rank| {
            // Spec 116: the second and third data of devices 16 to 31 (the sixteen buttons'
            // devices, each bound by an equipment) are a `temperature` and a `humidity`, which the
            // history records: 32 series, its places all taken. Their keys must be the catalog's,
            // so they are shorter than the 32 characters of the others; `memory_worst_case.rs`
            // adds back what that saves.
            let temperature = rank == 1 && (16..32).contains(&index);
            let humidity = rank == 2 && (16..32).contains(&index);
            // Spec 096: a meter device has the catalog's `energy` (Wh) and `energy_total` (kWh).
            let meter_key = match (is_meter_device(index), rank) {
                (true, 1) => Some("energy"),
                (true, 2) => Some("energy_total"),
                _ => None,
            };
            let name = if let Some(meter_key) = meter_key {
                Cow::Borrowed(meter_key)
            } else if rank == 0 && index < 32 {
                Cow::Borrowed("voltage")
            } else if temperature {
                Cow::Borrowed("temperature")
            } else if humidity {
                Cow::Borrowed("humidity")
            } else {
                Cow::Owned(key("data", index, rank))
            };
            // The last data of each light (devices 0 to 15, those with a `state` order) is a
            // colour: Zigbee2MQTT's object with its four fields, the largest value the radio can
            // give a data (spec 031). A colour object costs 632 bytes (one B-tree node); only a
            // light has a Color Control cluster, so only the 16 lights hold one.
            let colour = rank == MAX_DATA - 1 && index < 16;
            DeviceData {
                id: id(counter),
                key: name,
                value_type: if colour {
                    ValueType::Json
                } else {
                    ValueType::Number
                },
                // Spec 117: the devices of equipments 28 to 31 give temperatures only, so that the
                // owner can choose on all their bindings.
                category: Cow::Borrowed(if colour {
                    "light_color"
                } else if meter_key == Some("energy") {
                    "energy"
                } else if temperature || (28..32).contains(&index) {
                    "temperature"
                } else if humidity {
                    "humidity"
                } else {
                    "measure"
                }),
                value: if colour {
                    json!({"x": 0.3127, "y": 0.329, "hue": 359, "saturation": 100})
                } else {
                    json!(3000)
                },
                unit: (!colour).then_some(Cow::Borrowed(match meter_key {
                    Some("energy") => "Wh",
                    Some(_) => "kWh",
                    None => "mV",
                })),
                last_updated: Some(T0),
                last_changed: Some(T0),
            }
        })
        .collect();
    let orders = (0..MAX_ORDERS)
        .map(|rank| {
            let name = if rank == 0 && index < 16 {
                Cow::Borrowed("state")
            } else {
                Cow::Owned(key("order", index, rank))
            };
            DeviceOrder {
                id: id(counter),
                key: name,
                value_type: ValueType::Boolean,
                category: Some(Cow::Borrowed("light")),
                min: None,
                max: None,
                value_on: Some(Cow::Borrowed("ON")),
                value_off: Some(Cow::Borrowed("OFF")),
            }
        })
        .collect();
    DeviceWithDetails {
        device: Device {
            id: id(counter),
            source_device_id: format!("0x00124b00123456{index:02x}").into_boxed_str(),
            name: format!("{:D<64}", format!("Device {index:02}")).into_boxed_str(),
            manufacturer: Some("Manufacturer".into()),
            model: Some("Model".into()),
            zone_id: None,
            status: DeviceStatus::Online,
            power_source: PowerSource::Mains,
            last_seen: Some(T0),
            created_at: T0,
            updated_at: T0,
        },
        data,
        orders,
        route: Route {
            nwk: Some(0x1234),
            endpoint: Some(1),
        },
    }
}

pub fn created_id(reply: &solite_core::api::Response) -> String {
    let value: Value = serde_json::from_str(reply.body.as_ref().unwrap()).unwrap();
    value["id"].as_str().unwrap().to_string()
}

/// A data folder on the disk, for the files the home reads when it needs them (the modes' impacts,
/// spec 071): they must not sit in the test's memory, which is what is measured.
pub struct DiskFiles(pub std::path::PathBuf);

impl solite_core::engine::Storage for DiskFiles {
    fn read(&self, name: &str) -> Result<Option<String>, String> {
        match std::fs::read_to_string(self.0.join(name)) {
            Ok(text) => Ok(Some(text)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(format!("{name}: cannot read: {e}")),
        }
    }

    fn read_capped(&self, name: &str, max: usize) -> Result<Option<String>, String> {
        if let Ok(meta) = std::fs::metadata(self.0.join(name))
            && meta.len() > max as u64
        {
            return Ok(None);
        }
        self.read(name)
    }

    fn write(
        &self,
        name: &str,
        next: &mut dyn FnMut() -> std::io::Result<Option<String>>,
    ) -> Result<(), String> {
        use std::io::Write;
        let temporary = self.0.join(format!("{name}.tmp"));
        let mut file = std::fs::File::create(&temporary).map_err(|e| e.to_string())?;
        while let Some(chunk) = next().map_err(|e| e.to_string())? {
            file.write_all(chunk.as_bytes())
                .map_err(|e| e.to_string())?;
        }
        drop(file);
        std::fs::rename(&temporary, self.0.join(name)).map_err(|e| e.to_string())
    }

    fn locate(&self, name: &str) -> String {
        self.0.join(name).display().to_string()
    }

    fn remove(&self, name: &str) -> Result<(), String> {
        match std::fs::remove_file(self.0.join(name)) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(e.to_string()),
        }
    }

    // The history's ring (spec 116) is a file of the disk: only what a call holds is counted.
    fn ring_size(&self, name: &str) -> Result<Option<u64>, String> {
        match std::fs::metadata(self.0.join(name)) {
            Ok(meta) => Ok(Some(meta.len())),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e.to_string()),
        }
    }

    fn ring_read(&self, name: &str, ranges: &[(u64, u32)]) -> Result<Option<Vec<u8>>, String> {
        use std::io::{Read, Seek, SeekFrom};
        let total: usize = ranges.iter().map(|r| r.1 as usize).sum();
        assert!(total <= 8192, "a ring read of {total} bytes in one call");
        let mut file = match std::fs::File::open(self.0.join(name)) {
            Ok(file) => file,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(e.to_string()),
        };
        let mut out = Vec::with_capacity(total);
        for (offset, length) in ranges {
            file.seek(SeekFrom::Start(*offset))
                .map_err(|e| e.to_string())?;
            let at = out.len();
            out.resize(at + *length as usize, 0);
            file.read_exact(&mut out[at..]).map_err(|e| e.to_string())?;
        }
        Ok(Some(out))
    }

    fn ring_write(
        &self,
        name: &str,
        size: u64,
        sectors: &[(u64, &[u8])],
        make: bool,
    ) -> Result<(), String> {
        use std::io::{Seek, SeekFrom, Write};
        let path = self.0.join(name);
        let mut file = if make {
            let file = std::fs::OpenOptions::new()
                .read(true)
                .write(true)
                .create_new(true)
                .open(&path)
                .map_err(|e| e.to_string())?;
            file.set_len(size).map_err(|e| e.to_string())?;
            file
        } else {
            std::fs::OpenOptions::new()
                .read(true)
                .write(true)
                .open(&path)
                .map_err(|_| solite_core::engine::RING_MISSING.to_string())?
        };
        for (offset, bytes) in sectors {
            assert!(
                bytes.len() == 4096 && offset % 4096 == 0,
                "not a whole aligned sector"
            );
            file.seek(SeekFrom::Start(*offset))
                .map_err(|e| e.to_string())?;
            file.write_all(bytes).map_err(|e| e.to_string())?;
        }
        Ok(())
    }
}

/// The history's ring (spec 116) as the disk holds it for the worst case: the 7 days of hours and
/// 370 days before `now` written for the 32 places, so that the two largest answers (576 `raw`
/// points, a year of days) have their data. The file is on the disk: only what the home's reads
/// and the saver's pass hold is counted.
pub fn populate_ring(storage: &DiskFiles, file_id: u32, now: u64) {
    use solite_core::engine::{HISTORY_RING_FILE, Storage};
    use solite_core::history::ring::{
        Directory, FILE_BYTES, HourCells, MAX_SERIES, SECTOR, day_of, day_offset, dir_offset,
        encode_directory, encode_hour, hour_of, hour_offset, merge_day_sector,
    };
    let directory = encode_directory(&Directory::empty(file_id, 1));
    storage
        .ring_write(
            HISTORY_RING_FILE,
            FILE_BYTES,
            &[(dir_offset(0), &directory)],
            true,
        )
        .unwrap();
    drop(directory);
    let (current, today) = (hour_of(now), day_of(now));
    let mut cells: HourCells = [[0.0; 12]; MAX_SERIES];
    for (place, cell) in cells.iter_mut().enumerate() {
        for (slot, mean) in cell.iter_mut().enumerate() {
            *mean = 15.0 + place as f32 / 10.0 + slot as f32 / 10.0;
        }
    }
    for hour in current - 167..=current {
        let sector = encode_hour(file_id, hour, &cells);
        storage
            .ring_write(
                HISTORY_RING_FILE,
                FILE_BYTES,
                &[(hour_offset(hour), &sector)],
                false,
            )
            .unwrap();
    }
    let closed = [Some([10.0f32, 20.0, 30.0]); MAX_SERIES];
    for day in today - 370..today {
        let read = [
            (day_offset(day, 0), SECTOR as u32),
            (day_offset(day, 1), SECTOR as u32),
        ];
        let bytes = storage
            .ring_read(HISTORY_RING_FILE, &read)
            .unwrap()
            .unwrap();
        let (sector, copy) = merge_day_sector(
            Some(&bytes[..SECTOR]),
            Some(&bytes[SECTOR..]),
            file_id,
            day,
            &closed,
        );
        storage
            .ring_write(
                HISTORY_RING_FILE,
                FILE_BYTES,
                &[(day_offset(day, copy), &sector)],
                false,
            )
            .unwrap();
    }
}
