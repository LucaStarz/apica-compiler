use std::io::Write;
use apica_common::bytecodes::{ApicaBytecode, TypeBytecode};
use apica_common::utils::InternalError;
use apica_common::values::TypeValue;
use crate::core::analyzer::Analyzer;
use crate::core::emitter::Emitter;
use crate::nodes::node::{Node, NodeInfo};
use crate::utils::indent::calculate_indent;
use crate::utils::position::Position;
use crate::utils::type_spec::TypeSpec;

#[derive(Debug, Clone)]
pub struct FunctionParam {
    pub name: String,
    /// Position of the parameter name in the source.
    pub position: Position,
    pub param_type: TypeSpec,
    pub is_variadic: bool,
    pub default_value: Option<Box<Node>>,
}

#[derive(Debug, Clone)]
pub struct NodeFunctionDeclaration {
    pub name: String,
    pub params: Vec<FunctionParam>,
    pub return_type: Option<TypeSpec>,
    pub body: Box<Node>,
    pub func_index: u16,
    pub is_used: bool,
    /// `export func`: callable from the files importing this one.
    pub is_exported: bool,
}

impl NodeFunctionDeclaration {
    pub fn show(&self, indent: &str, io: &mut dyn Write) -> Result<(), InternalError> {
        write!(
            io,
            "{indent}NodeFunctionDeclaration<name: \"{}\", params: (",
            self.name
        )
            .map_err(|_| InternalError::WriteFailed)?;
        for (i, p) in self.params.iter().enumerate() {
            if i > 0 {
                write!(io, ", ").map_err(|_| InternalError::WriteFailed)?;
            }
            if p.is_variadic {
                write!(io, "{}<", p.name).map_err(|_| InternalError::WriteFailed)?;
                p.param_type.format(io)?;
                write!(io, ">").map_err(|_| InternalError::WriteFailed)?;
            } else {
                write!(io, "{}: ", p.name).map_err(|_| InternalError::WriteFailed)?;
                p.param_type.format(io)?;
            }
        }
        write!(io, "), return: ").map_err(|_| InternalError::WriteFailed)?;
        if let Some(rt) = &self.return_type {
            rt.format(io)?;
        } else {
            write!(io, "void").map_err(|_| InternalError::WriteFailed)?;
        }
        writeln!(io, ">").map_err(|_| InternalError::WriteFailed)?;

        let mut indent_buf = [0u8; 512];
        self.body
            .show(calculate_indent(indent, &mut indent_buf), io)
    }

    pub fn analyze(
        &mut self,
        _pos: Position,
        info: &mut NodeInfo,
        analyzer: &mut Analyzer,
    ) -> Result<(), InternalError> {
        let Some(func_sym) = analyzer.lookup_function(&self.name).cloned() else {
            return Ok(());
        };
        self.func_index = func_sym.func_index;

        analyzer.push_scope();
        let prev_return = analyzer.current_return_type.take();
        let prev_in_function = analyzer.in_function;
        let prev_func_name = analyzer.current_function_name.replace(self.name.clone());

        analyzer.current_return_type = func_sym.return_type.clone();
        analyzer.in_function = true;

        for (idx, param) in self.params.iter().enumerate() {
            let resolved_param = &func_sym.params[idx];
            let var_type = if param.is_variadic {
                TypeValue::with_contained(
                    TypeBytecode::List,
                    false,
                    vec![resolved_param.param_type.clone()],
                )
            } else {
                resolved_param.param_type.clone()
            };

            analyzer.declare_symbol(
                param.position,
                crate::core::analyzer::Symbol {
                    name: param.name.clone(),
                    is_const: false,
                    is_global: false,
                    is_parameter: true,
                    var_type,
                    const_value: None,
                    position: param.position,
                    used: true,
                    mutated: true,
                },
            );
        }

        self.body.analyze(analyzer)?;

        analyzer.current_return_type = prev_return;
        analyzer.in_function = prev_in_function;
        analyzer.current_function_name = prev_func_name;
        analyzer.pop_scope();

        info.associated_type = Analyzer::make_simple_type(TypeBytecode::Null, true);
        Ok(())
    }

    pub fn emit(&self, emitter: &mut Emitter) -> Result<(), InternalError> {
        if !self.is_used {
            return Ok(());
        }

        emitter.write_op(ApicaBytecode::Jump)?;
        let skip_patch = emitter.emit_jump_placeholder()?;

        let start_offset = emitter.current_offset();
        emitter.register_function(self.func_index, start_offset);

        let saved_local_slot = emitter.next_local_slot;
        let saved_is_global = emitter.is_global_scope;
        emitter.next_local_slot = 0;
        emitter.is_global_scope = false;

        emitter.enter_scope();
        for param in &self.params {
            emitter.declare_variable(&param.name);
        }
        for param in self.params.iter().rev() {
            let entry = emitter.get_variable(&param.name);
            emitter.write_op(ApicaBytecode::DeclareVar)?;
            emitter.write_u16(entry.slot)?;
            emitter.write_bool(false)?;
        }

        self.body.emit(emitter)?;
        emitter.write_op(ApicaBytecode::BlankReturn)?;
        emitter.exit_scope();

        emitter.next_local_slot = saved_local_slot;
        emitter.is_global_scope = saved_is_global;

        emitter.patch_jump(skip_patch)
    }
}