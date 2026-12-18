//! The types: reading them, comparing them, converting to them.

use apica_common::operations as ops;
use apica_common::bytecodes::TypeBytecode;
use apica_common::constants::system::files::BUILTIN_PACKAGE_NAME;
use apica_common::results::Element;
use apica_common::values::{BUILTIN_TYPE_NAME, TypeValue, Value};
use crate::nodes::declarations::type_alias::NodeTypeAlias;
use crate::nodes::node::{Node, NodeContent};
use crate::utils::suggest;
use crate::utils::constants::{lookup_builtin_constant, lookup_builtin_function};
use crate::utils::position::Position;
use crate::utils::type_spec::{ENUM_TYPE_NAME, STRUCT_TYPE_NAME, TypeSpec, is_builtin_type_name};
use super::Analyzer;

impl crate::utils::type_spec::TypeNames for Analyzer<'_> {
    fn enum_key(&self, written: &str) -> Option<String> {
        self.resolve_enum_name(written)
    }

    fn struct_key(&self, written: &str) -> Option<String> {
        self.resolve_struct_name(written)
    }

    fn is_flag(&self, key: &str) -> bool {
        self.enums.get(key).is_some_and(|e| e.is_flag)
    }

    fn alias(&self, written: &str) -> Option<TypeValue> {
        let key = self.resolve_alias_name(written)?;
        self.type_aliases.get(&key).cloned()
    }
}

impl<'a> Analyzer<'a> {
    /// Hint for `name`, which is not declared: a variable, a function or a type of the current
    /// file that looks like it, or the builtin that has this name.
    pub fn name_hint(&self, name: &str) -> String {
        if lookup_builtin_function(name).is_some() || lookup_builtin_constant(name).is_some() {
            return suggest::did_you_mean(&format!("{BUILTIN_PACKAGE_NAME}::{name}"));
        }
        let mut names: Vec<&str> = Vec::new();
        let mut scope = Some(self.current_scope);
        while let Some(index) = scope {
            names.extend(self.scopes[index].symbols.keys().map(String::as_str));
            scope = self.scopes[index].parent;
        }
        let functions = self.functions.keys();
        names.extend(functions.chain(self.structs.keys()).chain(self.enums.keys()).filter_map(|key| self.local_name(key)));
        suggest::hint(name, names)
    }

    /// Hint for the type `spec`, which does not exist.
    pub fn type_hint(&self, spec: &TypeSpec) -> String {
        let hint = |name: &str, keys: &mut dyn Iterator<Item = &String>| {
            suggest::hint(name, keys.filter_map(|key| match key.starts_with(BUILTIN_PACKAGE_NAME) {
                true => Some(key.as_str()),
                false => self.local_name(key),
            }))
        };
        if let [inner] = spec.contained.as_slice() {
            if spec.name == ENUM_TYPE_NAME && self.resolve_enum_name(&inner.name).is_none() {
                return hint(&inner.name, &mut self.enums.keys());
            }
            if spec.name == STRUCT_TYPE_NAME && self.resolve_struct_name(&inner.name).is_none() {
                return hint(&inner.name, &mut self.structs.keys());
            }
            if spec.name == crate::utils::type_spec::TYPEALIAS_TYPE_NAME && self.resolve_alias_name(&inner.name).is_none() {
                return hint(&inner.name, &mut self.type_aliases.keys());
            }
            if spec.name == crate::utils::type_spec::FLAG_TYPE_NAME
                && let Some(key) = self.resolve_enum_name(&inner.name)
                && !self.enums[&key].is_flag
            {
                return suggest::did_you_mean(&format!("{ENUM_TYPE_NAME}<{}>", inner.name));
            }
            if spec.name == ENUM_TYPE_NAME
                && let Some(key) = self.resolve_enum_name(&inner.name)
                && self.enums[&key].is_flag
            {
                return suggest::did_you_mean(&format!("{}<{}>", crate::utils::type_spec::FLAG_TYPE_NAME, inner.name));
            }
        }
        if matches!(
            spec.name.as_str(),
            ENUM_TYPE_NAME | STRUCT_TYPE_NAME | BUILTIN_TYPE_NAME | crate::utils::type_spec::FLAG_TYPE_NAME | crate::utils::type_spec::TYPEALIAS_TYPE_NAME
        ) {
            return String::new();
        }
        if is_builtin_type_name(&spec.name) {
            return spec.contained.iter().map(|inner| self.type_hint(inner)).find(|hint| !hint.is_empty()).unwrap_or_default();
        }
        if self.resolve_struct_name(&spec.name).is_some() {
            return suggest::did_you_mean(&format!("{STRUCT_TYPE_NAME}<{}>", spec.name));
        }
        if let Some(key) = self.resolve_enum_name(&spec.name) {
            let kind = if self.enums[&key].is_flag { crate::utils::type_spec::FLAG_TYPE_NAME } else { ENUM_TYPE_NAME };
            return suggest::did_you_mean(&format!("{kind}<{}>", spec.name));
        }
        if self.resolve_alias_name(&spec.name).is_some() {
            return suggest::did_you_mean(&format!("{}<{}>", crate::utils::type_spec::TYPEALIAS_TYPE_NAME, spec.name));
        }
        suggest::hint(&spec.name, TypeBytecode::SOURCE_NAMEABLE.iter().map(|kind| kind.repr()))
    }

