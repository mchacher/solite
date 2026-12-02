//! Spec 089 R1, R2: the power-cut slots, on an in-memory medium that counts its reads and writes
//! and can simulate a power cut at one write (`slots.rs` tests the API's request slots).

use std::io;

use solite_core::engine::slots::{
    ENERGY_REGIONS, OldFiles, PROBE_REGIONS, Region, SLOT_SECTOR, STATE_REGIONS, SlotMedium, Slots,
    file_bytes, first_sector_offsets, read_slotted, remove_slotted, save_slotted,
};

const SECTOR: usize = SLOT_SECTOR as usize;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Cut {
    /// The write never happened.
    NotDone,
    /// The sector was erased and left blank.
    Blank,
    /// The first half is the new bytes, the second half is blank.
    Half,
}

struct Mem {
    bytes: Vec<u8>,
    reads: usize,
    writes: Vec<u64>,
    /// `(k, kind)`: the write number k (from 0, counted from now) is cut, and so are all after.
    cut: Option<(usize, Cut)>,
    dead: bool,
}

impl Mem {
    fn new(size: u64) -> Mem {
        Mem {
            bytes: vec![0; size as usize],
            reads: 0,
            writes: vec![],
            cut: None,
            dead: false,
        }
    }
    fn filled(size: u64, byte: u8) -> Mem {
        Mem {
            bytes: vec![byte; size as usize],
            ..Mem::new(0)
        }
    }
    /// The power is back: writes work again, the counters restart.
    fn power_back(&mut self) {
        self.cut = None;
        self.dead = false;
        self.writes.clear();
        self.reads = 0;
    }
}

impl SlotMedium for Mem {
    fn read_at(&mut self, offset: u64, buf: &mut [u8]) -> io::Result<()> {
        self.reads += 1;
        let at = offset as usize;
        buf.copy_from_slice(&self.bytes[at..at + buf.len()]);
        Ok(())
    }
    fn write_at(&mut self, offset: u64, bytes: &[u8]) -> io::Result<()> {
        assert_eq!(offset % SLOT_SECTOR, 0, "aligned offset");
        assert_eq!(bytes.len() % SECTOR, 0, "whole sectors");
        if self.dead {
            return Err(io::Error::other("power cut"));
        }
        if let Some((k, kind)) = self.cut
            && self.writes.len() == k
        {
            self.dead = true;
            let at = offset as usize;
            match kind {
                Cut::NotDone => {}
                Cut::Blank => self.bytes[at..at + bytes.len()].fill(0xFF),
                Cut::Half => {
                    let half = bytes.len() / 2;
                    self.bytes[at..at + half].copy_from_slice(&bytes[..half]);
                    self.bytes[at + half..at + bytes.len()].fill(0xFF);
                }
            }
            return Err(io::Error::other("power cut"));
        }
        self.writes.push(offset);
        let at = offset as usize;
        self.bytes[at..at + bytes.len()].copy_from_slice(bytes);
        Ok(())
    }
}

const VALUES: &str = "device-values.json";
const RECIPES: &str = "recipe-state.json";

fn state_slots() -> Slots<Mem> {
    Slots::new(Mem::new(file_bytes(&STATE_REGIONS)), &STATE_REGIONS)
}

fn probe_slots() -> Slots<Mem> {
    Slots::new(Mem::new(file_bytes(&PROBE_REGIONS)), &PROBE_REGIONS)
}

fn payload(len: usize, seed: u8) -> Vec<u8> {
    (0..len)
        .map(|i| (i as u8).wrapping_mul(7).wrapping_add(seed))
        .collect()
}

/// Restart: a new `Slots` over the same medium, the power back.
fn restart(slots: Slots<Mem>, regions: &'static [Region]) -> Slots<Mem> {
    let mut mem = slots.into_medium();
    mem.power_back();
    Slots::new(mem, regions)
}

