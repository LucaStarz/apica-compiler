use std::io::Write;
use apica_common::utils::InternalError;
use crate::utils::position::Position;

/// One `[export] "path" as Name` of an `import`.
#[derive(Debug, Clone)]
pub struct ImportEntry {
    /// Path of the imported file, relative to the project root.
    pub path: String,
    pub path_position: Position,
    /// Name under which the file's exports are reached: `Name::item`.
    pub alias: String,
    pub alias_position: Position,
    /// `export "path" as Name`: files importing this one reach it as `This::Name::item`.
    pub is_exported: bool,
}

/// `import ( … )`. The imported files are loaded and analyzed before the file that
/// imports them (see `core::program`); the node itself emits nothing.
#[derive(Debug, Clone)]
pub struct NodeImport {
    pub entries: Vec<ImportEntry>,
}

impl NodeImport {
    pub fn show(&self, indent: &str, io: &mut dyn Write) -> Result<(), InternalError> {
        writeln!(io, "{indent}NodeImport").map_err(|_| InternalError::WriteFailed)?;
        for entry in &self.entries {
            writeln!(
                io,
                "{indent}  ImportEntry<path: \"{}\", alias: {}, export: {}>",
                entry.path, entry.alias, entry.is_exported
            )
            .map_err(|_| InternalError::WriteFailed)?;
        }
        Ok(())
    }
}
