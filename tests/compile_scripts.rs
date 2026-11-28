//! APC compilation tests.
//!
//! Every `tests/apc/**/*.apc` file must compile without errors or warnings
//! (`apic build --werror`).

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

fn collect_apc_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let entries =
        fs::read_dir(dir).unwrap_or_else(|e| panic!("Failed to read dir {}: {e}", dir.display()));
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_apc_files(&path, out);
        } else if path.extension().and_then(|s| s.to_str()) == Some("apc") {
            out.push(path);
        }
    }
}

fn compile(apc_path: &Path, apb_path: &Path) -> Result<(), String> {
    let output = Command::new(env!("CARGO_BIN_EXE_apic"))
        .arg("build")
        .arg("-i")
        .arg(apc_path)
        .arg("-o")
        .arg(apb_path)
        .arg("--werror")
        .output()
        .map_err(|e| format!("Failed to run apic: {e}"))?;

    if output.status.success() {
        Ok(())
    } else {
        Err(format!(
            "Compilation failed ({}):\nstdout: {}\nstderr: {}",
            output.status,
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr),
        ))
    }
}

#[test]
fn compile_all_apica_scripts() {
    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let apc_dir = manifest_dir.join("tests/apc");
    let out_dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("compile_scripts");

    let mut apc_files = Vec::new();
    collect_apc_files(&apc_dir, &mut apc_files);
    apc_files.sort();
    assert!(!apc_files.is_empty(), "No .apc files found in {}", apc_dir.display());

    let failures: Vec<String> = apc_files
        .iter()
        .filter_map(|apc_path| {
            let rel_path = apc_path.strip_prefix(&apc_dir).unwrap();
            let out_path = out_dir.join(rel_path).with_extension("apb");
            fs::create_dir_all(out_path.parent().unwrap()).unwrap();

            compile(apc_path, &out_path)
                .err()
                .map(|msg| format!("{}: {msg}", rel_path.display()))
        })
        .collect();

    assert!(
        failures.is_empty(),
        "{} / {} file(s) failed to compile:\n\n{}",
        failures.len(),
        apc_files.len(),
        failures.join("\n\n")
    );
}
