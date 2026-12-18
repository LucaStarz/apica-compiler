use apica_common::bytecodes::TypeBytecode;
use apica_common::utils::InternalError;
use apica_common::values::{BUILTIN_TYPE_NAME, HandleType, TypeValue};
use std::io::Write;

/// Written as the return type of `function<…>` for a function that returns nothing.
pub const NULL_TYPE_NAME: &str = "null";
/// `enum<Name>`: a value of the enumeration `Name`, a `uint` at runtime.
pub const ENUM_TYPE_NAME: &str = "enum";
/// `struct<Name>`: an instance of the structure `Name`.
pub const STRUCT_TYPE_NAME: &str = "struct";
/// `flag<Name>`: a combination of the members of the flag `Name`, a `uint` at runtime.
pub const FLAG_TYPE_NAME: &str = "flag";
/// `typealias<Name>`: the type that the alias `Name` stands for.
pub const TYPEALIAS_TYPE_NAME: &str = "typealias";

/// Whether `name` is the name of a builtin type (`int`, `enum`, `builtin`…): no
/// enumeration, structure or function can take it.
pub fn is_builtin_type_name(name: &str) -> bool {
    TypeBytecode::from_name(name).is_some()
        || name == ENUM_TYPE_NAME
        || name == STRUCT_TYPE_NAME
        || name == FLAG_TYPE_NAME
        || name == TYPEALIAS_TYPE_NAME
        || name == BUILTIN_TYPE_NAME
}

/// What the names written in a type designate.
pub trait TypeNames {
    /// Internal name of the enumeration or the flag `written` designates, if any.
    fn enum_key(&self, written: &str) -> Option<String>;
    /// Internal name of the structure `written` designates, if any.
    fn struct_key(&self, written: &str) -> Option<String>;
    /// Whether the enumeration of internal name `key` is a flag.
    fn is_flag(&self, key: &str) -> bool;
    /// The type the alias `written` stands for, if any.
    fn alias(&self, written: &str) -> Option<TypeValue>;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TypeSpec {
    pub name: String,
    pub is_nullable: bool,
    pub contained: Vec<TypeSpec>,
}

impl TypeSpec {
    /// Resolves the type, with the names that `names` gives.
    pub fn resolve(&self, names: &dyn TypeNames) -> Option<TypeValue> {
        self.resolve_inner(false, names)
    }

    /// `null` names the return type of a function that returns nothing, so it is only
    /// accepted as the first type of `function<…>` (`allow_null`).
    fn resolve_inner(&self, allow_null: bool, names: &dyn TypeNames) -> Option<TypeValue> {
        if self.name == NULL_TYPE_NAME {
            if !allow_null || !self.contained.is_empty() {
                return None;
            }
            return Some(TypeValue::new(TypeBytecode::Null, true));
        }
        let single_name = || match self.contained.as_slice() {
            [inner] if inner.contained.is_empty() => Some(inner.name.as_str()),
            _ => None,
        };
        if self.name == ENUM_TYPE_NAME || self.name == FLAG_TYPE_NAME {
            let key = names.enum_key(single_name()?)?;
            if names.is_flag(&key) != (self.name == FLAG_TYPE_NAME) {
                return None;
            }
            return Some(TypeValue::enumeration(key, self.is_nullable));
        }
        if self.name == STRUCT_TYPE_NAME {
            return Some(TypeValue::structure(names.struct_key(single_name()?)?, self.is_nullable));
        }
        if self.name == TYPEALIAS_TYPE_NAME {
            // `typealias<Grid>` keeps the nullability of the alias; `typealias<Grid>!` excludes null.
            let mut aliased = names.alias(single_name()?)?;
            if !self.is_nullable {
                aliased.is_nullable = false;
            }
            return Some(aliased);
        }

        if self.name == BUILTIN_TYPE_NAME {
            // `builtin<font>`: a resource of the system.
            let [inner] = self.contained.as_slice() else {
                return None;
            };
            if !inner.contained.is_empty() || !inner.is_nullable {
                return None;
            }
            return Some(TypeValue::handle(HandleType::from_name(&inner.name)?, self.is_nullable));
        }

        let kind = TypeBytecode::from_name(&self.name)?;
        match kind {
            TypeBytecode::List | TypeBytecode::Reference | TypeBytecode::Set => {
                if self.contained.len() != 1 {
                    return None;
                }
            }
            TypeBytecode::Dict => {
                if self.contained.len() != 2 {
                    return None;
                }
            }
            TypeBytecode::Function => {
                if self.contained.is_empty() {
                    return None;
                }
            }
            _ => {
                if !self.contained.is_empty() {
                    return None;
                }
            }
        }

        let mut children = Vec::with_capacity(self.contained.len());
        for (i, child_spec) in self.contained.iter().enumerate() {
            children.push(
                child_spec.resolve_inner(kind == TypeBytecode::Function && i == 0, names)?,
            );
        }

        // A set holds values a dictionary takes as keys.
        if kind == TypeBytecode::Set
            && !children.iter().all(|child| {
                matches!(
                    child.kind,
                    TypeBytecode::Int | TypeBytecode::UnsignedInt | TypeBytecode::Bool | TypeBytecode::Char
                        | TypeBytecode::String | TypeBytecode::Any
                )
            })
        {
            return None;
        }

        Some(TypeValue::with_contained(kind, self.is_nullable, children))
    }

    /// Representation in messages, like [`apica_common::operations::repr_type`]:
    /// `<list<foo>>`.
    pub fn repr(&self) -> String {
        let mut buf = Vec::new();
        let _ = self.format(&mut buf);
        format!("<{}>", String::from_utf8_lossy(&buf))
    }

    pub fn format(&self, io: &mut dyn Write) -> Result<(), InternalError> {
        write!(io, "{}", self.name).map_err(|_| InternalError::WriteFailed)?;
        if !self.contained.is_empty() {
            write!(io, "<").map_err(|_| InternalError::WriteFailed)?;
            for (i, c) in self.contained.iter().enumerate() {
                if i > 0 {
                    write!(io, ", ").map_err(|_| InternalError::WriteFailed)?;
                }
                c.format(io)?;
            }
            write!(io, ">").map_err(|_| InternalError::WriteFailed)?;
        }
        if !self.is_nullable && self.name != NULL_TYPE_NAME {
            write!(io, "!").map_err(|_| InternalError::WriteFailed)?;
        }
        Ok(())
    }
}