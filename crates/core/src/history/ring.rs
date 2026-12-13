//! The layout of `history.ring` (spec 116): pure encoding and decoding of its three kinds of
//! sector, no I/O. The core owns the format and every decision; the program only gives byte
//! ranges of a file (`Storage::ring_read` and `ring_write`). The module is generic (a cell is a
//! few `f32`, a place an index): the Energy row reuses it for its own file.
//!
//! # Layout, little-endian, every write one whole 4 KiB sector at an aligned offset
//!
//! - sectors 0 and 1, the **directory**, copies A and B used in turn: a 32-byte header (magic
//!   `HRD1`, version `u16`, count `u16`, the **file id** `u32`, a `sequence` `u32`, a CRC-32 of
//!   the 16 bytes before it and of the entries) then 32 entries of 88 bytes (equipment id 16, alias
//!   length 1, alias 64, padding 3, `since` `u32`; length 0: a free place).
//! - sectors 2 to 169, the **hour records**: hour `h` (whole hours since 1970) in sector
//!   `2 + h % 168`: a 32-byte header (magic `HRH1`, version, the file id, `h`, a CRC-32 of the 16
//!   bytes before it) then 32 cells of 52 bytes: the 12 five-minute means as `f32` (NaN: no
//!   reading) and a CRC-32 of the 48 bytes with `h` and the place's index. 1,696 bytes used.
//! - sectors 170 to 275, the **day sectors**: 53 pairs (A and B), the UTC day `d` in group
//!   `g = d / 7`, pair `g % 53`, record `d % 7`: a 32-byte header (magic `HRY1`, version, the file
//!   id, `g`, a `sequence`, a CRC-32 of the 20 bytes before it) then 7 records of 32 cells of 16
//!   bytes (min, mean, max as `f32` and a CRC-32 of the 12 bytes with `d` and the place's index).
//!
//! A header whose file id is not the directory's, whose magic or CRC is wrong, or whose number is
//! not the one its place holds now (an older week, an older year) is no data; so is a cell whose
//! CRC is wrong (a sector torn while programmed never reads as values).

use crate::devices::Id;

/// The box's FAT and wear-levelling sector: every write is one, at an aligned offset.
pub const SECTOR: usize = 4096;
/// Places (series) in the file.
pub const MAX_SERIES: usize = 32;
/// Five-minute means in an hour.
pub const SLOTS_PER_HOUR: usize = 12;
/// Hour records: 7 days of hours.
pub const HOUR_SECTORS: u32 = 168;
/// Pairs of day sectors (A and B).
pub const DAY_PAIRS: u32 = 53;
/// Days in a day sector.
pub const DAYS_PER_SECTOR: u32 = 7;
/// Days kept: 53 groups of 7.
pub const DAYS_KEPT: u32 = DAY_PAIRS * DAYS_PER_SECTOR;
/// The directory's two sectors.
pub const DIR_SECTORS: u32 = 2;
/// The file's size in sectors and bytes: (2 + 168 + 106) × 4096 = 1,130,496.
pub const FILE_SECTORS: u32 = DIR_SECTORS + HOUR_SECTORS + 2 * DAY_PAIRS;
pub const FILE_BYTES: u64 = FILE_SECTORS as u64 * SECTOR as u64;
/// The longest alias a directory entry holds, in bytes.
pub const MAX_STORED_ALIAS_BYTES: usize = 64;
/// The most bytes one `ring_read` call returns (the core splits).
pub const MAX_RING_READ_BYTES: usize = 8192;

const HOUR_MS: u64 = 3_600_000;
const DAY_MS: u64 = 86_400_000;

const DIR_HEADER: usize = 32;
const DIR_ENTRY: usize = 88;
pub const HOUR_HEADER: usize = 32;
pub const HOUR_CELL: usize = SLOTS_PER_HOUR * 4 + 4;
/// The bytes of an hour record that hold something: header and 32 cells.
pub const HOUR_USED: usize = HOUR_HEADER + MAX_SERIES * HOUR_CELL;
pub const DAY_HEADER_READ: usize = 24;
const DAY_HEADER: usize = 32;
pub const DAY_CELL: usize = 16;
const DAY_RECORD: usize = MAX_SERIES * DAY_CELL;

