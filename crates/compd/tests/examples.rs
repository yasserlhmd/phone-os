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

/// The component manifests and role defaults that the image installs
/// (RFC-0002, RFC-0003) load together and pick our components.
#[test]
fn image_role_files_pick_our_components() {
    use phoneos_compd::load::{load_registry, Paths};
    use phoneos_roles::{InterfaceVersion, Role};
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../../image/packages");
    // The image puts every package's manifest in one folder.
    let dir = tempfile::tempdir().unwrap();
    for (pkg, file) in [
        ("phoneos-lockscreen", "org.phoneos.lockscreen.toml"),
        (
            "phoneos-notification-panel",
            "org.phoneos.notifications.toml",
        ),
        ("phoneos-keyboard-screen", "org.phoneos.keyboard.toml"),
        ("phoneos-launcher", "org.phoneos.launcher.toml"),
        ("postmarketos-ui-phoneos", "org.swaywm.swaylock.toml"),
    ] {
        std::fs::copy(format!("{root}/{pkg}/{file}"), dir.path().join(file)).unwrap();
    }
    let paths = Paths {
        components: dir.path().into(),
        defaults: format!("{root}/postmarketos-ui-phoneos/roles.toml").into(),
        chosen: format!("{root}/no-such-file.toml").into(),
        require_root: false,
    };
    let v1 = InterfaceVersion::new(1, 0);
    let (reg, warnings) = load_registry(
        &paths,
        &[
            (Role::LockScreen, InterfaceVersion::new(1, 1)),
            (Role::Notifications, v1),
            (Role::Keyboard, v1),
            (Role::Launcher, v1),
        ],
    );
    assert!(warnings.is_empty(), "{warnings:?}");
    let home = reg.active(Role::Launcher).unwrap();
    assert_eq!(home.id, "org.phoneos.launcher");
    assert_eq!(
        home.exec.as_deref(),
        Some(&["/usr/bin/phoneos-launcher".to_string()][..])
    );
    let lock = reg.active(Role::LockScreen).unwrap();
    assert_eq!(lock.id, "org.phoneos.lockscreen");
    assert_eq!(
        lock.exec.as_deref(),
        Some(&["/usr/bin/phoneos-lockscreen".to_string()][..])
    );
    let kb = reg.active(Role::Keyboard).unwrap();
    assert_eq!(
        kb.exec.as_deref(),
        Some(&["/usr/bin/phoneos-keyboard-screen".to_string()][..])
    );
    let notif = reg.active(Role::Notifications).unwrap();
    assert_eq!(notif.id, "org.phoneos.notifications");
    assert_eq!(
        notif.exec.as_deref(),
        Some(&["/usr/bin/phoneos-notification-panel".to_string()][..])
    );
}

#[test]
fn swaylock_can_be_chosen_as_the_lock_screen() {
    use phoneos_compd::load::{load_registry, Paths};
    use phoneos_roles::{InterfaceVersion, Role};
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../../image/packages");
    let dir = tempfile::tempdir().unwrap();
    for (pkg, file) in [
        ("phoneos-lockscreen", "org.phoneos.lockscreen.toml"),
        ("postmarketos-ui-phoneos", "org.swaywm.swaylock.toml"),
    ] {
        std::fs::copy(format!("{root}/{pkg}/{file}"), dir.path().join(file)).unwrap();
    }
    let chosen = dir.path().join("chosen.toml");
    std::fs::write(&chosen, "[chosen]\nlock-screen = \"org.swaywm.swaylock\"\n").unwrap();
    let paths = Paths {
        components: dir.path().into(),
        defaults: format!("{root}/postmarketos-ui-phoneos/roles.toml").into(),
        chosen,
        require_root: false,
    };
    // A shell offering lock-screen 1.1 (ext-session-lock) runs swaylock...
    let (reg, _) = load_registry(&paths, &[(Role::LockScreen, InterfaceVersion::new(1, 1))]);
    let lock = reg.active(Role::LockScreen).unwrap();
    assert_eq!(lock.id, "org.swaywm.swaylock");
    assert_eq!(lock.exec.as_ref().unwrap()[0], "/usr/bin/swaylock");
    // ...but an older shell offering only 1.0 keeps our own lock screen.
    let (reg, _) = load_registry(&paths, &[(Role::LockScreen, InterfaceVersion::new(1, 0))]);
    assert_eq!(
        reg.active(Role::LockScreen).unwrap().id,
        "org.phoneos.lockscreen"
    );
}
