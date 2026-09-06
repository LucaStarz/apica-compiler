use crate::core::analyzer::analyzer::Analyzer;
use crate::core::context::compiler_context::CompilerContext;
use crate::core::emitter::Emitter;
use crate::nodes::node::{Node, NodeContent, NodeTrait};
use crate::utils::diag::{Diagnostic, DiagnosticKind};
use crate::utils::constants::errors;
use crate::utils::position::Position;
use apica_common::bytecodes::apica::ApicaBytecode;
use apica_common::bytecodes::types::ApicaTypeBytecode;
use apica_common::values::value::{Value, ValueTrait};
use crate::utils::info::analyze_info::AnalyzeInfo;
use crate::utils::modifiers::optimization::OptimizedResultModifier;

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

    fn analyze(&mut self, _analyzer: &mut Analyzer, _context: &mut CompilerContext, position: Position) -> AnalyzeInfo {
        AnalyzeInfo::with_data(
            OptimizedResultModifier::LITERAL,
            Node::new(NodeContent::Literal(NodeLiteral::new(self.value.copy())), position),
            self.value.value_type(),
        )
    }

    fn emit(&self, emitter: &mut Emitter, context: &mut CompilerContext, position: &Position) {
        emitter.write_bytecode(context, ApicaBytecode::Literal);
        match &self.value {
            Value::Null(_) => emitter.write_type_bytecode(context, ApicaTypeBytecode::Null),

            Value::U32(val) => {
                emitter.write_type_bytecode(context, ApicaTypeBytecode::U32);
                emitter.write_u32(context, val.value().unwrap_or(0));
            },

            Value::U64(val) => {
                emitter.write_type_bytecode(context, ApicaTypeBytecode::U64);
                emitter.write_u64(context, val.value().unwrap_or(0));
            },
            
            Value::F32(val) => {
                emitter.write_type_bytecode(context, ApicaTypeBytecode::F32);
                emitter.write_f32(context, val.value().unwrap_or(0.0));
            },
            
            Value::F64(val) => {
                emitter.write_type_bytecode(context, ApicaTypeBytecode::F64);
                emitter.write_f64(context, val.value().unwrap_or(0.0));
            },

            Value::Bool(val) => {
                emitter.write_type_bytecode(context, ApicaTypeBytecode::Bool);
                emitter.write_u8(context, val.value().unwrap_or(false) as u8);
            },

            Value::Char(val) => {
                emitter.write_type_bytecode(context, ApicaTypeBytecode::Char);
                emitter.write_u32(context, val.value().unwrap_or(0));
            }

            Value::String(val) => {
                emitter.write_type_bytecode(context, ApicaTypeBytecode::String);
                emitter.write_string(context, val.value().unwrap_or(""));
            },

            _ => {
                context.diagnostic_bag.add(Diagnostic::with_position(
                    DiagnosticKind::Error,
                    errors::EMT_ERROR_INCORRECT_LITERAL.into(),
                    Position::copy(position),
                ));
            }
        }
    }
}