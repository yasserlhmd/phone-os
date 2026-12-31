//! Swappable parts (RFC-0006): which installed component fills each role.
//! Settings reads the manifests and choices itself (everyone may read
//! them); saving goes through the phoneos-pin root helper.

use phoneos_compd::load::{self, Paths};
use phoneos_roles::{Manifest, Role};

use crate::pin::{outcome_for, Outcome};

/// One role that has more than one component to pick from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RoleChoice {
    /// The role.
    pub role: Role,
    /// Changing it needs the PIN (the role sees secrets).
    pub secret: bool,
    /// The component in use now.
    pub current: String,
    /// What can be picked: (id, name).
    pub choices: Vec<(String, String)>,
}

/// The roles that offer a choice, from installed manifests and the
/// defaults and choices files. A choice naming something not installed
/// falls back to the default, like the shell does.
pub fn options(
    manifests: &[Manifest],
    defaults: &std::collections::BTreeMap<Role, String>,
    chosen: &std::collections::BTreeMap<Role, String>,
) -> Vec<RoleChoice> {
    let mut out = Vec::new();
    for role in Role::ALL {
        let choices: Vec<(String, String)> = manifests
            .iter()
            .filter(|m| m.provides_role(role).is_some())
            .map(|m| (m.id.clone(), m.name.clone()))
            .collect();
        if choices.len() < 2 {
            continue;
        }
        let installed = |id: &String| choices.iter().any(|(c, _)| c == id);
        let current = chosen
            .get(&role)
            .filter(|id| installed(id))
            .or_else(|| defaults.get(&role).filter(|id| installed(id)))
            .cloned()
            .unwrap_or_else(|| choices[0].0.clone());
        out.push(RoleChoice {
            role,
            secret: role.sees_secrets(),
            current,
            choices,
        });
    }
    out
}

/// Read the real system files (only trusting root's, like the shell).
pub fn read_system() -> Vec<RoleChoice> {
    let p = Paths::system();
    let (manifests, _) = load::load_manifests(&p.components, true);
    let (defaults, _) = load::read_roles(&p.defaults, true).unwrap_or_default();
    let (_, chosen) = load::read_roles(&p.chosen, true).unwrap_or_default();
    options(&manifests, &defaults, &chosen)
}

/// Demo mode: our lock screen and swaylock.
pub fn demo() -> Vec<RoleChoice> {
    vec![RoleChoice {
        role: Role::LockScreen,
        secret: true,
        current: "org.phoneos.lockscreen".into(),
        choices: vec![
            (
                "org.phoneos.lockscreen".into(),
                "phone-os lock screen".into(),
            ),
            ("org.swaywm.swaylock".into(), "swaylock".into()),
        ],
    }]
}

/// As JSON for QML: `[{role, secret, current, choices: [{id, name}]}]`.
pub fn json(rows: &[RoleChoice]) -> String {
    let v: Vec<serde_json::Value> = rows
        .iter()
        .map(|r| {
            serde_json::json!({
                "role": r.role.id(),
                "secret": r.secret,
                "current": r.current,
                "choices": r.choices.iter().map(|(id, name)| serde_json::json!({"id": id, "name": name})).collect::<Vec<_>>(),
            })
        })
        .collect();
    serde_json::Value::Array(v).to_string()
}

/// Ask the helper to save a choice (synchronous: call from the Qt thread).
pub fn choose(role: &str, component: &str, pin: &str) -> Outcome {
    let result: zbus::Result<()> = zbus::block_on(async {
        let conn = zbus::Connection::system().await?;
        let p = zbus::Proxy::new(
            &conn,
            "org.phoneos.Pin1",
            "/org/phoneos/Parts1",
            "org.phoneos.Parts1",
        )
        .await?;
        p.call_method("Choose", &(role, component, pin)).await?;
        Ok(())
    });
    match result {
        Ok(()) => Outcome::Done,
        Err(zbus::Error::MethodError(name, msg, _)) => {
            outcome_for(name.as_str(), msg.as_deref().unwrap_or(""))
        }
        Err(e) => {
            tracing::warn!("parts helper: {e}");
            Outcome::Failed
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    fn manifest(id: &str, role: &str) -> Manifest {
        Manifest::from_toml(&format!(
            "id = \"{id}\"\nname = \"{id} name\"\nversion = \"1\"\nprovides = [\"role:{role}@1.0\"]\n"
        ))
        .expect("manifest")
    }

    #[test]
    fn only_roles_with_a_choice_are_listed() {
        let m = [
            manifest("org.phoneos.lockscreen", "lock-screen"),
            manifest("org.swaywm.swaylock", "lock-screen"),
            manifest("org.phoneos.keyboard", "keyboard"),
        ];
        let defaults = BTreeMap::from([(Role::LockScreen, "org.phoneos.lockscreen".to_string())]);
        let rows = options(&m, &defaults, &BTreeMap::new());
        assert_eq!(rows.len(), 1, "one keyboard is no choice");
        assert_eq!(rows[0].role, Role::LockScreen);
        assert!(rows[0].secret);
        assert_eq!(rows[0].current, "org.phoneos.lockscreen");
        assert_eq!(rows[0].choices.len(), 2);
    }

    #[test]
    fn the_choice_wins_unless_it_is_not_installed() {
        let m = [
            manifest("org.phoneos.lockscreen", "lock-screen"),
            manifest("org.swaywm.swaylock", "lock-screen"),
        ];
        let defaults = BTreeMap::from([(Role::LockScreen, "org.phoneos.lockscreen".to_string())]);
        let picked = BTreeMap::from([(Role::LockScreen, "org.swaywm.swaylock".to_string())]);
        assert_eq!(
            options(&m, &defaults, &picked)[0].current,
            "org.swaywm.swaylock"
        );
        let gone = BTreeMap::from([(Role::LockScreen, "org.example.gone".to_string())]);
        assert_eq!(
            options(&m, &defaults, &gone)[0].current,
            "org.phoneos.lockscreen"
        );
    }

    #[test]
    fn json_has_what_qml_reads() {
        let v: serde_json::Value = serde_json::from_str(&json(&demo())).expect("json");
        assert_eq!(v[0]["role"], "lock-screen");
        assert_eq!(v[0]["secret"], true);
        assert_eq!(v[0]["choices"][1]["id"], "org.swaywm.swaylock");
    }
}
