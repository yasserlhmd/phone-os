//! Picking which installed component fills a role (RFC-0006): writes the
//! `[chosen]` table of `/etc/phoneos/roles.toml` for the Settings app.
//!
//! Only components installed in the root-owned components folder can be
//! picked, and roles that see secrets (lock screen, keyboard) need the
//! caller's current PIN, because whoever picks the lock screen can unlock
//! the phone (RFC-0002).

use std::collections::{BTreeMap, HashMap};
use std::io::Write;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Instant;

use phoneos_roles::Role;

use crate::guard::Guard;
use crate::{lock, rules, PinError, FIRST_PERSON_UID, WRONG_DELAY};

/// Object path of the parts interface (on the `org.phoneos.Pin1` name).
pub const PARTS_PATH: &str = "/org/phoneos/Parts1";

/// Checks a PIN for a user. Shared with the PIN change.
pub type SharedChecker = Arc<dyn Fn(&str, &str) -> bool + Send + Sync>;

/// Where the parts live.
#[derive(Debug, Clone)]
pub struct PartsPaths {
    /// Installed component manifests (root-owned).
    pub components: PathBuf,
    /// Defaults file (`[defaults]`).
    pub defaults: PathBuf,
    /// The choices file this writes (`[chosen]`).
    pub chosen: PathBuf,
    /// Ignore files that are not root's. Only tests turn this off.
    pub require_root: bool,
}

impl PartsPaths {
    /// The real system locations (RFC-0002).
    pub fn system() -> Self {
        let p = phoneos_compd::load::Paths::system();
        PartsPaths {
            components: p.components,
            defaults: p.defaults,
            chosen: p.chosen,
            require_root: true,
        }
    }
}

/// The parts service object.
pub struct Parts {
    pub(crate) guards: Arc<Mutex<HashMap<u32, Guard>>>,
    pub(crate) last_use: Arc<Mutex<Instant>>,
    pub(crate) check: SharedChecker,
    pub(crate) paths: PartsPaths,
    /// Finds the account name for a uid (the real one asks the password
    /// database).
    pub(crate) user_of: fn(u32) -> Option<String>,
}

#[derive(serde::Serialize)]
struct ChosenFile<'a> {
    chosen: &'a BTreeMap<String, String>,
}

impl Parts {
    /// The whole decision, without D-Bus: may `uid` pick `component` for
    /// `role`, with `pin` when the role sees secrets?
    pub fn pick(&self, uid: u32, role: &str, component: &str, pin: &str) -> Result<(), PinError> {
        *lock(&self.last_use) = Instant::now();
        if uid < FIRST_PERSON_UID {
            return Err(PinError::NotAllowed("not for system accounts".into()));
        }
        let role: Role = role
            .parse()
            .map_err(|_| PinError::NotFound(format!("no role called {role}")))?;
        let (manifests, _) =
            phoneos_compd::load::load_manifests(&self.paths.components, self.paths.require_root);
        if !manifests
            .iter()
            .any(|m| m.id == component && m.provides_role(role).is_some())
        {
            return Err(PinError::NotFound(format!(
                "{component} is not an installed {role}"
            )));
        }
        if role.sees_secrets() {
            let user = (self.user_of)(uid)
                .ok_or_else(|| PinError::NotAllowed("unknown account".into()))?;
            if let Err(wait) = lock(&self.guards)
                .entry(uid)
                .or_default()
                .may_try(Instant::now())
            {
                return Err(PinError::TooManyTries(wait.as_secs().max(1).to_string()));
            }
            let digits = rules::normalize(pin).unwrap_or_else(|| pin.to_string());
            if !(self.check)(&user, &digits) {
                lock(&self.guards)
                    .entry(uid)
                    .or_default()
                    .failed(Instant::now());
                tracing::warn!(uid, %role, "wrong PIN for a part change");
                std::thread::sleep(WRONG_DELAY);
                return Err(PinError::WrongPin("the PIN is not right".into()));
            }
            lock(&self.guards).entry(uid).or_default().succeeded();
        }
        self.write(role, component).map_err(|e| {
            tracing::error!(%role, "could not save the choice: {e}");
            PinError::Failed("could not save the choice".into())
        })?;
        tracing::info!(uid, %role, component, "part chosen");
        Ok(())
    }

    /// Save the choice, keeping the other roles' lines. Picking the default
    /// removes the line.
    fn write(&self, role: Role, component: &str) -> Result<(), String> {
        let req = self.paths.require_root;
        let (defaults, _) =
            phoneos_compd::load::read_roles(&self.paths.defaults, req).unwrap_or_default();
        // A choices file we can't trust or read starts again from empty.
        let (_, chosen) =
            phoneos_compd::load::read_roles(&self.paths.chosen, req).unwrap_or_default();
        let mut out: BTreeMap<String, String> = chosen
            .into_iter()
            .map(|(r, id)| (r.id().to_string(), id))
            .collect();
        if defaults.get(&role).map(String::as_str) == Some(component) {
            out.remove(role.id());
        } else {
            out.insert(role.id().to_string(), component.to_string());
        }
        let text = toml::to_string(&ChosenFile { chosen: &out }).map_err(|e| e.to_string())?;
        let text = format!(
            "# Written by Settings (RFC-0006). One line per role: the component picked.\n{text}"
        );
        let dir = self
            .paths
            .chosen
            .parent()
            .ok_or("the choices file has no folder")?;
        std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        let tmp = dir.join(".roles.toml.new");
        {
            use std::os::unix::fs::OpenOptionsExt;
            let mut f = std::fs::OpenOptions::new()
                .write(true)
                .create(true)
                .truncate(true)
                .mode(0o644)
                .open(&tmp)
                .map_err(|e| format!("{}: {e}", tmp.display()))?;
            f.write_all(text.as_bytes())
                .and_then(|()| f.sync_all())
                .map_err(|e| format!("{}: {e}", tmp.display()))?;
        }
        std::fs::rename(&tmp, &self.paths.chosen)
            .map_err(|e| format!("{}: {e}", self.paths.chosen.display()))
    }
}

