//! The library shared between the window and the network service, with a revision number that
//! goes up on every change so the window can redraw and the app can save.
use crate::library::Library;
use std::sync::Mutex;
use tokio::sync::watch;

/// The library behind a lock, plus a change counter.
pub struct Shared {
    lib: Mutex<Library>,
    rev: watch::Sender<u64>,
}

impl Shared {
    /// Share `lib`.
    pub fn new(lib: Library) -> Self {
        Shared { lib: Mutex::new(lib), rev: watch::channel(0).0 }
    }

    /// Read the library.
    pub fn read<T>(&self, f: impl FnOnce(&Library) -> T) -> T {
        f(&self.lib.lock().unwrap_or_else(|e| e.into_inner()))
    }

    /// Change the library; the revision goes up afterwards.
    pub fn write<T>(&self, f: impl FnOnce(&mut Library) -> T) -> T {
        let out = f(&mut self.lib.lock().unwrap_or_else(|e| e.into_inner()));
        self.rev.send_modify(|r| *r += 1);
        out
    }

    /// The current revision.
    pub fn revision(&self) -> u64 {
        *self.rev.borrow()
    }

    /// Wait for changes.
    pub fn subscribe(&self) -> watch::Receiver<u64> {
        self.rev.subscribe()
    }
}
