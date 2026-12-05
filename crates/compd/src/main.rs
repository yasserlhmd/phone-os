//! `phoneos-compd list <dir>`: read every `*.toml` component manifest in a
//! folder and show which components could fill each role.

use phoneos_roles::{Manifest, Role};
use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.as_slice() {
        [cmd, dir] if cmd == "list" => match list(dir) {
            Ok(()) => ExitCode::SUCCESS,
            Err(e) => {
                eprintln!("error: {e}");
                ExitCode::FAILURE
            }
        },
        _ => {
            eprintln!("usage: phoneos-compd list <manifest-dir>");
            ExitCode::from(2)
        }
    }
}

fn list(dir: &str) -> Result<(), String> {
    let mut manifests = Vec::new();
    let entries = std::fs::read_dir(dir).map_err(|e| format!("{dir}: {e}"))?;
    for entry in entries {
        let path = entry.map_err(|e| e.to_string())?.path();
        if path.extension().is_some_and(|x| x == "toml") {
            let text = std::fs::read_to_string(&path).map_err(|e| e.to_string())?;
            let m = Manifest::from_toml(&text).map_err(|e| format!("{}: {e}", path.display()))?;
            manifests.push(m);
        }
    }
    manifests.sort_by(|a, b| a.id.cmp(&b.id));
    for role in Role::ALL {
        let providers: Vec<String> = manifests
            .iter()
            .filter_map(|m| m.provides_role(role).map(|v| format!("{} (v{v})", m.id)))
            .collect();
        let shown = if providers.is_empty() {
            "-".to_string()
        } else {
            providers.join(", ")
        };
        println!("{:<14} {shown}", role.id());
    }
    Ok(())
}
