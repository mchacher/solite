//! The layout of `history.ring` (spec 116): the directory, the hour records and the day sectors,
//! encoded, decoded, torn and stale. Pure bytes: no storage, no home.

use solite_core::devices::Id;
use solite_core::history::ring::{
    DAY_CELL, Directory, Entry, FILE_BYTES, HOUR_CELL, HOUR_HEADER, HOUR_USED, HourCells,
    MAX_SERIES, SECTOR, day_cell_offset, day_offset, decode_day_cell, decode_day_header,
    decode_directory, decode_hour, decode_hour_cell, decode_hour_header, encode_directory,
    encode_hour, hour_cell_offset, hour_offset, merge_day_sector, pick_directory,
};

const FILE: u32 = 0xA1B2_C3D4;

fn id(n: u8) -> Id {
    Id::from_random([n; 16])
}

fn directory(sequence: u32) -> Directory {
    let mut d = Directory::empty(FILE, sequence);
    d.entries[0] = Some(Entry {
        id: id(1),
        alias: "temperature".into(),
        since: 490_000,
    });
    d.entries[31] = Some(Entry {
        id: id(2),
        alias: "power".into(),
        since: 490_100,
    });
    d
}

fn cells() -> HourCells {
    let mut cells = [[f32::NAN; 12]; MAX_SERIES];
    for (place, cell) in cells.iter_mut().enumerate() {
        for (slot, mean) in cell.iter_mut().enumerate() {
            if (place + slot) % 5 != 0 {
                *mean = place as f32 + slot as f32 / 10.0;
            }
        }
    }
    cells
}

fn same_means(a: &[f32; 12], b: &[f32; 12]) -> bool {
    a.iter()
        .zip(b)
        .all(|(x, y)| x.to_bits() == y.to_bits() || (x.is_nan() && y.is_nan()))
}

#[test]
fn the_directory_round_trips() {
    let d = directory(7);
    let bytes = encode_directory(&d);
    assert_eq!(bytes.len(), SECTOR);
    assert_eq!(decode_directory(&bytes), Some(d));
}

#[test]
fn the_directory_copy_with_the_higher_sequence_wins_and_a_torn_one_falls_back() {
    let (a, b) = (directory(4), directory(5));
    let picked = pick_directory(Some(a.clone()), Some(b.clone())).unwrap();
    assert_eq!((picked.0.sequence, picked.1), (5, 1));
    // The other way round.
    let picked = pick_directory(Some(directory(9)), Some(b)).unwrap();
    assert_eq!((picked.0.sequence, picked.1), (9, 0));
    // B torn (a few bytes changed): A is the directory.
    let mut torn = encode_directory(&directory(5));
    torn[200] ^= 0xFF;
    assert_eq!(decode_directory(&torn), None);
    let picked = pick_directory(Some(a.clone()), decode_directory(&torn)).unwrap();
    assert_eq!((picked.0, picked.1), (a, 0));
    // Erased flash, a wrong magic: no directory.
    assert_eq!(decode_directory(&vec![0xFF; SECTOR]), None);
    assert_eq!(decode_directory(&vec![0; SECTOR]), None);
}

#[test]
fn both_directory_copies_invalid_is_no_directory() {
    assert_eq!(pick_directory(None, None), None);
}

#[test]
fn an_hour_record_round_trips_with_its_gaps() {
    let bytes = encode_hour(FILE, 490_123, &cells());
    assert_eq!(bytes.len(), SECTOR);
    assert_eq!(decode_hour_header(&bytes, FILE), Some(490_123));
    let read = decode_hour(&bytes, FILE, 490_123).unwrap();
    for (place, cell) in read.iter().enumerate() {
        assert!(
            same_means(cell.as_ref().unwrap(), &cells()[place]),
            "place {place}"
        );
    }
}

#[test]
fn an_hour_record_of_another_file_a_bad_header_or_another_week_is_no_data() {
    let bytes = encode_hour(FILE, 490_123, &cells());
    assert_eq!(
        decode_hour(&bytes, FILE + 1, 490_123),
        None,
        "another file id"
    );
    // One week older (the same sector, 168 hours before): the number is not the place's.
    assert_eq!(decode_hour(&bytes, FILE, 490_123 + 168), None);
    let mut bad = bytes.clone();
    bad[13] ^= 1;
    assert_eq!(decode_hour(&bad, FILE, 490_123), None, "header CRC");
    assert_eq!(decode_hour(&vec![0xFF; SECTOR], FILE, 490_123), None);
}

