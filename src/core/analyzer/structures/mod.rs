//! Structures in the analyzer: registration of `struct` declarations, their
//! attributes, constructors and methods, access rules and mutation tracking.

mod mutations;
mod registration;
mod symbols;

use std::collections::HashMap;
use apica_common::bytecodes::TypeBytecode;
use apica_common::operations::repr_type;
use apica_common::utils::InternalError;
use apica_common::values::TypeValue;
use crate::core::analyzer::Analyzer;
use crate::nodes::declarations::func_decl::NodeFunctionDeclaration;
use crate::nodes::declarations::structure::{
    InstanceLayout, MemberKind, NodeStructDeclaration, THIS_NAME,
};
use crate::nodes::node::{Node, NodeContent};
use crate::utils::position::Position;
use mutations::assigns_field;

pub use mutations::{MethodEffects, PlaceRoot, ReceiverCheck};
pub use symbols::{
    CurrentMember, StructSymbol,
};

impl Analyzer<'_> {
    /// Structure whose attributes a value of `ty` gives access to: `struct<S>` or
    /// `reference<struct<S>>`.
    pub fn struct_of_type(ty: &TypeValue) -> Option<&str> {
        match ty.kind {
            TypeBytecode::Struct => ty.struct_name.as_deref(),
            TypeBytecode::Reference => ty
                .contained
                .first()
                .filter(|inner| inner.kind == TypeBytecode::Struct)
                .and_then(|inner| inner.struct_name.as_deref()),
            _ => None,
        }
    }

    /// Internal name of the structure written `written` (`Vector2`, `Maths::Vector2`).
    pub fn resolve_struct_name(&self, written: &str) -> Option<String> {
        if self.structs.contains_key(written) && written.contains("::") {
            return Some(written.to_string());
        }
        let segments: Vec<String> = written.split("::").map(str::to_string).collect();
        let (name, path) = segments.split_last()?;
        let key = if path.is_empty() {
            self.qualify(name)
        } else {
            self.resolve_imported_name(path, name).ok()?
        };
        self.structs.contains_key(&key).then_some(key)
    }

    /// Structure named by `node` when it is the left side of `Name.member`, not shadowed by a
    /// variable.
    pub fn struct_access_target(&self, node: &Node) -> Option<String> {
        match &node.content {
            NodeContent::VarConstCall(call) if self.lookup_symbol(&call.name).is_none() => {
                self.resolve_struct_name(&call.name)
            }
            NodeContent::PackageCall(package) => {
                let (path, inner) = package.flatten();
                let NodeContent::VarConstCall(call) = &inner.content else {
                    return None;
                };
                self.resolve_struct_name(&format!("{}::{}", path.join("::"), call.name))
            }
            _ => None,
        }
    }

    /// Name of `key` in the current module: without the prefix of the module if it is its own.
    pub fn name_here(&self, key: &str) -> String {
        let plain = Self::plain_name(key);
        if self.qualify(plain) == key { plain.to_string() } else { key.to_string() }
    }

    /// Analyzes the default values of the attributes, where the declaration is.
    pub fn analyze_struct_declaration(&mut self, decl: &mut NodeStructDeclaration) -> Result<(), InternalError> {
        let key = self.qualify(&decl.name);
        let Some(symbol) = self.structs.get(&key).cloned() else {
            return Ok(());
        };
        let mut defaults = Vec::with_capacity(symbol.fields.len());
        for field in &mut decl.fields {
            let Some(expr) = &mut field.default_value else {
                continue;
            };
            let Some((_, field_symbol)) = symbol.field(&field.name) else {
                continue;
            };
            let outer_member = self.current_member.replace(CurrentMember::of_structure(key.clone()));
            let result = expr.analyze(self);
            self.current_member = outer_member;
            result?;
            let actual = expr.effective().info.associated_type.clone();
            if expr.effective().info.is_void {
                self.report_error(expr.position, "Cannot use a void expression as default value");
            } else if !Self::is_type_compatible(&field_symbol.field_type, &actual) {
                self.report_error(
                    expr.position,
                    format!(
                        "Default value of `{}` expects {}, got {}",
                        field.name,
                        repr_type(&field_symbol.field_type),
                        repr_type(&actual)
                    ),
                );
            }
            Self::coerce(expr, &field_symbol.field_type);
            defaults.push((field.name.clone(), (**expr).clone()));
        }
        if let Some(symbol) = self.structs.get_mut(&key) {
            for (name, value) in defaults {
                if let Some(field) = symbol.fields.iter_mut().find(|f| f.name == name) {
                    field.default_value = Some(value);
                }
            }
        }
        Ok(())
    }

    /// Enters the body of a constructor or a method: declares `this`, a reference to the
    /// instance. Returns the member that was being analyzed, for [`Self::exit_member`].
    pub(crate) fn enter_member(&mut self, decl: &NodeFunctionDeclaration, pos: Position) -> Option<Option<CurrentMember>> {
        let member = decl.member.as_ref()?;
        let struct_key = self.qualify(&member.struct_name);
        if member.kind == MemberKind::Static {
            return Some(self.current_member.replace(CurrentMember::of_structure(struct_key)));
        }
        let this_type = TypeValue::with_contained(
            TypeBytecode::Reference,
            false,
            vec![TypeValue::structure(struct_key.clone(), false)],
        );
        self.declare_symbol(
            pos,
            crate::core::analyzer::Symbol {
                name: THIS_NAME.to_string(),
                is_const: true,
                is_global: false,
                is_parameter: true,
                var_type: this_type,
                const_value: None,
                known_content: None,
                position: pos,
                used: true,
                mutated: true,
            },
        );
        let function_key = self.qualify(&decl.name);
        if member.kind == MemberKind::Method {
            self.method_effects.entry(function_key.clone()).or_default();
        }
        Some(self.current_member.replace(CurrentMember {
            struct_key,
            kind: member.kind,
            function_key,
            const_assignments: HashMap::new(),
        }))
    }

    /// Leaves a constructor or a method. For a constructor, checks that every required
    /// attribute is assigned and gives the declaration the layout of its instance.
    pub(crate) fn exit_member(&mut self, decl: &mut NodeFunctionDeclaration, pos: Position, previous: Option<CurrentMember>) {
        let current = std::mem::replace(&mut self.current_member, previous);
        let (Some(current), Some(member)) = (current, &mut decl.member) else {
            return;
        };
        if current.kind != MemberKind::Constructor {
            return;
        }
        let Some(symbol) = self.structs.get(&current.struct_key).cloned() else {
            return;
        };
        for field in &symbol.fields {
            let required = !field.field_type.is_nullable
                && !field.has_default
                && field.field_type.kind != TypeBytecode::Any;
            if required && !assigns_field(&decl.body, &field.name) {
                self.report_error(
                    pos,
                    format!(
                        "This constructor of `{}` must assign `this.{}`: the attribute is not \
                         nullable and has no default value",
                        symbol.plain_name(),
                        field.name
                    ),
                );
            }
        }
        member.instance = Some(InstanceLayout {
            struct_key: current.struct_key,
            fields: symbol
                .fields
                .iter()
                .map(|f| (f.name.clone(), f.default_value.clone()))
                .collect(),
        });
    }

    /// Whether the member `name` of `symbol` (an attribute or a method) can be used from
    /// the code being analyzed: public, or used by a member of the same structure.
    pub fn can_access_member(&self, symbol: &StructSymbol, is_public: bool) -> bool {
        is_public || self.current_member.as_ref().is_some_and(|m| m.struct_key == symbol.name)
    }
}
