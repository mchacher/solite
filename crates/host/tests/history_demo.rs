//! Writes a `history.ring` holding a year of a synthetic temperature (spec 116), to see the
//! history's panel on the Mac with a full year behind it. Not part of the checks (`#[ignore]`):
//!
//! ```text
//! SOLITE_DEMO_DATA=/tmp/solite-demo SOLITE_DEMO_EQUIPMENT=<equipment id> \
//!   cargo test -p solite-host --test history_demo -- --ignored --nocapture
//! ```
//!
//! `SOLITE_DEMO_DATA` is the data folder of the host (`--data`); `SOLITE_DEMO_EQUIPMENT` is the
//! UUID of an equipment of that home; `SOLITE_DEMO_ALIAS` (default `temperature`) its alias. The
//! file is written with the core's own ring format: the last 7 days by the hour (12 means of 5
//! minutes), the 365 days before by the day (min, mean, max). The host then reads it as it reads
//! any ring. The values are made up: a year's season and a day's rhythm, no real data.

use std::f32::consts::TAU;
use std::fs;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use solite_core::devices::Id;
use solite_core::history::ring::{
    DAYS_KEPT, Directory, Entry, FILE_BYTES, HOUR_SECTORS, HourCells, MAX_SERIES, SECTOR,
    SLOTS_PER_HOUR, day_cell_offset, day_of, day_offset, day_sector, decode_day_cell,
    decode_directory, dir_offset, encode_directory, encode_hour, hour_of, hour_offset,
    merge_day_sector,
};

/// The made-up temperature at `slot` (a 5-minute slot counted from 1970), in degrees.
fn temperature(slot: u64) -> f32 {
    let hours = slot as f32 / 12.0;
    let year = (hours / 24.0 / 365.0) * TAU;
    let day = (hours / 24.0) * TAU;
    16.0 + 8.0 * year.sin() + 3.0 * (day - 2.0).sin()
}

fn put(file: &mut [u8], offset: u64, bytes: &[u8]) {
    let at = offset as usize;
    file[at..at + bytes.len()].copy_from_slice(bytes);
}

#[test]
#[ignore = "writes a demo file: run by hand, see the top of the file"]
fn writes_a_year_of_temperature() {
    // Without the variables (the pre-merge runs the ignored tests too): a folder of its own under
    // the system's temporary folder and a fixed id, so the year is still written and read back.
    let data = std::env::var("SOLITE_DEMO_DATA").map_or_else(
        |_| std::env::temp_dir().join(format!("solite-history-demo-{}", std::process::id())),
        PathBuf::from,
    );
    let equipment = std::env::var("SOLITE_DEMO_EQUIPMENT")
        .unwrap_or_else(|_| "6f1c2a3b-4d5e-4f60-8a7b-9c0d1e2f3a4b".into());
    let alias = std::env::var("SOLITE_DEMO_ALIAS").unwrap_or_else(|_| "temperature".into());
    let id = Id::parse(&equipment).expect("SOLITE_DEMO_EQUIPMENT is not a UUID");
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("the clock")
        .as_millis() as u64;
    let this_hour = hour_of(now);
    let today = day_of(now);
    let file_id = 0x5011_7e00 | (this_hour & 0xff);

    let mut file = vec![0u8; FILE_BYTES as usize];

    // The days: every closed day of the year behind today, by group of seven.
    let first_day = today.saturating_sub(DAYS_KEPT - 7);
    let mut written = std::collections::BTreeSet::new();
    for day in first_day..today {
        let slots: Vec<f32> = (0..288)
            .map(|s| temperature(u64::from(day) * 288 + s))
            .collect();
        let min = slots.iter().copied().fold(f32::INFINITY, f32::min);
        let max = slots.iter().copied().fold(f32::NEG_INFINITY, f32::max);
        let mean = slots.iter().sum::<f32>() / slots.len() as f32;
        let mut closed = [None; MAX_SERIES];
        closed[0] = Some([min, mean, max]);
        // The sector in force is built on the one before it: the copy 0 and 1 alternate.
        let sector = |copy: usize| -> Option<Vec<u8>> {
            let at = day_offset(day, copy) as usize;
            let bytes = &file[at..at + SECTOR];
            (bytes[..4] != [0; 4]).then(|| bytes.to_vec())
        };
        let (a, b) = (sector(0), sector(1));
        let (bytes, copy) = merge_day_sector(a.as_deref(), b.as_deref(), file_id, day, &closed);
        put(&mut file, day_offset(day, copy), &bytes);
        written.insert(day_sector(day, copy));
    }

    // The hours: the last week, each hour of 12 means.
    for hour in this_hour.saturating_sub(HOUR_SECTORS - 1)..this_hour {
        let mut cells: HourCells = [[f32::NAN; SLOTS_PER_HOUR]; MAX_SERIES];
        for (s, slot) in cells[0].iter_mut().enumerate() {
            *slot = temperature(u64::from(hour) * 12 + s as u64);
        }
        put(
            &mut file,
            hour_offset(hour),
            &encode_hour(file_id, hour, &cells),
        );
    }

    // The directory: one place, the equipment's temperature, started a year ago.
    let mut directory = Directory::empty(file_id, 1);
    directory.entries[0] = Some(Entry {
        id,
        alias: alias.clone(),
        since: first_day * 24,
    });
    put(&mut file, dir_offset(0), &encode_directory(&directory));

    // What was written reads back with the core's own decoders.
    let read = |offset: u64| file[offset as usize..offset as usize + SECTOR].to_vec();
    assert!(decode_directory(&read(dir_offset(0))).is_some());
    let yesterday = today - 1;
    let (copy_a, copy_b) = (
        read(day_offset(yesterday, 0)),
        read(day_offset(yesterday, 1)),
    );
    let cell = |copy: &[u8]| {
        let at = day_cell_offset(yesterday, 0, 0) as usize % SECTOR;
        decode_day_cell(&copy[at..at + 16], yesterday, 0)
    };
    assert!(cell(&copy_a).or(cell(&copy_b)).is_some());

    fs::create_dir_all(&data).expect("the data folder");
    let path = data.join("history.ring");
    fs::write(&path, &file).expect("the ring file");
    println!(
        "{}: {} days and {} hours of {alias} for {equipment} ({} day sectors)",
        path.display(),
        today - first_day,
        HOUR_SECTORS - 1,
        written.len()
    );
    if std::env::var("SOLITE_DEMO_DATA").is_err() {
        let _ = fs::remove_dir_all(&data);
    }
}
