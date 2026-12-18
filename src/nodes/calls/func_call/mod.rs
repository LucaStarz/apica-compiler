mod analysis;
mod arguments;

use std::io::Write;
use apica_common::bytecodes::ApicaBytecode;
use apica_common::utils::InternalError;
use crate::core::emitter::Emitter;
use crate::nodes::node::Node;
use crate::utils::indent::calculate_indent;
use arguments::{emit_spread, emit_variadic};

pub use arguments::CompiledArg;

#[derive(Debug, Clone)]
pub struct NodeFunctionCall {
    /// Name of the called function; empty when `callee` is an expression.
    pub name: String,
    /// Function value being called: an expression (`fns[0](1)`), or a variable whose
    /// name is `name` (set by the analyzer). `None` for a call to a user function.
    pub callee: Option<Box<Node>>,
    pub parameters: Vec<Node>,
    pub func_index: Option<u16>,
    pub compiled_args: Option<Vec<CompiledArg>>,
    /// Set by the analyzer when this is the builtin `error(name, details)` constructor.
    pub is_error_constructor: bool,
    /// Whether a call through a function value must leave the returned value on the
    /// stack (false when the function type returns `null`).
    pub wants_value: bool,
    /// Call of a method of a structure (`instance.method(…)`): the emitter pushes a
    /// reference to the instance before the arguments.
    pub is_method: bool,
}

impl NodeFunctionCall {
    pub fn show(&self, indent: &str, io: &mut dyn Write) -> Result<(), InternalError> {
        let mut indent_buf = [0u8; 512];
        let child_indent = calculate_indent(indent, &mut indent_buf);
        if let (Some(callee), true) = (&self.callee, self.name.is_empty()) {
            writeln!(io, "{indent}NodeFunctionCall<callee>")
                .map_err(|_| InternalError::WriteFailed)?;
            callee.show(child_indent, io)?;
        } else {
            writeln!(io, "{indent}NodeFunctionCall<name: {}>", self.name)
                .map_err(|_| InternalError::WriteFailed)?;
        }
        for param in &self.parameters {
            param.show(child_indent, io)?;
        }
        Ok(())
    }

    pub fn emit(&self, emitter: &mut Emitter) -> Result<(), InternalError> {
        if let Some(callee) = &self.callee {
            callee.emit(emitter)?;
            let args = self.compiled_args.as_deref().unwrap_or_default();
            for arg in args {
                match arg {
                    CompiledArg::Single(expr) => expr.emit(emitter)?,
                    CompiledArg::Spread { list, types } => emit_spread(list, types, emitter)?,
                    _ => {}
                }
            }
            emitter.write_op(ApicaBytecode::CallValue)?;
            emitter.write_u8(args.iter().map(CompiledArg::count).sum::<usize>() as u8)?;
            return emitter.write_bool(self.wants_value);
        }

        if let Some(args) = &self.compiled_args {
            for arg in args {
                match arg {
                    CompiledArg::Single(expr) => expr.emit(emitter)?,
                    CompiledArg::Default(expr) => emitter.at_current_position(|emitter| expr.emit(emitter))?,
                    CompiledArg::Variadic { items, element_type } => emit_variadic(items, element_type, emitter)?,
                    CompiledArg::Spread { list, types } => emit_spread(list, types, emitter)?,
                }
            }
            if self.is_error_constructor {
                return emitter.write_op(ApicaBytecode::BuildError);
            }
            if let Some(index) = self.func_index.filter(|&index| emitter.is_inlined(index)) {
                return emitter.emit_inlined(index);
            }
            emitter.write_op(ApicaBytecode::Call)?;
            emitter.write_u16(emitter.function_slot(self.func_index.unwrap_or(0)))?;
            let count: usize = args.iter().map(CompiledArg::count).sum();
            return emitter.write_u8((count + usize::from(self.is_method)) as u8);
        }

        for param in &self.parameters {
            param.emit(emitter)?;
        }
        emitter.write_op(ApicaBytecode::Call)?;
        emitter.write_u16(emitter.function_slot(self.func_index.unwrap_or(0)))?;
        emitter.write_u8(self.parameters.len() as u8)
    }
}