const MAGIC_DIR: [u8; 4] = *b"HRD1";
const MAGIC_HOUR: [u8; 4] = *b"HRH1";
const MAGIC_DAY: [u8; 4] = *b"HRY1";
const VERSION: u16 = 1;

/// The five-minute means of one place in one hour (NaN: no reading).
pub type Means = [f32; SLOTS_PER_HOUR];
/// The cells of every place for one hour.
pub type HourCells = [Means; MAX_SERIES];
/// A place's minimum, mean and maximum for one day.
pub type DayStats = [f32; 3];

/// The whole hour in which `ms` falls, since 1970-01-01 UTC.
pub fn hour_of(ms: u64) -> u32 {
    u32::try_from(ms / HOUR_MS).unwrap_or(u32::MAX)
}

/// The UTC day (whole days since 1970-01-01) in which `ms` falls.
pub fn day_of(ms: u64) -> u32 {
    u32::try_from(ms / DAY_MS).unwrap_or(u32::MAX)
}

/// The start of an hour, in milliseconds.
pub fn hour_start(hour: u32) -> u64 {
    u64::from(hour) * HOUR_MS
}

/// The start of a day, in milliseconds.
pub fn day_start(day: u32) -> u64 {
    u64::from(day) * DAY_MS
}

fn crc(parts: &[&[u8]]) -> u32 {
    let mut hasher = crc32fast::Hasher::new();
    for part in parts {
        hasher.update(part);
    }
    hasher.finalize()
}

fn u16_at(bytes: &[u8], at: usize) -> u16 {
    u16::from_le_bytes([bytes[at], bytes[at + 1]])
}

fn u32_at(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]])
}

fn f32_at(bytes: &[u8], at: usize) -> f32 {
    f32::from_bits(u32_at(bytes, at))
}

/// True when sequence `a` is after `b` (a counter that wraps).
fn newer(a: u32, b: u32) -> bool {
    a != b && a.wrapping_sub(b) < 0x8000_0000
}

// ---------------------------------------------------------------- the directory

/// A place's name: the (equipment, alias) it follows and the hour its series started.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub id: Id,
    pub alias: String,
    pub since: u32,
}

/// The directory: which series each place holds. Entries are by place; `None`: a free place.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Directory {
    pub file_id: u32,
    pub sequence: u32,
    pub entries: Vec<Option<Entry>>,
}

impl Directory {
    /// A directory with no place taken.
    pub fn empty(file_id: u32, sequence: u32) -> Directory {
        Directory {
            file_id,
            sequence,
            entries: vec![None; MAX_SERIES],
        }
    }
}

/// The offset of directory copy `copy` (0 or 1).
pub fn dir_offset(copy: usize) -> u64 {
    (copy * SECTOR) as u64
}

pub fn encode_directory(directory: &Directory) -> Vec<u8> {
    let mut out = vec![0u8; SECTOR];
    out[0..4].copy_from_slice(&MAGIC_DIR);
    out[4..6].copy_from_slice(&VERSION.to_le_bytes());
    out[6..8].copy_from_slice(&(MAX_SERIES as u16).to_le_bytes());
    out[8..12].copy_from_slice(&directory.file_id.to_le_bytes());
    out[12..16].copy_from_slice(&directory.sequence.to_le_bytes());
    for (index, entry) in directory.entries.iter().take(MAX_SERIES).enumerate() {
        let Some(entry) = entry else { continue };
        let at = DIR_HEADER + index * DIR_ENTRY;
        let alias = entry.alias.as_bytes();
        let len = alias.len().min(MAX_STORED_ALIAS_BYTES);
        out[at..at + 16].copy_from_slice(entry.id.as_bytes());
        out[at + 16] = len as u8;
        out[at + 17..at + 17 + len].copy_from_slice(&alias[..len]);
        out[at + 84..at + 88].copy_from_slice(&entry.since.to_le_bytes());
    }
    let end = DIR_HEADER + MAX_SERIES * DIR_ENTRY;
    let check = crc(&[&out[0..16], &out[DIR_HEADER..end]]);
    out[16..20].copy_from_slice(&check.to_le_bytes());
    out
}

