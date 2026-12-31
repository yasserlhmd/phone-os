//! Reading installed components, defaults and choices from disk (RFC-0002).
//!
//! Everything is read from root-owned system folders only: whoever can pick
//! the lock screen can unlock the phone, so a file that anyone but root can
//! change is ignored.

use crate::Registry;
use phoneos_roles::{InterfaceVersion, Manifest, Role};
use serde::Deserialize;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// Where the component manager reads from.
#[derive(Debug, Clone)]
pub struct Paths {
    /// Folder of `*.toml` component manifests.
    pub components: PathBuf,
    /// File with the `[defaults]` table.
    pub defaults: PathBuf,
    /// File with the user's `[chosen]` table (may be missing).
    pub chosen: PathBuf,
    /// Ignore files that are not owned by root or that others can write.
    /// Only tests turn this off.
    pub require_root: bool,
}

impl Paths {
    /// The real system locations.
    pub fn system() -> Self {
        Paths {
            components: "/usr/share/phoneos/components".into(),
            defaults: "/usr/share/phoneos/roles.toml".into(),
            chosen: "/etc/phoneos/roles.toml".into(),
            require_root: true,
        }
    }
}

/// A `roles.toml` file: role id to component id, per table.
#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct RolesFile {
    #[serde(default)]
    defaults: BTreeMap<Role, String>,
    #[serde(default)]
    chosen: BTreeMap<Role, String>,
}

/// Check that only root can change this file or folder.
fn check_trusted(path: &Path, require_root: bool) -> Result<(), String> {
    use std::os::unix::fs::MetadataExt;
    let meta = std::fs::metadata(path).map_err(|e| format!("{}: {e}", path.display()))?;
    if require_root && (meta.uid() != 0 || meta.mode() & 0o022 != 0) {
        return Err(format!(
            "{}: ignored, it must be owned by root and writable only by root",
            path.display()
        ));
    }
    Ok(())
}

fn read_trusted(path: &Path, require_root: bool) -> Result<String, String> {
    check_trusted(path, require_root)?;
    std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))
}

/// Read every `*.toml` manifest in a folder, sorted by id. Bad or untrusted
/// files are skipped and described in the returned warnings.
pub fn load_manifests(dir: &Path, require_root: bool) -> (Vec<Manifest>, Vec<String>) {
    let mut warnings = Vec::new();
    let mut manifests = Vec::new();
    if let Err(e) = check_trusted(dir, require_root) {
        warnings.push(e);
        return (manifests, warnings);
    }
    let entries = match std::fs::read_dir(dir) {
        Ok(e) => e,
        Err(e) => {
            warnings.push(format!("{}: {e}", dir.display()));
            return (manifests, warnings);
        }
    };
    let mut paths: Vec<PathBuf> = entries
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|x| x == "toml"))
        .collect();
    paths.sort();
    for path in paths {
        match read_trusted(&path, require_root).and_then(|text| {
            Manifest::from_toml(&text).map_err(|e| format!("{}: {e}", path.display()))
        }) {
            Ok(m) => manifests.push(m),
            Err(e) => warnings.push(e),
        }
    }
    manifests.sort_by(|a, b| a.id.cmp(&b.id));
    (manifests, warnings)
}

/// A `roles.toml` file's `[defaults]` and `[chosen]` tables.
pub type RoleMaps = (BTreeMap<Role, String>, BTreeMap<Role, String>);

/// Read a `roles.toml` file (`[defaults]`, `[chosen]`). Missing reads as empty.
pub fn read_roles(path: &Path, require_root: bool) -> Result<RoleMaps, String> {
    if !path.exists() {
        return Ok(Default::default());
    }
    let text = read_trusted(path, require_root)?;
    let f: RolesFile =
        toml::from_str(&text).map_err(|e| format!("{}: {}", path.display(), e.message()))?;
    Ok((f.defaults, f.chosen))
}

fn load_roles_file(path: &Path, require_root: bool, warnings: &mut Vec<String>) -> RolesFile {
    if !path.exists() {
        return RolesFile::default();
    }
    match read_trusted(path, require_root).and_then(|text| {
        toml::from_str(&text).map_err(|e| format!("{}: {}", path.display(), e.message()))
    }) {
        Ok(f) => f,
        Err(e) => {
            warnings.push(e);
            RolesFile::default()
        }
    }
}

/// Build a registry from disk for a host (such as the shell) that offers
/// these role interface versions. Problems never stop it: a bad choice falls
/// back to the default, and each problem is described in the warnings.
pub fn load_registry(
    paths: &Paths,
    offers: &[(Role, InterfaceVersion)],
) -> (Registry, Vec<String>) {
    let mut reg = Registry::new();
    for &(role, version) in offers {
        reg.offer(role, version);
    }
    let (manifests, mut warnings) = load_manifests(&paths.components, paths.require_root);
    for m in manifests {
        reg.install(m);
    }
    let defaults = load_roles_file(&paths.defaults, paths.require_root, &mut warnings);
    for (role, id) in &defaults.defaults {
        if let Err(e) = reg.set_default(*role, id) {
            warnings.push(format!("default for {role}: {e}"));
        }
    }
    let chosen = load_roles_file(&paths.chosen, paths.require_root, &mut warnings);
    for (role, id) in &chosen.chosen {
        if let Err(e) = reg.choose(*role, id) {
            warnings.push(format!("choice for {role} ignored: {e}"));
        }
    }
    (reg, warnings)
}

