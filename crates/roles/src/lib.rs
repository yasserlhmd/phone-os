//! The component and role model from RFC-0001.
//!
//! A *role* is a slot in the system that exactly one component fills at a time,
//! for example the keyboard or the lock screen. Each role has a versioned
//! interface. A component declares which roles it provides in its manifest,
//! for example `provides = ["role:keyboard@2"]`.

use serde::{Deserialize, Serialize};
use std::fmt;
use std::str::FromStr;

/// Errors from parsing roles, versions and manifests.
#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum Error {
    /// The role name is not one we know.
    #[error("unknown role `{0}`")]
    UnknownRole(String),
    /// A `role:name@version` string was malformed.
    #[error("bad provides entry `{0}`: expected `role:<name>@<major>[.<minor>]`")]
    BadProvides(String),
    /// An interface version was malformed.
    #[error("bad interface version `{0}`")]
    BadVersion(String),
    /// The manifest file was not valid.
    #[error("bad manifest: {0}")]
    BadManifest(String),
}

/// Every role in the system. Adding a role needs an RFC.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Role {
    /// Home screen, gestures and multitasking on the phone.
    PhoneShell,
    /// The shell used in desktop (convergence) mode.
    DesktopShell,
    /// App list, search and widgets.
    Launcher,
    /// On-screen keyboard and input method.
    Keyboard,
    /// The lock screen. It never sees the PIN; it hands input to the authenticator.
    LockScreen,
    /// Notification centre and quick settings.
    Notifications,
    /// Phone calls.
    Dialer,
    /// SMS and other messages.
    Messages,
    /// The engine that renders web pages inside apps.
    WebView,
    /// Voice and action assistant.
    Assistant,
    /// Colours, fonts, icons and sounds (design tokens).
    Theme,
}

impl Role {
    /// All roles, in display order.
    pub const ALL: [Role; 11] = [
        Role::PhoneShell,
        Role::DesktopShell,
        Role::Launcher,
        Role::Keyboard,
        Role::LockScreen,
        Role::Notifications,
        Role::Dialer,
        Role::Messages,
        Role::WebView,
        Role::Assistant,
        Role::Theme,
    ];

    /// The short id used in manifests, such as `keyboard`.
    pub fn id(self) -> &'static str {
        match self {
            Role::PhoneShell => "phone-shell",
            Role::DesktopShell => "desktop-shell",
            Role::Launcher => "launcher",
            Role::Keyboard => "keyboard",
            Role::LockScreen => "lock-screen",
            Role::Notifications => "notifications",
            Role::Dialer => "dialer",
            Role::Messages => "messages",
            Role::WebView => "web-view",
            Role::Assistant => "assistant",
            Role::Theme => "theme",
        }
    }

    /// Roles that can see secrets get a stricter sandbox and a mandatory security review.
    pub fn sees_secrets(self) -> bool {
        matches!(self, Role::Keyboard | Role::LockScreen)
    }
}

impl fmt::Display for Role {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.id())
    }
}

impl FromStr for Role {
    type Err = Error;
    fn from_str(s: &str) -> Result<Self, Error> {
        Role::ALL
            .into_iter()
            .find(|r| r.id() == s)
            .ok_or_else(|| Error::UnknownRole(s.to_string()))
    }
}

/// A role interface version. Same major = compatible; a higher minor only adds things.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct InterfaceVersion {
    /// Breaking changes bump this.
    pub major: u32,
    /// Backwards-compatible additions bump this.
    pub minor: u32,
}

impl InterfaceVersion {
    /// Make a version.
    pub const fn new(major: u32, minor: u32) -> Self {
        Self { major, minor }
    }

    /// True if a component built for `self` works on a system offering `system`.
    pub fn works_on(self, system: InterfaceVersion) -> bool {
        self.major == system.major && self.minor <= system.minor
    }
}

impl fmt::Display for InterfaceVersion {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}", self.major, self.minor)
    }
}

impl FromStr for InterfaceVersion {
    type Err = Error;
    fn from_str(s: &str) -> Result<Self, Error> {
        let bad = || Error::BadVersion(s.to_string());
        let mut parts = s.split('.');
        let major = parts.next().ok_or_else(bad)?.parse().map_err(|_| bad())?;
        let minor = match parts.next() {
            Some(m) => m.parse().map_err(|_| bad())?,
            None => 0,
        };
        if parts.next().is_some() {
            return Err(bad());
        }
        Ok(Self { major, minor })
    }
}

/// One `role:<name>@<version>` entry from a manifest.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Provides {
    /// Which role.
    pub role: Role,
    /// Which interface version it was built against.
    pub version: InterfaceVersion,
}

impl FromStr for Provides {
    type Err = Error;
    fn from_str(s: &str) -> Result<Self, Error> {
        let bad = || Error::BadProvides(s.to_string());
        let rest = s.strip_prefix("role:").ok_or_else(bad)?;
        let (name, ver) = rest.split_once('@').ok_or_else(bad)?;
        Ok(Self {
            role: name.parse()?,
            version: ver.parse().map_err(|_| bad())?,
        })
    }
}

impl fmt::Display for Provides {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "role:{}@{}", self.role, self.version)
    }
}

/// How stable an interface is. Only `Stable` may be used by third parties.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Stability {
    /// Frozen; follows semantic versioning with a 12-month deprecation window.
    Stable,
    /// May change between releases.
    #[default]
    Beta,
    /// Internal only.
    Private,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawManifest {
    id: String,
    name: String,
    version: String,
    #[serde(default)]
    provides: Vec<String>,
    #[serde(default)]
    permissions: Vec<String>,
    #[serde(default)]
    stability: Stability,
    #[serde(default)]
    exec: Option<Vec<String>>,
}

