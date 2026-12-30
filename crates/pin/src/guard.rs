//! Slows down PIN guessing: after every 5 wrong PINs in a row the lock
//! screen refuses to check for a while (30 s, then 1, 2, 4 ... minutes, at
//! most 15). A right PIN resets it.

use std::time::{Duration, Instant};

/// Wrong PINs allowed before a wait.
pub const FREE_TRIES: u32 = 5;
const FIRST_WAIT: Duration = Duration::from_secs(30);
const LONGEST_WAIT: Duration = Duration::from_secs(15 * 60);

/// Counts wrong PINs and says when the next try is allowed.
#[derive(Debug, Default)]
pub struct Guard {
    failures: u32,
    wait_until: Option<Instant>,
}

impl Guard {
    /// Ok when a PIN may be checked now, else how long to wait.
    pub fn may_try(&self, now: Instant) -> Result<(), Duration> {
        match self.wait_until {
            Some(t) if t > now => Err(t - now),
            _ => Ok(()),
        }
    }

    /// A wrong PIN was entered.
    pub fn failed(&mut self, now: Instant) {
        self.failures += 1;
        if self.failures.is_multiple_of(FREE_TRIES) {
            let round = self.failures / FREE_TRIES - 1; // 0, 1, 2 ...
            let wait = FIRST_WAIT
                .checked_mul(1u32 << round.min(10))
                .unwrap_or(LONGEST_WAIT)
                .min(LONGEST_WAIT);
            self.wait_until = Some(now + wait);
        }
    }

    /// The right PIN was entered.
    pub fn succeeded(&mut self) {
        *self = Guard::default();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn five_free_tries_then_waits_that_grow() {
        let t0 = Instant::now();
        let mut g = Guard::default();
        for _ in 0..4 {
            g.failed(t0);
            assert!(g.may_try(t0).is_ok());
        }
        g.failed(t0);
        assert_eq!(g.may_try(t0), Err(FIRST_WAIT));
        let t1 = t0 + FIRST_WAIT;
        assert!(g.may_try(t1).is_ok());
        for _ in 0..5 {
            g.failed(t1);
        }
        assert_eq!(g.may_try(t1), Err(FIRST_WAIT * 2));
    }

    #[test]
    fn wait_is_capped() {
        let t = Instant::now();
        let mut g = Guard::default();
        for _ in 0..(FREE_TRIES * 20) {
            g.failed(t);
        }
        assert_eq!(g.may_try(t), Err(LONGEST_WAIT));
    }

    #[test]
    fn right_pin_resets() {
        let t = Instant::now();
        let mut g = Guard::default();
        for _ in 0..FREE_TRIES {
            g.failed(t);
        }
        g.succeeded();
        assert!(g.may_try(t).is_ok());
    }
}