/// A directory copy; `None` when the sector is not a valid one (magic, version, CRC).
pub fn decode_directory(bytes: &[u8]) -> Option<Directory> {
    let end = DIR_HEADER + MAX_SERIES * DIR_ENTRY;
    if bytes.len() < end || bytes[0..4] != MAGIC_DIR || u16_at(bytes, 4) != VERSION {
        return None;
    }
    if usize::from(u16_at(bytes, 6)) != MAX_SERIES
        || u32_at(bytes, 16) != crc(&[&bytes[0..16], &bytes[DIR_HEADER..end]])
    {
        return None;
    }
    let mut entries = Vec::with_capacity(MAX_SERIES);
    for index in 0..MAX_SERIES {
        let at = DIR_HEADER + index * DIR_ENTRY;
        let len = usize::from(bytes[at + 16]);
        if len == 0 || len > MAX_STORED_ALIAS_BYTES {
            entries.push(None);
            continue;
        }
        let mut id = [0u8; 16];
        id.copy_from_slice(&bytes[at..at + 16]);
        let alias = std::str::from_utf8(&bytes[at + 17..at + 17 + len]).ok()?;
        entries.push(Some(Entry {
            id: Id::from_bytes(id),
            alias: alias.to_string(),
            since: u32_at(bytes, at + 84),
        }));
    }
    Some(Directory {
        file_id: u32_at(bytes, 8),
        sequence: u32_at(bytes, 12),
        entries,
    })
}

/// The directory in force among the two copies, and the copy (0 or 1) it came from: the valid one
/// with the higher sequence; `None` when neither is valid.
pub fn pick_directory(a: Option<Directory>, b: Option<Directory>) -> Option<(Directory, usize)> {
    match (a, b) {
        (Some(a), Some(b)) => Some(if newer(b.sequence, a.sequence) {
            (b, 1)
        } else {
            (a, 0)
        }),
        (Some(a), None) => Some((a, 0)),
        (None, Some(b)) => Some((b, 1)),
        (None, None) => None,
    }
}

// ---------------------------------------------------------------- the hour records

/// The sector of hour `hour`.
pub fn hour_sector(hour: u32) -> u32 {
    DIR_SECTORS + hour % HOUR_SECTORS
}

/// The offset of the sector of hour `hour`.
pub fn hour_offset(hour: u32) -> u64 {
    u64::from(hour_sector(hour)) * SECTOR as u64
}

/// The offset of a place's cell in the record of hour `hour`.
pub fn hour_cell_offset(hour: u32, place: usize) -> u64 {
    hour_offset(hour) + (HOUR_HEADER + place * HOUR_CELL) as u64
}

fn encode_hour_cell(means: &Means, hour: u32, place: usize, out: &mut [u8]) {
    for (i, mean) in means.iter().enumerate() {
        let value = if mean.is_nan() { f32::NAN } else { *mean };
        out[i * 4..i * 4 + 4].copy_from_slice(&value.to_bits().to_le_bytes());
    }
    let split = SLOTS_PER_HOUR * 4;
    let check = crc(&[
        &out[..split],
        &hour.to_le_bytes(),
        &(place as u32).to_le_bytes(),
    ]);
    out[split..split + 4].copy_from_slice(&check.to_le_bytes());
}

/// The sector of an hour record: the header and the 32 cells.
pub fn encode_hour(file_id: u32, hour: u32, cells: &HourCells) -> Vec<u8> {
    let mut out = vec![0u8; SECTOR];
    out[0..4].copy_from_slice(&MAGIC_HOUR);
    out[4..6].copy_from_slice(&VERSION.to_le_bytes());
    out[8..12].copy_from_slice(&file_id.to_le_bytes());
    out[12..16].copy_from_slice(&hour.to_le_bytes());
    let check = crc(&[&out[0..16]]);
    out[16..20].copy_from_slice(&check.to_le_bytes());
    for (place, means) in cells.iter().enumerate() {
        let at = HOUR_HEADER + place * HOUR_CELL;
        encode_hour_cell(means, hour, place, &mut out[at..at + HOUR_CELL]);
    }
    out
}