const SLOT_A: u64 = 33 * SLOT_SECTOR;

#[test]
fn save_then_load_small_payload_gives_same_bytes() {
    let mut s = state_slots();
    let p = payload(100, 1);
    s.save(VALUES, &p).unwrap();
    assert_eq!(s.load(VALUES).unwrap(), Some(p));
}

#[test]
fn save_then_load_multi_sector_payload_gives_same_bytes() {
    let mut s = state_slots();
    let p = payload(20_000, 2);
    s.save(VALUES, &p).unwrap();
    let mut s = restart(s, &STATE_REGIONS);
    assert_eq!(s.load(VALUES).unwrap(), Some(p));
}

#[test]
fn an_empty_payload_reads_as_no_content() {
    let mut s = state_slots();
    s.save(VALUES, &[]).unwrap();
    assert_eq!(s.load(VALUES).unwrap(), None);
}

#[test]
fn three_saves_go_to_slots_a_b_a_with_sequences_1_2_3_and_load_gives_the_last() {
    let mut s = state_slots();
    for (i, expected) in [
        "seq 1 in slot A, the other invalid",
        "seq 2 in slot B, the other seq 1",
        "seq 3 in slot A, the other seq 2",
    ]
    .iter()
    .enumerate()
    {
        s.save(VALUES, &payload(50, i as u8)).unwrap();
        // Describe from a fresh start: what the medium holds, not the RAM's idea.
        let desc = restart_describe(&mut s, VALUES);
        assert_eq!(desc, format!("{VALUES}: {expected}"));
    }
    assert_eq!(s.load(VALUES).unwrap(), Some(payload(50, 2)));
}

/// Describes a region as a fresh start would see it, then puts the medium back.
fn restart_describe(s: &mut Slots<Mem>, name: &str) -> String {
    let copy = Mem {
        bytes: s.medium().bytes.clone(),
        reads: 0,
        writes: vec![],
        cut: None,
        dead: false,
    };
    Slots::new(copy, &STATE_REGIONS).describe(name)
}

#[test]
fn zeroed_or_blank_medium_has_no_content() {
    let mut zero = state_slots();
    assert_eq!(zero.load(VALUES).unwrap(), None);
    assert_eq!(zero.describe(VALUES), format!("{VALUES}: empty"));
    let mut blank = Slots::new(
        Mem::filled(file_bytes(&STATE_REGIONS), 0xFF),
        &STATE_REGIONS,
    );
    assert_eq!(blank.load(RECIPES).unwrap(), None);
}

#[test]
fn save_writes_the_sectors_after_the_first_then_the_first_sector_last() {
    let mut s = state_slots();
    s.save(VALUES, &payload(3 * SECTOR, 3)).unwrap();
    // 3 * 4096 + 64 bytes: 4 sectors, in slot A (offset 0).
    assert_eq!(
        s.medium().writes,
        vec![SLOT_SECTOR, 2 * SLOT_SECTOR, 3 * SLOT_SECTOR, 0]
    );
}

#[test]
fn a_7_kb_payload_writes_exactly_two_sectors() {
    let mut s = state_slots();
    s.save(VALUES, &payload(7 * 1024, 4)).unwrap();
    assert_eq!(s.medium().writes.len(), 2);
}

