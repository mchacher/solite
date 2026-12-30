//! Spec 035 R9: an archive of 1 MB is exported, then restored, through one buffer of 4 KB, the
//! hash, MAC and cipher states: the peak of the heap stays under 32 KB each way, whatever the
//! size. The files are made on the fly and the staged copies only counted: nothing holds a byte.
//! One test only in this file, so the counting allocator sees nothing else.

use std::cell::Cell;
use std::io::{self, Read, Write};
use std::rc::Rc;

use peak_alloc::PeakAlloc;
use solite_core::backup::{BackupFiles, Pacing, StagedFile};
use solite_core::home::Home;

#[global_allocator]
static ALLOCATOR: PeakAlloc = PeakAlloc;

const FILE_BYTES: usize = 512 * 1024;
const PEAK_BOUND: usize = 32 * 1024;

/// A file of `FILE_BYTES` bytes, made as it is read: a list of the same element (a real one, so
/// that the restore's check reads it as a start would), padded with spaces.
struct Generated {
    element: Rc<[u8]>,
    position: usize,
}

impl Read for Generated {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        let count = out.len().min(FILE_BYTES - self.position);
        let step = self.element.len() + 1;
        let elements = (FILE_BYTES - 2) / step;
        for (i, slot) in out[..count].iter_mut().enumerate() {
            let at = self.position + i;
            *slot = if at == 0 {
                b'['
            } else if at == FILE_BYTES - 1 {
                b']'
            } else if (at - 1) / step >= elements || (at == elements * step) {
                b' '
            } else {
                *self.element.get((at - 1) % step).unwrap_or(&b',')
            };
        }
        self.position += count;
        Ok(count)
    }
}

/// The first element of a list of the firmware's fixtures, as text.
fn first_of(list: &str) -> Rc<[u8]> {
    let list: serde_json::Value = serde_json::from_str(list).unwrap();
    list[0].to_string().into_bytes().into()
}

/// A staged copy that keeps nothing: it counts.
struct Counting {
    written: Rc<Cell<usize>>,
}

impl Write for Counting {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.written.set(self.written.get() + bytes.len());
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl StagedFile for Counting {
    fn finish(self: Box<Self>) -> Result<(), String> {
        Ok(())
    }
}

/// Two files of 512 KB, `devices.json` and `zones.json`; nothing else.
struct Files {
    written: Rc<Cell<usize>>,
    device: Rc<[u8]>,
    zone: Rc<[u8]>,
}

impl Files {
    fn new(written: &Rc<Cell<usize>>) -> Files {
        Files {
            written: Rc::clone(written),
            device: first_of(include_str!("../../../firmware/fixtures/devices.json")),
            zone: first_of(include_str!("../../../firmware/fixtures/zones.json")),
        }
    }