/// A component manifest (`component.toml`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Manifest {
    /// Reverse-DNS id, such as `org.phoneos.keyboard`.
    pub id: String,
    /// Human-readable name.
    pub name: String,
    /// The component's own version.
    pub version: String,
    /// The roles it fills.
    pub provides: Vec<Provides>,
    /// Permissions it asks for.
    pub permissions: Vec<String>,
    /// Stability of what it exposes.
    pub stability: Stability,
    /// How to start the component (RFC-0002): an absolute program path, then
    /// its arguments. `None` for components that are not programs, like themes.
    pub exec: Option<Vec<String>>,
}

impl Manifest {
    /// Parse a manifest from TOML text.
    pub fn from_toml(text: &str) -> Result<Self, Error> {
        let raw: RawManifest =
            toml::from_str(text).map_err(|e| Error::BadManifest(e.message().to_string()))?;
        if raw.id.is_empty() || !raw.id.contains('.') {
            return Err(Error::BadManifest(format!(
                "id `{}` must be reverse-DNS, like org.example.keyboard",
                raw.id
            )));
        }
        if let Some(exec) = &raw.exec {
            match exec.first() {
                Some(program) if program.starts_with('/') => {}
                _ => {
                    return Err(Error::BadManifest(format!(
                        "exec of `{}` must start with an absolute program path",
                        raw.id
                    )))
                }
            }
        }
        let provides = raw
            .provides
            .iter()
            .map(|p| p.parse())
            .collect::<Result<Vec<Provides>, _>>()?;
        Ok(Self {
            id: raw.id,
            name: raw.name,
            version: raw.version,
            provides,
            permissions: raw.permissions,
            stability: raw.stability,
            exec: raw.exec,
        })
    }

    /// The interface version this component provides for `role`, if any.
    pub fn provides_role(&self, role: Role) -> Option<InterfaceVersion> {
        self.provides
            .iter()
            .find(|p| p.role == role)
            .map(|p| p.version)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn role_ids_round_trip() {
        for r in Role::ALL {
            assert_eq!(r.id().parse::<Role>(), Ok(r));
        }
        assert!(matches!(
            "toaster".parse::<Role>(),
            Err(Error::UnknownRole(_))
        ));
    }

    #[test]
    fn secret_roles() {
        assert!(Role::Keyboard.sees_secrets());
        assert!(Role::LockScreen.sees_secrets());
        assert!(!Role::Launcher.sees_secrets());
    }

    #[test]
    fn versions_parse_and_compare() {
        let v: InterfaceVersion = "2".parse().unwrap();
        assert_eq!(v, InterfaceVersion::new(2, 0));
        assert_eq!("2.3".parse(), Ok(InterfaceVersion::new(2, 3)));
        assert!("2.3.4".parse::<InterfaceVersion>().is_err());
        assert!("x".parse::<InterfaceVersion>().is_err());
        let sys = InterfaceVersion::new(2, 3);
        assert!(InterfaceVersion::new(2, 1).works_on(sys));
        assert!(InterfaceVersion::new(2, 3).works_on(sys));
        assert!(!InterfaceVersion::new(2, 4).works_on(sys));
        assert!(!InterfaceVersion::new(1, 0).works_on(sys));
        assert!(!InterfaceVersion::new(3, 0).works_on(sys));
    }

    #[test]
    fn provides_parse() {
        let p: Provides = "role:keyboard@2.1".parse().unwrap();
        assert_eq!(p.role, Role::Keyboard);
        assert_eq!(p.version, InterfaceVersion::new(2, 1));
        assert_eq!(p.to_string(), "role:keyboard@2.1");
        assert!("keyboard@2".parse::<Provides>().is_err());
        assert!("role:keyboard".parse::<Provides>().is_err());
        assert!(matches!(
            "role:fridge@1".parse::<Provides>(),
            Err(Error::UnknownRole(_))
        ));
    }

    #[test]
    fn manifest_parses() {
        let m = Manifest::from_toml(
            r#"
            id = "org.phoneos.keyboard"
            name = "Keyboard"
            version = "0.1.0"
            provides = ["role:keyboard@1"]
            permissions = ["input-method"]
            stability = "stable"
            "#,
        )
        .unwrap();
        assert_eq!(
            m.provides_role(Role::Keyboard),
            Some(InterfaceVersion::new(1, 0))
        );
        assert_eq!(m.provides_role(Role::Dialer), None);
        assert_eq!(m.stability, Stability::Stable);
        assert_eq!(m.exec, None);
    }

    #[test]
    fn manifest_exec() {
        let base = "id = \"org.phoneos.lockscreen\"\nname = \"Lock\"\nversion = \"0.1.0\"\n";
        let m = Manifest::from_toml(&format!(
            "{base}exec = [\"/usr/bin/phoneos-lockscreen\", \"--big\"]"
        ))
        .unwrap();
        assert_eq!(
            m.exec.as_deref(),
            Some(
                &[
                    "/usr/bin/phoneos-lockscreen".to_string(),
                    "--big".to_string()
                ][..]
            )
        );
        assert!(Manifest::from_toml(&format!("{base}exec = []")).is_err());
        assert!(Manifest::from_toml(&format!("{base}exec = [\"phoneos-lockscreen\"]")).is_err());
    }

    #[test]
    fn manifest_rejects_bad_input() {
        assert!(Manifest::from_toml("id = \"nodots\"\nname=\"x\"\nversion=\"1\"").is_err());
        assert!(Manifest::from_toml("id = \"a.b\"\nname=\"x\"\nversion=\"1\"\nextra=1").is_err());
        assert!(Manifest::from_toml(
            "id = \"a.b\"\nname=\"x\"\nversion=\"1\"\nprovides=[\"role:nope@1\"]"
        )
        .is_err());
    }
}