/// A 3-sector payload (4 sectors with the header would not fit the probe's slot: 12224 bytes).
fn cut_sweep(kind: Cut) {
    let n = 3 * SECTOR - 64; // fills the 3 sectors of a probe slot
    for k in 0..3 {
        let mut s = probe_slots();
        let first = payload(n, 10);
        s.save("probe", &first).unwrap();
        s.medium_mut().writes.clear();
        s.medium_mut().cut = Some((k, kind));
        let second = payload(n, 11);
        assert!(s.save("probe", &second).is_err(), "k={k} {kind:?}");
        let mut s = restart(s, &PROBE_REGIONS);
        assert_eq!(s.load("probe").unwrap(), Some(first), "k={k} {kind:?}");
        // The next save works and goes to the torn slot (B), not over the current one (A).
        let third = payload(n, 12);
        s.save("probe", &third).unwrap();
        let slot_b = 3 * SLOT_SECTOR;
        assert!(
            s.medium().writes.iter().all(|w| *w >= slot_b),
            "k={k} {kind:?}"
        );
        assert_eq!(s.load("probe").unwrap(), Some(third));
        let mut s = restart(s, &PROBE_REGIONS);
        assert_eq!(
            s.describe("probe"),
            "probe: seq 2 in slot B, the other seq 1"
        );
    }
}

/// The cut save targets a slot that still holds an older valid save: A seq 1 (3 sectors), B
/// seq 2, the cut save 3 goes into A.
fn cut_sweep_over_an_older_slot(kind: Cut) {
    let n = 3 * SECTOR - 64;
    for k in 0..3 {
        let mut s = probe_slots();
        s.save("probe", &payload(n, 20)).unwrap();
        let second = payload(n, 21);
        s.save("probe", &second).unwrap();
        s.medium_mut().writes.clear();
        s.medium_mut().cut = Some((k, kind));
        assert!(s.save("probe", &payload(n, 22)).is_err(), "k={k} {kind:?}");
        let mut s = restart(s, &PROBE_REGIONS);
        assert_eq!(s.load("probe").unwrap(), Some(second), "k={k} {kind:?}");
        let fourth = payload(n, 23);
        s.save("probe", &fourth).unwrap();
        assert_eq!(s.load("probe").unwrap(), Some(fourth), "k={k} {kind:?}");
    }
}

#[test]
fn cut_over_an_older_valid_slot_keeps_the_current_one() {
    cut_sweep_over_an_older_slot(Cut::NotDone);
    cut_sweep_over_an_older_slot(Cut::Blank);
    cut_sweep_over_an_older_slot(Cut::Half);
}

fn chunks(p: &[u8], size: usize) -> Vec<String> {
    p.chunks(size)
        .map(|c| c.iter().map(|b| char::from(b % 90 + 32)).collect())
        .collect()
}

#[test]
fn a_streamed_save_equals_a_save_of_the_slice() {
    let text: String = chunks(&payload(20_000, 5), 20_000).concat();
    for size in [1, 7, 4032, 4096, 5000, 20_000] {
        let mut a = state_slots();
        a.save(VALUES, text.as_bytes()).unwrap();
        let mut b = state_slots();
        let mut parts = text
            .as_bytes()
            .chunks(size)
            .map(|c| String::from_utf8(c.to_vec()).unwrap());
        b.save_from(VALUES, &mut || Ok(parts.next())).unwrap();
        assert_eq!(a.medium().bytes, b.medium().bytes, "chunk {size}");
        assert_eq!(a.medium().writes, b.medium().writes, "chunk {size}");
        assert_eq!(b.load(VALUES).unwrap(), Some(text.clone().into_bytes()));
    }
}

#[test]
fn a_streamed_save_over_the_cap_midway_keeps_the_previous_content() {
    let mut s = probe_slots();
    let first = payload(5000, 30);
    s.save("probe", &first).unwrap();
    let cap = 3 * SECTOR - 64;
    let mut sent = 0;
    let result = s.save_from("probe", &mut || {
        sent += 1;
        Ok((sent <= 4).then(|| "x".repeat(cap / 3)))
    });
    assert!(result.is_err());
    // Nothing was written after the refusal, and not the first sector of the target slot.
    assert!(!s.medium().writes.contains(&(3 * SLOT_SECTOR)));
    assert_eq!(s.load("probe").unwrap(), Some(first));
    let mut s = restart(s, &PROBE_REGIONS);
    let again = payload(100, 31);
    s.save("probe", &again).unwrap();
    assert_eq!(s.load("probe").unwrap(), Some(again));
}

