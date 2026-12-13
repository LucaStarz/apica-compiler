use std::io::Write;
use apica_common::utils::InternalError;
use crate::nodes::node::Node;
use crate::utils::indent::calculate_indent;
use crate::utils::position::Position;
use crate::utils::type_spec::TypeSpec;

/// Separates the structure name from the member name in the internal name of the
/// functions generated for its constructors and methods (`Vector2@add`). It cannot
/// appear in an identifier, so these names never clash with user functions.
pub const MEMBER_SEPARATOR: char = '@';
/// Contextual keywords of a structure body.
pub const CONSTRUCTOR_KEYWORD: &str = "constructor";
pub const PUBLIC_KEYWORD: &str = "public";
pub const PRIVATE_KEYWORD: &str = "private";
/// Marks a member that belongs to the structure itself: `Vector2.zero()`.
pub const STATIC_KEYWORD: &str = "static";
/// The instance a method or a constructor works on.
pub const THIS_NAME: &str = "this";
/// Hidden local holding the instance a constructor builds.
pub const INSTANCE_SLOT_NAME: &str = "@instance";

/// Internal name of the method or of the static member `member` of `structure`.
pub fn member_name(structure: &str, member: &str) -> String {
    format!("{structure}{MEMBER_SEPARATOR}{member}")
}

/// Internal function name of the constructor of `structure` taking `arity` parameters.
pub fn constructor_function_name(structure: &str, arity: usize) -> String {
    format!("{structure}{MEMBER_SEPARATOR}{arity}")
}

/// Internal name as it is written: `Vector2.add` for `Vector2@add`.
pub fn display_name(name: &str) -> String {
    let plain = name.rsplit("::").next().unwrap_or(name);
    match plain.split_once(MEMBER_SEPARATOR) {
        Some((structure, member)) if member.starts_with(|c: char| c.is_ascii_digit()) => {
            format!("{structure} constructor")
        }
        Some((structure, member)) => format!("{structure}.{member}"),
        None => plain.to_string(),
    }
}

#[derive(Debug, Clone)]
pub struct StructField {
    pub name: String,
    /// Position of the attribute name in the source.
    pub position: Position,
    pub is_public: bool,
    pub is_const: bool,
    pub field_type: TypeSpec,
    /// Value the attribute holds before the constructor body runs (`null` without one).
    pub default_value: Option<Box<Node>>,
}

/// `struct Name { … }`. Its constructors and methods are parsed into function
/// declarations placed right after this node (see [`MemberInfo`]).
#[derive(Debug, Clone)]
pub struct NodeStructDeclaration {
    pub name: String,
    pub fields: Vec<StructField>,
    /// `export struct`: usable from the files importing this one.
    pub is_exported: bool,
}

impl NodeStructDeclaration {
    pub fn show(&self, indent: &str, io: &mut dyn Write) -> Result<(), InternalError> {
        writeln!(io, "{indent}NodeStructDeclaration<name: \"{}\">", self.name)
            .map_err(|_| InternalError::WriteFailed)?;
        let mut indent_buf = [0u8; 512];
        let child_indent = calculate_indent(indent, &mut indent_buf);
        for field in &self.fields {
            write!(
                io,
                "{child_indent}StructField<{} {} {}: ",
                if field.is_public { "public" } else { "private" },
                if field.is_const { "const" } else { "var" },
                field.name
            )
            .map_err(|_| InternalError::WriteFailed)?;
            field.field_type.format(io)?;
            writeln!(io, ">").map_err(|_| InternalError::WriteFailed)?;
            if let Some(value) = &field.default_value {
                let mut value_buf = [0u8; 512];
                value.show(calculate_indent(child_indent, &mut value_buf), io)?;
            }
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MemberKind {
    Constructor,
    Method,
    /// A function or a variable of the structure itself, without `this`.
    Static,
}

/// Marks the global variable generated for a `static` attribute of a structure.
#[derive(Debug, Clone)]
pub struct StaticInfo {
    /// Name of the structure, as written in its declaration.
    pub struct_name: String,
    pub is_public: bool,
    pub member_name: String,
}

/// How a constructor builds its instance: the internal name of the structure and the
/// default value of each field, in declaration order (set by the analyzer).
#[derive(Debug, Clone)]
pub struct InstanceLayout {
    pub struct_key: String,
    pub fields: Vec<(String, Option<Node>)>,
}

/// Marks a function declaration generated for a constructor or a method of a
/// structure. A method receives `this` (a reference to the instance) before its
/// parameters; a constructor builds the instance and returns it.
#[derive(Debug, Clone)]
pub struct MemberInfo {
    /// Name of the structure, as written in its declaration.
    pub struct_name: String,
    pub kind: MemberKind,
    pub is_public: bool,
    /// Name of the method; `constructor` for a constructor.
    pub member_name: String,
    pub instance: Option<InstanceLayout>,
}
