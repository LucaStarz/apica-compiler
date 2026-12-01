use apica_common::bytecodes::TypeBytecode;
use apica_common::utils::InternalError;
use apica_common::values::TypeValue;
use std::io::Write;

/// Written as the return type of `function<…>` for a function that returns nothing.
pub const NULL_TYPE_NAME: &str = "null";
/// `enum<Name>`: a value of the enumeration `Name`, a `uint` at runtime.
pub const ENUM_TYPE_NAME: &str = "enum";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TypeSpec {
    pub name: String,
    pub is_nullable: bool,
    pub contained: Vec<TypeSpec>,
}

impl TypeSpec {
    /// Resolves the type; `enum_key` gives the internal name of the enumeration a
    /// written name designates, if any.
    pub fn resolve(&self, enum_key: &dyn Fn(&str) -> Option<String>) -> Option<TypeValue> {
        self.resolve_inner(false, enum_key)
    }

    /// `null` names the return type of a function that returns nothing, so it is only
    /// accepted as the first type of `function<…>` (`allow_null`).
    fn resolve_inner(&self, allow_null: bool, enum_key: &dyn Fn(&str) -> Option<String>) -> Option<TypeValue> {
        if self.name == NULL_TYPE_NAME {
            if !allow_null || !self.contained.is_empty() {
                return None;
            }
            return Some(TypeValue::new(TypeBytecode::Null, true));
        }
        if self.name == ENUM_TYPE_NAME {
            let [inner] = self.contained.as_slice() else {
                return None;
            };
            if !inner.contained.is_empty() {
                return None;
            }
            return Some(TypeValue::enumeration(enum_key(&inner.name)?, self.is_nullable));
        }

        let kind = TypeBytecode::from_name(&self.name)?;
        match kind {
            TypeBytecode::List | TypeBytecode::Reference => {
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
                child_spec.resolve_inner(kind == TypeBytecode::Function && i == 0, enum_key)?,
            );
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