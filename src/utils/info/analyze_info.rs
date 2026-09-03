use apica_common::bytecodes::types::ApicaTypeBytecode;
use apica_common::values::value::{Value, ValueTrait};
use crate::nodes::node::{Node, NodeContent};
use crate::utils::modifiers::optimization::OptimizedResultModifier;

pub struct AnalyzeInfo {
    optimized_modifier: OptimizedResultModifier,
    optimized_result: Option<Node>,
    associated_type: ApicaTypeBytecode,
}

impl AnalyzeInfo {
    pub fn new(optimized_modifier: OptimizedResultModifier) -> AnalyzeInfo {
        AnalyzeInfo {
            optimized_modifier,
            optimized_result: None,
            associated_type: ApicaTypeBytecode::Any,
        }
    }
    
    pub fn with_type(optimized_modifier: OptimizedResultModifier, associated_type: ApicaTypeBytecode) -> AnalyzeInfo {
        AnalyzeInfo {
            optimized_modifier,
            optimized_result: None,
            associated_type,
        }
    }

    pub fn with_data(optimized_modifier: OptimizedResultModifier, optimized_result: Node, associated_type: ApicaTypeBytecode) -> AnalyzeInfo {
        AnalyzeInfo { optimized_modifier, optimized_result: Some(optimized_result), associated_type }
    }

    pub fn optimized_modifier(&self) -> &OptimizedResultModifier {
        &self.optimized_modifier
    }

    pub fn optimized_result(&self) -> Option<&Node> {
        self.optimized_result.as_ref()
    }

    pub fn take_optimized_result(&mut self) -> Option<Node> {
        self.optimized_result.take()
    }

    pub fn associated_type(&self) -> &ApicaTypeBytecode {
        &self.associated_type
    }

    pub fn check_is_true(node: &Node) -> bool {
        if let NodeContent::Literal(literal) = node.content() {
            let boolean = match literal.value().auto_convert(ApicaTypeBytecode::Bool) {
                Some(b) => Some(b),
                None => literal.value().convert(ApicaTypeBytecode::Bool),
            };

            if let Some(value) = boolean && let Value::Bool(boolean_value) = &value {
                return boolean_value.value().unwrap_or(false);
            }
        }

        false
    }
}