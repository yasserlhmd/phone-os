//! The component manager decides which installed component fills each role.
//!
//! Rules (from RFC-0001):
//! - Each role has a default component that we ship. It is always installed.
//! - The user may pick another component, if it provides the role with an
//!   interface version that works on this system.
//! - A picked component that crashes [`CRASH_LIMIT`] times in a row is set
//!   aside and the default takes over until the user re-enables it.
//! - The previous choice is kept, so the user can roll back in one tap.

use phoneos_roles::{InterfaceVersion, Manifest, Role};
use std::collections::BTreeMap;

pub mod load;

/// How many crashes in a row before a component is replaced by the default.
pub const CRASH_LIMIT: u32 = 3;

/// Errors from the component manager.
#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum Error {
    /// No installed component has this id.
    #[error("component `{0}` is not installed")]
    NotInstalled(String),
    /// The component does not provide the role.
    #[error("component `{id}` does not provide role `{role}`")]
    DoesNotProvide {
        /// Component id.
        id: String,
        /// Role asked for.
        role: Role,
    },
    /// The component was built for an interface version this system does not offer.
    #[error("component `{id}` needs {role} interface {needs}, system offers {offers}")]
    Incompatible {
        /// Component id.
        id: String,
        /// Role asked for.
        role: Role,
        /// Version the component was built for.
        needs: InterfaceVersion,
        /// Version the system offers.
        offers: InterfaceVersion,
    },
    /// The system has no interface for this role yet.
    #[error("this system offers no interface for role `{0}`")]
    NoSystemInterface(Role),
    /// There is no default for this role, so nothing can fill it.
    #[error("no default component for role `{0}`")]
    NoDefault(Role),
    /// There is no earlier choice to go back to.
    #[error("nothing to roll back to for role `{0}`")]
    NothingToRollBack(Role),
}

/// What happened after a crash was recorded.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CrashOutcome {
    /// Below the limit; the same component keeps running.
    Restart {
        /// Crashes in a row so far.
        count: u32,
    },
    /// The limit was hit; the default component now fills the role.
    FellBackToDefault {
        /// The component that was set aside.
        disabled: String,
    },
}

#[derive(Debug, Default, Clone)]
struct Slot {
    chosen: Option<String>,
    previous: Option<String>,
    crashes: u32,
    disabled: bool,
}

/// The component manager's state.
#[derive(Debug, Default, Clone)]
pub struct Registry {
    installed: BTreeMap<String, Manifest>,
    system: BTreeMap<Role, InterfaceVersion>,
    defaults: BTreeMap<Role, String>,
    slots: BTreeMap<Role, Slot>,
}

impl Registry {
    /// An empty registry.
    pub fn new() -> Self {
        Self::default()
    }

    /// Declare which interface version the system offers for a role.
    pub fn offer(&mut self, role: Role, version: InterfaceVersion) {
        self.system.insert(role, version);
    }

    /// Record an installed component (replaces one with the same id).
    pub fn install(&mut self, manifest: Manifest) {
        self.installed.insert(manifest.id.clone(), manifest);
    }

    /// All installed components.
    pub fn installed(&self) -> impl Iterator<Item = &Manifest> {
        self.installed.values()
    }

    /// Set the default component for a role. It must be installed and compatible.
    pub fn set_default(&mut self, role: Role, id: &str) -> Result<(), Error> {
        self.check(role, id)?;
        self.defaults.insert(role, id.to_string());
        Ok(())
    }

    /// Components that could fill `role` on this system.
    pub fn candidates(&self, role: Role) -> Vec<&Manifest> {
        self.installed
            .values()
            .filter(|m| self.check(role, &m.id).is_ok())
            .collect()
    }

