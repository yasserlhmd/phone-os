//! The example manifests in `examples/components` must always parse.

use phoneos_roles::{Manifest, Role};

#[test]
fn example_manifests_parse() {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples/components");
    let mut count = 0;
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_some_and(|x| x == "toml") {
            let text = std::fs::read_to_string(&path).unwrap();
            let m =
                Manifest::from_toml(&text).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
            assert!(!m.provides.is_empty(), "{} provides no role", m.id);
            count += 1;
        }
    }
    assert!(count >= 2);
    let kb = Manifest::from_toml(&std::fs::read_to_string(format!("{dir}/keyboard.toml")).unwrap())
        .unwrap();
    assert!(kb.provides_role(Role::Keyboard).is_some());
}

/// The lock screen manifest and role defaults that the image installs
/// (RFC-0002) load together and pick our lock screen.
#[test]
fn image_role_files_pick_our_lock_screen() {
    use phoneos_compd::load::{load_registry, Paths};
    use phoneos_roles::{InterfaceVersion, Role};
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../../image/packages");
    let paths = Paths {
        components: format!("{root}/phoneos-lockscreen").into(),
        defaults: format!("{root}/postmarketos-ui-phoneos/roles.toml").into(),
        chosen: format!("{root}/no-such-file.toml").into(),
        require_root: false,
    };
    let (reg, warnings) = load_registry(&paths, &[(Role::LockScreen, InterfaceVersion::new(1, 0))]);
    assert!(warnings.is_empty(), "{warnings:?}");
    let m = reg.active(Role::LockScreen).unwrap();
    assert_eq!(m.id, "org.phoneos.lockscreen");
    assert_eq!(
        m.exec.as_deref(),
        Some(&["/usr/bin/phoneos-lockscreen".to_string()][..])
    );
}
