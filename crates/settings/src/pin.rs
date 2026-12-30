//! Changing the PIN through the phoneos-pin service (RFC-0005).

/// How a PIN change ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    /// Changed.
    Done,
    /// The current PIN was wrong.
    Wrong,
    /// The new PIN breaks a rule.
    Weak,
    /// Too many wrong tries: wait this many seconds.
    Wait(u64),
    /// Anything else (no service, not allowed, saving failed).
    Failed,
}

/// The outcome for a D-Bus error name and its message.
pub fn outcome_for(name: &str, message: &str) -> Outcome {
    match name.strip_prefix("org.phoneos.Pin1.Error.") {
        Some("WrongPin") => Outcome::Wrong,
        Some("TooWeak") => Outcome::Weak,
        Some("TooManyTries") => Outcome::Wait(message.trim().parse().unwrap_or(30)),
        _ => Outcome::Failed,
    }
}

/// Ask the service to change the PIN (synchronous: call from the Qt thread).
pub fn change(current: &str, new: &str) -> Outcome {
    let result: zbus::Result<()> = zbus::block_on(async {
        let conn = zbus::Connection::system().await?;
        let p = zbus::Proxy::new(
            &conn,
            "org.phoneos.Pin1",
            "/org/phoneos/Pin1",
            "org.phoneos.Pin1",
        )
        .await?;
        p.call_method("ChangePin", &(current, new)).await?;
        Ok(())
    });
    match result {
        Ok(()) => Outcome::Done,
        Err(zbus::Error::MethodError(name, msg, _)) => {
            outcome_for(name.as_str(), msg.as_deref().unwrap_or(""))
        }
        Err(e) => {
            tracing::warn!("PIN service: {e}");
            Outcome::Failed
        }
    }
}

/// Demo mode: the current PIN is 1357, and the same rules apply roughly.
pub fn change_demo(current: &str, new: &str) -> Outcome {
    if current != "1357" {
        Outcome::Wrong
    } else if new.chars().count() < 4 || new == current {
        Outcome::Weak
    } else {
        Outcome::Done
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn error_names_map_to_outcomes() {
        assert_eq!(
            outcome_for("org.phoneos.Pin1.Error.WrongPin", "x"),
            Outcome::Wrong
        );
        assert_eq!(
            outcome_for("org.phoneos.Pin1.Error.TooWeak", "Run"),
            Outcome::Weak
        );
        assert_eq!(
            outcome_for("org.phoneos.Pin1.Error.TooManyTries", "120"),
            Outcome::Wait(120)
        );
        assert_eq!(
            outcome_for("org.phoneos.Pin1.Error.NotAllowed", ""),
            Outcome::Failed
        );
        assert_eq!(
            outcome_for("org.freedesktop.DBus.Error.ServiceUnknown", ""),
            Outcome::Failed
        );
    }
}