    /// Registers the type aliases of the current module. An alias can use another one,
    /// declared before or after it, but not itself.
    pub(super) fn register_type_aliases(&mut self, root: &[Node]) {
        let mut pending: Vec<(&NodeTypeAlias, Position)> = Vec::new();
        for node in root {
            let NodeContent::TypeAlias(alias) = &node.content else {
                continue;
            };
            let key = self.qualify(&alias.name);
            let first = self.structs.get(&key).map(|s| s.position)
                .or_else(|| self.enums.get(&key).and_then(|e| e.position))
                .or_else(|| pending.iter().find(|(other, _)| other.name == alias.name).map(|(_, p)| *p));
            if let Some(first) = first {
                self.report_error_with(node.position, format!("`{}` is already declared", alias.name), Self::first_place(first));
                continue;
            }
            if is_builtin_type_name(&alias.name) {
                self.report_error(node.position, format!("`{}` is a builtin type name and cannot be used as an alias name", alias.name));
                continue;
            }
            crate::core::lints::naming::check(crate::core::lints::naming::NameKind::Type, &alias.name, node.position, self);
            if alias.is_exported {
                self.export_name(&alias.name);
            }
            self.add_reference(node.position, node.position, false);
            pending.push((alias, node.position));
        }
        // Each round resolves the aliases whose aliases are known.
        while !pending.is_empty() {
            let before = pending.len();
            pending.retain(|(alias, _)| match self.resolve_type(&alias.aliased) {
                Some(resolved) => {
                    self.type_aliases.insert(self.qualify(&alias.name), resolved);
                    false
                }
                None => true,
            });
            if pending.len() == before {
                break;
            }
        }
        fn mentions(spec: &TypeSpec, names: &[&str]) -> bool {
            let named = spec.name == crate::utils::type_spec::TYPEALIAS_TYPE_NAME
                && spec.contained.first().is_some_and(|inner| names.contains(&inner.name.as_str()));
            named || spec.contained.iter().any(|inner| mentions(inner, names))
        }
        let unresolved: Vec<&str> = pending.iter().map(|(alias, _)| alias.name.as_str()).collect();
        for (alias, pos) in &pending {
            let message = if mentions(&alias.aliased, &unresolved) {
                format!("The alias `{}` stands for itself, directly or through another alias", alias.name)
            } else {
                format!("Invalid type {} for the alias `{}`{}", alias.aliased.repr(), alias.name, self.type_hint(&alias.aliased))
            };
            self.report_error(*pos, message);
        }
    }

    /// Resolves a written type, `enum<Name>` included.
    pub fn resolve_type(&self, spec: &TypeSpec) -> Option<TypeValue> {
        spec.resolve(self)
    }

