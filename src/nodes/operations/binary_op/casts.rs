//! `value as type`.

use apica_common::bytecodes::TypeBytecode;
use apica_common::utils::InternalError;
use apica_common::values::{TypeValue, Value};
use crate::core::analyzer::Analyzer;
use crate::nodes::literals::literal::NodeLiteral;
use crate::nodes::node::{Node, NodeContent, NodeInfo};
use crate::utils::optimized::OptimizedResultModifier;
use crate::utils::position::Position;
use crate::utils::token::TokenKind;
use super::NodeBinaryOperation;

impl NodeBinaryOperation {
    /// Whether this is a cast to the type the value already has: `x as int!` on an `int!`.
    pub(crate) fn is_needless_cast(&self) -> bool {
        if self.operator != TokenKind::As || self.left.info.coerce_to.is_some() {
            return false;
        }
        let Some(NodeContent::Literal(NodeLiteral { value: Value::Type(target) })) =
            self.right.as_deref().map(|right| &right.effective().content)
        else {
            return false;
        };
        let source = &self.left.effective().info.associated_type;
        target.enum_name.is_none()
            && !matches!(source.kind, TypeBytecode::Any | TypeBytecode::Null)
            && TypeValue { is_nullable: target.is_nullable, ..source.clone() } == **target
            && (target.is_nullable || !source.is_nullable)
    }

    /// Whether `value as target` can succeed for some non-null `value` of type `source`,
    /// following the conversion rules of the runtime (`apica_common::operations::convert`).
    /// Unknown types (`any`) and `null` are given the benefit of the doubt.
    pub fn cast_can_succeed(source: &TypeValue, target: &TypeValue) -> bool {
        use TypeBytecode as T;
        const SCALARS: [TypeBytecode; 5] = [T::Int, T::UnsignedInt, T::Float, T::Bool, T::Char];
        if matches!(source.kind, T::Any | T::Null) || target.kind == T::Any {
            return true;
        }
        // Every value has a truth, a representation and a type.
        if matches!(target.kind, T::Bool | T::String | T::Type) {
            return true;
        }
        match source.kind {
            kind if SCALARS.contains(&kind) => SCALARS.contains(&target.kind),
            T::Error => target.kind == T::Error,
            // A list and a set give each other their elements.
            T::List | T::Set => match (source.contained.first(), target.contained.first()) {
                (Some(from), Some(to)) if matches!(target.kind, T::List | T::Set) => Self::cast_can_succeed(from, to),
                _ => false,
            },
            T::Dict => {
                target.kind == T::Dict
                    && source.contained.len() == 2
                    && target.contained.len() == 2
                    && source.contained.iter().zip(&target.contained).all(|(from, to)| Self::cast_can_succeed(from, to))
            }
            T::Reference => {
                target.kind == T::Reference
                    && matches!((target.contained.first(), source.contained.first()), (Some(to), Some(from)) if to.can_collect(from))
            }
            T::Function => {
                let mut expected = target.clone();
                expected.is_nullable = source.is_nullable;
                target.kind == T::Function && expected.can_collect(source)
            }
            T::Struct => target.kind == T::Struct && target.struct_name == source.struct_name,
            _ => target.kind == source.kind,
        }
    }

    /// `value as enum<Name>`: a literal is checked now; any other value is checked at
    /// runtime by the generated checker function of `Name`.
    fn analyze_enum_cast(
        enum_name: &str,
        target: &TypeValue,
        eff_left: &Node,
        pos: Position,
        info: &mut NodeInfo,
        analyzer: &mut Analyzer,
    ) {
        let source = &eff_left.info.associated_type;
        if !matches!(
            source.kind,
            TypeBytecode::Int
                | TypeBytecode::UnsignedInt
                | TypeBytecode::Char
                | TypeBytecode::Any
                | TypeBytecode::Null
        ) {
            analyzer.report_error(
                pos,
                format!(
                    "Cannot cast {} to {}: only integers convert to an enumeration",
                    apica_common::operations::repr_type(source),
                    apica_common::operations::repr_type(target)
                ),
            );
            return;
        }

        let NodeContent::Literal(lit) = &eff_left.content else {
            analyzer.require_enum_checker(enum_name);
            return;
        };
        let converted = apica_common::operations::convert(
            &apica_common::results::Element::init(lit.value.clone()),
            target,
            false,
        );
        let is_member = |value: &Value| match value {
            Value::UnsignedInteger(Some(v)) => analyzer
                .enums
                .get(enum_name)
                .is_some_and(|e| e.has_value(*v)),
            _ => true,
        };
        match converted {
            Ok(converted) if is_member(&converted.value) => {
                if let (Value::UnsignedInteger(Some(v)), Some(enumeration)) = (&converted.value, analyzer.enums.get(enum_name))
                    && let Some(member) = enumeration.members.iter().find(|m| m.value == *v)
                {
                    let used = format!("{enum_name}.{}", member.name);
                    analyzer.used_enum_members.insert(used);
                }
                let mut lit_node = Node::create(
                    NodeContent::Literal(NodeLiteral { value: converted.value }),
                    pos,
                );
                lit_node.info.associated_type = target.clone();
                lit_node.info.optimized_modifier = OptimizedResultModifier::LITERAL;
                info.optimized_result = Some(Box::new(lit_node));
            }
            _ if analyzer.enums.get(enum_name).is_some_and(|e| e.is_flag) => analyzer.report_error(
                pos,
                format!(
                    "`{}` is not a combination of the members of the flag `{}`",
                    apica_common::operations::repr_value(&lit.value),
                    Analyzer::plain_name(enum_name)
                ),
            ),
            _ => analyzer.report_error(
                pos,
                format!(
                    "No member of {} has the value `{}`",
                    apica_common::operations::repr_type(&TypeValue::enumeration(enum_name, true)),
                    apica_common::operations::repr_value(&lit.value)
                ),
            ),
        }
    }