#[test]
fn a_chunk_error_keeps_the_previous_content_and_the_next_save_works() {
    let mut s = probe_slots();
    let first = payload(9000, 32);
    s.save("probe", &first).unwrap();
    let mut n = 0;
    let result = s.save_from("probe", &mut || {
        n += 1;
        if n == 3 {
            Err(io::Error::other("chunk failed"))
        } else {
            Ok(Some("y".repeat(3000)))
        }
    });
    assert!(result.unwrap_err().contains("chunk failed"));
    let written = s.medium().writes.len();
    assert_eq!(s.load("probe").unwrap(), Some(first));
    assert_eq!(s.medium().writes.len(), written);
    let next = payload(300, 33);
    s.save("probe", &next).unwrap();
    assert_eq!(s.load("probe").unwrap(), Some(next));
}

#[test]
fn a_corrupt_payload_read_after_the_state_is_cached_is_never_returned() {
    let mut s = probe_slots();
    let first = payload(9000, 40);
    let second = payload(9000, 41);
    s.save("probe", &first).unwrap();
    s.save("probe", &second).unwrap();
    // The state is cached (B current); a bit rots in B's second sector.
    s.medium_mut().bytes[3 * SECTOR + SECTOR + 10] ^= 0xFF;
    assert_eq!(s.load("probe").unwrap(), Some(first));
    // Corrupt A as well: nothing valid is left.
    s.medium_mut().bytes[SECTOR + 10] ^= 0xFF;
    assert_eq!(s.load("probe").unwrap(), None);
}

#[test]
fn cut_before_each_sector_write_keeps_the_previous_payload() {
    cut_sweep(Cut::NotDone);
}

#[test]
fn cut_leaving_the_sector_blank_at_each_write_keeps_the_previous_payload() {
    cut_sweep(Cut::Blank);
}

#[test]
fn cut_leaving_the_sector_half_written_at_each_write_keeps_the_previous_payload() {
    cut_sweep(Cut::Half);
}

#[test]
fn cut_during_the_very_first_save_leaves_no_content() {
    for kind in [Cut::NotDone, Cut::Blank, Cut::Half] {
        for k in 0..3 {
            let mut s = probe_slots();
            s.medium_mut().cut = Some((k, kind));
            assert!(s.save("probe", &payload(3 * SECTOR - 64, 1)).is_err());
            let mut s = restart(s, &PROBE_REGIONS);
            assert_eq!(s.load("probe").unwrap(), None, "k={k} {kind:?}");
        }
    }
}

#[test]
fn a_failed_write_makes_the_state_read_again_not_claim_the_new_slot() {
    let mut s = probe_slots();
    s.save("probe", &payload(100, 1)).unwrap();
    s.medium_mut().writes.clear();
    s.medium_mut().cut = Some((0, Cut::NotDone));
    assert!(s.save("probe", &payload(100, 2)).is_err());
    s.medium_mut().power_back();
    assert_eq!(s.load("probe").unwrap(), Some(payload(100, 1)));
    assert!(s.medium().reads > 0, "the region was read again");
}

fn corrupt_and_load(byte_at: usize, mask: u8) -> (Option<Vec<u8>>, String) {
    let mut s = state_slots();
    s.save(VALUES, &payload(5000, 1)).unwrap(); // slot A, seq 1
    s.save(VALUES, &payload(5000, 2)).unwrap(); // slot B, seq 2
    // Corrupt slot B (offset SLOT_A).
    s.medium_mut().bytes[SLOT_A as usize + byte_at] ^= mask;
    let mut s = restart(s, &STATE_REGIONS);
    let loaded = s.load(VALUES).unwrap();
    (loaded, s.describe(VALUES))
}

