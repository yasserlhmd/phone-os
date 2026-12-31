//! phoneos-pin: the Settings app's root helper on the system bus, name
//! `org.phoneos.Pin1`. It changes the calling user's own PIN after checking
//! the current one (`ChangePin`, RFC-0005), and picks which installed
//! component fills a role (`org.phoneos.Parts1.Choose`, RFC-0006).
//!
//! The PIN is the user's Linux password (the lock screen checks it with
//! PAM). The caller is known from the bus, never from the arguments, so a
//! caller can only change their own PIN, and only with the current one.

pub mod guard;
pub mod pam;
pub mod parts;
pub mod rules;

use std::collections::HashMap;
use std::io::Write;
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use guard::Guard;

/// Well-known bus name.
pub const BUS_NAME: &str = "org.phoneos.Pin1";
/// Object path.
pub const PATH: &str = "/org/phoneos/Pin1";
/// Accounts below this uid (root, system users) are never changed.
pub const FIRST_PERSON_UID: u32 = 1000;
/// Extra delay after every wrong current PIN.
pub(crate) const WRONG_DELAY: Duration = Duration::from_secs(1);

/// Errors callers see, with fixed names the Settings app turns into words.
#[derive(Debug, zbus::DBusError)]
#[zbus(prefix = "org.phoneos.Pin1.Error")]
pub enum PinError {
    /// A D-Bus problem.
    #[zbus(error)]
    ZBus(zbus::Error),
    /// The current PIN is not right.
    WrongPin(String),
    /// The new PIN breaks a rule (the text says which).
    TooWeak(String),
    /// Too many wrong tries: wait (the text says how many seconds).
    TooManyTries(String),
    /// This caller may not change a PIN here (root or a system account).
    NotAllowed(String),
    /// Saving failed.
    Failed(String),
    /// No such role, or no such installed component for it (RFC-0006).
    NotFound(String),
}

/// What changes the PIN in the end. The real one runs `chpasswd`; tests
/// pass their own.
pub type Setter = Box<dyn Fn(&str, &str) -> Result<(), String> + Send + Sync>;
/// What checks the current PIN. The real one asks PAM.
pub type Checker = parts::SharedChecker;

/// The service object.
pub struct Pin {
    guards: Arc<Mutex<HashMap<u32, Guard>>>,
    last_use: Arc<Mutex<Instant>>,
    check: Checker,
    set: Setter,
}

/// Save a new PIN with shadow's `chpasswd` (SHA-512 hash).
pub fn set_with_chpasswd(user: &str, pin: &str) -> Result<(), String> {
    let mut child = Command::new("chpasswd")
        .args(["-c", "SHA512"])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("chpasswd: {e}"))?;
    if let Some(mut stdin) = child.stdin.take() {
        writeln!(stdin, "{user}:{pin}").map_err(|e| format!("chpasswd: {e}"))?;
    }
    let out = child
        .wait_with_output()
        .map_err(|e| format!("chpasswd: {e}"))?;
    if out.status.success() {
        Ok(())
    } else {
        Err(format!(
            "chpasswd failed: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        ))
    }
}

impl Pin {
    /// The real service: PAM to check, chpasswd to save.
    pub fn new() -> Self {
        Self::with(
            std::sync::Arc::new(|user: &str, pin: &str| pam::check(pam::SERVICE, user, pin)),
            Box::new(set_with_chpasswd),
        )
    }

    /// With other check and save steps (for tests).
    pub fn with(check: Checker, set: Setter) -> Self {
        Pin {
            guards: Arc::new(Mutex::new(HashMap::new())),
            last_use: Arc::new(Mutex::new(Instant::now())),
            check,
            set,
        }
    }

    /// The parts interface (RFC-0006), sharing this service's wrong-PIN
    /// count and PIN check.
    pub fn parts(&self, paths: parts::PartsPaths) -> parts::Parts {
        parts::Parts {
            guards: self.guards.clone(),
            last_use: self.last_use.clone(),
            check: self.check.clone(),
            paths,
            user_of: pam::user_name,
        }
    }

    /// A handle the main loop keeps to decide when to exit.
    pub fn watch(&self) -> Watch {
        Watch {
            guards: self.guards.clone(),
            last_use: self.last_use.clone(),
        }
    }

    /// The whole decision, without D-Bus: may `uid` change their PIN from
    /// `current` to `new`?
    pub fn change(&self, uid: u32, current: &str, new: &str) -> Result<(), PinError> {
        *lock(&self.last_use) = Instant::now();
        if uid < FIRST_PERSON_UID {
            return Err(PinError::NotAllowed("not for system accounts".into()));
        }
        let user =
            pam::user_name(uid).ok_or_else(|| PinError::NotAllowed("unknown account".into()))?;
        if let Err(wait) = lock(&self.guards)
            .entry(uid)
            .or_default()
            .may_try(Instant::now())
        {
            return Err(PinError::TooManyTries(wait.as_secs().max(1).to_string()));
        }
        let current_digits = rules::normalize(current).unwrap_or_else(|| current.to_string());
        if !(self.check)(&user, &current_digits) {
            lock(&self.guards)
                .entry(uid)
                .or_default()
                .failed(Instant::now());
            tracing::warn!(uid, "wrong current PIN");
            std::thread::sleep(WRONG_DELAY);
            return Err(PinError::WrongPin("the current PIN is not right".into()));
        }
        lock(&self.guards).entry(uid).or_default().succeeded();
        let new = rules::check_new(&current_digits, new)
            .map_err(|w| PinError::TooWeak(format!("{w:?}")))?;
        (self.set)(&user, &new).map_err(|e| {
            tracing::error!(uid, "could not save the new PIN: {e}");
            PinError::Failed("could not save the new PIN".into())
        })?;
        tracing::info!(uid, "PIN changed");
        Ok(())
    }
}

/// Tells the main loop whether the service may exit.
pub struct Watch {
    guards: Arc<Mutex<HashMap<u32, Guard>>>,
    last_use: Arc<Mutex<Instant>>,
}

impl Watch {
    /// How long since the last call.
    pub fn idle_for(&self) -> Duration {
        lock(&self.last_use).elapsed()
    }

    /// True while some caller has to wait (so the service stays up and
    /// keeps the count).
    pub fn waiting(&self) -> bool {
        let now = Instant::now();
        lock(&self.guards).values().any(|g| g.may_try(now).is_err())
    }
}

impl Default for Pin {
    fn default() -> Self {
        Self::new()
    }
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|p| p.into_inner())
}