    fn check(&self, role: Role, id: &str) -> Result<(), Error> {
        let m = self
            .installed
            .get(id)
            .ok_or_else(|| Error::NotInstalled(id.to_string()))?;
        let needs = m.provides_role(role).ok_or_else(|| Error::DoesNotProvide {
            id: id.to_string(),
            role,
        })?;
        let offers = *self
            .system
            .get(&role)
            .ok_or(Error::NoSystemInterface(role))?;
        if needs.works_on(offers) {
            Ok(())
        } else {
            Err(Error::Incompatible {
                id: id.to_string(),
                role,
                needs,
                offers,
            })
        }
    }

    /// The user picks a component for a role.
    pub fn choose(&mut self, role: Role, id: &str) -> Result<(), Error> {
        self.check(role, id)?;
        let current = self.active(role).ok().map(|m| m.id.clone());
        let slot = self.slots.entry(role).or_default();
        slot.previous = current;
        slot.chosen = Some(id.to_string());
        slot.crashes = 0;
        slot.disabled = false;
        Ok(())
    }

    /// Go back to the previous choice for a role.
    pub fn roll_back(&mut self, role: Role) -> Result<(), Error> {
        let prev = self
            .slots
            .get(&role)
            .and_then(|s| s.previous.clone())
            .ok_or(Error::NothingToRollBack(role))?;
        self.choose(role, &prev)
    }

    /// The component currently filling a role.
    pub fn active(&self, role: Role) -> Result<&Manifest, Error> {
        if let Some(slot) = self.slots.get(&role) {
            if let (Some(id), false) = (&slot.chosen, slot.disabled) {
                if self.check(role, id).is_ok() {
                    if let Some(m) = self.installed.get(id) {
                        return Ok(m);
                    }
                }
            }
        }
        let id = self.defaults.get(&role).ok_or(Error::NoDefault(role))?;
        self.installed
            .get(id)
            .ok_or_else(|| Error::NotInstalled(id.clone()))
    }

    /// Record that the active component for a role crashed.
    pub fn record_crash(&mut self, role: Role) -> CrashOutcome {
        let default = self.defaults.get(&role).cloned();
        let slot = self.slots.entry(role).or_default();
        let is_default = slot.disabled || slot.chosen.is_none() || slot.chosen == default;
        slot.crashes += 1;
        if !is_default && slot.crashes >= CRASH_LIMIT {
            slot.disabled = true;
            slot.crashes = 0;
            CrashOutcome::FellBackToDefault {
                disabled: slot.chosen.clone().unwrap_or_default(),
            }
        } else {
            CrashOutcome::Restart {
                count: slot.crashes,
            }
        }
    }

    /// Record that the active component ran fine (resets the crash count).
    pub fn record_healthy(&mut self, role: Role) {
        if let Some(slot) = self.slots.get_mut(&role) {
            slot.crashes = 0;
        }
    }

