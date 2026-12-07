//! Saves that survive a power cut (spec 089): files written in place, in two slots A and B used in
//! turn, each with a sequence number and a CRC, so a cut tears at most the slot being written and
//! the other one holds the previous save.
//!
//! The core owns the format and every decision; the firmware only gives it a [`SlotMedium`] (a
//! file kept open on the data partition) and routes the slotted names to it. Nothing here knows
//! FAT.
//!
//! # Layout
//!
//! A slot file is made of [`Region`]s, one per slotted name, in order; a region is two slots of the
//! same size (`round_up(64 + max_payload, SLOT_SECTOR)`). A slot's first sector holds a 64-byte
//! header then the payload's first bytes; the next sectors hold the rest of the payload.
//! Header, little-endian: `magic "SLT1"` (0..4), `version u16 = 1` (4..6), `region u16` (6..8),
//! `sequence u32` (8..12), `length u32` (12..16), `payload_crc u32` (16..20), `header_crc u32`
//! (20..24, CRC-32 of the 20 bytes before it), zeros to 64.
//!
//! # Intended call sequence for the firmware (the old-file rule, R2)
//!
//! * `read(name)`: [`read_slotted`] with an [`OldFiles`] over the firmware's files.
//! * `write(name, chunks)`: [`save_slotted_from`] (the old file is removed after every successful
//!   slot save while it exists; a failed removal is logged and retried, never an error).
//! * `remove(name)`: [`remove_slotted`].
//! * `over_cap(name)`: [`Slots::payload_cap`].
//!
//! # Bounds
//!
//! The state per region is a few bytes. A save holds two sectors (8 KiB: the first sector's
//! payload part and the sector being filled), whatever the payload's size; a load builds the
//! payload (at most the region's cap) and checks its CRC as it reads; the validation of a slot
//! streams its sectors through a 4 KiB buffer.

use std::io;

/// The box's FAT and wear-levelling sector: every offset and size of a slot file is a multiple.
pub const SLOT_SECTOR: u64 = 4096;

const SECTOR: usize = SLOT_SECTOR as usize;
const HEADER_BYTES: usize = 64;
/// Bytes of the header the header CRC covers.
const HEADER_CRC_FROM: usize = 20;
const MAGIC: [u8; 4] = *b"SLT1";
const VERSION: u16 = 1;

/// One slotted name: two slots, each holding a payload of at most `max_payload` bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Region {
    pub name: &'static str,
    pub max_payload: usize,
}

impl Region {
    /// Size of one slot: header and payload, rounded up to whole sectors.
    pub const fn slot_bytes(&self) -> u64 {
        (HEADER_BYTES as u64 + self.max_payload as u64).div_ceil(SLOT_SECTOR) * SLOT_SECTOR
    }
}

/// The box's slot file and its two regions (R1.2): 33 sectors per slot, 528 KiB in all.
pub const STATE_SLOTS_FILE: &str = "state.slots";
pub const STATE_REGIONS: [Region; 2] = [
    Region {
        name: super::DEVICE_VALUES_FILE,
        max_payload: super::MAX_VALUES_FILE_BYTES,
    },
    Region {
        name: super::RECIPE_STATE_FILE,
        max_payload: crate::recipes::MAX_KEPT_FILE_BYTES,
    },
];

/// The energy counters' slot file (spec 096): one region of two slots of 2 sectors (8 KiB each, a
/// payload of at most `MAX_ENERGY_FILE_BYTES`), 16 KiB in all, made at the first save.
pub const ENERGY_SLOTS_FILE: &str = "energy.slots";
pub const ENERGY_REGIONS: [Region; 1] = [Region {
    name: super::ENERGY_FILE,
    max_payload: crate::energy::MAX_ENERGY_FILE_BYTES,
}];

/// The health days' slot file (spec 112): one region of two slots of 2 sectors (8 KiB each, a
/// payload of at most `MAX_HEALTH_FILE_BYTES`), 16 KiB in all, made at the first save.
pub const HEALTH_SLOTS_FILE: &str = "health.slots";
pub const HEALTH_REGIONS: [Region; 1] = [Region {
    name: super::HEALTH_FILE,
    max_payload: crate::trends::MAX_HEALTH_FILE_BYTES,
}];

/// The probe's slot file (R4): one region of two slots of 3 sectors.
pub const PROBE_SLOTS_FILE: &str = "probe.slots";
pub const PROBE_REGIONS: [Region; 1] = [Region {
    name: "probe",
    max_payload: 3 * SECTOR - HEADER_BYTES,
}];