#[cfg(test)]
mod tests {
    use super::*;

    const LOCK: InterfaceVersion = InterfaceVersion::new(1, 0);

    fn write(dir: &Path, name: &str, text: &str) {
        std::fs::write(dir.join(name), text).unwrap_or_else(|e| panic!("{name}: {e}"));
    }

    fn lock_manifest(id: &str, provides: &str) -> String {
        format!(
            "id = \"{id}\"\nname = \"{id}\"\nversion = \"1.0.0\"\nprovides = [\"{provides}\"]\nexec = [\"/usr/bin/{id}\"]\n"
        )
    }

    /// A temporary system: components folder, defaults and choice files.
    fn setup(chosen: Option<&str>) -> (tempfile::TempDir, Paths) {
        let tmp = tempfile::tempdir().unwrap_or_else(|e| panic!("{e}"));
        let comp = tmp.path().join("components");
        std::fs::create_dir(&comp).unwrap_or_else(|e| panic!("{e}"));
        write(
            &comp,
            "ours.toml",
            &lock_manifest("org.phoneos.lockscreen", "role:lock-screen@1"),
        );
        write(
            &comp,
            "other.toml",
            &lock_manifest("org.example.lock", "role:lock-screen@1"),
        );
        write(
            &comp,
            "future.toml",
            &lock_manifest("org.example.future", "role:lock-screen@2"),
        );
        write(&comp, "broken.toml", "id = \"nodots\"");
        write(&comp, "README", "not a manifest");
        write(
            tmp.path(),
            "defaults.toml",
            "[defaults]\nlock-screen = \"org.phoneos.lockscreen\"\n",
        );
        if let Some(c) = chosen {
            write(tmp.path(), "chosen.toml", c);
        }
        let paths = Paths {
            components: comp,
            defaults: tmp.path().join("defaults.toml"),
            chosen: tmp.path().join("chosen.toml"),
            require_root: false,
        };
        (tmp, paths)
    }

    fn active(reg: &Registry) -> String {
        reg.active(Role::LockScreen)
            .map(|m| m.id.clone())
            .unwrap_or_else(|e| e.to_string())
    }

    #[test]
    fn default_without_choice() {
        let (_tmp, paths) = setup(None);
        let (reg, warnings) = load_registry(&paths, &[(Role::LockScreen, LOCK)]);
        assert_eq!(active(&reg), "org.phoneos.lockscreen");
        assert_eq!(reg.installed().count(), 3);
        assert_eq!(warnings.len(), 1, "only broken.toml: {warnings:?}");
        assert!(warnings[0].contains("broken.toml"));
    }

    #[test]
    fn choice_is_used() {
        let (_tmp, paths) = setup(Some("[chosen]\nlock-screen = \"org.example.lock\"\n"));
        let (reg, _) = load_registry(&paths, &[(Role::LockScreen, LOCK)]);
        assert_eq!(active(&reg), "org.example.lock");
    }

    #[test]
    fn bad_choices_fall_back_to_default() {
        for (chosen, why) in [
            (
                "[chosen]\nlock-screen = \"org.example.future\"\n",
                "interface 2",
            ),
            (
                "[chosen]\nlock-screen = \"org.example.missing\"\n",
                "not installed",
            ),
            ("[chosen]\ntoaster = \"org.example.lock\"\n", "unknown role"),
            (
                "[picked]\nlock-screen = \"org.example.lock\"\n",
                "unknown table",
            ),
        ] {
            let (_tmp, paths) = setup(Some(chosen));
            let (reg, warnings) = load_registry(&paths, &[(Role::LockScreen, LOCK)]);
            assert_eq!(active(&reg), "org.phoneos.lockscreen", "{why}");
            assert_eq!(warnings.len(), 2, "{why}: {warnings:?}");
        }
    }

    #[test]
    fn nothing_offered_means_nothing_active() {
        let (_tmp, paths) = setup(None);
        let (reg, warnings) = load_registry(&paths, &[]);
        assert!(reg.active(Role::LockScreen).is_err());
        assert!(warnings
            .iter()
            .any(|w| w.contains("default for lock-screen")));
    }

    #[test]
    fn files_not_owned_by_root_are_ignored() {
        let (_tmp, mut paths) = setup(None);
        paths.require_root = true;
        // Tests do not run as root, so every file counts as untrusted.
        if check_trusted(&paths.components, true).is_ok() {
            return;
        }
        let (reg, warnings) = load_registry(&paths, &[(Role::LockScreen, LOCK)]);
        assert_eq!(reg.installed().count(), 0);
        assert!(warnings
            .iter()
            .all(|w| w.contains("ignored") || w.contains("default")));
    }
}
