//! Mounting the data partition without ever erasing a home (spec 087, D114). The firmware gives
//! two hardware calls through `PartitionAccess`; the decision, what the partition holds and
//! whether to format it, is here, tested on the Mac.

use std::time::Duration;

/// Mount attempts before the partition is read raw.
pub const MOUNT_ATTEMPTS: u32 = 3;
/// The wait between two attempts.
pub const MOUNT_RETRY_WAIT: Duration = Duration::from_millis(200);
/// The raw read's chunk: the buffer is 4 KB, freed after the read.
pub const READ_CHUNK: usize = 4096;
/// The kept state's second line is repeated at this interval.
pub const KEPT_REPEAT: Duration = Duration::from_secs(60);

/// `sizeof(wl_state_t)` in ESP-IDF v5.5.5 (`WL_State.h`): 8 words, 7 reserved words and the CRC,
/// 60 bytes, aligned to 32.
const WL_STATE_BYTES: u32 = 64;
/// The wear-levelling's position record size (`WL_DEFAULT_WRITE_SIZE`, `wear_levelling.cpp`).
const WL_POS_RECORD_BYTES: u32 = 16;

/// The bytes the wear-levelling layer keeps at the end of the partition: two copies of its state
/// and one config sector, as `WL_Flash::config` of ESP-IDF v5.5.5 computes them (the config
/// structure is smaller than a sector, so it takes one). For 0x7E0000 and 4 KB sectors:
/// 2 x 32 KB + 4 KB = 0x11000.
pub fn trailer_size(partition_size: u32, sector_size: u32) -> u32 {
    if sector_size == 0 {
        return 0;
    }
    let sectors = partition_size / sector_size;
    let needed = WL_STATE_BYTES + sectors * WL_POS_RECORD_BYTES;
    let state = if needed > sector_size {
        needed.div_ceil(sector_size) * sector_size
    } else {
        sector_size
    };
    state * 2 + sector_size
}

/// The data region, `[0, length)`: the partition without the trailer. The wear-levelling writes
/// the trailer at its first mount, even when the mount fails, so only this region tells blank.
pub fn data_region(partition_size: u32, sector_size: u32) -> u32 {
    partition_size.saturating_sub(trailer_size(partition_size, sector_size))
}

/// The two calls the firmware gives.
pub trait PartitionAccess {
    /// Mounts the partition, formatting it first when it does not mount if `format` is set.
    fn mount(&mut self, format: bool) -> Result<(), String>;
    /// Reads raw bytes of the partition at `offset`.
    fn read(&mut self, offset: u32, buf: &mut [u8]) -> Result<(), String>;
    /// The partition's size in bytes.
    fn size(&self) -> u32;
}

/// What mounting gave.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MountOutcome {
    /// Mounted as it was.
    Mounted,
    /// Formatted, for this reason.
    Formatted(String),
    /// Does not mount and holds data (or cannot be read): left as it is.
    Kept { reason: String, offset: u32 },
}

/// The first line of the kept state.
pub fn kept_line(base: &str, reason: &str, offset: u32) -> String {
    format!(
        "storage: cannot mount {base} ({reason}), the partition holds data (at 0x{offset:x}): kept, not formatted"
    )
}

/// The line repeated every minute in the kept state: the way out.
pub fn way_out_line() -> &'static str {
    "storage: kept unreadable; to recover: sh scripts/box.sh backup --out <folder>, then sh scripts/box.sh flash --image <image> (erases it); without the repository: esptool erase_flash, then write_flash of the release (docs/release.md)"
}

/// Mounts the partition, formatting it only when its data region is blank. `sleep` waits between
/// attempts (the firmware's sleep; a test's no-op).
pub fn decide(
    access: &mut dyn PartitionAccess,
    base: &str,
    sector_size: u32,
    sleep: &mut dyn FnMut(Duration),
) -> Result<MountOutcome, String> {
    let mut reason = String::new();
    for attempt in 1..=MOUNT_ATTEMPTS {
        match access.mount(false) {
            Ok(()) => {
                if attempt > 1 {
                    log::warn!("storage: {base} mounted at attempt {attempt} (earlier: {reason})");
                }
                return Ok(MountOutcome::Mounted);
            }
            Err(e) => {
                reason = e;
                if attempt < MOUNT_ATTEMPTS {
                    sleep(MOUNT_RETRY_WAIT);
                }
            }
        }
    }
    match first_used(access, sector_size) {
        Ok(None) => {
            access
                .mount(true)
                .map_err(|e| format!("storage: cannot mount or format {base}: {e}"))?;
            Ok(MountOutcome::Formatted("blank partition".to_string()))
        }
        Ok(Some(offset)) => Ok(MountOutcome::Kept { reason, offset }),
        Err((offset, e)) => Ok(MountOutcome::Kept {
            reason: format!("{reason}; raw read failed at 0x{offset:x}: {e}"),
            offset,
        }),
    }
}

/// The offset of the first byte of the data region that is not `0xFF`, or `None` when it is
/// blank; a failed read is `Err((offset of the chunk, error))`.
fn first_used(
    access: &mut dyn PartitionAccess,
    sector_size: u32,
) -> Result<Option<u32>, (u32, String)> {
    let end = data_region(access.size(), sector_size);
    let mut buf = vec![0u8; READ_CHUNK];
    let mut offset = 0u32;
    while offset < end {
        let len = ((end - offset) as usize).min(READ_CHUNK);
        let chunk = &mut buf[..len];
        access.read(offset, chunk).map_err(|e| (offset, e))?;
        if let Some(at) = chunk.iter().position(|b| *b != 0xFF) {
            return Ok(Some(offset + at as u32));
        }
        offset += len as u32;
    }
    Ok(None)
}
