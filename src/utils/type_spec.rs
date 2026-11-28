use apica_common::bytecodes::TypeBytecode;
use apica_common::utils::InternalError;
use apica_common::values::TypeValue;
use std::io::Write;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TypeSpec {
    pub name: String,
    pub is_nullable: bool,
    pub contained: Vec<TypeSpec>,
}

impl TypeSpec {
    pub fn resolve(&self) -> Option<TypeValue> {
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
            _ => {
                if !self.contained.is_empty() {
                    return None;
                }
            }
        }

        let mut children = Vec::with_capacity(self.contained.len());
        for child_spec in &self.contained {
            children.push(child_spec.resolve()?);
        }

        Some(TypeValue {
            kind,
            is_nullable: self.is_nullable,
            contained: children,
        })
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
        if !self.is_nullable {
            write!(io, "!").map_err(|_| InternalError::WriteFailed)?;
        }
        Ok(())
    }
}