#[zbus::interface(name = "org.phoneos.Pin1")]
impl Pin {
    /// Change the caller's own PIN.
    async fn change_pin(
        &self,
        #[zbus(header)] header: zbus::message::Header<'_>,
        #[zbus(connection)] conn: &zbus::Connection,
        current: &str,
        new: &str,
    ) -> Result<(), PinError> {
        let uid = caller_uid(&header, conn).await?;
        self.change(uid, current, new)
    }
}

/// The calling account, from the bus (never from the arguments).
pub(crate) async fn caller_uid(
    header: &zbus::message::Header<'_>,
    conn: &zbus::Connection,
) -> Result<u32, PinError> {
    let sender = header
        .sender()
        .ok_or_else(|| PinError::NotAllowed("no sender".into()))?
        .to_owned();
    let bus = zbus::fdo::DBusProxy::new(conn).await?;
    bus.get_connection_unix_user(sender.into())
        .await
        .map_err(|e| PinError::NotAllowed(format!("unknown caller: {e}")))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn uid_with_name() -> Option<u32> {
        // A uid >= 1000 that exists here, else skip (CI containers often
        // have only root).
        (1000..65534).find(|&u| pam::user_name(u).is_some())
    }

    #[test]
    fn system_accounts_are_refused() {
        let pin = Pin::with(
            std::sync::Arc::new(|_: &str, _: &str| true),
            Box::new(|_, _| Ok(())),
        );
        assert!(matches!(
            pin.change(0, "1357", "2468"),
            Err(PinError::NotAllowed(_))
        ));
    }

    #[test]
    fn checks_current_then_rules_then_saves() {
        let Some(uid) = uid_with_name() else {
            eprintln!("no account with uid >= 1000 here: skipped");
            return;
        };
        let saved = Arc::new(Mutex::new(None::<String>));
        let s = saved.clone();
        let pin = Pin::with(
            std::sync::Arc::new(|_: &str, cur: &str| cur == "1357"),
            Box::new(move |_, new| {
                *lock(&s) = Some(new.to_string());
                Ok(())
            }),
        );
        assert!(matches!(
            pin.change(uid, "0000", "2468"),
            Err(PinError::WrongPin(_))
        ));
        assert!(matches!(
            pin.change(uid, "١٣٥٧", "1111"),
            Err(PinError::TooWeak(_))
        ));
        assert!(matches!(
            pin.change(uid, "1357", "1357"),
            Err(PinError::TooWeak(_))
        ));
        assert!(pin.change(uid, "1357", "٢٤٦٨").is_ok());
        assert_eq!(lock(&saved).as_deref(), Some("2468"));
    }
}
