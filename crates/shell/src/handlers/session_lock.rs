//! ext-session-lock-v1: the standard way for a lock screen to lock the
//! screen (lock-screen interface 1.1, RFC-0002).
//!
//! Only the lock screen program the shell started may bind the global (the
//! filter compares the client's process id with the running lock screen's).
//! While the phone is locked and that program shows a lock surface, the
//! shell draws only the lock surface and sends it all input.
//! `unlock_and_destroy` unlocks; the program dying without it keeps the
//! phone locked and the shell starts the lock screen again.

use smithay::delegate_session_lock;
use smithay::reexports::wayland_server::{protocol::wl_output::WlOutput, Client, DisplayHandle};
use smithay::wayland::session_lock::{
    LockSurface, SessionLockHandler, SessionLockManagerState, SessionLocker,
};
use std::sync::atomic::{AtomicI32, Ordering};
use std::sync::Arc;

use crate::state::ShellState;

/// Make the ext-session-lock global, visible only to the process whose id
/// is in `lock_pid` (the running lock screen program).
pub fn offer(dh: &DisplayHandle, lock_pid: Arc<AtomicI32>) -> SessionLockManagerState {
    SessionLockManagerState::new::<ShellState, _>(dh, move |client: &Client| {
        // The process id read when the client connected: asking the display
        // here would deadlock (filters run while it is busy).
        let want = lock_pid.load(Ordering::SeqCst);
        want != 0
            && client
                .get_data::<crate::state::ClientState>()
                .and_then(|d| d.pid.get())
                .is_some_and(|&pid| pid == want)
    })
}

impl SessionLockHandler for ShellState {
    fn lock_state(&mut self) -> &mut SessionLockManagerState {
        self.session_lock
            .as_mut()
            .expect("session lock global exists before clients can bind it")
    }

    fn lock(&mut self, confirmation: SessionLocker) {
        // The phone is already locked whenever the lock screen runs, and
        // while locked only the lock screen is drawn: confirm right away.
        if self.lock.is_locked() {
            tracing::info!("lock screen locked the session (ext-session-lock)");
            confirmation.lock();
        } else {
            // Dropping the locker tells the client locking failed.
            tracing::warn!("session lock asked for while unlocked; refused");
        }
    }

    fn unlock(&mut self) {
        let event = self.lock.unlocked_by_protocol();
        self.lock_surface = None;
        self.after_lock_event(event);
    }

    fn new_surface(&mut self, surface: LockSurface, _output: WlOutput) {
        if let Some((w, h)) = self.screen_size() {
            surface.with_pending_state(|s| {
                s.size = Some((w.max(1) as u32, h.max(1) as u32).into());
            });
        }
        // Smithay sends the first configure after this returns.
        self.lock_surface = Some(surface);
        self.raise_lock();
    }
}

delegate_session_lock!(ShellState);