/// Size of a slot file made of these regions.
pub fn file_bytes(regions: &[Region]) -> u64 {
    regions.iter().map(|r| 2 * r.slot_bytes()).sum()
}

/// Offset of every slot's first sector, in file order: the sectors a creation writes zero so no
/// stale content of freed clusters reads as valid (R3.3).
pub fn first_sector_offsets(regions: &[Region]) -> Vec<u64> {
    let mut offsets = Vec::with_capacity(regions.len() * 2);
    let mut at = 0;
    for region in regions {
        for _ in 0..2 {
            offsets.push(at);
            at += region.slot_bytes();
        }
    }
    offsets
}

/// Where the slots live. `write_at` always gets whole sectors (a multiple of [`SLOT_SECTOR`]
/// bytes) at sector-aligned offsets, one sector per call; a medium may rely on it.
pub trait SlotMedium {
    fn read_at(&mut self, offset: u64, buf: &mut [u8]) -> io::Result<()>;
    fn write_at(&mut self, offset: u64, bytes: &[u8]) -> io::Result<()>;
}

/// What the medium said of a region, read once then kept: the sequence and the payload length of
/// each slot when valid.
#[derive(Debug, Clone, Copy)]
struct Known {
    slots: [Option<(u32, u32)>; 2],
}

impl Known {
    /// The current slot: the valid one with the higher sequence, with its sequence and length.
    fn current(&self) -> Option<(usize, u32, u32)> {
        match self.slots {
            [None, None] => None,
            [Some((s, l)), None] => Some((0, s, l)),
            [None, Some((s, l))] => Some((1, s, l)),
            [Some((a, la)), Some((b, lb))] => Some(if b > a { (1, b, lb) } else { (0, a, la) }),
        }
    }

    /// The current slot when it holds content: an empty payload is an invalidation (R1.7).
    fn content(&self) -> Option<(usize, u32)> {
        self.current()
            .filter(|(_, _, len)| *len > 0)
            .map(|(slot, seq, _)| (slot, seq))
    }
}

/// The slots of one slot file.
pub struct Slots<M: SlotMedium> {
    medium: M,
    regions: &'static [Region],
    /// Per region; `None` = unknown, read at the next use.
    state: Vec<Option<Known>>,
}

struct Header {
    sequence: u32,
    length: u32,
    payload_crc: u32,
}

fn encode_header(region: usize, h: &Header) -> [u8; HEADER_BYTES] {
    let mut b = [0u8; HEADER_BYTES];
    b[0..4].copy_from_slice(&MAGIC);
    b[4..6].copy_from_slice(&VERSION.to_le_bytes());
    b[6..8].copy_from_slice(&(region as u16).to_le_bytes());
    b[8..12].copy_from_slice(&h.sequence.to_le_bytes());
    b[12..16].copy_from_slice(&h.length.to_le_bytes());
    b[16..20].copy_from_slice(&h.payload_crc.to_le_bytes());
    let crc = crc32fast::hash(&b[..HEADER_CRC_FROM]);
    b[20..24].copy_from_slice(&crc.to_le_bytes());
    b
}

fn u32_at(b: &[u8], at: usize) -> u32 {
    let mut four = [0u8; 4];
    four.copy_from_slice(&b[at..at + 4]);
    u32::from_le_bytes(four)
}

fn u16_at(b: &[u8], at: usize) -> u16 {
    u16::from_le_bytes([b[at], b[at + 1]])
}

/// The header of a first sector when magic, version, region and header CRC match and the length is
/// within the cap (the payload's CRC is checked once its sectors are read).
fn decode_header(sector: &[u8], region: usize, cap: usize) -> Option<Header> {
    if sector.len() < HEADER_BYTES
        || sector[0..4] != MAGIC
        || u16_at(sector, 4) != VERSION
        || usize::from(u16_at(sector, 6)) != region
        || u32_at(sector, 20) != crc32fast::hash(&sector[..HEADER_CRC_FROM])
    {
        return None;
    }
    let length = u32_at(sector, 12);
    if length as usize > cap {
        return None;
    }
    Some(Header {
        sequence: u32_at(sector, 8),
        length,
        payload_crc: u32_at(sector, 16),
    })
}

fn slot_letter(slot: usize) -> char {
    if slot == 0 { 'A' } else { 'B' }
}

/// A save in progress: the first sector's payload part and the sector being filled.
struct SaveSink<'a, M: SlotMedium> {
    name: &'a str,
    medium: &'a mut M,
    /// Offset of the target slot.
    at: u64,
    cap: usize,
    first: Vec<u8>,
    cur: Vec<u8>,
    /// The next sector to write (the first sector is written last).
    next_sector: u64,
    len: usize,
    hasher: crc32fast::Hasher,
}