    /// True if the user's choice for a role was set aside after crashes.
    pub fn is_set_aside(&self, role: Role) -> bool {
        self.slots.get(&role).is_some_and(|s| s.disabled)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn manifest(id: &str, provides: &str) -> Manifest {
        Manifest::from_toml(&format!(
            "id = \"{id}\"\nname = \"{id}\"\nversion = \"1.0.0\"\nprovides = [\"{provides}\"]"
        ))
        .unwrap()
    }

    fn registry() -> Registry {
        let mut r = Registry::new();
        r.offer(Role::Keyboard, InterfaceVersion::new(2, 1));
        r.install(manifest("org.phoneos.keyboard", "role:keyboard@2"));
        r.install(manifest("org.example.swipe", "role:keyboard@2.1"));
        r.install(manifest("org.example.future", "role:keyboard@2.5"));
        r.install(manifest("org.example.old", "role:keyboard@1"));
        r.install(manifest("org.example.shell", "role:phone-shell@1"));
        r.set_default(Role::Keyboard, "org.phoneos.keyboard")
            .unwrap();
        r
    }

    #[test]
    fn default_is_active_until_user_chooses() {
        let mut r = registry();
        assert_eq!(r.active(Role::Keyboard).unwrap().id, "org.phoneos.keyboard");
        r.choose(Role::Keyboard, "org.example.swipe").unwrap();
        assert_eq!(r.active(Role::Keyboard).unwrap().id, "org.example.swipe");
    }

    #[test]
    fn rejects_incompatible_and_wrong_role() {
        let mut r = registry();
        assert!(matches!(
            r.choose(Role::Keyboard, "org.example.future"),
            Err(Error::Incompatible { .. })
        ));
        assert!(matches!(
            r.choose(Role::Keyboard, "org.example.old"),
            Err(Error::Incompatible { .. })
        ));
        assert!(matches!(
            r.choose(Role::Keyboard, "org.example.shell"),
            Err(Error::DoesNotProvide { .. })
        ));
        assert!(matches!(
            r.choose(Role::Keyboard, "nope.nope"),
            Err(Error::NotInstalled(_))
        ));
        assert_eq!(
            r.choose(Role::PhoneShell, "org.example.shell"),
            Err(Error::NoSystemInterface(Role::PhoneShell))
        );
    }

    #[test]
    fn candidates_lists_only_compatible() {
        let r = registry();
        let ids: Vec<_> = r
            .candidates(Role::Keyboard)
            .iter()
            .map(|m| m.id.as_str())
            .collect();
        assert_eq!(ids, ["org.example.swipe", "org.phoneos.keyboard"]);
    }

    #[test]
    fn three_crashes_fall_back_to_default() {
        let mut r = registry();
        r.choose(Role::Keyboard, "org.example.swipe").unwrap();
        assert_eq!(
            r.record_crash(Role::Keyboard),
            CrashOutcome::Restart { count: 1 }
        );
        assert_eq!(
            r.record_crash(Role::Keyboard),
            CrashOutcome::Restart { count: 2 }
        );
        assert_eq!(
            r.record_crash(Role::Keyboard),
            CrashOutcome::FellBackToDefault {
                disabled: "org.example.swipe".into()
            }
        );
        assert!(r.is_set_aside(Role::Keyboard));
        assert_eq!(r.active(Role::Keyboard).unwrap().id, "org.phoneos.keyboard");
        // Re-enabling by choosing again clears the flag.
        r.choose(Role::Keyboard, "org.example.swipe").unwrap();
        assert!(!r.is_set_aside(Role::Keyboard));
    }

    #[test]
    fn healthy_run_resets_crash_count() {
        let mut r = registry();
        r.choose(Role::Keyboard, "org.example.swipe").unwrap();
        r.record_crash(Role::Keyboard);
        r.record_crash(Role::Keyboard);
        r.record_healthy(Role::Keyboard);
        assert_eq!(
            r.record_crash(Role::Keyboard),
            CrashOutcome::Restart { count: 1 }
        );
        assert!(!r.is_set_aside(Role::Keyboard));
    }

    #[test]
    fn default_is_never_set_aside() {
        let mut r = registry();
        for _ in 0..10 {
            assert!(matches!(
                r.record_crash(Role::Keyboard),
                CrashOutcome::Restart { .. }
            ));
        }
        assert_eq!(r.active(Role::Keyboard).unwrap().id, "org.phoneos.keyboard");
    }

    #[test]
    fn roll_back_returns_to_previous_choice() {
        let mut r = registry();
        assert_eq!(
            r.roll_back(Role::Keyboard),
            Err(Error::NothingToRollBack(Role::Keyboard))
        );
        r.choose(Role::Keyboard, "org.example.swipe").unwrap();
        r.roll_back(Role::Keyboard).unwrap();
        assert_eq!(r.active(Role::Keyboard).unwrap().id, "org.phoneos.keyboard");
        r.roll_back(Role::Keyboard).unwrap();
        assert_eq!(r.active(Role::Keyboard).unwrap().id, "org.example.swipe");
    }
}