#[test]
fn payload_crc_wrong_makes_that_slot_invalid_and_the_other_current() {
    // Byte in the payload's second sector.
    let (loaded, desc) = corrupt_and_load(SECTOR + 10, 0xFF);
    assert_eq!(loaded, Some(payload(5000, 1)));
    assert_eq!(
        desc,
        format!("{VALUES}: seq 1 in slot A, the other invalid")
    );
}

#[test]
fn header_crc_wrong_makes_the_slot_invalid() {
    // Sequence byte flipped: the header CRC no longer matches.
    let (loaded, _) = corrupt_and_load(8, 0x01);
    assert_eq!(loaded, Some(payload(5000, 1)));
}

#[test]
fn header_of_another_region_other_magic_other_version_or_length_over_cap_is_invalid() {
    use crc32fast::hash;
    // Rebuild slot B's header with one field changed and a valid header CRC, so only that field
    // can make it invalid.
    type Change = Box<dyn Fn(&mut [u8])>;
    let cases: Vec<(&str, Change)> = vec![
        ("region", Box::new(|h| h[6] = 1)),
        ("magic", Box::new(|h| h[0] = b'X')),
        ("version", Box::new(|h| h[4] = 2)),
        (
            "length over cap",
            Box::new(|h| h[12..16].copy_from_slice(&(128u32 * 1024 + 1).to_le_bytes())),
        ),
    ];
    for (what, change) in cases {
        let mut s = state_slots();
        s.save(VALUES, &payload(100, 1)).unwrap();
        s.save(VALUES, &payload(100, 2)).unwrap();
        let at = SLOT_A as usize;
        change(&mut s.medium_mut().bytes[at..at + 64]);
        let crc = hash(&s.medium().bytes[at..at + 20]);
        s.medium_mut().bytes[at + 20..at + 24].copy_from_slice(&crc.to_le_bytes());
        let mut s = restart(s, &STATE_REGIONS);
        assert_eq!(s.load(VALUES).unwrap(), Some(payload(100, 1)), "{what}");
    }
}

#[test]
fn payload_over_the_cap_is_refused_and_at_the_cap_it_is_saved() {
    let mut s = state_slots();
    s.save(VALUES, &payload(10, 1)).unwrap();
    s.medium_mut().writes.clear();
    let over = payload(128 * 1024 + 1, 2);
    assert_eq!(
        s.save(VALUES, &over).unwrap_err(),
        format!(
            "{VALUES}: {} bytes, over its slot's {}: not written",
            128 * 1024 + 1,
            128 * 1024
        )
    );
    assert!(s.medium().writes.is_empty());
    assert_eq!(s.load(VALUES).unwrap(), Some(payload(10, 1)));
    let exact = payload(128 * 1024, 3);
    s.save(VALUES, &exact).unwrap();
    assert_eq!(s.medium().writes.len(), 33);
    assert_eq!(s.load(VALUES).unwrap(), Some(exact));
}

#[test]
fn invalidate_is_a_one_sector_save_of_an_empty_payload_then_load_is_none_and_save_works() {
    let mut s = state_slots();
    s.save(VALUES, &payload(100, 1)).unwrap(); // A, seq 1
    s.save(VALUES, &payload(100, 2)).unwrap(); // B, seq 2
    s.medium_mut().writes.clear();
    s.invalidate(VALUES).unwrap();
    assert_eq!(
        s.medium().writes,
        vec![0],
        "one sector, into slot A (not the current B)"
    );
    assert_eq!(s.load(VALUES).unwrap(), None);
    assert_eq!(s.describe(VALUES), format!("{VALUES}: empty"));
    let mut s = restart(s, &STATE_REGIONS);
    assert_eq!(s.load(VALUES).unwrap(), None);
    s.save(VALUES, &payload(100, 3)).unwrap();
    assert_eq!(s.load(VALUES).unwrap(), Some(payload(100, 3)));
    let mut s = restart(s, &STATE_REGIONS);
    assert_eq!(
        s.describe(VALUES),
        format!("{VALUES}: seq 4 in slot B, the other seq 3")
    );
}

