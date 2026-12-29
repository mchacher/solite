//! The flags' check of the image QEMU runs (feature `sim`): the NVS partition is opened and each
//! flag set and read back through `flags.rs`, the box's own code, on a blank partition. The open
//! runs on its own thread, the writes on a thread of 4 KB as the box's `marker` thread has; both
//! log their unused stack (`job_thread`). The line `flags check: ok, internal <before> -> <after>
//! bytes free, <used> used` is read by `scripts/qemu.sh`.

use solite_core::flags::{Flag, Flags, put};

use crate::job_thread::{self, StackPlace};

/// The open's stack (the box opens from its engine thread, of 24 KB).
const OPEN_STACK_BYTES: usize = 8 * 1024;
/// The `marker` thread's stack on the box.
const WRITE_STACK_BYTES: usize = 4 * 1024;

fn round_trip(flags: &dyn Flags) -> Result<(), String> {
    for flag in [Flag::Booting, Flag::Home, Flag::Lost] {
        for on in [true, false] {
            put(flags, flag, on)?;
            if flags.get(flag)? != on {
                return Err(format!("{flag:?}: {on} was not read back"));
            }
        }
    }
    Ok(())
}

/// Runs the check and logs its line.
pub fn run() {
    let opened = job_thread::run(
        c"flags-open",
        OPEN_STACK_BYTES,
        StackPlace::Internal,
        || {
            let before = crate::memory::read().internal_free;
            let flags = crate::flags::flags();
            // The first read says whether the open worked.
            let read = flags.get(Flag::Booting);
            let after = crate::memory::read().internal_free;
            read.map(|_| (flags, before, after))
        },
    );
    let (flags, before, after) = match opened {
        Ok(Some(Ok(opened))) => opened,
        Ok(Some(Err(e))) | Err(e) => return log::error!("flags check: {e}"),
        Ok(None) => return log::error!("flags check: its thread panicked"),
    };
    let written = job_thread::run(
        c"flags-write",
        WRITE_STACK_BYTES,
        StackPlace::Internal,
        || round_trip(&*flags),
    );
    match written {
        Ok(Some(Ok(()))) => log::info!(
            "flags check: ok, internal {before} -> {after} bytes free, {} used",
            before.saturating_sub(after)
        ),
        Ok(Some(Err(e))) | Err(e) => log::error!("flags check: {e}"),
        Ok(None) => log::error!("flags check: its thread panicked"),
    }
}
