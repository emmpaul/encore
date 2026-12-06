//! Applies the rules of `docs/domains.md` to the workspace on disk.
//!
//! Every `.rs` file under a domain directory is scanned, declared as a module or not.
//! A domain directory is any directory directly under a crate's `src/`, except those in
//! `NOT_DOMAINS`; the domains are the union of those names across all crates.

use encore_architecture::{NOT_DOMAINS, cross_domain_paths, forbidden_in_core, module_path};
use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

fn workspace_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .expect("tests/architecture sits two levels below the workspace root")
        .to_path_buf()
}

/// Each crate under `crates/`: its directory and its name as a Rust identifier.
fn crates() -> Vec<(PathBuf, String)> {
    let mut crates = Vec::new();
    for entry in fs::read_dir(workspace_root().join("crates")).expect("crates/ is readable") {
        let dir = entry.expect("crates/ entry").path();
        let manifest = dir.join("Cargo.toml");
        if !manifest.is_file() {
            continue;
        }
        let text = fs::read_to_string(&manifest).expect("manifest is readable");
        let name = text
            .lines()
            .find_map(|line| {
                let (key, value) = line.split_once('=')?;
                (key.trim() == "name").then(|| value.trim().trim_matches('"').to_string())
            })
            .unwrap_or_else(|| panic!("{} has no package name", manifest.display()));
        crates.push((dir, name.replace('-', "_")));
    }
    crates.sort();
    assert!(!crates.is_empty(), "no crate found under crates/");
    crates
}

fn domain_dirs(crate_dir: &Path) -> Vec<PathBuf> {
    let mut dirs: Vec<PathBuf> = fs::read_dir(crate_dir.join("src"))
        .map(|entries| entries.map(|e| e.expect("src/ entry").path()).collect())
        .unwrap_or_default();
    dirs.retain(|path| {
        path.is_dir()
            && !NOT_DOMAINS.contains(&path.file_name().and_then(|n| n.to_str()).unwrap_or(""))
    });
    dirs.sort();
    dirs
}

fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(dir).expect("directory is readable") {
        let path = entry.expect("directory entry").path();
        if path.is_dir() {
            rust_files(&path, out);
        } else if path.extension().is_some_and(|ext| ext == "rs") {
            out.push(path);
        }
    }
}

#[test]
fn no_domain_imports_another_domain() {
    let root = workspace_root();
    let crates = crates();
    let domains: Vec<String> = crates
        .iter()
        .flat_map(|(dir, _)| domain_dirs(dir))
        .map(|dir| dir.file_name().unwrap().to_string_lossy().into_owned())
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    assert!(
        domains.iter().any(|d| d == "session") && domains.iter().any(|d| d == "playback"),
        "expected at least the session and playback domains, found {domains:?}"
    );

    let mut violations = Vec::new();
    let mut scanned = 0;
    for (crate_dir, crate_ident) in &crates {
        let src = crate_dir.join("src");
        for domain_dir in domain_dirs(crate_dir) {
            let own = domain_dir
                .file_name()
                .unwrap()
                .to_string_lossy()
                .into_owned();
            let mut files = Vec::new();
            rust_files(&domain_dir, &mut files);
            files.sort();
            for file in files {
                scanned += 1;
                let source = fs::read_to_string(&file).expect("source is readable");
                let module = module_path(crate_ident, file.strip_prefix(&src).unwrap());
                for found in cross_domain_paths(&source, &module, &own, &domains) {
                    violations.push(format!(
                        "{} (domain `{own}`) reaches into another domain: `{found}`",
                        file.strip_prefix(&root).unwrap().display()
                    ));
                }
            }
        }
    }
    assert!(scanned > 0, "no file found under any domain directory");
    assert!(
        violations.is_empty(),
        "a domain never reaches into another domain (docs/domains.md, rule 1); \
         route it through `shell` or move shared types to `shared/`:\n  {}",
        violations.join("\n  ")
    );
}

#[test]
fn core_dependency_tree_has_no_gui_runtime_or_network_crate() {
    let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".to_string());
    let output = Command::new(cargo)
        .current_dir(workspace_root())
        .args([
            "tree",
            "--package",
            "encore-core",
            "--edges",
            "normal,build",
            "--target",
            "all",
            "--prefix",
            "none",
            "--format",
            "{p}",
        ])
        .output()
        .expect("cargo tree runs");
    assert!(
        output.status.success(),
        "cargo tree failed:\n{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let tree = String::from_utf8(output.stdout).expect("cargo tree prints UTF-8");
    let names: Vec<&str> = tree
        .lines()
        .filter_map(|line| line.split_whitespace().next())
        .collect();
    assert!(
        names.contains(&"encore-core"),
        "unexpected cargo tree output:\n{tree}"
    );

    let forbidden = forbidden_in_core(names);
    assert!(
        forbidden.is_empty(),
        "encore-core stays pure (docs/domains.md, rule 4), but its dependency tree holds: {}",
        forbidden.join(", ")
    );
}
