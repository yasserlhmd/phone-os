//! A/B updates in plain words: the phone has two copies of the system, slot A
//! and slot B. It runs from one while the update is written to the other. On
//! the next boot it tries the new slot a few times. If the new system never
//! reports that it started fine, the bootloader goes back to the old slot.
//!
//! This crate holds the decision logic. The part that talks to the real
//! bootloader (on Qualcomm phones, `qbootctl`) sits behind [`BootControl`], so
//! the logic can be tested without a phone.

use std::fmt;

/// How many times the bootloader tries a new slot before giving up on it.
pub const BOOT_TRIES: u8 = 3;

/// One of the two system copies.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Slot {
    /// Slot A.
    A,
    /// Slot B.
    B,
}

impl Slot {
    /// The other slot.
    pub fn other(self) -> Slot {
        match self {
            Slot::A => Slot::B,
            Slot::B => Slot::A,
        }
    }
}

impl fmt::Display for Slot {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Slot::A => "a",
            Slot::B => "b",
        })
    }
}

/// What the bootloader knows about one slot.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SlotInfo {
    /// The slot holds a system that may be booted.
    pub bootable: bool,
    /// The system in this slot has reported a good start.
    pub successful: bool,
    /// Boot attempts left before the bootloader gives up on it.
    pub tries_left: u8,
}

/// The interface to the real bootloader.
pub trait BootControl {
    /// The slot we are running from now.
    fn current(&self) -> Slot;
    /// The slot the bootloader will start next time.
    fn next_boot(&self) -> Slot;
    /// Read what the bootloader knows about a slot.
    fn info(&self, slot: Slot) -> SlotInfo;
    /// Make `slot` the one to boot next, with a fresh try counter.
    fn set_active(&mut self, slot: Slot, tries: u8) -> Result<(), Error>;
    /// Mark a slot unbootable (for example while writing to it).
    fn set_unbootable(&mut self, slot: Slot) -> Result<(), Error>;
    /// Mark the current slot as having started fine.
    fn mark_successful(&mut self) -> Result<(), Error>;
}

/// Errors from the updater.
#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum Error {
    /// The bootloader refused a command.
    #[error("bootloader error: {0}")]
    Bootloader(String),
    /// An update was started while another is waiting for a reboot.
    #[error("an update to slot {0} is already waiting for a reboot")]
    AlreadyPending(Slot),
    /// We tried to commit without having started an update.
    #[error("no update in progress")]
    NotStarted,
    /// The running system has not been confirmed good, so we must not overwrite the other slot.
    #[error("current slot {0} is not yet marked successful; refusing to overwrite the fallback")]
    CurrentNotConfirmed(Slot),
}

/// What the system should do right after it boots.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BootCheck {
    /// Normal boot of an already-good system.
    Normal,
    /// First boot(s) of a new update: run health checks, then call `confirm`.
    TrialBoot {
        /// Tries left after this one.
        tries_left: u8,
    },
    /// The new update failed and we are back on the old slot.
    RolledBack {
        /// The slot that failed.
        failed: Slot,
    },
}

/// Drives an update through its steps.
pub struct Updater<B: BootControl> {
    boot: B,
    writing: Option<Slot>,
}

impl<B: BootControl> Updater<B> {
    /// Wrap a bootloader backend.
    pub fn new(boot: B) -> Self {
        Self {
            boot,
            writing: None,
        }
    }

    /// Access the backend.
    pub fn backend(&self) -> &B {
        &self.boot
    }

    /// Step 1: pick the spare slot and mark it unbootable while we write it.
    pub fn begin(&mut self) -> Result<Slot, Error> {
        let cur = self.boot.current();
        if !self.boot.info(cur).successful {
            return Err(Error::CurrentNotConfirmed(cur));
        }
        if self.boot.next_boot() != cur {
            return Err(Error::AlreadyPending(self.boot.next_boot()));
        }
        let target = cur.other();
        self.boot.set_unbootable(target)?;
        self.writing = Some(target);
        Ok(target)
    }

    /// Step 2 (after the image is written and verified): boot the new slot next time.
    pub fn commit(&mut self) -> Result<Slot, Error> {
        let target = self.writing.take().ok_or(Error::NotStarted)?;
        self.boot.set_active(target, BOOT_TRIES)?;
        Ok(target)
    }

    /// Cancel an update that is being written.
    pub fn abort(&mut self) {
        self.writing = None;
    }

    /// Call early in every boot to learn whether this is a trial or a rollback.
    pub fn check_boot(&self) -> BootCheck {
        let cur = self.boot.current();
        let info = self.boot.info(cur);
        if info.successful {
            let other = cur.other();
            let o = self.boot.info(other);
            if !o.successful && o.bootable && o.tries_left == 0 {
                return BootCheck::RolledBack { failed: other };
            }
            BootCheck::Normal
        } else {
            BootCheck::TrialBoot {
                tries_left: info.tries_left,
            }
        }
    }

