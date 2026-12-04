//! The runtime builds without the compiler: it depends on `nx-ir`, `nx-value` and `nx-value-stream`,
//! `nx-value-stream` on `nx-ir` and `nx-value`, `nx-ir` only on `nx-value`, and `nx-value` on no other
//! crate of this workspace.

use std::path::Path;

/// The names under `[dependencies]` in a crate's manifest.
fn dependencies(krate: &str) -> Vec<String> {
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join(krate)
        .join("Cargo.toml");
    let text = std::fs::read_to_string(&manifest)
        .unwrap_or_else(|error| panic!("{}: {error}", manifest.display()));
    text.lines()
        .skip_while(|line| line.trim() != "[dependencies]")
        .skip(1)
        .take_while(|line| !line.starts_with('['))
        .filter_map(|line| line.split(['=', '.', ' ']).next())
        .filter(|name| !name.is_empty() && !name.starts_with('#'))
        .map(str::to_string)
        .collect()
}

#[test]
fn the_runtime_depends_on_no_compiler_crate() {
    assert_eq!(
        dependencies("nx-ir-runtime"),
        ["nx-ir", "nx-value", "nx-value-stream", "serde"]
    );
    assert_eq!(
        dependencies("nx-value-stream"),
        ["nx-ir", "nx-value", "serde_json"]
    );
    assert_eq!(dependencies("nx-ir"), ["nx-value"]);
    let workspace: Vec<String> = dependencies("nx-value")
        .into_iter()
        .filter(|name| name.starts_with("nx-"))
        .collect();
    assert_eq!(workspace, [] as [&str; 0]);
}
