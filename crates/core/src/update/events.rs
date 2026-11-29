//! Sowel's `system.update.*` events (spec 065): where the update path says what it does. The
//! hub is set by the home; without one (a test of the update alone) nothing is sent. An event is
//! built only when a client listens (`LiveHub::emit`), so the path costs nothing otherwise.

use std::sync::Mutex;

use crate::devices::lock;
use crate::live::{EngineEvent, LiveHandle, Topic};

/// The hub the update path sends to.
#[derive(Debug, Default)]
pub struct UpdateEvents {
    live: Mutex<Option<LiveHandle>>,
}

impl UpdateEvents {
    /// The hub to send to.
    pub fn set_live(&self, live: LiveHandle) {
        *lock(&self.live) = Some(live);
    }

    fn emit(&self, build: impl FnOnce() -> EngineEvent) {
        let live = lock(&self.live).clone();
        if let Some(live) = live {
            live.emit(Topic::System, build);
        }
    }

    /// A check found a release the box can install.
    pub fn available(&self, current: &str, latest: &str, release_url: Option<&str>) {
        self.emit(|| EngineEvent::UpdateAvailable {
            current: current.to_string(),
            latest: latest.to_string(),
            release_url: release_url.unwrap_or_default().to_string(),
        });
    }

    /// A step of the installation.
    pub fn progress(&self, step: &str, message: String) {
        self.emit(|| EngineEvent::UpdateProgress {
            step: step.to_string(),
            message,
        });
    }

    /// An update attempt failed.
    pub fn error(&self, message: &str) {
        self.emit(|| EngineEvent::UpdateError {
            error: message.to_string(),
            operation: "update".to_string(),
        });
    }
}