#[test]
fn a_cut_invalidation_leaves_the_previous_content() {
    // A half-written sector that kept the whole 64-byte header is a complete empty save (no
    // payload to tear), so only the not-done and blank cuts are torn here.
    for kind in [Cut::NotDone, Cut::Blank] {
        let mut s = state_slots();
        s.save(VALUES, &payload(100, 1)).unwrap();
        s.medium_mut().writes.clear();
        s.medium_mut().cut = Some((0, kind));
        assert!(s.invalidate(VALUES).is_err());
        let mut s = restart(s, &STATE_REGIONS);
        assert_eq!(s.load(VALUES).unwrap(), Some(payload(100, 1)), "{kind:?}");
    }
}

#[test]
fn a_shorter_payload_over_a_longer_one_in_the_same_slot_ignores_the_stale_tail() {
    let mut s = state_slots();
    s.save(VALUES, &payload(20_000, 1)).unwrap(); // A
    s.save(VALUES, &payload(100, 2)).unwrap(); // B
    s.save(VALUES, &payload(5_000, 3)).unwrap(); // A again, over the 20 KB
    let mut s = restart(s, &STATE_REGIONS);
    assert_eq!(s.load(VALUES).unwrap(), Some(payload(5_000, 3)));
}

#[test]
fn a_sequence_at_u32_max_is_refused_not_wrapped() {
    let mut s = state_slots();
    s.save(VALUES, b"a").unwrap();
    // Hand-write slot B with sequence u32::MAX and a valid header.
    let payload = b"b";
    let mut h = vec![0u8; 64];
    h[0..4].copy_from_slice(b"SLT1");
    h[4..6].copy_from_slice(&1u16.to_le_bytes());
    h[6..8].copy_from_slice(&0u16.to_le_bytes());
    h[8..12].copy_from_slice(&u32::MAX.to_le_bytes());
    h[12..16].copy_from_slice(&1u32.to_le_bytes());
    h[16..20].copy_from_slice(&crc32fast::hash(payload).to_le_bytes());
    let crc = crc32fast::hash(&h[..20]);
    h[20..24].copy_from_slice(&crc.to_le_bytes());
    let at = SLOT_A as usize;
    s.medium_mut().bytes[at..at + 64].copy_from_slice(&h);
    s.medium_mut().bytes[at + 64] = b'b';
    let mut s = restart(s, &STATE_REGIONS);
    assert_eq!(s.load(VALUES).unwrap(), Some(b"b".to_vec()));
    assert!(s.save(VALUES, b"c").unwrap_err().contains("sequence"));
    assert!(s.medium().writes.is_empty());
}

#[test]
fn a_save_of_one_region_leaves_the_other_regions_content() {
    let mut s = state_slots();
    s.save(VALUES, &payload(300, 1)).unwrap();
    s.save(RECIPES, &payload(9000, 2)).unwrap();
    s.save(VALUES, &payload(300, 3)).unwrap();
    let mut s = restart(s, &STATE_REGIONS);
    assert_eq!(s.load(RECIPES).unwrap(), Some(payload(9000, 2)));
    assert_eq!(s.load(VALUES).unwrap(), Some(payload(300, 3)));
}

#[test]
fn state_kept_in_ram_means_the_second_save_reads_no_header() {
    let mut s = state_slots();
    s.save(VALUES, &payload(100, 1)).unwrap();
    let reads = s.medium().reads;
    assert!(reads > 0);
    s.save(VALUES, &payload(100, 2)).unwrap();
    s.load(VALUES).unwrap();
    // Only the load's own sector read; the saves read nothing.
    assert_eq!(s.medium().reads, reads + 1);
}