    fn generated(&self, name: &str) -> Option<Box<dyn Read>> {
        let element = match name {
            "devices.json" => &self.device,
            "zones.json" => &self.zone,
            _ => return None,
        };
        Some(Box::new(Generated {
            element: Rc::clone(element),
            position: 0,
        }))
    }
}

impl BackupFiles for Files {
    fn has_wifi(&self) -> bool {
        false
    }
    fn restarts(&self) -> bool {
        true
    }
    fn scripts(&mut self) -> Result<Vec<String>, String> {
        Ok(Vec::new())
    }
    fn open(&mut self, name: &str) -> Result<Option<Box<dyn Read>>, String> {
        Ok(self.generated(name))
    }
    fn stage(&mut self, _: &str) -> Result<Box<dyn StagedFile>, String> {
        Ok(Box::new(Counting {
            written: Rc::clone(&self.written),
        }))
    }
    fn open_staged(&mut self, name: &str) -> Result<Option<Box<dyn Read>>, String> {
        Ok(self.generated(name))
    }
    fn discard(&mut self) -> Result<(), String> {
        Ok(())
    }
    fn commit(&mut self, _: &str) -> Result<(), String> {
        Ok(())
    }
    fn pending(&mut self) -> Result<Option<String>, String> {
        Ok(None)
    }
    fn promote(&mut self, _: &str) -> Result<(), String> {
        Ok(())
    }
    fn remove(&mut self, _: &str) -> Result<(), String> {
        Ok(())
    }
    fn set_aside(&mut self, _: &str, _: &str) -> Result<(), String> {
        Ok(())
    }
    fn clear_pending(&mut self) -> Result<(), String> {
        Ok(())
    }
    fn restore_mark(&mut self) -> Result<bool, String> {
        Ok(false)
    }
    fn set_restore_mark(&mut self) -> Result<(), String> {
        Ok(())
    }
    fn clear_restore_mark(&mut self) -> Result<(), String> {
        Ok(())
    }
}

struct NoPacing;

impl Pacing for NoPacing {
    fn now_ms(&mut self) -> u64 {
        0
    }
    fn pause(&mut self) {}
    fn wait_ms(&mut self, _ms: u64) {}
}

fn random(buffer: &mut [u8]) -> Result<(), String> {
    buffer.fill(0x5A);
    Ok(())
}

#[test]
fn an_archive_of_a_megabyte_is_exported_then_restored_under_32_kb_of_heap_each_way() {
    let written = Rc::new(Cell::new(0));
    // The homes and their tickets are made before the measure: they are not the backup's.
    let home = Home::new(0);
    let export_ticket = home.backup_begin(false).unwrap();
    let other = Home::new(0);
    let restore_ticket = other.backup_begin(true).unwrap();
    let password = "a%20long%20enough%20password";

    // The fakes too (their elements are read from the fixtures).
    let (source_files, feeder_files, mut target_files) = (
        Files::new(&written),
        Files::new(&written),
        Files::new(&written),
    );

    // Export: the archive is read into a stack buffer and counted.
    let base = ALLOCATOR.current_usage();
    ALLOCATOR.reset_peak_usage();
    let mut archive = export_ticket
        .export(
            Some(password),
            Box::new(source_files),
            Box::new(NoPacing),
            &mut random,
        )
        .unwrap_or_else(|e| panic!("export refused: {e:?}"));
    let mut buffer = [0u8; 8192];
    let mut total = 0usize;
    loop {
        let count = archive.read(&mut buffer).unwrap();
        if count == 0 {
            break;
        }
        total += count;
    }
    drop(archive);
    let export_peak = ALLOCATOR.peak_usage().saturating_sub(base);
    assert!(total > 2 * FILE_BYTES, "{total} bytes");
    println!("backup: {total} bytes exported, peak heap {export_peak} bytes");
    assert!(export_peak < PEAK_BOUND, "export peak {export_peak} bytes");

    // Restore: the body is a live export (nothing holds it); the peak counts both ends.
    let feeder_ticket = home.backup_begin(false).unwrap();
    let base = ALLOCATOR.current_usage();
    ALLOCATOR.reset_peak_usage();
    let mut source = feeder_ticket
        .export(
            Some(password),
            Box::new(feeder_files),
            Box::new(NoPacing),
            &mut random,
        )
        .unwrap_or_else(|e| panic!("export refused: {e:?}"));
    let response = restore_ticket.restore(
        false,
        false,
        None,
        Some(password),
        &mut source,
        &mut target_files,
        &mut NoPacing,
    );
    let restore_peak = ALLOCATOR.peak_usage().saturating_sub(base);
    assert_eq!(response.status, 200, "{:?}", response.body);
    assert_eq!(written.get(), 2 * FILE_BYTES, "both files staged");
    println!(
        "backup: {total} bytes restored, peak heap {restore_peak} bytes (export end included)"
    );
    assert!(
        restore_peak < PEAK_BOUND,
        "restore peak {restore_peak} bytes"
    );
}
