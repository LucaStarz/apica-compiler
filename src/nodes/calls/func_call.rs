use std::io::Write;
use apica_common::bytecodes::{ApicaBytecode, TypeBytecode};
use apica_common::utils::InternalError;
use apica_common::values::TypeValue;
use crate::core::analyzer::Analyzer;
use crate::core::emitter::Emitter;
use crate::nodes::node::{Node, NodeContent, NodeInfo};
use crate::utils::indent::calculate_indent;
use crate::utils::constants::ERROR_CONSTRUCTOR_NAME;
use crate::utils::position::Position;

#[derive(Debug, Clone)]
pub enum CompiledArg {
    Single(Node),
    Variadic {
        items: Vec<Node>,
        element_type: TypeValue,
    },
}

#[derive(Debug, Clone)]
pub struct NodeFunctionCall {
    pub name: String,
    pub parameters: Vec<Node>,
    pub func_index: Option<u16>,
    pub compiled_args: Option<Vec<CompiledArg>>,
    /// Set by the analyzer when this is the builtin `error(name, details)` constructor.
    pub is_error_constructor: bool,
}

impl NodeFunctionCall {
    pub fn show(&self, indent: &str, io: &mut dyn Write) -> Result<(), InternalError> {
        writeln!(io, "{indent}NodeFunctionCall<name: {}>", self.name)
            .map_err(|_| InternalError::WriteFailed)?;
        let mut indent_buf = [0u8; 512];
        let child_indent = calculate_indent(indent, &mut indent_buf);
        for param in &self.parameters {
            param.show(child_indent, io)?;
        }
        Ok(())
    }

