//! The arguments of a call, spread or not.

use apica_common::bytecodes::{ApicaBytecode, TypeBytecode};
use apica_common::utils::InternalError;
use apica_common::values::TypeValue;
use crate::core::emitter::Emitter;
use crate::nodes::node::{Node, NodeContent};

#[derive(Debug, Clone)]
pub enum CompiledArg {
    Single(Box<Node>),
    /// Default value of a parameter, written where the function is declared.
    Default(Box<Node>),
    Variadic {
        items: Vec<Node>,
        element_type: TypeValue,
    },
    /// `...values` for the parameters of `types`: the list, unpacked into as many arguments.
    Spread {
        list: Box<Node>,
        types: Vec<TypeValue>,
    },
}

impl CompiledArg {
    /// The arguments this one gives.
    pub fn count(&self) -> usize {
        match self {
            Self::Spread { types, .. } => types.len(),
            _ => 1,
        }
    }
}

/// `...list` among the items of a list literal: one of the values given to a variadic
/// parameter.
pub(super) fn spread_item(list: &Node) -> Node {
    let mut item = Node::create(
        NodeContent::UnaryOp(crate::nodes::operations::unary_op::NodeUnaryOperation {
            operator: crate::utils::token::TokenKind::Ellipsis,
            operand: Box::new(list.clone()),
        }),
        list.position,
    );
    item.info.associated_type = list.effective().info.associated_type.contained.first().cloned()
        .unwrap_or_else(|| TypeValue::new(TypeBytecode::Any, true));
    item
}

/// Emits `...list` for parameters of `types`.
pub(super) fn emit_spread(list: &Node, types: &[TypeValue], emitter: &mut Emitter) -> Result<(), InternalError> {
    list.emit(emitter)?;
    for ty in types {
        emitter.write_type_value(ty)?;
    }
    emitter.write_op(ApicaBytecode::Unpack)?;
    emitter.write_u8(types.len() as u8)
}

/// Emits the values given to a variadic parameter, as a list.
pub(super) fn emit_variadic(items: &[Node], element_type: &TypeValue, emitter: &mut Emitter) -> Result<(), InternalError> {
    if items.iter().any(|item| crate::nodes::literals::list_literal::spread_operand_ref(item).is_some()) {
        let list = crate::nodes::literals::list_literal::NodeListLiteral { items: items.to_vec(), element_type: element_type.clone() };
        return list.emit(emitter);
    }
    for item in items {
        item.emit(emitter)?;
    }
    emitter.write_op(ApicaBytecode::BuildList)?;
    emitter.write_u32(items.len() as u32)?;
    emitter.write_type_value(element_type)
}