/// The hour a header says it holds, when it is valid and of the file `file_id`.
pub fn decode_hour_header(bytes: &[u8], file_id: u32) -> Option<u32> {
    if bytes.len() < 20 || bytes[0..4] != MAGIC_HOUR || u16_at(bytes, 4) != VERSION {
        return None;
    }
    if u32_at(bytes, 16) != crc(&[&bytes[0..16]]) || u32_at(bytes, 8) != file_id {
        return None;
    }
    Some(u32_at(bytes, 12))
}

/// A place's means of hour `hour` from its 52 bytes; `None` when the CRC is wrong.
pub fn decode_hour_cell(bytes: &[u8], hour: u32, place: usize) -> Option<Means> {
    if bytes.len() < HOUR_CELL {
        return None;
    }
    let split = SLOTS_PER_HOUR * 4;
    let check = crc(&[
        &bytes[..split],
        &hour.to_le_bytes(),
        &(place as u32).to_le_bytes(),
    ]);
    if u32_at(bytes, split) != check {
        return None;
    }
    let mut means = [f32::NAN; SLOTS_PER_HOUR];
    for (i, mean) in means.iter_mut().enumerate() {
        *mean = f32_at(bytes, i * 4);
    }
    Some(means)
}

/// The whole record of hour `hour` (`HOUR_USED` bytes at least): every cell that reads, `None`
/// for the others; `None` as a whole when the header is not the file's or not the hour's.
pub fn decode_hour(bytes: &[u8], file_id: u32, hour: u32) -> Option<[Option<Means>; MAX_SERIES]> {
    if bytes.len() < HOUR_USED || decode_hour_header(bytes, file_id)? != hour {
        return None;
    }
    let mut cells = [None; MAX_SERIES];
    for (place, cell) in cells.iter_mut().enumerate() {
        let at = HOUR_HEADER + place * HOUR_CELL;
        *cell = decode_hour_cell(&bytes[at..at + HOUR_CELL], hour, place);
    }
    Some(cells)
}

// ---------------------------------------------------------------- the day sectors

/// The group of days a day belongs to.
pub fn group_of(day: u32) -> u32 {
    day / DAYS_PER_SECTOR
}

/// The sector of copy `copy` (0: A, 1: B) of the group of `day`.
pub fn day_sector(day: u32, copy: usize) -> u32 {
    DIR_SECTORS + HOUR_SECTORS + 2 * (group_of(day) % DAY_PAIRS) + copy as u32
}

/// The offset of copy `copy` of the group of `day`.
pub fn day_offset(day: u32, copy: usize) -> u64 {
    u64::from(day_sector(day, copy)) * SECTOR as u64
}

/// The offset of a place's cell for `day` in copy `copy`.
pub fn day_cell_offset(day: u32, copy: usize, place: usize) -> u64 {
    day_offset(day, copy)
        + (DAY_HEADER + (day % DAYS_PER_SECTOR) as usize * DAY_RECORD + place * DAY_CELL) as u64
}

fn encode_day_cell(stats: &DayStats, day: u32, place: usize, out: &mut [u8]) {
    for (i, value) in stats.iter().enumerate() {
        out[i * 4..i * 4 + 4].copy_from_slice(&value.to_bits().to_le_bytes());
    }
    let check = crc(&[
        &out[..12],
        &day.to_le_bytes(),
        &(place as u32).to_le_bytes(),
    ]);
    out[12..16].copy_from_slice(&check.to_le_bytes());
}

/// A place's minimum, mean and maximum of `day` from its 16 bytes; `None` when the CRC is wrong.
pub fn decode_day_cell(bytes: &[u8], day: u32, place: usize) -> Option<DayStats> {
    if bytes.len() < DAY_CELL {
        return None;
    }
    let check = crc(&[
        &bytes[..12],
        &day.to_le_bytes(),
        &(place as u32).to_le_bytes(),
    ]);
    if u32_at(bytes, 12) != check {
        return None;
    }
    Some([f32_at(bytes, 0), f32_at(bytes, 4), f32_at(bytes, 8)])
}

