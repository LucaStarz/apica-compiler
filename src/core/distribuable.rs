//! Apica Distribuable (`.apd`): a ZIP archive holding the bytecode of an application,
//! `<NAME>.apb`, and its asset directories. `NAME` is the name of the `.apd` file: the
//! system installs the archive into `apps/<NAME>/`, as `apps/APICA_MENU/APICA_MENU.apb`.

use apica_common::constants::files::{BYTECODE_EXTENSION, bytecode_file_name};
use std::collections::HashSet;
use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Component, Path, PathBuf};
use zip::CompressionMethod;
use zip::ZipWriter;
use zip::write::SimpleFileOptions;

/// What `pack` put in the archive.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PackSummary {
    pub app_name: String,
    /// Path of each asset directory inside the archive.
    pub asset_directories: Vec<String>,
    pub asset_files: usize,
}

/// Same rule as the system's application names.
pub fn is_valid_app_name(name: &str) -> bool {
    !name.is_empty()
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

/// Path of an asset directory inside the archive: the path as given when it is relative
/// and stays inside the current directory (`res/images` stays `res/images`, so the
/// application finds its assets at the same place as during development), its last
/// component otherwise (`../shared/fonts` becomes `fonts`).
fn archive_directory(dir: &Path) -> Option<String> {
    let mut parts: Vec<String> = Vec::new();
    let mut keep_whole = true;
    for component in dir.components() {
        match component {
            Component::Normal(part) => parts.push(part.to_str()?.to_string()),
            Component::CurDir => {}
            _ => keep_whole = false,
        }
    }
    if keep_whole {
        (!parts.is_empty()).then(|| parts.join("/"))
    } else {
        let canonical = fs::canonicalize(dir).ok()?;
        Some(canonical.file_name()?.to_str()?.to_string())
    }
}

/// Files of `dir`, recursively, sorted so that archives are reproducible.
fn collect_files(dir: &Path, out: &mut Vec<PathBuf>) -> io::Result<()> {
    let mut entries: Vec<PathBuf> = fs::read_dir(dir)?
        .map(|e| e.map(|e| e.path()))
        .collect::<io::Result<_>>()?;
    entries.sort();
    for path in entries {
        if path.is_dir() {
            collect_files(&path, out)?;
        } else if path.is_file() {
            out.push(path);
        }
    }
    Ok(())
}

/// Packs `apb` and the directories `assets` into the archive `output`. The bytecode is
/// stored as `<NAME>.apb`, `NAME` being the name of `output` without its extension.
pub fn pack(apb: &Path, assets: &[&str], output: &Path) -> Result<PackSummary, String> {
    if apb.extension().and_then(|e| e.to_str()) != Some(BYTECODE_EXTENSION) {
        return Err(format!(
            "`{}` is not a bytecode file (`.{BYTECODE_EXTENSION}`)",
            apb.display()
        ));
    }
    let bytecode =
        fs::read(apb).map_err(|err| format!("Failed to read `{}`: {err}", apb.display()))?;

    let app_name = output
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or_default()
        .to_string();
    if !is_valid_app_name(&app_name) {
        return Err(format!(
            "Invalid application name `{app_name}` (name of `{}`): only letters, digits, `_` and `-` are allowed",
            output.display()
        ));
    }
    let apb_entry = bytecode_file_name(&app_name);

    // Files to store, with their path in the archive.
    let mut files: Vec<(PathBuf, String)> = Vec::new();
    let mut asset_directories = Vec::new();
    let mut taken: HashSet<String> = HashSet::from([apb_entry.clone()]);
    for dir in assets {
        let dir_path = Path::new(dir);
        if !dir_path.is_dir() {
            return Err(format!("Asset directory `{dir}` does not exist"));
        }
        let prefix = archive_directory(dir_path)
            .ok_or_else(|| format!("Invalid asset directory `{dir}`"))?;
        if asset_directories.iter().any(|d: &String| {
            d == &prefix || d.starts_with(&format!("{prefix}/")) || prefix.starts_with(&format!("{d}/"))
        }) {
            return Err(format!("Asset directory `{dir}` overlaps another asset directory (`{prefix}`)"));
        }
        let mut found = Vec::new();
        collect_files(dir_path, &mut found)
            .map_err(|err| format!("Failed to read asset directory `{dir}`: {err}"))?;
        for file in found {
            let relative = file.strip_prefix(dir_path).unwrap_or(&file);
            let mut entry = prefix.clone();
            for part in relative.components() {
                let Component::Normal(part) = part else { continue };
                let part = part
                    .to_str()
                    .ok_or_else(|| format!("Non UTF-8 file name in `{}`", file.display()))?;
                entry.push('/');
                entry.push_str(part);
            }
            if !taken.insert(entry.clone()) {
                return Err(format!("`{entry}` is packaged twice"));
            }
            files.push((file, entry));
        }
        asset_directories.push(prefix);
    }

    if let Some(parent) = output.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)
                .map_err(|err| format!("Failed to create `{}` directory: {err}", parent.display()))?;
        }
    }
    let result = write_archive(output, &apb_entry, &bytecode, &asset_directories, &files);
    if let Err(err) = result {
        let _ = fs::remove_file(output);
        return Err(format!("Failed to write `{}`: {err}", output.display()));
    }

    Ok(PackSummary {
        app_name,
        asset_directories,
        asset_files: files.len(),
    })
}