#[test]
fn a_cell_that_is_erased_or_torn_reads_as_no_data_and_the_others_read() {
    let mut bytes = encode_hour(FILE, 490_123, &cells());
    // A torn page: the tail of the record reads as erased flash from the 20th cell on.
    let torn_from = HOUR_HEADER + 20 * HOUR_CELL;
    bytes[torn_from..HOUR_USED].fill(0xFF);
    // A few bytes of cell 3 changed.
    bytes[HOUR_HEADER + 3 * HOUR_CELL + 5] ^= 0x55;
    let read = decode_hour(&bytes, FILE, 490_123).unwrap();
    for (place, cell) in read.iter().enumerate() {
        if place == 3 || place >= 20 {
            assert!(cell.is_none(), "place {place}");
        } else {
            assert!(
                same_means(cell.as_ref().unwrap(), &cells()[place]),
                "place {place}"
            );
        }
    }
    // A cell read from another place's offset does not pass.
    let ok = &bytes[HOUR_HEADER..HOUR_HEADER + HOUR_CELL];
    assert!(decode_hour_cell(ok, 490_123, 0).is_some());
    assert!(decode_hour_cell(ok, 490_123, 1).is_none());
    assert!(decode_hour_cell(ok, 490_124, 0).is_none());
}

#[test]
fn offsets_follow_the_layout() {
    assert_eq!(FILE_BYTES, 276 * 4096);
    assert_eq!(hour_offset(0), 2 * 4096);
    assert_eq!(hour_offset(168), hour_offset(0), "the week comes round");
    assert_eq!(
        hour_cell_offset(5, 3),
        hour_offset(5) + (HOUR_HEADER + 3 * HOUR_CELL) as u64
    );
    assert_eq!(day_offset(0, 0), 170 * 4096);
    assert_eq!(day_offset(0, 1), 171 * 4096);
    assert_eq!(
        day_offset(7 * 53, 0),
        day_offset(0, 0),
        "the year comes round"
    );
    assert_eq!(day_offset(6, 0), day_offset(0, 0), "7 days in a sector");
    assert_eq!(
        day_cell_offset(1, 0, 2) - day_offset(1, 0),
        32 + 512 + 2 * 16
    );
}

fn stats(day: u32, place: usize) -> [f32; 3] {
    let base = day as f32 + place as f32 / 100.0;
    [base, base + 1.0, base + 2.0]
}

fn closed(day: u32, places: &[usize]) -> [Option<[f32; 3]>; MAX_SERIES] {
    let mut out = [None; MAX_SERIES];
    for place in places {
        out[*place] = Some(stats(day, *place));
    }
    out
}

/// The cell of `day` and `place` in a sector, if it reads.
fn cell(sector: &[u8], day: u32, place: usize) -> Option<[f32; 3]> {
    let at = (day_cell_offset(day, 0, place) - day_offset(day, 0)) as usize;
    decode_day_cell(&sector[at..at + DAY_CELL], day, place)
}

#[test]
fn a_day_sector_round_trips_seven_records_and_raises_the_sequence_on_the_other_copy() {
    let base = 7_000u32; // a multiple of 7: the group's first day
    let (first, copy) = merge_day_sector(None, None, FILE, base, &closed(base, &[0, 4]));
    assert_eq!(copy, 0, "no copy yet: A");
    assert_eq!(decode_day_header(&first, FILE, base / 7), Some(1));
    // The next day of the group goes to B with sequence 2, keeping the first day.
    let (second, copy) =
        merge_day_sector(Some(&first), None, FILE, base + 1, &closed(base + 1, &[0]));
    assert_eq!(copy, 1, "the other copy");
    assert_eq!(decode_day_header(&second, FILE, base / 7), Some(2));
    assert_eq!(cell(&second, base, 4), Some(stats(base, 4)));
    assert_eq!(cell(&second, base + 1, 0), Some(stats(base + 1, 0)));
    assert_eq!(
        cell(&second, base + 1, 4),
        None,
        "no data for that place that day"
    );
    // A third goes back to A (the older), whichever order the sectors are given.
    let (third, copy) = merge_day_sector(
        Some(&first),
        Some(&second),
        FILE,
        base + 6,
        &closed(base + 6, &[31]),
    );
    assert_eq!(copy, 0);
    assert_eq!(decode_day_header(&third, FILE, base / 7), Some(3));
    for day in [base, base + 1] {
        assert_eq!(cell(&third, day, 0), Some(stats(day, 0)));
    }
    assert_eq!(cell(&third, base + 6, 31), Some(stats(base + 6, 31)));
    let (again, copy) = merge_day_sector(
        Some(&second),
        Some(&first),
        FILE,
        base + 2,
        &closed(base + 2, &[1]),
    );
    // The copy index follows the arguments: `second` was given as A, so the other is B.
    assert_eq!(
        (copy, decode_day_header(&again, FILE, base / 7)),
        (1, Some(3))
    );
}