    /// Step 3 (on the new system, after health checks pass): keep this slot.
    pub fn confirm(&mut self) -> Result<(), Error> {
        self.boot.mark_successful()
    }
}

/// An in-memory bootloader that behaves like the real one. Used in tests and
/// on the virtual phone.
#[derive(Debug, Clone)]
pub struct FakeBoot {
    current: Slot,
    next: Slot,
    slots: [SlotInfo; 2],
}

impl FakeBoot {
    /// A fresh phone running a good system from slot A.
    pub fn new() -> Self {
        let good = SlotInfo {
            bootable: true,
            successful: true,
            tries_left: BOOT_TRIES,
        };
        Self {
            current: Slot::A,
            next: Slot::A,
            slots: [good, good],
        }
    }

    fn idx(s: Slot) -> usize {
        match s {
            Slot::A => 0,
            Slot::B => 1,
        }
    }

    /// Simulate a reboot, with the bootloader's fallback rule.
    pub fn reboot(&mut self) {
        let n = Self::idx(self.next);
        let s = &mut self.slots[n];
        if s.bootable && (s.successful || s.tries_left > 0) {
            if !s.successful {
                s.tries_left -= 1;
            }
            self.current = self.next;
        } else {
            self.next = self.next.other();
            self.current = self.next;
        }
    }
}

impl Default for FakeBoot {
    fn default() -> Self {
        Self::new()
    }
}

impl BootControl for FakeBoot {
    fn current(&self) -> Slot {
        self.current
    }
    fn next_boot(&self) -> Slot {
        self.next
    }
    fn info(&self, slot: Slot) -> SlotInfo {
        self.slots[Self::idx(slot)]
    }
    fn set_active(&mut self, slot: Slot, tries: u8) -> Result<(), Error> {
        self.slots[Self::idx(slot)] = SlotInfo {
            bootable: true,
            successful: false,
            tries_left: tries,
        };
        self.next = slot;
        Ok(())
    }
    fn set_unbootable(&mut self, slot: Slot) -> Result<(), Error> {
        let s = &mut self.slots[Self::idx(slot)];
        s.bootable = false;
        s.successful = false;
        Ok(())
    }
    fn mark_successful(&mut self) -> Result<(), Error> {
        let s = &mut self.slots[Self::idx(self.current)];
        s.successful = true;
        s.tries_left = BOOT_TRIES;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn happy_path_switches_slot() {
        let mut u = Updater::new(FakeBoot::new());
        assert_eq!(u.begin(), Ok(Slot::B));
        assert_eq!(u.commit(), Ok(Slot::B));
        u.boot.reboot();
        assert_eq!(u.boot.current(), Slot::B);
        assert_eq!(u.check_boot(), BootCheck::TrialBoot { tries_left: 2 });
        u.confirm().unwrap();
        assert_eq!(u.check_boot(), BootCheck::Normal);
        u.boot.reboot();
        assert_eq!(u.boot.current(), Slot::B);
    }

    #[test]
    fn failed_update_rolls_back_after_tries() {
        let mut u = Updater::new(FakeBoot::new());
        u.begin().unwrap();
        u.commit().unwrap();
        for _ in 0..BOOT_TRIES {
            u.boot.reboot();
            assert_eq!(u.boot.current(), Slot::B);
            // never confirms: health checks failed
        }
        u.boot.reboot();
        assert_eq!(u.boot.current(), Slot::A);
        assert_eq!(u.check_boot(), BootCheck::RolledBack { failed: Slot::B });
    }

    #[test]
    fn refuses_to_overwrite_fallback_before_confirm() {
        let mut u = Updater::new(FakeBoot::new());
        u.begin().unwrap();
        u.commit().unwrap();
        u.boot.reboot();
        // On the trial system, a second update must wait for confirm.
        assert_eq!(u.begin(), Err(Error::CurrentNotConfirmed(Slot::B)));
    }

    #[test]
    fn refuses_double_update_and_commit_without_begin() {
        let mut u = Updater::new(FakeBoot::new());
        assert_eq!(u.commit(), Err(Error::NotStarted));
        u.begin().unwrap();
        u.commit().unwrap();
        assert_eq!(u.begin(), Err(Error::AlreadyPending(Slot::B)));
    }

    #[test]
    fn abort_leaves_current_slot_booting() {
        let mut u = Updater::new(FakeBoot::new());
        u.begin().unwrap();
        u.abort();
        assert_eq!(u.commit(), Err(Error::NotStarted));
        u.boot.reboot();
        assert_eq!(u.boot.current(), Slot::A);
        assert_eq!(u.check_boot(), BootCheck::Normal);
    }

    #[test]
    fn slot_names() {
        assert_eq!(Slot::A.to_string(), "a");
        assert_eq!(Slot::B.other(), Slot::A);
    }
}