impl<M: SlotMedium> SaveSink<'_, M> {
    fn write_sector(&mut self, n: u64, sector: &[u8]) -> Result<(), String> {
        self.medium
            .write_at(self.at + n * SLOT_SECTOR, sector)
            .map_err(|e| format!("{}: write: {e}", self.name))
    }

    fn push(&mut self, mut bytes: &[u8]) -> Result<(), String> {
        if self.len + bytes.len() > self.cap {
            return Err(format!(
                "{}: {} bytes, over its slot's {}: not written",
                self.name,
                self.len + bytes.len(),
                self.cap
            ));
        }
        self.len += bytes.len();
        self.hasher.update(bytes);
        let room = SECTOR - HEADER_BYTES - self.first.len();
        let take = room.min(bytes.len());
        self.first.extend_from_slice(&bytes[..take]);
        bytes = &bytes[take..];
        while !bytes.is_empty() {
            let take = (SECTOR - self.cur.len()).min(bytes.len());
            self.cur.extend_from_slice(&bytes[..take]);
            bytes = &bytes[take..];
            if self.cur.len() == SECTOR {
                let full = std::mem::take(&mut self.cur);
                self.write_sector(self.next_sector, &full)?;
                self.next_sector += 1;
                self.cur = full;
                self.cur.clear();
            }
        }
        Ok(())
    }

    /// The last partial sector padded, then the first sector (header and first bytes).
    fn finish(mut self, region: usize, sequence: u32) -> Result<(), String> {
        if !self.cur.is_empty() {
            self.cur.resize(SECTOR, 0);
            let last = std::mem::take(&mut self.cur);
            self.write_sector(self.next_sector, &last)?;
        }
        let header = Header {
            sequence,
            length: self.len as u32,
            payload_crc: self.hasher.clone().finalize(),
        };
        let mut sector = vec![0u8; SECTOR];
        sector[..HEADER_BYTES].copy_from_slice(&encode_header(region, &header));
        sector[HEADER_BYTES..HEADER_BYTES + self.first.len()].copy_from_slice(&self.first);
        self.write_sector(0, &sector)
    }
}

impl<M: SlotMedium> Slots<M> {
    pub fn new(medium: M, regions: &'static [Region]) -> Self {
        Slots {
            medium,
            regions,
            state: vec![None; regions.len()],
        }
    }

    pub fn medium(&self) -> &M {
        &self.medium
    }

    pub fn medium_mut(&mut self) -> &mut M {
        &mut self.medium
    }

    pub fn into_medium(self) -> M {
        self.medium
    }

    /// Whether `name` is one of this file's regions.
    pub fn has(&self, name: &str) -> bool {
        self.regions.iter().any(|r| r.name == name)
    }

    /// The payload cap of a region (`None` for another name).
    pub fn payload_cap(&self, name: &str) -> Option<usize> {
        self.region_index(name)
            .ok()
            .map(|i| self.regions[i].max_payload)
    }

    fn region_index(&self, name: &str) -> Result<usize, String> {
        self.regions
            .iter()
            .position(|r| r.name == name)
            .ok_or_else(|| format!("{name}: not a slotted name"))
    }

    fn slot_offset(&self, region: usize, slot: usize) -> u64 {
        let before: u64 = self.regions[..region]
            .iter()
            .map(|r| 2 * r.slot_bytes())
            .sum();
        before + slot as u64 * self.regions[region].slot_bytes()
    }

    /// Reads a slot's header and, when it fits, checks the payload's CRC sector by sector.
    fn validate(&mut self, region: usize, slot: usize) -> Result<Option<Header>, String> {
        let at = self.slot_offset(region, slot);
        let cap = self.regions[region].max_payload;
        let mut sector = vec![0u8; SECTOR];
        self.medium
            .read_at(at, &mut sector)
            .map_err(|e| format!("{}: read: {e}", self.regions[region].name))?;
        let Some(header) = decode_header(&sector, region, cap) else {
            return Ok(None);
        };
        let total = header.length as usize;
        let mut hasher = crc32fast::Hasher::new();
        let first = total.min(SECTOR - HEADER_BYTES);
        hasher.update(&sector[HEADER_BYTES..HEADER_BYTES + first]);
        let mut done = first;
        let mut n = 1u64;
        while done < total {
            self.medium
                .read_at(at + n * SLOT_SECTOR, &mut sector)
                .map_err(|e| format!("{}: read: {e}", self.regions[region].name))?;
            let take = (total - done).min(SECTOR);
            hasher.update(&sector[..take]);
            done += take;
            n += 1;
        }
        Ok((hasher.finalize() == header.payload_crc).then_some(header))
    }