#[zbus::interface(name = "org.phoneos.Parts1")]
impl Parts {
    /// Pick `component` for `role`. `pin` is the caller's current PIN; only
    /// roles that see secrets check it.
    async fn choose(
        &self,
        #[zbus(header)] header: zbus::message::Header<'_>,
        #[zbus(connection)] conn: &zbus::Connection,
        role: &str,
        component: &str,
        pin: &str,
    ) -> Result<(), PinError> {
        let uid = crate::caller_uid(&header, conn).await?;
        self.pick(uid, role, component, pin)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn setup() -> (tempfile::TempDir, Parts) {
        let dir = tempfile::tempdir().expect("temp dir");
        let comps = dir.path().join("components");
        std::fs::create_dir(&comps).expect("dir");
        for (id, role) in [
            ("org.phoneos.lockscreen", "lock-screen"),
            ("org.swaywm.swaylock", "lock-screen"),
            ("org.phoneos.notifications", "notifications"),
            ("org.example.panel", "notifications"),
        ] {
            std::fs::write(
                comps.join(format!("{id}.toml")),
                format!(
                    "id = \"{id}\"\nname = \"{id}\"\nversion = \"1\"\nprovides = [\"role:{role}@1.0\"]\nexec = [\"/bin/true\"]\n"
                ),
            )
            .expect("manifest");
        }
        std::fs::write(
            dir.path().join("defaults.toml"),
            "[defaults]\nlock-screen = \"org.phoneos.lockscreen\"\nnotifications = \"org.phoneos.notifications\"\n",
        )
        .expect("defaults");
        let parts = Parts {
            guards: Arc::default(),
            last_use: Arc::new(Mutex::new(Instant::now())),
            check: Arc::new(|_user: &str, pin: &str| pin == "1357"),
            paths: PartsPaths {
                components: comps,
                defaults: dir.path().join("defaults.toml"),
                chosen: dir.path().join("etc/roles.toml"),
                require_root: false,
            },
            user_of: |_| Some("person".into()),
        };
        (dir, parts)
    }

    fn chosen(p: &Parts) -> BTreeMap<Role, String> {
        phoneos_compd::load::read_roles(&p.paths.chosen, false)
            .expect("readable")
            .1
    }

    #[test]
    fn the_lock_screen_needs_the_pin() {
        let (_d, p) = setup();
        assert!(matches!(
            p.pick(1000, "lock-screen", "org.swaywm.swaylock", "0000"),
            Err(PinError::WrongPin(_))
        ));
        assert!(chosen(&p).is_empty(), "nothing written on a wrong PIN");
        p.pick(1000, "lock-screen", "org.swaywm.swaylock", "1357")
            .expect("right PIN");
        assert_eq!(chosen(&p)[&Role::LockScreen], "org.swaywm.swaylock");
    }

    #[test]
    fn other_roles_need_no_pin_and_keep_other_lines() {
        let (_d, p) = setup();
        p.pick(1000, "lock-screen", "org.swaywm.swaylock", "1357")
            .expect("lock");
        p.pick(1000, "notifications", "org.example.panel", "")
            .expect("no PIN needed");
        let c = chosen(&p);
        assert_eq!(c.len(), 2);
        assert_eq!(c[&Role::Notifications], "org.example.panel");
    }

    #[test]
    fn picking_the_default_removes_the_line() {
        let (_d, p) = setup();
        p.pick(1000, "notifications", "org.example.panel", "")
            .expect("pick");
        p.pick(1000, "notifications", "org.phoneos.notifications", "")
            .expect("back to default");
        assert!(chosen(&p).is_empty());
    }

    #[test]
    fn only_installed_components_for_that_role() {
        let (_d, p) = setup();
        for (role, id) in [
            ("lock-screen", "org.example.missing"),
            ("lock-screen", "org.example.panel"),
            ("no-such-role", "org.swaywm.swaylock"),
        ] {
            assert!(
                matches!(p.pick(1000, role, id, "1357"), Err(PinError::NotFound(_))),
                "{role} {id}"
            );
        }
    }

    #[test]
    fn system_accounts_are_refused() {
        let (_d, p) = setup();
        assert!(matches!(
            p.pick(0, "notifications", "org.example.panel", ""),
            Err(PinError::NotAllowed(_))
        ));
    }
}