    pub fn analyze(
        &mut self,
        pos: Position,
        info: &mut NodeInfo,
        analyzer: &mut Analyzer,
    ) -> Result<(), InternalError> {
        for param in &mut self.parameters {
            param.analyze(analyzer)?;
        }

        let func_sym = if self.name == ERROR_CONSTRUCTOR_NAME {
            self.is_error_constructor = true;
            Analyzer::error_constructor()
        } else {
            let Some(func_sym) = analyzer.lookup_function(&self.name).cloned() else {
                analyzer.report_error(pos, format!("Undefined function `{}`", self.name));
                info.associated_type = Analyzer::make_simple_type(TypeBytecode::Any, true);
                return Ok(());
            };
            analyzer.mark_function_used(&self.name);
            let name_pos = Position::init(pos.start, pos.start + self.name.len() as u32);
            analyzer.add_reference(name_pos, func_sym.position, true);
            self.func_index = Some(func_sym.func_index);
            func_sym
        };
        if let Some(rt) = &func_sym.return_type {
            info.associated_type = rt.clone();
            info.is_void = false;
        } else {
            info.associated_type = Analyzer::make_simple_type(TypeBytecode::Null, true);
            info.is_void = true;
        }

        let mut slots: Vec<Option<Node>> = vec![None; func_sym.params.len()];
        let mut variadic_items = Vec::new();
        let mut next_positional = 0;

        for param_node in &self.parameters {
            let NodeContent::Parameter(param) = &param_node.content else {
                continue;
            };

            if let Some(arg_name) = &param.name {
                let Some(target_idx) = func_sym.params.iter().position(|fp| fp.name == *arg_name)
                else {
                    analyzer.report_error(
                        param_node.position,
                        format!(
                            "Unknown parameter `{arg_name}` for function `{}`",
                            self.name
                        ),
                    );
                    continue;
                };

                if func_sym.params[target_idx].is_variadic {
                    analyzer.report_error(
                        param_node.position,
                        format!("Cannot pass variadic parameter `{arg_name}` by name"),
                    );
                    continue;
                }

                if slots[target_idx].is_some() {
                    analyzer.report_error(
                        param_node.position,
                        format!(
                            "Duplicate argument `{arg_name}` in call to `{}`",
                            self.name
                        ),
                    );
                    continue;
                }

                let expected = &func_sym.params[target_idx].param_type;
                let actual = &param.expression.effective().info.associated_type;
                if !Analyzer::is_type_compatible(expected, actual) {
                    analyzer.report_error(
                        param_node.position,
                        format!(
                            "Parameter `{arg_name}` of `{}` expects {}, got {}",
                            self.name,
                            apica_common::operations::repr_type(expected),
                            apica_common::operations::repr_type(actual)
                        ),
                    );
                }
                let mut arg = (*param.expression).clone();
                Analyzer::coerce(&mut arg, expected);
                slots[target_idx] = Some(arg);
            } else {
                while next_positional < func_sym.params.len()
                    && !func_sym.params[next_positional].is_variadic
                    && slots[next_positional].is_some()
                {
                    next_positional += 1;
                }

                if next_positional >= func_sym.params.len() {
                    analyzer.report_error(
                        param_node.position,
                        format!("Too many arguments in call to `{}`", self.name),
                    );
                    continue;
                }

                let fp = &func_sym.params[next_positional];
                let actual = &param.expression.effective().info.associated_type;
                if !Analyzer::is_type_compatible(&fp.param_type, actual) {
                    analyzer.report_error(
                        param_node.position,
                        format!(
                            "Argument for `{}` in `{}` expects {}, got {}",
                            fp.name,
                            self.name,
                            apica_common::operations::repr_type(&fp.param_type),
                            apica_common::operations::repr_type(actual)
                        ),
                    );
                }

                let mut arg = (*param.expression).clone();
                Analyzer::coerce(&mut arg, &fp.param_type);
                if fp.is_variadic {
                    variadic_items.push(arg);
                } else {
                    slots[next_positional] = Some(arg);
                    next_positional += 1;
                }
            }
        }

        let mut final_args = Vec::with_capacity(func_sym.params.len());
        for (idx, fp) in func_sym.params.iter().enumerate() {
            if fp.is_variadic {
                final_args.push(CompiledArg::Variadic {
                    items: std::mem::take(&mut variadic_items),
                    element_type: fp.param_type.clone(),
                });
            } else if let Some(expr) = slots[idx].take() {
                final_args.push(CompiledArg::Single(expr));
            } else if let Some(def_expr) = &fp.default_value {
                let mut arg = def_expr.clone();
                Analyzer::coerce(&mut arg, &fp.param_type);
                final_args.push(CompiledArg::Single(arg));
            } else {
                analyzer.report_error(
                    pos,
                    format!(
                        "Missing required argument `{}` in call to `{}`",
                        fp.name, self.name
                    ),
                );
                return Ok(());
            }
        }

        self.compiled_args = Some(final_args);
        Ok(())
    }

    pub fn emit(&self, emitter: &mut Emitter) -> Result<(), InternalError> {
        if let Some(args) = &self.compiled_args {
            for arg in args {
                match arg {
                    CompiledArg::Single(expr) => expr.emit(emitter)?,
                    CompiledArg::Variadic {
                        items,
                        element_type,
                    } => {
                        for item in items {
                            item.emit(emitter)?;
                        }
                        emitter.write_op(ApicaBytecode::BuildList)?;
                        emitter.write_u32(items.len() as u32)?;
                        emitter.write_type_value(element_type)?;
                    }
                }
            }
            if self.is_error_constructor {
                return emitter.write_op(ApicaBytecode::BuildError);
            }
            emitter.write_op(ApicaBytecode::Call)?;
            emitter.write_u16(emitter.function_slot(self.func_index.unwrap_or(0)))?;
            return emitter.write_u8(args.len() as u8);
        }

        for param in &self.parameters {
            param.emit(emitter)?;
        }
        emitter.write_op(ApicaBytecode::Call)?;
        emitter.write_u16(emitter.function_slot(self.func_index.unwrap_or(0)))?;
        emitter.write_u8(self.parameters.len() as u8)
    }
}