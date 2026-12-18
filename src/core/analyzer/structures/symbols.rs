//! What the analyzer knows of a structure.

use std::collections::HashMap;
use apica_common::constants::geometry::move_result::{MOVE_RESULT_FIELDS, MOVE_RESULT_STRUCT_NAME};
use apica_common::constants::graphics::particles::{
    PARTICLE_CONFIG_FIELDS, PARTICLE_CONFIG_STRUCT_NAME,
};
use apica_common::constants::system::app_info::{APP_INFO_FIELDS, APP_INFO_STRUCT_NAME};
use apica_common::values::TypeValue;
use crate::core::analyzer::Analyzer;
use crate::nodes::declarations::structure::MemberKind;
use crate::nodes::node::Node;
use crate::utils::position::Position;

#[derive(Debug, Clone)]
pub struct StructFieldSymbol {
    pub name: String,
    pub position: Position,
    pub is_public: bool,
    pub is_const: bool,
    pub field_type: TypeValue,
    /// Analyzed default value, set when the declaration itself is analyzed.
    pub default_value: Option<Node>,
    pub has_default: bool,
}

#[derive(Debug, Clone)]
pub struct StructMethodSymbol {
    pub name: String,
    /// Internal name of the function implementing the method.
    pub function_key: String,
    pub is_public: bool,
    pub position: Position,
}

/// A member of the structure itself (`Enemy.MAX_LIFE`, `Vector2.zero()`).
#[derive(Debug, Clone)]
pub struct StructStaticSymbol {
    pub name: String,
    /// Internal name of the function or of the global variable behind it.
    pub key: String,
    pub is_public: bool,
    pub is_function: bool,
    /// Of a `static const` attribute.
    pub is_const: bool,
    /// Type of an attribute, known once its declaration is analyzed.
    pub value_type: Option<TypeValue>,
    pub position: Position,
}

#[derive(Debug, Clone)]
pub struct StructConstructorSymbol {
    pub function_key: String,
    /// Number of parameters, and of parameters without default value.
    pub arity: usize,
    pub required: usize,
}

/// A user structure.
#[derive(Debug, Clone)]
pub struct StructSymbol {
    /// Internal name (`Vector2`, `src/maths::Vector2`).
    pub name: String,
    pub position: Position,
    pub fields: Vec<StructFieldSymbol>,
    pub methods: Vec<StructMethodSymbol>,
    pub constructors: Vec<StructConstructorSymbol>,
    pub statics: Vec<StructStaticSymbol>,
}

impl StructSymbol {
    /// The builtin structure `name`: public attributes (name and type), read-only unless
    /// `is_modifiable`, no constructor (only the system builds instances).
    fn builtin(
        name: &str,
        is_modifiable: bool,
        fields: impl Iterator<Item = (&'static str, TypeValue)>,
    ) -> Self {
        Self {
            name: name.to_string(),
            position: Position::empty(),
            fields: fields
                .map(|(name, field_type)| StructFieldSymbol {
                    name: name.to_string(),
                    position: Position::empty(),
                    is_public: true,
                    is_const: !is_modifiable,
                    field_type,
                    default_value: None,
                    has_default: false,
                })
                .collect(),
            methods: Vec::new(),
            constructors: Vec::new(),
            statics: Vec::new(),
        }
    }

    /// Every builtin structure, by name.
    pub fn builtins() -> HashMap<String, Self> {
        let app_info = APP_INFO_FIELDS
            .iter()
            .map(|field| (field.name, TypeValue::new(field.field_type, field.spec.is_some())));
        let move_result = MOVE_RESULT_FIELDS.iter().map(|&(name, kind)| (name, TypeValue::new(kind, false)));
        let particles = PARTICLE_CONFIG_FIELDS.iter().map(|field| {
            let ty = match field.handle {
                Some(handle) => TypeValue::handle(handle, false),
                None => TypeValue::new(field.kind, false),
            };
            (field.name, ty)
        });
        [
            Self::builtin(APP_INFO_STRUCT_NAME, false, app_info),
            Self::builtin(MOVE_RESULT_STRUCT_NAME, false, move_result),
            Self::builtin(PARTICLE_CONFIG_STRUCT_NAME, true, particles),
        ]
        .into_iter()
        .chain(apica_common::constants::geometry::shapes::BUILTIN_SHAPES.iter().map(|&(name, fields)| {
            Self::builtin(name, false, fields.iter().map(|&(field, kind)| (field, TypeValue::new(kind, false))))
        }))
        .map(|symbol| (symbol.name.clone(), symbol))
        .collect()
    }

    pub fn field(&self, name: &str) -> Option<(usize, &StructFieldSymbol)> {
        self.fields.iter().enumerate().find(|(_, f)| f.name == name)
    }

    pub fn method(&self, name: &str) -> Option<&StructMethodSymbol> {
        self.methods.iter().find(|m| m.name == name)
    }

    pub fn static_member(&self, name: &str) -> Option<&StructStaticSymbol> {
        self.statics.iter().find(|member| member.name == name)
    }

    /// Whether a member of any kind is named `name`.
    pub(super) fn has_member(&self, name: &str) -> bool {
        self.field(name).is_some() || self.method(name).is_some() || self.static_member(name).is_some()
    }

    pub fn plain_name(&self) -> &str {
        Analyzer::plain_name(&self.name)
    }
}

/// Constructor or method being analyzed.
#[derive(Debug, Clone)]
pub struct CurrentMember {
    pub struct_key: String,
    pub kind: MemberKind,
    pub function_key: String,
    /// Constant attributes assigned so far by the constructor being analyzed.
    pub const_assignments: HashMap<String, usize>,
}

impl CurrentMember {
    /// Code of the structure `struct_key` that has no instance: the value of an attribute.
    pub fn of_structure(struct_key: String) -> Self {
        Self {
            struct_key,
            kind: MemberKind::Static,
            function_key: String::new(),
            const_assignments: HashMap::new(),
        }
    }
}
