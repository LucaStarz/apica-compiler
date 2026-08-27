use apica_common::bytecodes::types::ApicaTypeBytecode;
use apica_common::values::value::{Value, ValueTrait};
use bitflags::bitflags;
use crate::core::optimizer::Optimizer;
use crate::nodes::node::{Node, NodeContent};
use crate::utils::diag::{Diagnostic, DiagnosticKind};
use crate::utils::errors;
use crate::utils::position::Position;

bitflags! {
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub struct OptimizedResultModifier: u8 {
        const NONE =                0b0000_0000;
        const ALWAYS_NULL =         0b0000_0001;
        const USELESS =             0b0000_0010;
        const OPTIMIZED =           0b0000_0100;
        const LITERAL =             0b0000_1000;
        const VAR_CONST_ACCESS =    0b0001_0000;
    }
}

impl OptimizedResultModifier {
    pub fn check_var_const_access(&self, optimizer: &mut Optimizer, position: Position) -> OptimizedResult {
        if !self.contains(OptimizedResultModifier::VAR_CONST_ACCESS) {
            optimizer.diagnostic_bag().add(Diagnostic::with_position(
                DiagnosticKind::Error,
                errors::OPM_ERROR_OPERATOR_EXPECTED_VAR_CONST.into(),
                position,
            ));
        }

        OptimizedResult::new(
            OptimizedResultModifier::NONE,
            None
        )
    }
}

pub struct OptimizedResult {
    pub modifier: OptimizedResultModifier,
    pub optimized: Option<Node>,
}

impl OptimizedResult {
    pub fn new(flags: OptimizedResultModifier, optimized: Option<Node>) -> OptimizedResult {
        OptimizedResult { modifier: flags, optimized }
    }

    pub fn literal_boolean_value(&self) -> bool {
        if let Some(literal_node) = &self.optimized && let NodeContent::Literal(literal) = literal_node.content() {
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