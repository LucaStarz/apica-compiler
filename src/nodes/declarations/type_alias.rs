use std::io::Write;
use apica_common::utils::InternalError;
use crate::utils::type_spec::TypeSpec;

/// `typealias Grid = list<list<int!>!>!`: another name for a type, written
/// `typealias<Grid>`. Aliases only exist at compile time: the declaration emits nothing.
#[derive(Debug, Clone)]
pub struct NodeTypeAlias {
    pub name: String,
    pub aliased: TypeSpec,
    /// `export typealias`: usable from the files importing this one.
    pub is_exported: bool,
}

impl NodeTypeAlias {
    pub fn show(&self, indent: &str, io: &mut dyn Write) -> Result<(), InternalError> {
        writeln!(io, "{indent}NodeTypeAlias<name: \"{}\", type: {}>", self.name, self.aliased.repr())
            .map_err(|_| InternalError::WriteFailed)
    }
}
