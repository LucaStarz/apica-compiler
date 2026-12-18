//! The members of an enumeration: `Color.Red`, `Color.values()`.

use apica_common::bytecodes::TypeBytecode;
use apica_common::utils::InternalError;
use apica_common::values::{TypeValue, Value};
use crate::core::analyzer::Analyzer;
use crate::nodes::literals::literal::NodeLiteral;
use crate::nodes::node::{Node, NodeContent, NodeInfo};
use crate::utils::suggest;
use crate::utils::optimized::OptimizedResultModifier;
use crate::utils::position::Position;
use super::NodeBinaryOperation;

impl NodeBinaryOperation {
    /// `Name.Member`: folded into the `uint` value of the member, typed `enum<Name>!`.
    pub(super) fn analyze_enum_member(
        &mut self,
        enum_name: &str,
        pos: Position,
        info: &mut NodeInfo,
        analyzer: &mut Analyzer,
    ) -> Result<(), InternalError> {
        info.associated_type = Analyzer::make_simple_type(TypeBytecode::Any, true);
        let Some(enumeration) = analyzer.enums.get(enum_name).cloned() else {
            return Ok(());
        };
        let is_local = !enum_name.contains("::");
        analyzer.check_deprecation(enum_name, self.left.position);
        if let (NodeContent::VarConstCall(_), Some(decl), true) =
            (&self.left.content, enumeration.position, is_local)
        {
            analyzer.add_reference(self.left.position, decl, false);
        }
        let Some(right) = &self.right else {
            return Ok(());
        };
        if let NodeContent::FunctionCall(call) = &right.content
            && call.name == "values"
            && call.callee.is_none()
        {
            if !call.parameters.is_empty() {
                analyzer.report_error(right.position, "Method `values` takes 0 arguments");
            }
            // Every member, in the order of the declaration: a list known at compile time.
            for member in &enumeration.members {
                analyzer.used_enum_members.insert(format!("{enum_name}.{}", member.name));
            }
            let list_type = TypeValue::with_contained(TypeBytecode::List, false, vec![member_type(enum_name)]);
            let mut list = Node::create(NodeContent::Literal(NodeLiteral { value: enum_members_list(&enumeration) }), pos);
            list.info.associated_type = list_type.clone();
            info.associated_type = list_type;
            info.optimized_result = Some(Box::new(list));
            return Ok(());
        }
        let NodeContent::VarConstCall(member_call) = &right.content else {
            analyzer.report_error(
                right.position,
                format!("Expected a member of enumeration `{enum_name}` after `.`"),
            );
            return Ok(());
        };
        let Some(member) = enumeration.member(&member_call.name) else {
            analyzer.report_error(
                right.position,
                format!(
                    "Enumeration `{enum_name}` has no member `{}`{}",
                    member_call.name,
                    suggest::hint(&member_call.name, enumeration.members.iter().map(|member| member.name.as_str()))
                ),
            );
            return Ok(());
        };
        if let (Some(decl), true) = (member.position, is_local) {
            analyzer.add_reference(right.position, decl, false);
        }
        analyzer.used_enum_members.insert(format!("{enum_name}.{}", member.name));

        let enum_type = member_type(enum_name);
        let mut lit_node = Node::create(
            NodeContent::Literal(NodeLiteral {
                value: Value::UnsignedInteger(Some(member.value)),
            }),
            pos,
        );
        lit_node.info.associated_type = enum_type.clone();
        lit_node.info.optimized_modifier = OptimizedResultModifier::LITERAL;
        info.associated_type = enum_type;
        info.optimized_result = Some(Box::new(lit_node));
        Ok(())
    }
}

/// The members of `enumeration` as a constant `list<uint!>!`, in the order of the declaration.
pub(crate) fn enum_members_list(enumeration: &crate::core::analyzer::EnumSymbol) -> Value {
    let items = enumeration.members.iter().map(|member| Value::UnsignedInteger(Some(member.value))).collect();
    Value::List(Box::new(apica_common::values::ListValue {
        items: Some(items),
        r#type: TypeValue::new(TypeBytecode::UnsignedInt, false),
    }))
}

/// Type of the members of the enumeration `enum_name`: `enum<Name>!`, but `builtin<color>!` for the
/// colours of `APICA::Color`.
fn member_type(enum_name: &str) -> TypeValue {
    if enum_name == apica_common::constants::enums::COLOR_ENUM_NAME {
        return TypeValue::handle(apica_common::values::HandleType::Color, false);
    }
    TypeValue::enumeration(enum_name, false)
}