    fn contains_enum(ty: &TypeValue) -> bool {
        ty.enum_name.is_some() || ty.contained.iter().any(Self::contains_enum)
    }

    /// Enumeration targeted by `as` when `right` is an `enum<Name>` type.
    pub(super) fn enum_cast_target(right: &Node) -> Option<&str> {
        match &right.effective().content {
            NodeContent::Literal(NodeLiteral { value: Value::Type(tv) }) => tv.enum_name.as_deref(),
            _ => None,
        }
    }

    /// `value as type`.
    pub(super) fn analyze_cast(
        &mut self,
        eff_left: Node,
        eff_right: Node,
        pos: Position,
        info: &mut NodeInfo,
        analyzer: &mut Analyzer,
    ) -> Result<(), InternalError> {
        let Some(right_node) = &mut self.right else {
            return Ok(());
        };
        if let NodeContent::Literal(NodeLiteral {
                                        value: Value::Type(tv),
                                    }) = &eff_right.content
        {
            info.associated_type = (**tv).clone();
        } else if let NodeContent::Typeof(t) = &eff_right.content {
            info.associated_type = analyzer
                .resolve_type(&t.target_type)
                .unwrap_or_else(|| Analyzer::make_simple_type(TypeBytecode::Any, true));
        } else if eff_right.info.associated_type.kind != TypeBytecode::Type
            && eff_right.info.associated_type.kind != TypeBytecode::Any
        {
            analyzer.report_error(
                right_node.position,
                format!(
                    "Right operand of `as` must be a type expression, got {}",
                    apica_common::operations::repr_type(&eff_right.info.associated_type)
                ),
            );
            info.associated_type = Analyzer::make_simple_type(TypeBytecode::Any, true);
        } else {
            info.associated_type = Analyzer::make_simple_type(TypeBytecode::Any, true);
        }

        // Converting a value that is never null never gives null (it gives a value or
        // throws), whatever the nullability written after `as`.
        let source = &eff_left.info.associated_type;
        let written = info.associated_type.clone();
        if !source.is_nullable && source.kind != TypeBytecode::Any {
            info.associated_type.is_nullable = false;
        }
        // `x as int!` when `x` is already an `int!`.
        let same_type = TypeValue { is_nullable: written.is_nullable, ..source.clone() } == written;
        if same_type
            && !matches!(source.kind, TypeBytecode::Any | TypeBytecode::Null)
            && (written.is_nullable || !source.is_nullable)
            && !matches!(eff_left.content, NodeContent::Literal(_))
        {
            analyzer.report_warning(
                pos,
                format!(
                    "This cast changes nothing: the value is already {}",
                    apica_common::operations::repr_type(source)
                ),
            );
        }
        let target = info.associated_type.clone();
        // Enumeration casts and literals have their own, more precise, checks.
        if target.enum_name.is_none()
            && !matches!(eff_left.content, NodeContent::Literal(_))
            && !Self::cast_can_succeed(source, &target)
        {
            analyzer.report_error(
                pos,
                format!(
                    "Cannot cast {} to {}: this conversion always fails",
                    apica_common::operations::repr_type(source),
                    apica_common::operations::repr_type(&target)
                ),
            );
            return Ok(());
        }
        if let Some(enum_name) = &target.enum_name {
            Self::analyze_enum_cast(enum_name, &target, &eff_left, pos, info, analyzer);
            return Ok(());
        }
        if target.contained.iter().any(Self::contains_enum) {
            analyzer.report_error(
                pos,
                format!(
                    "Cannot cast to {}: only a direct `as enum<…>` checks enumeration values",
                    apica_common::operations::repr_type(&target)
                ),
            );
            return Ok(());
        }

        // A cast applied to a literal is evaluated now, with the runtime's own
        // conversion rules: impossible casts become compile errors.
        if target.kind != TypeBytecode::Any
            && let NodeContent::Literal(lit) = &eff_left.content {
                match apica_common::operations::convert(
                    &apica_common::results::Element::init(lit.value.clone()),
                    &target,
                    false,
                ) {
                    Ok(converted) => {
                        let mut lit_node = Node::create(
                            NodeContent::Literal(NodeLiteral { value: converted.value }),
                            pos,
                        );
                        lit_node.info.associated_type = target;
                        lit_node.info.optimized_modifier = OptimizedResultModifier::LITERAL;
                        info.optimized_result = Some(Box::new(lit_node));
                    }
                    Err(_) => analyzer.report_error(
                        pos,
                        format!(
                            "Cannot convert `{}` to {}",
                            apica_common::operations::repr_value(&lit.value),
                            apica_common::operations::repr_type(&target)
                        ),
                    ),
                }
            }
        Ok(())
    }
}
