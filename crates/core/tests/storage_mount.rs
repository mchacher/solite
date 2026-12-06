//! Spec 087: the data partition is formatted only when its data region is blank.

use std::time::Duration;

use solite_core::storage_mount::{
    MountOutcome, PartitionAccess, data_region, decide, kept_line, trailer_size, way_out_line,
};

const SIZE: u32 = 0x5E0000;
const SECTOR: u32 = 4096;

struct Fake {
    bytes: Vec<u8>,
    /// Mount attempts (without format) that fail before one succeeds; `u32::MAX` never.
    failures: u32,
    mounts: u32,
    formats: u32,
    format_fails: bool,
    read_fails_at: Option<u32>,
    reads: u32,
}

impl Fake {
    fn blank() -> Self {
        Fake {
            bytes: vec![0xFF; SIZE as usize],
            failures: u32::MAX,
            mounts: 0,
            formats: 0,
            format_fails: false,
            read_fails_at: None,
            reads: 0,
        }
    }
}

impl PartitionAccess for Fake {
    fn mount(&mut self, format: bool) -> Result<(), String> {
        if format {
            self.formats += 1;
            return if self.format_fails {
                Err("ESP_FAIL".to_string())
            } else {
                Ok(())
            };
        }
        self.mounts += 1;
        if self.mounts <= self.failures {
            Err("ESP_ERR_INVALID_STATE".to_string())
        } else {
            Ok(())
        }
    }

    fn read(&mut self, offset: u32, buf: &mut [u8]) -> Result<(), String> {
        self.reads += 1;
        if self.read_fails_at.is_some_and(|at| offset >= at) {
            return Err("flash read refused".to_string());
        }
        let start = offset as usize;
        buf.copy_from_slice(&self.bytes[start..start + buf.len()]);
        Ok(())
    }

    fn size(&self) -> u32 {
        SIZE
    }
}

fn run(fake: &mut Fake) -> (Result<MountOutcome, String>, Vec<Duration>) {
    let mut waits = Vec::new();
    let result = decide(fake, "/data", SECTOR, &mut |d| waits.push(d));
    (result, waits)
}

#[test]
fn mount_succeeds_at_once() {
    let mut fake = Fake::blank();
    fake.failures = 0;
    let (result, waits) = run(&mut fake);
    assert_eq!(result, Ok(MountOutcome::Mounted));
    assert_eq!((fake.reads, fake.formats, fake.mounts), (0, 0, 1));
    assert!(waits.is_empty());
}

#[test]
fn mount_fails_once_then_succeeds() {
    let mut fake = Fake::blank();
    fake.failures = 1;
    let (result, waits) = run(&mut fake);
    assert_eq!(result, Ok(MountOutcome::Mounted));
    assert_eq!((fake.reads, fake.formats, fake.mounts), (0, 0, 2));
    assert_eq!(waits, vec![Duration::from_millis(200)]);
}

#[test]
fn blank_partition_is_formatted() {
    let mut fake = Fake::blank();
    let (result, waits) = run(&mut fake);
    assert_eq!(
        result,
        Ok(MountOutcome::Formatted("blank partition".to_string()))
    );
    assert_eq!((fake.mounts, fake.formats), (3, 1));
    assert_eq!(waits.len(), 2);
}

#[test]
fn a_byte_at_0x2000_is_kept_never_formatted() {
    let mut fake = Fake::blank();
    fake.bytes[0x2000] = 0x00;
    let (result, _) = run(&mut fake);
    assert_eq!(
        result,
        Ok(MountOutcome::Kept {
            reason: "ESP_ERR_INVALID_STATE".to_string(),
            offset: 0x2000
        })
    );
    assert_eq!(fake.formats, 0);
    // Stopped at the chunk holding the byte: 3 chunks read.
    assert_eq!(fake.reads, 3);
}

#[test]
fn trailer_written_data_region_blank_is_formatted() {
    let mut fake = Fake::blank();
    let region = data_region(SIZE, SECTOR) as usize;
    for byte in &mut fake.bytes[region..] {
        *byte = 0x5A;
    }
    let (result, _) = run(&mut fake);
    assert_eq!(
        result,
        Ok(MountOutcome::Formatted("blank partition".to_string()))
    );
    assert_eq!(fake.formats, 1);
}

#[test]
fn data_with_a_blank_trailer_is_kept() {
    let mut fake = Fake::blank();
    fake.bytes[0] = 0xEB;
    let (result, _) = run(&mut fake);
    assert!(matches!(result, Ok(MountOutcome::Kept { offset: 0, .. })));
    assert_eq!(fake.formats, 0);
}

#[test]
fn the_trailer_of_the_boxs_partition() {
    assert_eq!(trailer_size(SIZE, SECTOR), 0xD000);
    assert_eq!(data_region(SIZE, SECTOR), 0x5D3000);
}

#[test]
fn the_trailer_of_a_box_still_on_the_old_table() {
    // Spec 107: the new image on an old-table box (a 0x7E0000 partition) still finds its data region.
    assert_eq!(trailer_size(0x7E0000, SECTOR), 0x11000);
    assert_eq!(data_region(0x7E0000, SECTOR), 0x7CF000);
}

#[test]
fn a_read_error_on_a_later_chunk_is_kept() {
    let mut fake = Fake::blank();
    fake.read_fails_at = Some(0x5000);
    let (result, _) = run(&mut fake);
    match result {
        Ok(MountOutcome::Kept { reason, offset }) => {
            assert_eq!(offset, 0x5000);
            assert!(reason.contains("flash read refused"), "{reason}");
        }
        other => panic!("{other:?}"),
    }
    assert_eq!(fake.formats, 0);
}

#[test]
fn an_unreadable_partition_is_kept_with_the_error() {
    let mut fake = Fake::blank();
    fake.read_fails_at = Some(0);
    let (result, _) = run(&mut fake);
    match result {
        Ok(MountOutcome::Kept { reason, offset }) => {
            assert_eq!(offset, 0);
            assert!(reason.contains("ESP_ERR_INVALID_STATE"), "{reason}");
            assert!(reason.contains("flash read refused"), "{reason}");
        }
        other => panic!("{other:?}"),
    }
    assert_eq!(fake.formats, 0);
}

#[test]
fn a_failed_format_of_a_blank_partition_is_the_error() {
    let mut fake = Fake::blank();
    fake.format_fails = true;
    let (result, _) = run(&mut fake);
    assert_eq!(
        result,
        Err("storage: cannot mount or format /data: ESP_FAIL".to_string())
    );
}

#[test]
fn the_lines_are_the_specified_texts() {
    assert_eq!(
        kept_line("/data", "ESP_ERR_INVALID_STATE", 0x2000),
        "storage: cannot mount /data (ESP_ERR_INVALID_STATE), the partition holds data (at 0x2000): kept, not formatted"
    );
    assert_eq!(
        way_out_line(),
        "storage: kept unreadable; to recover: sh scripts/box.sh backup --out <folder>, then sh scripts/box.sh flash --image <image> (erases it); without the repository: esptool erase_flash, then write_flash of the release (docs/release.md)"
    );
}