    /// `[1, 2]` where a `set` is expected: converted into the set, its repeated elements
    /// dropped. Whether `node` is such a list literal, now typed as the set.
    pub fn list_literal_as_set(node: &mut Node, target: &TypeValue) -> bool {
        if target.kind != TypeBytecode::Set || !matches!(node.effective().content, NodeContent::ListLiteral(_)) {
            return false;
        }
        let source = node.effective().info.associated_type.clone();
        if !crate::nodes::operations::binary_op::NodeBinaryOperation::cast_can_succeed(&source, target) {
            return false;
        }
        let mut set = target.clone();
        set.is_nullable = false;
        node.info.coerce_to = Some(set.clone());
        node.info.associated_type = set;
        true
    }

    /// Makes a value stored into a `target`-typed slot (declaration, argument, return)
    /// actually hold that numeric type: integer literals are `uint`, so without this
    /// `const x: int! = 0` would store a `uint` and `~x` would not be `-1`.
    /// Literals are converted at compile time; other values get a `Cast` when emitted.
    /// A literal collection takes the types of its elements from the target: `[1, 2]` given to a
    /// `list<int!>` holds `int`.
    pub fn coerce(node: &mut Node, target: &TypeValue) {
        match &mut node.content {
            NodeContent::ListLiteral(list) if target.kind == TypeBytecode::List => {
                if let Some(element_type) = target.contained.first() {
                    list.element_type = element_type.clone();
                }
                node.info.associated_type = target.clone();
                return;
            }
            NodeContent::DictLiteral(dict) if target.kind == TypeBytecode::Dict => {
                if let [key_type, value_type] = &target.contained[..] {
                    dict.key_type = key_type.clone();
                    dict.value_type = value_type.clone();
                }
                node.info.associated_type = target.clone();
                return;
            }
            _ => {}
        }
        // A value of unknown type (an element of a `list<any>`…) is checked when it is
        // stored: the conversion throws when it does not fit.
        if Self::needs_runtime_check(target, &node.effective().info.associated_type) {
            node.info.coerce_to = Some(target.clone());
            return;
        }
        const NUMERIC: [TypeBytecode; 3] =
            [TypeBytecode::Int, TypeBytecode::UnsignedInt, TypeBytecode::Float];
        let source_kind = node.effective().info.associated_type.kind;
        if !NUMERIC.contains(&target.kind)
            || !NUMERIC.contains(&source_kind)
            || source_kind == target.kind
        {
            return;
        }

        // The converted value is null only if the value was.
        let source_is_nullable = node.effective().info.associated_type.is_nullable;
        let target = &TypeValue { is_nullable: target.is_nullable && source_is_nullable, ..target.clone() };
        if let NodeContent::Literal(lit) = &node.effective().content {
            let converted = ops::convert(&Element::init(lit.value.clone()), target, true);
            if let Ok(element) = converted {
                let mut lit_node = Node::create(
                    NodeContent::Literal(crate::nodes::literals::literal::NodeLiteral {
                        value: element.value,
                    }),
                    node.position,
                );
                lit_node.info.associated_type = target.clone();
                lit_node.info.optimized_modifier =
                    crate::utils::optimized::OptimizedResultModifier::LITERAL;
                node.info.optimized_result = Some(Box::new(lit_node));
                node.info.associated_type = target.clone();
                return;
            }
        }
        node.info.coerce_to = Some(target.clone());
    }

    #[inline]
    pub fn make_simple_type(kind: TypeBytecode, is_nullable: bool) -> TypeValue {
        TypeValue::new(kind, is_nullable)
    }