#[test]
fn creation_headers_are_every_slots_first_sector_and_the_file_is_528_kib() {
    assert_eq!(file_bytes(&STATE_REGIONS), 528 * 1024);
    let slot = 33 * SLOT_SECTOR;
    assert_eq!(
        first_sector_offsets(&STATE_REGIONS),
        vec![0, slot, 2 * slot, 3 * slot]
    );
    assert_eq!(file_bytes(&PROBE_REGIONS), 24 * 1024);
    assert_eq!(
        first_sector_offsets(&PROBE_REGIONS),
        vec![0, 3 * SLOT_SECTOR]
    );
}

#[test]
fn stale_valid_slot_in_freed_clusters_is_zeroed_by_the_creations_headers() {
    // A valid save lives in the bytes the new file lands on.
    let mut old = state_slots();
    old.save(VALUES, &payload(500, 1)).unwrap();
    let mut mem = restart(old, &STATE_REGIONS).into_medium();
    assert!(
        Slots::new(
            Mem {
                bytes: mem.bytes.clone(),
                ..Mem::new(0)
            },
            &STATE_REGIONS
        )
        .load(VALUES)
        .unwrap()
        .is_some()
    );
    for offset in first_sector_offsets(&STATE_REGIONS) {
        mem.write_at(offset, &vec![0u8; SECTOR]).unwrap();
    }
    let mut s = Slots::new(mem, &STATE_REGIONS);
    assert_eq!(s.load(VALUES).unwrap(), None);
    assert_eq!(s.load(RECIPES).unwrap(), None);
}

#[derive(Default)]
struct Old {
    text: Option<String>,
    removals: usize,
    fail_removal: bool,
}

impl OldFiles for Old {
    fn read_old(&mut self, _: &str) -> Result<Option<String>, String> {
        Ok(self.text.clone())
    }
    fn old_exists(&mut self, _: &str) -> Result<bool, String> {
        Ok(self.text.is_some())
    }
    fn remove_old(&mut self, _: &str) -> Result<(), String> {
        if self.fail_removal {
            return Err("busy".into());
        }
        self.removals += 1;
        self.text = None;
        Ok(())
    }
}

fn old(text: Option<&str>) -> Old {
    Old {
        text: text.map(str::to_string),
        ..Old::default()
    }
}

#[test]
fn old_file_present_and_slots_valid_reads_the_old_files_text() {
    let mut s = state_slots();
    s.save(VALUES, b"slot").unwrap();
    let got = read_slotted(&mut s, &mut old(Some("old")), VALUES).unwrap();
    assert_eq!(got, Some("old".into()));
}

#[test]
fn old_file_absent_and_slots_valid_reads_the_slots_payload() {
    let mut s = state_slots();
    s.save(VALUES, b"slot").unwrap();
    assert_eq!(
        read_slotted(&mut s, &mut old(None), VALUES).unwrap(),
        Some("slot".into())
    );
    assert_eq!(read_slotted(&mut s, &mut old(None), RECIPES).unwrap(), None);
}

#[test]
fn a_payload_that_is_not_utf8_is_no_content() {
    let mut s = state_slots();
    s.save(VALUES, &[0xFF, 0xFE]).unwrap();
    assert_eq!(read_slotted(&mut s, &mut old(None), VALUES).unwrap(), None);
}

#[test]
fn save_with_old_file_present_writes_the_slot_then_removes_the_old_file() {
    let mut s = state_slots();
    let mut o = old(Some("old"));
    save_slotted(&mut s, &mut o, VALUES, b"new").unwrap();
    assert_eq!(o.removals, 1);
    assert_eq!(s.load(VALUES).unwrap(), Some(b"new".to_vec()));
    // No old file: nothing to remove.
    save_slotted(&mut s, &mut o, VALUES, b"newer").unwrap();
    assert_eq!(o.removals, 1);
    // A refused save does not remove the old file.
    let mut o = old(Some("old"));
    assert!(save_slotted(&mut s, &mut o, VALUES, &payload(128 * 1024 + 1, 0)).is_err());
    assert_eq!(o.removals, 0);
}

