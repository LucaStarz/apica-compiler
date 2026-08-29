use apica_common::bytecodes::apica::ApicaBytecode;
use apica_common::bytecodes::types::ApicaTypeBytecode;
use apica_common::values::value::{Value, ValueTrait};
use crate::core::emitter::Emitter;
use crate::core::id_gen::IdGenerator;
use crate::core::optimizer::Optimizer;
use crate::nodes::node::{Node, NodeContent, NodeTrait};
use crate::utils::diag::{Diagnostic, DiagnosticKind};
use crate::utils::errors;
use crate::utils::optimized::{OptimizedResult, OptimizedResultModifier};
use crate::utils::position::Position;

pub struct NodeLiteral {
    value: Value,
}

impl NodeLiteral {
    pub fn new(value: Value) -> NodeLiteral {
        NodeLiteral { value }
    }

    pub fn value(&self) -> &Value {
        &self.value
    }
}

impl NodeTrait for NodeLiteral {
    fn show(&self, indent: &mut String, end: char) {
        print!("{}NodeLiteral<val: ", indent);
        self.value.show('\0');
        print!(">{}", end);
    }

    fn emit(&self, emitter: &mut Emitter, position: &Position) {
        emitter.write_bytecode(ApicaBytecode::Literal);
        match &self.value {
            Value::Null(_) => emitter.write_type_bytecode(ApicaTypeBytecode::Null),

            Value::U32(val) => {
                emitter.write_type_bytecode(ApicaTypeBytecode::U32);
                emitter.write_u32(val.value().unwrap_or(0));
            },

            Value::U64(val) => {
                emitter.write_type_bytecode(ApicaTypeBytecode::U64);
                emitter.write_u64(val.value().unwrap_or(0));
            },
            
            Value::F32(val) => {
                emitter.write_type_bytecode(ApicaTypeBytecode::F32);
                emitter.write_f32(val.value().unwrap_or(0.0));
            },
            
            Value::F64(val) => {
                emitter.write_type_bytecode(ApicaTypeBytecode::F64);
                emitter.write_f64(val.value().unwrap_or(0.0));
            },

            Value::Bool(val) => {
                emitter.write_type_bytecode(ApicaTypeBytecode::Bool);
                emitter.write_u8(val.value().unwrap_or(false) as u8);
            },

            Value::String(val) => {
                emitter.write_type_bytecode(ApicaTypeBytecode::String);
                emitter.write_string(val.value().unwrap_or(""));
            },

            _ => {
                emitter.diagnostic_bag().add(Diagnostic::with_position(
                    DiagnosticKind::Error,
                    errors::EMT_ERROR_INCORRECT_LITERAL.into(),
                    Position::copy(position),
                ));
            }
        }
    }

    fn set_id(&mut self, _id_gen: &mut IdGenerator, _position: Position) {

    }

    fn optimize(&mut self, _optimizer: &mut Optimizer, position: Position) -> OptimizedResult {
        OptimizedResult::new(
            OptimizedResultModifier::LITERAL,
            Some(Node::new(
                NodeContent::Literal(NodeLiteral::new(self.value.copy())),
                position,
            ))
        )
    }
}