//! A home written by the code of main before spec 126 (`fixtures/former-home/`): a room with a
//! lamp, a plug, a valve and a thermostat with a relay bound beside it, in the former names; a mode
//! with its impacts, a `motion-light` instance, two dashboard widgets, a temperature in the history
//! ring (its non-empty sectors, each after its offset) and `backup.sbk`, the backup of these files.
#![allow(dead_code)]

use std::io::Cursor;
use std::sync::{Arc, Mutex};

use solite_core::backup::apply_pending;
use solite_core::engine::{Saver, Storage, load_home};
use solite_core::history::ring::{FILE_BYTES, SECTOR};
use solite_core::home::Home;

use crate::ring_mem::RingMem;
use crate::support::backup_fake::{Clock, MemFiles};
use crate::support::{Rig, T0, counter};

/// When the home is read again: after the last temperature of its history.
pub const NOW: u64 = T0 + 2 * 3_600_000 + 60_000;

macro_rules! file {
    ($name:literal) => {
        (
            $name,
            include_str!(concat!("../fixtures/former-home/", $name)),
        )
    };
}

pub const FILES: [(&str, &str); 7] = [
    file!("devices.json"),
    file!("zones.json"),
    file!("equipments.json"),
    file!("modes.json"),
    file!("recipes.json"),
    file!("mode-impacts.json"),
    file!("dashboard-widgets.json"),
];

const SECTORS: &[u8] = include_bytes!("../fixtures/former-home/history.sectors");
const BACKUP: &[u8] = include_bytes!("../fixtures/former-home/backup.sbk");

/// Where the home is read from.
#[derive(Debug, Clone, Copy)]
pub enum From {
    Files,
    /// The backup, restored into an empty data folder.
    Backup,
}

fn restored() -> Vec<(&'static str, String)> {
    let files = MemFiles::new();
    let response = Home::new(0).backup_begin(true).unwrap().restore(
        false,
        false,
        Some(BACKUP.len() as u64),
        Some("correct%20horse%20battery"),
        &mut Cursor::new(BACKUP),
        &mut files.clone(),
        &mut Clock::new(),
    );
    assert_eq!(response.status, 200, "{:?}", response.body);
    apply_pending(&mut files.clone()).unwrap();
    FILES
        .iter()
        .map(|(name, _)| (*name, files.text(name).unwrap_or_else(|| panic!("{name}"))))
        .collect()
}

fn ring() -> Vec<u8> {
    let mut bytes = vec![0; usize::try_from(FILE_BYTES).unwrap()];
    for piece in SECTORS.chunks(8 + SECTOR) {
        let at = u64::from_le_bytes(piece[..8].try_into().unwrap()) as usize;
        bytes[at..at + SECTOR].copy_from_slice(&piece[8..]);
    }
    bytes
}

/// The home as the box starts on it, its history read.
pub fn former_home(from: From) -> Rig {
    let storage = RingMem::new();
    let files = match from {
        From::Files => FILES.map(|(name, text)| (name, text.to_string())).to_vec(),
        From::Backup => restored(),
    };
    for (name, text) in files {
        let mut text = Some(text);
        Storage::write(&storage, name, &mut || Ok(text.take())).unwrap();
    }
    storage.put_ring(Some(ring()));
    let mut home = load_home(&storage, NOW).unwrap();
    home.set_impact_storage(Arc::new(storage.clone()));
    let home = Mutex::new(home);
    Saver::new(storage, NOW).tick(&home, NOW, false).unwrap();
    let mut rig = Rig::of(home.into_inner().unwrap());
    rig.now = NOW;
    rig.random = Box::new(counter());
    rig.home.recompute(NOW);
    rig
}