    /// The region's state, read from the medium the first time.
    fn known(&mut self, region: usize) -> Result<Known, String> {
        if let Some(k) = self.state[region] {
            return Ok(k);
        }
        let a = self.validate(region, 0)?.map(|h| (h.sequence, h.length));
        let b = self.validate(region, 1)?.map(|h| (h.sequence, h.length));
        let known = Known { slots: [a, b] };
        self.state[region] = Some(known);
        Ok(known)
    }

    /// The current payload of a region; `None` when no slot is valid. The payload's CRC is checked
    /// while it is read, one sector at a time: on a mismatch the region's state is forgotten and
    /// read again, so the answer is the other slot's payload when it is valid, else `None`.
    pub fn load(&mut self, name: &str) -> Result<Option<Vec<u8>>, String> {
        let region = self.region_index(name)?;
        for _ in 0..2 {
            let Some((slot, _)) = self.known(region)?.content() else {
                return Ok(None);
            };
            if let Some(payload) = self.read_slot(name, region, slot)? {
                return Ok(Some(payload));
            }
            self.state[region] = None;
        }
        Ok(None)
    }

    /// The payload of a slot; `None` when its header or its CRC no longer match.
    fn read_slot(
        &mut self,
        name: &str,
        region: usize,
        slot: usize,
    ) -> Result<Option<Vec<u8>>, String> {
        let at = self.slot_offset(region, slot);
        let mut sector = vec![0u8; SECTOR];
        self.medium
            .read_at(at, &mut sector)
            .map_err(|e| format!("{name}: read: {e}"))?;
        let Some(header) = decode_header(&sector, region, self.regions[region].max_payload) else {
            return Ok(None);
        };
        let total = header.length as usize;
        let mut hasher = crc32fast::Hasher::new();
        let mut payload = Vec::with_capacity(total);
        let first = &sector[HEADER_BYTES..HEADER_BYTES + total.min(SECTOR - HEADER_BYTES)];
        hasher.update(first);
        payload.extend_from_slice(first);
        let mut n = 1u64;
        while payload.len() < total {
            self.medium
                .read_at(at + n * SLOT_SECTOR, &mut sector)
                .map_err(|e| format!("{name}: read: {e}"))?;
            let take = (total - payload.len()).min(SECTOR);
            hasher.update(&sector[..take]);
            payload.extend_from_slice(&sector[..take]);
            n += 1;
        }
        Ok((hasher.finalize() == header.payload_crc).then_some(payload))
    }

    /// Saves a payload to the slot that is not current (see [`Slots::save_from`]).
    pub fn save(&mut self, name: &str, payload: &[u8]) -> Result<(), String> {
        self.save_with(name, &mut |sink| sink.push(payload))
    }

    /// Saves a payload given in chunks, without ever holding it whole: the sectors after the first
    /// are written as soon as each is full, the first sector (the header and the payload's first
    /// bytes) last (R1.5). Only the sectors the payload needs are written, one per call. Memory:
    /// the first sector's payload part and the sector being filled, 8 KiB. A chunk that fails, or a
    /// payload over the region's cap, stops the save at once: nothing more is written, the
    /// current slot is untouched, and the region's state is forgotten and read again next time.
    pub fn save_from(
        &mut self,
        name: &str,
        next: &mut dyn FnMut() -> io::Result<Option<String>>,
    ) -> Result<(), String> {
        self.save_with(name, &mut |sink| {
            while let Some(chunk) = next().map_err(|e| format!("{name}: cannot write: {e}"))? {
                sink.push(chunk.as_bytes())?;
            }
            Ok(())
        })
    }

