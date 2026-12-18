//! Reading the declarations of the structures.

use apica_common::bytecodes::TypeBytecode;
use apica_common::values::TypeValue;
use crate::core::analyzer::Analyzer;
use crate::nodes::declarations::func_decl::NodeFunctionDeclaration;
use crate::nodes::declarations::structure::MemberKind;
use crate::nodes::node::{Node, NodeContent};
use crate::utils::position::Position;
use super::symbols::{
    StructConstructorSymbol, StructFieldSymbol, StructMethodSymbol, StructStaticSymbol,
    StructSymbol,
};

impl Analyzer<'_> {
    /// Records the names of the structures of the current module, before any type is
    /// resolved: attributes and signatures can then name every structure.
    pub(crate) fn register_struct_names(&mut self, root: &mut [Node]) {
        for node in root.iter() {
            let NodeContent::StructDecl(decl) = &node.content else {
                continue;
            };
            let pos = node.position;
            if crate::utils::type_spec::is_builtin_type_name(&decl.name) {
                self.report_error(
                    pos,
                    format!("`{}` is a builtin type name and cannot be used as a structure name", decl.name),
                );
                continue;
            }
            let key = self.qualify(&decl.name);
            if self.structs.contains_key(&key) || self.enums.contains_key(&key) {
                let first = self.structs.get(&key).map(|s| s.position)
                    .or_else(|| self.enums.get(&key).and_then(|e| e.position))
                    .unwrap_or_else(Position::empty);
                self.report_error_with(pos, format!("`{}` is already declared", decl.name), Self::first_place(first));
                continue;
            }
            if decl.is_exported {
                self.export_name(&decl.name);
            }
            crate::core::lints::naming::check(crate::core::lints::naming::NameKind::Type, &decl.name, pos, self);
            self.note_deprecation(pos, &key, &decl.name);
            self.add_reference(pos, pos, false);
            self.structs.insert(
                key.clone(),
                StructSymbol {
                    name: key,
                    position: pos,
                    fields: Vec::new(),
                    methods: Vec::new(),
                    constructors: Vec::new(),
                    statics: Vec::new(),
                },
            );
        }
    }

    /// Resolves the attribute types of the structures of the current module.
    pub(crate) fn register_struct_fields(&mut self, root: &mut [Node]) {
        for node in root.iter() {
            let NodeContent::StructDecl(decl) = &node.content else {
                continue;
            };
            let key = self.qualify(&decl.name);
            if self.structs.get(&key).is_none_or(|s| s.position != node.position) {
                continue;
            }
            let mut fields: Vec<StructFieldSymbol> = Vec::with_capacity(decl.fields.len());
            for field in &decl.fields {
                if let Some(first) = fields.iter().find(|f| f.name == field.name) {
                    let related = Self::first_place(first.position);
                    self.report_error_with(
                        field.position,
                        format!("Attribute `{}` is already declared in `{}`", field.name, decl.name),
                        related,
                    );
                    continue;
                }
                let holds_function = field.field_type.name == "function";
                crate::core::lints::naming::check(crate::core::lints::naming::NameKind::Variable { holds_function }, &field.name, field.position, self);
                let field_type = self.resolve_type(&field.field_type).unwrap_or_else(|| {
                    self.report_error(
                        field.position,
                        format!(
                            "Invalid type {} for attribute `{}` of `{}`{}",
                            field.field_type.repr(),
                            field.name,
                            decl.name,
                            self.type_hint(&field.field_type)
                        ),
                    );
                    Self::make_simple_type(TypeBytecode::Any, true)
                });
                if field_type.struct_name.as_deref() == Some(key.as_str()) && !field_type.is_nullable {
                    self.report_error(
                        field.position,
                        format!(
                            "Attribute `{}` cannot hold a non-nullable `{}`: an instance would \
                             contain itself forever",
                            field.name, decl.name
                        ),
                    );
                }
                self.add_reference(field.position, field.position, false);
                fields.push(StructFieldSymbol {
                    name: field.name.clone(),
                    position: field.position,
                    is_public: field.is_public,
                    is_const: field.is_const,
                    field_type,
                    default_value: None,
                    has_default: field.default_value.is_some(),
                });
            }
            if let Some(symbol) = self.structs.get_mut(&key) {
                symbol.fields = fields;
            }
        }
    }

    /// Adds the constructor or method `decl` to its structure (signature registered).
    pub(crate) fn register_struct_member(&mut self, pos: Position, decl: &NodeFunctionDeclaration) {
        let Some(member) = &decl.member else {
            return;
        };
        let struct_key = self.qualify(&member.struct_name);
        let function_key = self.qualify(&decl.name);
        let Some(symbol) = self.structs.get(&struct_key) else {
            return;
        };
        match member.kind {
            MemberKind::Constructor => {
                let required = decl
                    .params
                    .iter()
                    .filter(|p| p.default_value.is_none() && !p.is_variadic)
                    .count();
                if decl.params.iter().any(|p| p.is_variadic) {
                    self.report_error(pos, "A constructor cannot take a variadic parameter");
                }
                if let Some(symbol) = self.structs.get_mut(&struct_key) {
                    symbol.constructors.push(StructConstructorSymbol {
                        function_key,
                        arity: decl.params.len(),
                        required,
                    });
                }
            }
            MemberKind::Method | MemberKind::Static => {
                if symbol.has_member(&member.member_name) {
                    self.report_duplicate_member(pos, &member.struct_name, &member.member_name);
                    return;
                }
                if let Some(symbol) = self.structs.get_mut(&struct_key) {
                    if member.kind == MemberKind::Static {
                        symbol.statics.push(StructStaticSymbol {
                            name: member.member_name.clone(),
                            key: function_key,
                            is_public: member.is_public,
                            is_function: true,
                            is_const: false,
                            value_type: None,
                            position: pos,
                        });
                        return;
                    }
                    symbol.methods.push(StructMethodSymbol {
                        name: member.member_name.clone(),
                        function_key,
                        is_public: member.is_public,
                        position: pos,
                    });
                }
            }
        }
    }

    fn report_duplicate_member(&mut self, pos: Position, structure: &str, member: &str) {
        self.report_error(pos, format!("`{structure}` already has a member named `{member}`"));
    }

    /// Adds the static attributes of the current module to their structures.
    pub(crate) fn register_static_attributes(&mut self, root: &[Node]) {
        for node in root {
            let NodeContent::VarConstDecl(decl) = &node.content else {
                continue;
            };
            let Some(member) = &decl.member else {
                continue;
            };
            let struct_key = self.qualify(&member.struct_name);
            let key = self.qualify(&decl.name);
            let Some(symbol) = self.structs.get_mut(&struct_key) else {
                continue;
            };
            if symbol.has_member(&member.member_name) {
                self.report_duplicate_member(node.position, &member.struct_name, &member.member_name);
                continue;
            }
            symbol.statics.push(StructStaticSymbol {
                name: member.member_name.clone(),
                key,
                is_public: member.is_public,
                is_function: false,
                is_const: decl.is_const,
                value_type: None,
                position: node.position,
            });
        }
    }

    /// Records the type of the static attribute whose internal name is `name`.
    pub fn set_static_type(&mut self, structure: &str, name: &str, value_type: &TypeValue) {
        let (struct_key, key) = (self.qualify(structure), self.qualify(name));
        if let Some(symbol) = self.structs.get_mut(&struct_key)
            && let Some(member) = symbol.statics.iter_mut().find(|member| member.key == key)
        {
            member.value_type = Some(value_type.clone());
        }
    }

    /// Reports the structures of the current module that have no constructor.
    pub(crate) fn check_struct_constructors(&mut self, root: &[Node]) {
        for node in root {
            let NodeContent::StructDecl(decl) = &node.content else {
                continue;
            };
            let key = self.qualify(&decl.name);
            if self.structs.get(&key).is_some_and(|s| s.position == node.position && s.constructors.is_empty()) {
                self.report_error(
                    node.position,
                    format!("Structure `{}` must declare at least one constructor", decl.name),
                );
            }
        }
    }

    /// Constructor of `struct_key` to call with `argc` arguments: the one taking exactly
    /// `argc` parameters, else the only one accepting them thanks to default values.
    pub fn constructor_for(&self, struct_key: &str, argc: usize) -> Result<String, String> {
        let Some(symbol) = self.structs.get(struct_key) else {
            return Err(format!("Unknown structure `{struct_key}`"));
        };
        if let Some(ctor) = symbol.constructors.iter().find(|c| c.arity == argc) {
            return Ok(ctor.function_key.clone());
        }
        let candidates: Vec<&StructConstructorSymbol> = symbol
            .constructors
            .iter()
            .filter(|c| c.required <= argc && argc <= c.arity)
            .collect();
        match candidates.as_slice() {
            [single] => Ok(single.function_key.clone()),
            [] => {
                let mut arities: Vec<String> =
                    symbol.constructors.iter().map(|c| c.arity.to_string()).collect();
                arities.sort();
                Err(format!(
                    "`{}` has no constructor taking {argc} argument(s) (constructors take {})",
                    symbol.plain_name(),
                    arities.join(", ")
                ))
            }
            _ => Err(format!(
                "Ambiguous call: several constructors of `{}` accept {argc} argument(s)",
                symbol.plain_name()
            )),
        }
    }
}
