use std::collections::HashMap;
use apica_common::values::value::Value;
use bitflags::bitflags;
use crate::core::compiler_context::CompilerContext;
use crate::utils::diag::DiagnosticBag;

bitflags! {
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub struct OptimizerModifier: u8 {
        const NONE =                0b0000_0000;
        const BUILTIN =             0b0000_0001;
        const IGNORE_COMPOUND =  0b0000_0010;
    }
}

pub struct Optimizer<'a> {
    modifier: OptimizerModifier,
    context: &'a mut CompilerContext,
}

impl<'a> Optimizer<'a> {
    pub fn new(context: &'a mut CompilerContext) -> Optimizer<'a> {
        Optimizer { modifier: OptimizerModifier::NONE, context }
    }

    pub fn has_modifier(&self, modifier: OptimizerModifier) -> bool {
        self.modifier.contains(modifier)
    }

    pub fn add_modifier(&mut self, modifier: OptimizerModifier) {
        self.modifier |= modifier;
    }

    pub fn remove_modifier(&mut self, modifier: OptimizerModifier) {
        self.modifier.remove(modifier);
    }

    pub fn diagnostic_bag(&mut self) -> &mut DiagnosticBag {
        &mut self.context.diagnostic_bag
    }

    pub fn constants(&self) -> &HashMap<String, Value> {
        &self.context.constants
    }
}

#[cfg(test)]
mod tests {
    use apica_common::values::f64::ValueF64;
    use apica_common::values::u64::ValueU64;
    use apica_common::values::value::Value;
    use crate::core::compiler_context::CompilerContext;
    use crate::core::optimizer::Optimizer;
    use crate::nodes::binary::NodeBinaryOperation;
    use crate::nodes::compound::NodeCompound;
    use crate::nodes::literal::NodeLiteral;
    use crate::nodes::node::{Node, NodeContent, NodeTrait};
    use crate::utils::optimized::OptimizedResultModifier;
    use crate::utils::position::Position;
    use crate::utils::token::TokenKind;

    #[test]
    fn test_no_op() {
        let mut context = CompilerContext::new();
        let mut optimizer = Optimizer::new(&mut context);

        let mut empty_compound = NodeCompound::new(vec![]);
        let optimized = empty_compound.optimize(&mut optimizer, Position::new());

        const ERROR_MESSAGE: &str = "Empty compound should be optimized to no-op";
        assert!(optimized.optimized.is_some(), "{}", ERROR_MESSAGE);
        assert!(matches!(optimized.optimized.unwrap().content(), NodeContent::NoOp(_)), "{}", ERROR_MESSAGE);
        assert_eq!(optimized.modifier, OptimizedResultModifier::ALWAYS_NULL | OptimizedResultModifier::OPTIMIZED, "No-op should have modifiers `ALWAYS_NULL` and `OPTIMIZED`");
    }

    #[test]
    fn test_binary_op() {
        let mut context = CompilerContext::new();
        let mut optimizer = Optimizer::new(&mut context);

        let mut binary = NodeBinaryOperation::new(
            TokenKind::Plus,
            Box::new(Node::new(
                NodeContent::Literal(NodeLiteral::new(Value::U64(ValueU64::with_value(12)))),
                Position::new(),
            )),
            Some(Box::new(Node::new(
                NodeContent::Literal(NodeLiteral::new(Value::F64(ValueF64::with_value(12.0)))),
                Position::new()
            ))),
        );

        let optimized = binary.optimize(&mut optimizer, Position::new());

        const ERROR_MESSAGE: &str = "Binary operation of literals should be optimizer to a literal";
        assert!(optimized.optimized.is_some(), "{}", ERROR_MESSAGE);
        assert!(matches!(optimized.optimized.unwrap().content(), NodeContent::Literal(_)), "{}", ERROR_MESSAGE);
        assert_eq!(optimized.modifier, OptimizedResultModifier::LITERAL | OptimizedResultModifier::OPTIMIZED, "Binary optimized literal should have modifiers `LITERAL` and `OPTIMIZED`");
    }
}