#[test]
fn a_failed_removal_does_not_fail_the_save_and_is_retried_by_the_next_one() {
    let mut s = state_slots();
    let mut o = old(Some("old"));
    o.fail_removal = true;
    save_slotted(&mut s, &mut o, VALUES, b"a").unwrap();
    assert_eq!(o.removals, 0);
    assert_eq!(
        s.load(VALUES).unwrap(),
        Some(b"a".to_vec()),
        "the slot is saved all the same"
    );
    o.fail_removal = false;
    save_slotted(&mut s, &mut o, VALUES, b"b").unwrap();
    assert_eq!(o.removals, 1);
}

#[test]
fn remove_invalidates_the_region_and_removes_the_old_file() {
    let mut s = state_slots();
    s.save(VALUES, b"a").unwrap();
    s.save(RECIPES, b"b").unwrap();
    let mut o = old(Some("old"));
    remove_slotted(&mut s, &mut o, VALUES).unwrap();
    assert_eq!(o.removals, 1);
    assert_eq!(s.load(VALUES).unwrap(), None);
    assert_eq!(read_slotted(&mut s, &mut old(None), VALUES).unwrap(), None);
    assert_eq!(s.load(RECIPES).unwrap(), Some(b"b".to_vec()));
}

#[test]
fn probe_region_is_two_slots_of_three_sectors_with_an_8_kb_round_trip() {
    assert_eq!(PROBE_REGIONS[0].slot_bytes(), 3 * SLOT_SECTOR);
    let mut s = probe_slots();
    let p = payload(8 * 1024, 5);
    s.save("probe", &p).unwrap();
    s.save("probe", &payload(8 * 1024, 6)).unwrap();
    s.save("probe", &p).unwrap();
    let mut s = restart(s, &PROBE_REGIONS);
    assert_eq!(s.load("probe").unwrap(), Some(p));
}

#[test]
fn describe_lines_say_the_sequence_the_slot_and_the_other() {
    let mut s = state_slots();
    assert_eq!(s.describe(RECIPES), format!("{RECIPES}: empty"));
    s.save(RECIPES, b"1").unwrap();
    s.save(RECIPES, b"2").unwrap();
    let mut s = restart(s, &STATE_REGIONS);
    assert_eq!(
        s.describe(RECIPES),
        format!("{RECIPES}: seq 2 in slot B, the other seq 1")
    );
}

// ---- The energy counters' file (spec 096) ----

#[test]
fn energy_regions_are_a_16_kib_file_of_two_8_kib_slots() {
    assert_eq!(file_bytes(&ENERGY_REGIONS), 16_384);
    assert_eq!(ENERGY_REGIONS[0].slot_bytes(), 8_192);
    assert_eq!(ENERGY_REGIONS[0].name, "energy.json");
    assert_eq!(ENERGY_REGIONS[0].max_payload, 8_128);
}

#[test]
fn a_2_kb_energy_payload_writes_one_sector_and_an_8129_byte_one_is_refused_with_nothing_written() {
    let mut s = Slots::new(Mem::new(file_bytes(&ENERGY_REGIONS)), &ENERGY_REGIONS);
    s.save("energy.json", &payload(2_000, 5)).unwrap();
    assert_eq!(s.medium().writes.len(), 1, "the slot's first sector only");
    s.medium_mut().writes.clear();
    let err = s.save("energy.json", &payload(8_129, 6)).unwrap_err();
    assert!(err.contains("8129 bytes, over its slot's 8128"), "{err}");
    assert!(s.medium().writes.is_empty());
    assert_eq!(s.load("energy.json").unwrap(), Some(payload(2_000, 5)));
    // At the cap it is saved: two sectors.
    s.save("energy.json", &payload(8_128, 7)).unwrap();
    assert_eq!(s.medium().writes.len(), 2);
}