#[test]
fn a_day_sector_copy_torn_while_the_other_holds_the_group_reads_the_other() {
    let base = 7_000u32;
    let (a, _) = merge_day_sector(None, None, FILE, base, &closed(base, &[0]));
    let (b, _) = merge_day_sector(Some(&a), None, FILE, base + 1, &closed(base + 1, &[0]));
    // B torn: its header is new but its cells are partly old (erased here).
    let mut torn = b.clone();
    let at = (day_cell_offset(base, 0, 0) - day_offset(base, 0)) as usize;
    torn[at..at + DAY_CELL].fill(0xFF);
    // The next close merges the cells of the copy that holds them: the day `base` reads again.
    let (merged, copy) = merge_day_sector(
        Some(&a),
        Some(&torn),
        FILE,
        base + 2,
        &closed(base + 2, &[0]),
    );
    assert_eq!(copy, 0, "B has the higher sequence, A is written");
    assert_eq!(cell(&merged, base, 0), Some(stats(base, 0)), "taken from A");
    assert_eq!(cell(&merged, base + 1, 0), Some(stats(base + 1, 0)));
    // A torn header: that copy is not valid, the other one is the group.
    let mut no_header = b;
    no_header[13] ^= 1;
    assert_eq!(decode_day_header(&no_header, FILE, base / 7), None);
    let (merged, copy) = merge_day_sector(
        Some(&a),
        Some(&no_header),
        FILE,
        base + 3,
        &closed(base + 3, &[2]),
    );
    assert_eq!(copy, 1);
    assert_eq!(cell(&merged, base, 0), Some(stats(base, 0)));
}

#[test]
fn a_day_sector_of_another_group_or_file_is_no_data() {
    let base = 7_000u32;
    let (a, _) = merge_day_sector(None, None, FILE, base, &closed(base, &[0]));
    // 53 weeks later the same pair holds another group: the header says so.
    let later = base + 7 * 53;
    assert_eq!(decode_day_header(&a, FILE, later / 7), None);
    let (fresh, copy) = merge_day_sector(Some(&a), None, FILE, later, &closed(later, &[1]));
    assert_eq!(copy, 0, "no valid copy of this group");
    assert_eq!(decode_day_header(&fresh, FILE, later / 7), Some(1));
    assert_eq!(cell(&fresh, later, 1), Some(stats(later, 1)));
    assert_eq!(
        cell(&fresh, later - 7 * 53, 0).map(|_| ()),
        None,
        "the old week is gone"
    );
    // Another file id.
    assert_eq!(decode_day_header(&a, FILE + 1, base / 7), None);
}

/// A storage that keeps nothing but the three required calls: the ring calls are the defaults.
struct Bare;

impl solite_core::engine::Storage for Bare {
    fn read(&self, _name: &str) -> Result<Option<String>, String> {
        Ok(None)
    }
    fn write(
        &self,
        _name: &str,
        _next: &mut dyn FnMut() -> std::io::Result<Option<String>>,
    ) -> Result<(), String> {
        Ok(())
    }
    fn locate(&self, name: &str) -> String {
        name.to_string()
    }
}

#[test]
fn a_storage_without_a_ring_refuses_the_three_calls() {
    use solite_core::engine::{HISTORY_RING_FILE, Storage};
    let bare = Bare;
    assert!(bare.ring_size(HISTORY_RING_FILE).is_err());
    assert!(bare.ring_read(HISTORY_RING_FILE, &[(0, 16)]).is_err());
    assert!(bare.ring_write(HISTORY_RING_FILE, 4096, &[], true).is_err());
}
