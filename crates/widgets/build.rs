//! Compiles in every widget under `builtin/`, so that adding one is adding a folder.

use std::fmt::Write as _;
use std::path::PathBuf;

fn main() {
    let root = PathBuf::from(std::env::var_os("CARGO_MANIFEST_DIR").expect("set by Cargo"));
    let builtin = root.join("builtin");
    println!("cargo:rerun-if-changed=builtin");
    let mut ids: Vec<String> = std::fs::read_dir(&builtin)
        .map(|entries| {
            entries
                .flatten()
                .filter(|entry| entry.path().join("widget.json").is_file())
                .filter_map(|entry| entry.file_name().into_string().ok())
                .collect()
        })
        .unwrap_or_default();
    ids.sort();
    let mut list = String::from("pub(crate) const BUILTIN: &[(&str, &str)] = &[\n");
    for id in ids {
        let path = builtin.join(&id).join("widget.json");
        println!("cargo:rerun-if-changed={}", path.display());
        let _ = writeln!(
            list,
            "    ({id:?}, include_str!({:?})),",
            path.display().to_string()
        );
    }
    list.push_str("];\n");
    let out = PathBuf::from(std::env::var_os("OUT_DIR").expect("set by Cargo"));
    std::fs::write(out.join("builtin.rs"), list).expect("writable out dir");
}