    pub fn type_of_value(value: &Value) -> TypeValue {
        match value {
            Value::Null => Self::make_simple_type(TypeBytecode::Null, true),
            Value::Integer(v) => Self::make_simple_type(TypeBytecode::Int, v.is_none()),
            Value::UnsignedInteger(v) => {
                Self::make_simple_type(TypeBytecode::UnsignedInt, v.is_none())
            }
            Value::Float(v) => Self::make_simple_type(TypeBytecode::Float, v.is_none()),
            Value::Boolean(v) => Self::make_simple_type(TypeBytecode::Bool, v.is_none()),
            Value::Character(v) => Self::make_simple_type(TypeBytecode::Char, v.is_none()),
            Value::String(v) => Self::make_simple_type(TypeBytecode::String, v.is_none()),
            Value::Error(v) => Self::make_simple_type(TypeBytecode::Error, v.name.is_none()),
            Value::Type(v) => (**v).clone(),
            Value::Reference(v) => v.r#type.clone(),
            Value::List(v) => v.r#type.clone(),
            Value::Dict(v) => TypeValue::with_contained(
                TypeBytecode::Dict,
                v.entries.is_none(),
                vec![v.key_type.clone(), v.value_type.clone()],
            ),
            Value::Function(v) => {
                let mut signature = v.r#type.clone();
                signature.is_nullable = v.address.is_none();
                signature
            }
            Value::Struct(v) => TypeValue::structure(v.name.clone(), v.fields.is_none()),
            Value::Set(v) => TypeValue::with_contained(TypeBytecode::Set, v.items.is_none(), vec![v.r#type.clone()]),
        }
    }

    pub fn is_type_compatible(target: &TypeValue, source: &TypeValue) -> bool {
        if !Self::nullability_fits(target, source) {
            return false;
        }
        if target.can_collect(source) {
            return true;
        }
        // Only a value of the same enumeration (or `as enum<…>`) fits an enumeration,
        // and only a handle of the same kind (or `as font`…) fits a handle.
        if !target.is_nullable && source.is_nullable || target.enum_name.is_some() || target.handle.is_some() {
            return false;
        }
        match target.kind {
            TypeBytecode::Float => matches!(
                source.kind,
                TypeBytecode::Int
                | TypeBytecode::UnsignedInt
                | TypeBytecode::Char
                | TypeBytecode::Bool
            ),
            TypeBytecode::Int => matches!(
                source.kind,
                TypeBytecode::UnsignedInt | TypeBytecode::Char | TypeBytecode::Bool
            ),
            TypeBytecode::UnsignedInt => matches!(
                source.kind,
                TypeBytecode::Int | TypeBytecode::Char | TypeBytecode::Bool
            ),
            TypeBytecode::Char => {
                matches!(source.kind, TypeBytecode::Int | TypeBytecode::UnsignedInt)
            }
            TypeBytecode::Bool => matches!(
                source.kind,
                TypeBytecode::Int
                | TypeBytecode::UnsignedInt
                | TypeBytecode::Float
                | TypeBytecode::Char
            ),
            _ => false,
        }
    }

    /// Whether a value of type `source` stored where `target` is expected must be checked
    /// at runtime, because the compiler does not know its type (`any`) at some depth.
    pub fn needs_runtime_check(target: &TypeValue, source: &TypeValue) -> bool {
        if matches!(target.kind, TypeBytecode::Any | TypeBytecode::Null) {
            return false;
        }
        if source.kind == TypeBytecode::Any {
            return true;
        }
        matches!(target.kind, TypeBytecode::List | TypeBytecode::Dict)
            && target.kind == source.kind
            && target.contained.iter().zip(&source.contained).any(|(t, s)| Self::needs_runtime_check(t, s))
    }

    /// Whether a value of type `source` can never bring a null where `target` excludes it,
    /// at any depth: `list<int!>` does not accept a `list<int>`. Lists and dicts are copied,
    /// so a `list<int>` accepts a `list<int!>` (and a `reference<int>` a `reference<int!>`); a
    /// function accepts parameters at least as nullable as expected.
    pub fn nullability_fits(target: &TypeValue, source: &TypeValue) -> bool {
        if target.kind == TypeBytecode::Any || source.kind == TypeBytecode::Any {
            return true;
        }
        if !target.is_nullable && source.is_nullable {
            return false;
        }
        match target.kind {
            TypeBytecode::Function if source.kind == TypeBytecode::Function => {
                let (Some(expected_ret), Some(actual_ret)) = (target.contained.first(), source.contained.first()) else {
                    return true;
                };
                let return_fits = expected_ret.kind == TypeBytecode::Null || Self::nullability_fits(expected_ret, actual_ret);
                return_fits
                    && target.contained[1..]
                        .iter()
                        .zip(&source.contained[1..])
                        .all(|(expected, actual)| Self::nullability_fits(actual, expected))
            }
            _ => target.contained.iter().zip(&source.contained).all(|(t, s)| Self::nullability_fits(t, s)),
        }
    }
}