    fn save_with(
        &mut self,
        name: &str,
        fill: &mut dyn FnMut(&mut SaveSink<'_, M>) -> Result<(), String>,
    ) -> Result<(), String> {
        let region = self.region_index(name)?;
        let known = self.known(region)?;
        let (target, sequence) = match known.current() {
            Some((_, seq, _)) if seq == u32::MAX => {
                return Err(format!("{name}: sequence at its end: not written"));
            }
            Some((slot, seq, _)) => (1 - slot, seq + 1),
            None => (0, 1),
        };
        // The target slot is about to be overwritten: its older content is no fallback any more,
        // so the RAM state is forgotten until the save ends well.
        self.state[region] = None;
        let at = self.slot_offset(region, target);
        let cap = self.regions[region].max_payload;
        let mut sink = SaveSink {
            name,
            medium: &mut self.medium,
            at,
            cap,
            first: Vec::with_capacity(SECTOR - HEADER_BYTES),
            cur: Vec::with_capacity(SECTOR),
            next_sector: 1,
            len: 0,
            hasher: crc32fast::Hasher::new(),
        };
        fill(&mut sink)?;
        let length = sink.len as u32;
        sink.finish(region, sequence)?;
        let mut slots = known.slots;
        slots[target] = Some((sequence, length));
        self.state[region] = Some(Known { slots });
        Ok(())
    }

    /// Invalidates a region (R1.7): a save of an empty payload, power-safe like any save. The
    /// region has no content afterwards.
    pub fn invalidate(&mut self, name: &str) -> Result<(), String> {
        self.save(name, &[])
    }

    /// The sequence of the region's current slot (the last save's), `None` when no slot is valid.
    /// The probe logs it after each write (R4.1).
    pub fn current_sequence(&mut self, name: &str) -> Result<Option<u32>, String> {
        let region = self.region_index(name)?;
        Ok(self.known(region)?.current().map(|(_, seq, _)| seq))
    }

    /// The state of a region for the log (R3.6, without a `slots: ` prefix).
    pub fn describe(&mut self, name: &str) -> String {
        let known = match self.region_index(name).and_then(|r| self.known(r)) {
            Ok(k) => k,
            Err(e) => return e,
        };
        match known.content() {
            None => format!("{name}: empty"),
            Some((slot, seq)) => {
                let other = known.slots[1 - slot]
                    .map_or("invalid".to_string(), |(s, _)| format!("seq {s}"));
                format!(
                    "{name}: seq {seq} in slot {}, the other {other}",
                    slot_letter(slot)
                )
            }
        }
    }
}

/// The old JSON files of the slotted names, as the firmware sees them (R2): `<name>` and, for a cut
/// save of an older release, its `<name>.new` (the firmware's implementation recovers it in
/// `read_old`). The core never touches a file system.
pub trait OldFiles {
    /// The old file's text; `None` when there is none.
    fn read_old(&mut self, name: &str) -> Result<Option<String>, String>;
    /// Whether an old file (or its `.new`) exists.
    fn old_exists(&mut self, name: &str) -> Result<bool, String>;
    /// Removes the old file (and its `.new`); not an error when none exists.
    fn remove_old(&mut self, name: &str) -> Result<(), String>;
}

/// R2.1: the old file's text when it exists, else the current slot's payload as text, else none.
/// A payload that is not UTF-8 is no content (logged).
pub fn read_slotted<M: SlotMedium>(
    slots: &mut Slots<M>,
    old: &mut dyn OldFiles,
    name: &str,
) -> Result<Option<String>, String> {
    if let Some(text) = old.read_old(name)? {
        return Ok(Some(text));
    }
    Ok(slots
        .load(name)?
        .and_then(|bytes| match String::from_utf8(bytes) {
            Ok(text) => Some(text),
            Err(_) => {
                log::warn!("slots: {name}: payload is not UTF-8, ignored");
                None
            }
        }))
}

/// R2.2: saves to the slots, then removes the old file when it exists, after every successful
/// save. The slot is saved, so a failed removal does not fail the save: it is logged and retried
/// by the next one (until then the old file wins at a start, one cadence older at most).
pub fn save_slotted<M: SlotMedium>(
    slots: &mut Slots<M>,
    old: &mut dyn OldFiles,
    name: &str,
    payload: &[u8],
) -> Result<(), String> {
    slots.save(name, payload)?;
    remove_old_after_save(old, name);
    Ok(())
}

/// The old file's removal after a slot save (R2.2): logged when it fails, never an error.
fn remove_old_after_save(old: &mut dyn OldFiles, name: &str) {
    let removed = old
        .old_exists(name)
        .and_then(|there| if there { old.remove_old(name) } else { Ok(()) });
    if let Err(e) = removed {
        log::warn!("slots: {name}: saved, old file not removed (retried): {e}");
    }
}

/// [`save_slotted`] for a payload given in chunks (see [`Slots::save_from`]).
pub fn save_slotted_from<M: SlotMedium>(
    slots: &mut Slots<M>,
    old: &mut dyn OldFiles,
    name: &str,
    next: &mut dyn FnMut() -> io::Result<Option<String>>,
) -> Result<(), String> {
    slots.save_from(name, next)?;
    remove_old_after_save(old, name);
    Ok(())
}

/// R2.3: invalidates the region, then removes the old file.
pub fn remove_slotted<M: SlotMedium>(
    slots: &mut Slots<M>,
    old: &mut dyn OldFiles,
    name: &str,
) -> Result<(), String> {
    slots.invalidate(name)?;
    old.remove_old(name)
}
