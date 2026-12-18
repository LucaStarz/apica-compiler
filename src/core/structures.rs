//! Structures in the analyzer: registration of `struct` declarations, their
//! attributes, constructors and methods, access rules and mutation tracking.

use std::collections::{HashMap, HashSet};
use apica_common::bytecodes::TypeBytecode;
use apica_common::constants::app_info::{APP_INFO_FIELDS, APP_INFO_STRUCT_NAME};
use apica_common::constants::move_result::{MOVE_RESULT_FIELDS, MOVE_RESULT_STRUCT_NAME};
use apica_common::constants::particles::{PARTICLE_CONFIG_FIELDS, PARTICLE_CONFIG_STRUCT_NAME};
use apica_common::operations::repr_type;
use apica_common::utils::InternalError;
use apica_common::values::TypeValue;
use crate::core::analyzer::Analyzer;
use crate::nodes::declarations::func_decl::NodeFunctionDeclaration;
use crate::nodes::declarations::structure::{
    InstanceLayout, MemberKind, NodeStructDeclaration, THIS_NAME, display_name,
};
use crate::nodes::node::{Node, NodeContent};
use crate::utils::position::Position;
use crate::utils::token::TokenKind;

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
        .chain(apica_common::constants::shapes::BUILTIN_SHAPES.iter().map(|&(name, fields)| {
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
    fn has_member(&self, name: &str) -> bool {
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

/// What a method does to its instance, found while its body is analyzed.
#[derive(Debug, Clone, Default)]
pub struct MethodEffects {
    /// Assigns an attribute of `this`, or lets `this` escape.
    pub mutates: bool,
    /// Methods called on `this` (or on one of its attributes): the method mutates its
    /// instance when one of them does.
    pub calls: HashSet<String>,
}

/// A call to a method whose receiver must not change: an error when the method turns
/// out to modify its instance (known once every method is analyzed).
#[derive(Debug, Clone)]
pub struct ReceiverCheck {
    pub module: usize,
    pub position: Position,
    pub method_key: String,
    pub reason: String,
}

/// Where the receiver of a method or the owner of an attribute lives.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PlaceRoot {
    /// `this` inside a constructor or a method.
    This,
    /// A variable holding the instance.
    Variable { name: String, is_const: bool },
    /// The instance designated by a reference (`r.x`, `(*r).x`).
    Reference,
    /// A value with no variable behind it (`make().x`).
    Temporary,
}

#[derive(Debug, Clone)]
pub struct PlaceInfo {
    pub root: PlaceRoot,
    /// First constant attribute on the path from the root (`v.constant.x`).
    pub const_field: Option<String>,
}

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

    /// Records a use of `this` outside a `this.member` access: the method may then
    /// modify its instance through it.
    pub fn note_this_use(&mut self) {
        if std::mem::take(&mut self.this_as_receiver) {
            return;
        }
        self.mark_current_method_mutating();
    }

    pub fn mark_current_method_mutating(&mut self) {
        if let Some(current) = &self.current_member
            && current.kind == MemberKind::Method
        {
            self.method_effects.entry(current.function_key.clone()).or_default().mutates = true;
        }
    }

    /// Where the instance `node` designates lives.
    pub fn place_info(&self, node: &Node) -> PlaceInfo {
        let target = node.effective();
        match &target.content {
            NodeContent::VarConstCall(vc) if vc.name == THIS_NAME && self.current_member.is_some() => {
                PlaceInfo { root: PlaceRoot::This, const_field: None }
            }
            _ if target.info.associated_type.kind == TypeBytecode::Reference => {
                PlaceInfo { root: PlaceRoot::Reference, const_field: None }
            }
            NodeContent::VarConstCall(vc) if vc.function.is_none() => {
                match self.lookup_symbol(&vc.name) {
                    Some(sym) => PlaceInfo {
                        root: PlaceRoot::Variable { name: vc.name.clone(), is_const: sym.is_const },
                        const_field: None,
                    },
                    None => PlaceInfo { root: PlaceRoot::Temporary, const_field: None },
                }
            }
            NodeContent::UnaryOp(op) if op.operator == TokenKind::Star => {
                PlaceInfo { root: PlaceRoot::Reference, const_field: None }
            }
            NodeContent::BinaryOp(op) if op.field_index.is_some() => {
                let mut info = self.place_info(&op.left);
                if info.const_field.is_none()
                    && let Some(field) = self.field_of_access(op)
                    && field.is_const
                {
                    info.const_field = Some(field.name.clone());
                }
                info
            }
            // An element lives where its collection does.
            NodeContent::BinaryOp(op) if op.operator == TokenKind::LeftBracket && op.right.is_some() => {
                self.place_info(&op.left)
            }
            _ => PlaceInfo { root: PlaceRoot::Temporary, const_field: None },
        }
    }

    /// Attribute read by the access `op` (`left.field`).
    pub fn field_of_access(&self, op: &crate::nodes::operations::binary_op::NodeBinaryOperation) -> Option<&StructFieldSymbol> {
        let key = Self::struct_of_type(&op.left.effective().info.associated_type)?;
        self.structs.get(key)?.fields.get(op.field_index? as usize)
    }

    /// Checks that the attribute accessed by `node` (`place.field`) may be modified at
    /// `pos` (assignment, `++`, `--`, element assignment).
    pub fn check_field_mutation(&mut self, node: &Node, pos: Position) {
        let NodeContent::BinaryOp(op) = &node.content else {
            return;
        };
        let Some(field) = self.field_of_access(op).cloned() else {
            return;
        };
        let place = self.place_info(&op.left);
        match &place.root {
            PlaceRoot::Temporary => {
                self.report_error(
                    pos,
                    "Cannot modify an attribute of a temporary value: store the instance in a \
                     variable first",
                );
                return;
            }
            PlaceRoot::Variable { name, is_const } => {
                if *is_const {
                    self.report_error(pos, format!("Cannot modify an attribute of the constant `{}`", display_name(name)));
                    return;
                }
                self.mark_symbol_mutated(name);
            }
            PlaceRoot::This => self.mark_current_method_mutating(),
            PlaceRoot::Reference => {}
        }
        if let Some(const_field) = &place.const_field {
            self.report_error(pos, format!("Cannot modify the constant attribute `{const_field}`"));
            return;
        }
        if !field.is_const {
            return;
        }

        // A constant attribute: only `this.field = …` in a constructor, once.
        let direct_this = place.root == PlaceRoot::This
            && matches!(&op.left.content, NodeContent::VarConstCall(vc) if vc.name == THIS_NAME);
        let owner = Self::struct_of_type(&op.left.effective().info.associated_type).map(str::to_string);
        let in_own_constructor = self.current_member.as_ref().is_some_and(|m| {
            m.kind == MemberKind::Constructor && Some(&m.struct_key) == owner.as_ref()
        });
        if !(direct_this && in_own_constructor) {
            self.report_error(
                pos,
                format!(
                    "Cannot modify the constant attribute `{}`: it is only assigned by a constructor",
                    field.name
                ),
            );
            return;
        }
        let count = self
            .current_member
            .as_mut()
            .map(|m| {
                let c = m.const_assignments.entry(field.name.clone()).or_default();
                *c += 1;
                *c
            })
            .unwrap_or_default();
        if count > 1 || field.has_default {
            self.report_error(
                pos,
                format!(
                    "The constant attribute `{}` can only be assigned once{}",
                    field.name,
                    if field.has_default { ": it already has a default value" } else { "" }
                ),
            );
        }
    }

    /// Whether the member `name` of `symbol` (an attribute or a method) can be used from
    /// the code being analyzed: public, or used by a member of the same structure.
    pub fn can_access_member(&self, symbol: &StructSymbol, is_public: bool) -> bool {
        is_public || self.current_member.as_ref().is_some_and(|m| m.struct_key == symbol.name)
    }

    /// Records a call of the method `method_key` on the instance `receiver`.
    pub fn note_method_call(&mut self, receiver: &Node, method_key: &str, pos: Position) {
        let place = self.place_info(receiver);
        let reason = match &place.root {
            PlaceRoot::This => {
                if let Some(current) = &self.current_member
                    && current.kind == MemberKind::Method
                {
                    let caller = current.function_key.clone();
                    self.method_effects
                        .entry(caller)
                        .or_default()
                        .calls
                        .insert(method_key.to_string());
                }
                place
                    .const_field
                    .as_ref()
                    .map(|f| format!("the constant attribute `{f}`"))
            }
            PlaceRoot::Variable { name, is_const } => {
                if *is_const {
                    Some(format!("the constant `{}`", display_name(name)))
                } else {
                    let name = name.clone();
                    self.mark_symbol_mutated(&name);
                    place.const_field.as_ref().map(|f| format!("the constant attribute `{f}`"))
                }
            }
            PlaceRoot::Reference => place.const_field.as_ref().map(|f| format!("the constant attribute `{f}`")),
            PlaceRoot::Temporary => Some("a temporary value".to_string()),
        };
        if let Some(reason) = reason {
            self.receiver_checks.push(ReceiverCheck {
                module: self.current_module,
                position: pos,
                method_key: method_key.to_string(),
                reason,
            });
        }
    }

    /// Methods that modify their instance: directly, or by calling such a method on it.
    pub(crate) fn mutating_methods(&self) -> HashSet<String> {
        let mut mutating: HashSet<String> = self
            .method_effects
            .iter()
            .filter(|(_, e)| e.mutates)
            .map(|(k, _)| k.clone())
            .collect();
        loop {
            let before = mutating.len();
            for (key, effects) in &self.method_effects {
                if !mutating.contains(key) && effects.calls.iter().any(|c| mutating.contains(c)) {
                    mutating.insert(key.clone());
                }
            }
            if mutating.len() == before {
                return mutating;
            }
        }
    }

    /// Reports the calls of a modifying method on a receiver that must not change, in the
    /// current module.
    pub(crate) fn report_receiver_checks(&mut self, mutating: &HashSet<String>) {
        let module = self.current_module;
        let checks: Vec<ReceiverCheck> = self
            .receiver_checks
            .iter()
            .filter(|c| c.module == module && mutating.contains(&c.method_key))
            .cloned()
            .collect();
        for check in checks {
            self.report_error(
                check.position,
                format!(
                    "`{}` modifies its instance and cannot be called on {}",
                    display_name(&check.method_key),
                    check.reason
                ),
            );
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

/// Whether running `node` always assigns `this.field` (a sequence that assigns it, or
/// an `if` / `else`, or a `switch` that always runs a branch, whose every branch does).
fn assigns_field(node: &Node, field: &str) -> bool {
    match &node.content {
        NodeContent::Compound(compound) => compound.nodes.iter().any(|n| assigns_field(n, field)),
        NodeContent::IfElse(if_else) => {
            assigns_field(&if_else.if_body, field)
                && if_else.else_body.as_deref().is_some_and(|e| assigns_field(e, field))
        }
        NodeContent::Switch(switch) => {
            switch.cases.iter().all(|case| assigns_field(&case.body, field))
                && switch.default_body.as_deref().map_or(switch.is_exhaustive, |d| assigns_field(d, field))
        }
        NodeContent::BinaryOp(op) if op.operator == TokenKind::Equals => {
            let NodeContent::BinaryOp(access) = &op.left.content else {
                return false;
            };
            access.operator == TokenKind::Dot
                && matches!(&access.left.content, NodeContent::VarConstCall(vc) if vc.name == THIS_NAME)
                && matches!(access.right.as_deref().map(|r| &r.content),
                    Some(NodeContent::VarConstCall(vc)) if vc.name == field)
        }
        _ => false,
    }
}
