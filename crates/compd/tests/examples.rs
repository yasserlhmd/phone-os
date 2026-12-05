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
