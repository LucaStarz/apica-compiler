use std::io::Write;
use apica_common::operations::repr_value;
use apica_common::utils::InternalError;
use apica_common::values::Value;
use crate::core::analyzer::Analyzer;
use crate::core::emitter::Emitter;
use crate::nodes::node::NodeInfo;
use crate::utils::optimized::OptimizedResultModifier;

#[derive(Debug, Clone)]
pub struct NodeLiteral {
    pub value: Value,
}

impl NodeLiteral {
    pub fn show(&self, indent: &str, io: &mut dyn Write) -> Result<(), InternalError> {
        let repr = repr_value(&self.value);
        writeln!(io, "{indent}NodeLiteral<value: {repr}>").map_err(|_| InternalError::WriteFailed)
    }

    pub fn emit(&self, emitter: &mut Emitter) -> Result<(), InternalError> {
        emitter.write_value(&self.value)
    }

    pub fn analyze(&self, info: &mut NodeInfo) {
        info.associated_type = Analyzer::type_of_value(&self.value);
        info.optimized_modifier = match &self.value {
            Value::Null => OptimizedResultModifier::NULL_CONST,
            Value::Boolean(Some(v)) => OptimizedResultModifier::from_bool(*v),
            Value::Boolean(None) => OptimizedResultModifier::NULL_CONST,
            _ => OptimizedResultModifier::LITERAL,
        };
    }
}