fn write_archive(
    output: &Path,
    apb_entry: &str,
    bytecode: &[u8],
    directories: &[String],
    files: &[(PathBuf, String)],
) -> Result<(), String> {
    let file = File::create(output).map_err(|e| e.to_string())?;
    let mut zip = ZipWriter::new(file);
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);

    zip.start_file(apb_entry, options).map_err(|e| e.to_string())?;
    zip.write_all(bytecode).map_err(|e| e.to_string())?;
    // Directory entries keep empty asset directories.
    for dir in directories {
        zip.add_directory(format!("{dir}/"), options).map_err(|e| e.to_string())?;
    }
    for (path, entry) in files {
        let content = fs::read(path).map_err(|e| format!("`{}`: {e}", path.display()))?;
        zip.start_file(entry.as_str(), options).map_err(|e| e.to_string())?;
        zip.write_all(&content).map_err(|e| e.to_string())?;
    }
    zip.finish().map_err(|e| e.to_string())?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("apic_pack_{name}_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn entries(path: &Path) -> Vec<String> {
        let mut zip = zip::ZipArchive::new(File::open(path).unwrap()).unwrap();
        let mut names: Vec<String> = (0..zip.len())
            .map(|i| zip.by_index(i).unwrap().name().unwrap().to_string())
            .collect();
        names.sort();
        names
    }

    #[test]
    fn packs_the_bytecode_under_the_archive_name_and_the_assets() {
        let root = temp_dir("ok");
        fs::write(root.join("out.apb"), [1, 2, 3]).unwrap();
        fs::create_dir_all(root.join("assets/images")).unwrap();
        fs::write(root.join("assets/images/a.png"), "png").unwrap();
        fs::write(root.join("assets/b.txt"), "txt").unwrap();
        fs::create_dir_all(root.join("other/fonts")).unwrap();
        fs::write(root.join("other/fonts/f.ttf"), "ttf").unwrap();

        let output = root.join("dist/My_Game.apd");
        let assets = root.join("assets");
        let fonts = root.join("other/../other/fonts");
        let summary = pack(
            &root.join("out.apb"),
            &[assets.to_str().unwrap(), fonts.to_str().unwrap()],
            &output,
        )
        .unwrap();
        assert_eq!(summary.app_name, "My_Game");
        assert_eq!(summary.asset_files, 3);
        // Absolute paths keep their last component only.
        assert_eq!(summary.asset_directories, ["assets", "fonts"]);
        assert_eq!(
            entries(&output),
            ["My_Game.apb", "assets/", "assets/b.txt", "assets/images/a.png", "fonts/", "fonts/f.ttf"]
        );

        let mut zip = zip::ZipArchive::new(File::open(&output).unwrap()).unwrap();
        let mut bytecode = Vec::new();
        zip.by_name("My_Game.apb").unwrap().read_to_end(&mut bytecode).unwrap();
        assert_eq!(bytecode, [1, 2, 3]);
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn relative_directories_keep_their_path() {
        assert_eq!(archive_directory(Path::new("./res/images/")).as_deref(), Some("res/images"));
        assert_eq!(archive_directory(Path::new(".")), None);
    }

    #[test]
    fn invalid_inputs_are_refused() {
        let root = temp_dir("bad");
        let apb = root.join("out.apb");
        fs::write(&apb, [0]).unwrap();
        fs::create_dir_all(root.join("assets")).unwrap();
        let assets = root.join("assets");
        let assets = assets.to_str().unwrap();

        let err = |apb: &Path, assets: &[&str], out: &str| pack(apb, assets, &root.join(out)).unwrap_err();
        assert!(err(&root.join("main.apc"), &[], "a.apd").contains("not a bytecode file"));
        assert!(err(&root.join("none.apb"), &[], "a.apd").contains("Failed to read"));
        assert!(err(&apb, &[], "bad name.apd").contains("Invalid application name"));
        assert!(err(&apb, &["missing_dir"], "a.apd").contains("does not exist"));
        assert!(err(&apb, &[assets, assets], "a.apd").contains("overlaps"));
        assert!(!root.join("a.apd").exists());
        let _ = fs::remove_dir_all(root);
    }
}