/// A day sector's header: its sequence, when it is valid, of the file `file_id` and of the group
/// `group`.
pub fn decode_day_header(bytes: &[u8], file_id: u32, group: u32) -> Option<u32> {
    if bytes.len() < DAY_HEADER_READ || bytes[0..4] != MAGIC_DAY || u16_at(bytes, 4) != VERSION {
        return None;
    }
    if u32_at(bytes, 20) != crc(&[&bytes[0..20]])
        || u32_at(bytes, 8) != file_id
        || u32_at(bytes, 12) != group
    {
        return None;
    }
    Some(u32_at(bytes, 16))
}

/// The new content of the group's day sector once `day` is closed with `closed` (a place's
/// statistics, `None`: no data), and the copy (0 or 1) it goes to: the one the in-force copy is
/// not. `a` and `b` are the two copies as read (`None`: not read). Every cell of the in-force
/// copy that reads is kept, and a cell that does not read is taken from the other valid copy
/// (a sector torn while programmed); the cells of `day` are replaced.
pub fn merge_day_sector(
    a: Option<&[u8]>,
    b: Option<&[u8]>,
    file_id: u32,
    day: u32,
    closed: &[Option<DayStats>; MAX_SERIES],
) -> (Vec<u8>, usize) {
    let group = group_of(day);
    fn valid(bytes: Option<&[u8]>, file_id: u32, group: u32) -> Option<(u32, &[u8])> {
        bytes
            .filter(|b| b.len() >= SECTOR)
            .and_then(|b| decode_day_header(b, file_id, group).map(|seq| (seq, b)))
    }
    let (copy_a, copy_b) = (valid(a, file_id, group), valid(b, file_id, group));
    let (base, other, target) = match (copy_a, copy_b) {
        (Some(x), Some(y)) if newer(y.0, x.0) => (Some(y), Some(x), 0),
        (Some(x), Some(y)) => (Some(x), Some(y), 1),
        (Some(x), None) => (Some(x), None, 1),
        (None, Some(y)) => (Some(y), None, 0),
        (None, None) => (None, None, 0),
    };
    let mut out = vec![0u8; SECTOR];
    out[0..4].copy_from_slice(&MAGIC_DAY);
    out[4..6].copy_from_slice(&VERSION.to_le_bytes());
    out[8..12].copy_from_slice(&file_id.to_le_bytes());
    out[12..16].copy_from_slice(&group.to_le_bytes());
    let sequence = base.map_or(1, |(seq, _)| seq.wrapping_add(1));
    out[16..20].copy_from_slice(&sequence.to_le_bytes());
    let check = crc(&[&out[0..20]]);
    out[20..24].copy_from_slice(&check.to_le_bytes());
    for record in 0..DAYS_PER_SECTOR {
        let record_day = group * DAYS_PER_SECTOR + record;
        for (place, stats) in closed.iter().enumerate() {
            let at = DAY_HEADER + record as usize * DAY_RECORD + place * DAY_CELL;
            if record_day == day {
                if let Some(stats) = stats {
                    encode_day_cell(stats, day, place, &mut out[at..at + DAY_CELL]);
                }
                continue;
            }
            let kept = [base, other].into_iter().flatten().find_map(|(_, bytes)| {
                decode_day_cell(&bytes[at..at + DAY_CELL], record_day, place).map(|_| bytes)
            });
            if let Some(bytes) = kept {
                out[at..at + DAY_CELL].copy_from_slice(&bytes[at..at + DAY_CELL]);
            }
        }
    }
    (out, target)
}

// The sectors hold what the format puts in them (checked when it is built).
const _: () = {
    assert!(HOUR_USED <= SECTOR);
    assert!(DAY_HEADER + DAYS_PER_SECTOR as usize * DAY_RECORD <= SECTOR);
    assert!(DIR_HEADER + MAX_SERIES * DIR_ENTRY <= SECTOR);
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_file_has_the_size_of_the_spec() {
        assert_eq!(FILE_BYTES, 1_130_496);
    }
}
