use std::io::Write;
use apica_common::bytecodes::{ApicaBytecode, TypeBytecode};
use apica_common::utils::InternalError;
use apica_common::values::TypeValue;
use crate::core::analyzer::Analyzer;
use crate::core::emitter::Emitter;
use crate::nodes::calls::var_const_call::NodeVarConstCall;
use crate::nodes::node::{Node, NodeContent, NodeInfo};
use crate::utils::indent::calculate_indent;
use crate::utils::constants::ERROR_CONSTRUCTOR_NAME;
use crate::utils::position::Position;
use crate::utils::suggest;
use crate::nodes::declarations::structure::{MEMBER_SEPARATOR, display_name};

#[derive(Debug, Clone)]
pub enum CompiledArg {
    Single(Box<Node>),
    /// Default value of a parameter, written where the function is declared.
    Default(Box<Node>),
    Variadic {
        items: Vec<Node>,
        element_type: TypeValue,
    },
}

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

    pub fn analyze(
        &mut self,
        pos: Position,
        info: &mut NodeInfo,
        analyzer: &mut Analyzer,
    ) -> Result<(), InternalError> {
        for param in &mut self.parameters {
            param.analyze(analyzer)?;
        }

        // A variable shadows a function of the same name: `f(x)` calls its value.
        if self.callee.is_none() && analyzer.lookup_symbol(&self.name).is_some() {
            let name_pos = Position::init(pos.start, pos.start + self.name.len() as u32);
            self.callee = Some(Node::boxed(
                NodeContent::VarConstCall(NodeVarConstCall::new(self.name.clone())),
                name_pos,
            ));
        }
        if self.callee.is_some() {
            return self.analyze_value_call(pos, info, analyzer);
        }

        let func_sym = if self.name == ERROR_CONSTRUCTOR_NAME {
            self.is_error_constructor = true;
            Analyzer::error_constructor()
        } else {
            // `Name(…)` builds an instance of the structure `Name`.
            if analyzer.lookup_function(&self.name).is_none()
                && let Some(struct_key) = analyzer.resolve_struct_name(&self.name)
            {
                let name_pos = Position::init(pos.start, pos.start + self.name.len() as u32);
                analyzer.check_deprecation(&struct_key, name_pos);
                match analyzer.constructor_for(&struct_key, self.parameters.len()) {
                    Ok(constructor) => {
                        if let Some(symbol) = analyzer.structs.get(&struct_key)
                            && !self.name.contains("::")
                        {
                            let name_pos = Position::init(pos.start, pos.start + self.name.len() as u32);
                            analyzer.add_reference(name_pos, symbol.position, false);
                        }
                        self.name = constructor;
                    }
                    Err(message) => {
                        analyzer.report_error(pos, message);
                        info.associated_type = TypeValue::structure(struct_key, false);
                        return Ok(());
                    }
                }
            }
            let Some(func_sym) = analyzer.lookup_function(&self.name).cloned() else {
                if analyzer.is_uncaptured_local(&self.name) {
                    analyzer.report_error(
                        pos,
                        format!(
                            "A lambda cannot use the local `{}` of the enclosing code: lambdas \
                             only see their parameters and the globals",
                            self.name
                        ),
                    );
                } else {
                    let hint = analyzer.name_hint(&self.name);
                    analyzer.report_error(pos, format!("Undefined function `{}`{hint}", self.name));
                }
                info.associated_type = Analyzer::make_simple_type(TypeBytecode::Any, true);
                return Ok(());
            };
            analyzer.mark_function_used(&self.name);
            let name_pos = Position::init(pos.start, pos.start + self.name.len() as u32);
            let key = analyzer.qualify(&self.name);
            analyzer.check_deprecation(&key, if self.name.contains(MEMBER_SEPARATOR) { pos } else { name_pos });
            if !self.name.contains("::") && !self.name.contains(MEMBER_SEPARATOR) {
                analyzer.add_reference(name_pos, func_sym.position, true);
            }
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
                            "Unknown parameter `{arg_name}` for function `{}`{}",
                            display_name(&self.name),
                            suggest::hint(arg_name, func_sym.params.iter().map(|param| param.name.as_str()))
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
                            display_name(&self.name)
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
                            display_name(&self.name),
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
                        format!("Too many arguments in call to `{}`", display_name(&self.name)),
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
                            display_name(&self.name),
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
                final_args.push(CompiledArg::Single(Box::new(expr)));
            } else if let Some(def_expr) = &fp.default_value {
                let mut arg = def_expr.clone();
                Analyzer::coerce(&mut arg, &fp.param_type);
                final_args.push(CompiledArg::Default(Box::new(arg)));
            } else {
                analyzer.report_error(
                    pos,
                    format!(
                        "Missing required argument `{}` in call to `{}`",
                        fp.name, display_name(&self.name)
                    ),
                );
                return Ok(());
            }
        }

        self.compiled_args = Some(final_args);
        self.compute_const_call(pos, info, analyzer);
        Ok(())
    }

    /// Replaces a call of a `const func` whose arguments are known with its result, computed
    /// now. Its failure is a compile error. The calls of the other functions are computed
    /// after the analysis (see [`crate::core::const_eval::compute_calls`]).
    fn compute_const_call(&self, pos: Position, info: &mut NodeInfo, analyzer: &mut Analyzer) {
        use crate::core::const_eval::{self, Failure, MAX_DEPTH, MAX_STEPS};
        let Some(index) = self.func_index else { return };
        if analyzer.in_const_function || self.is_method || !analyzer.is_const_function(index) {
            return;
        }
        let Some(arguments) = self.compiled_args.as_deref().and_then(const_eval::known_arguments) else {
            return;
        };
        let name = display_name(&self.name);
        let message = match const_eval::call(&analyzer.const_functions, index, arguments, MAX_STEPS) {
            Ok(value) => {
                if crate::core::folding::is_writable(&value) {
                    crate::core::folding::replace(info, value, pos);
                }
                return;
            }
            Err(Failure::Unsupported) => return,
            Err(Failure::Failed(details)) => format!("This call of `{name}` fails at compile time: {details}"),
            Err(Failure::TooLong) => {
                format!("This call of `{name}` does not end within {MAX_STEPS} steps at compile time")
            }
            Err(Failure::TooDeep) => {
                format!("This call of `{name}` nests more than {MAX_DEPTH} calls at compile time")
            }
        };
        if !analyzer.in_dead_code {
            analyzer.report_error(pos, message);
        }
    }

    /// Analyzes a call through a function value: the arguments are checked against
    /// the parameters of its `function<…>` type, all of them positional and required.
    fn analyze_value_call(
        &mut self,
        pos: Position,
        info: &mut NodeInfo,
        analyzer: &mut Analyzer,
    ) -> Result<(), InternalError> {
        let Some(callee) = &mut self.callee else {
            return Ok(());
        };
        callee.analyze(analyzer)?;
        let callee_type = callee.effective().info.associated_type.clone();
        let callee_name = if self.name.is_empty() {
            "function value".to_string()
        } else {
            format!("`{}`", self.name)
        };
        info.associated_type = Analyzer::make_simple_type(TypeBytecode::Any, true);

        if callee_type.kind != TypeBytecode::Function || callee_type.contained.is_empty() {
            let hint = if callee_type.kind == TypeBytecode::Any {
                "; cast it to a `function<…>` type first"
            } else {
                ""
            };
            analyzer.report_error(
                callee.position,
                format!(
                    "Cannot call {callee_name} of type {}{hint}",
                    apica_common::operations::repr_type(&callee_type)
                ),
            );
            return Ok(());
        }

        let return_type = &callee_type.contained[0];
        let params = &callee_type.contained[1..];
        if return_type.kind == TypeBytecode::Null {
            info.associated_type = Analyzer::make_simple_type(TypeBytecode::Null, true);
            info.is_void = true;
        } else {
            info.associated_type = return_type.clone();
            info.is_void = false;
        }
        self.wants_value = !info.is_void;

        let mut args = Vec::with_capacity(params.len());
        for (idx, param_node) in self.parameters.iter().enumerate() {
            let NodeContent::Parameter(param) = &param_node.content else {
                continue;
            };
            if let Some(arg_name) = &param.name {
                analyzer.report_error(
                    param_node.position,
                    format!(
                        "Cannot pass `{arg_name}` by name: the arguments of a function value \
                         are positional"
                    ),
                );
                continue;
            }
            let Some(expected) = params.get(idx) else {
                analyzer.report_error(
                    param_node.position,
                    format!(
                        "Too many arguments in call to {callee_name}: {} expects {}",
                        apica_common::operations::repr_type(&callee_type),
                        params.len()
                    ),
                );
                continue;
            };
            let actual = &param.expression.effective().info.associated_type;
            if !Analyzer::is_type_compatible(expected, actual) {
                analyzer.report_error(
                    param_node.position,
                    format!(
                        "Argument {} of {callee_name} expects {}, got {}",
                        idx + 1,
                        apica_common::operations::repr_type(expected),
                        apica_common::operations::repr_type(actual)
                    ),
                );
            }
            let mut arg = (*param.expression).clone();
            Analyzer::coerce(&mut arg, expected);
            args.push(CompiledArg::Single(Box::new(arg)));
        }

        if self.parameters.len() < params.len() {
            analyzer.report_error(
                pos,
                format!(
                    "Missing arguments in call to {callee_name}: {} expects {}, got {}",
                    apica_common::operations::repr_type(&callee_type),
                    params.len(),
                    self.parameters.len()
                ),
            );
            return Ok(());
        }

        self.compiled_args = Some(args);
        Ok(())
    }

    pub fn emit(&self, emitter: &mut Emitter) -> Result<(), InternalError> {
        if let Some(callee) = &self.callee {
            callee.emit(emitter)?;
            let args = self.compiled_args.as_deref().unwrap_or_default();
            for arg in args {
                if let CompiledArg::Single(expr) = arg {
                    expr.emit(emitter)?;
                }
            }
            emitter.write_op(ApicaBytecode::CallValue)?;
            emitter.write_u8(args.len() as u8)?;
            return emitter.write_bool(self.wants_value);
        }

        if let Some(args) = &self.compiled_args {
            for arg in args {
                match arg {
                    CompiledArg::Single(expr) => expr.emit(emitter)?,
                    CompiledArg::Default(expr) => emitter.at_current_position(|emitter| expr.emit(emitter))?,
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
            if let Some(index) = self.func_index.filter(|&index| emitter.is_inlined(index)) {
                return emitter.emit_inlined(index);
            }
            emitter.write_op(ApicaBytecode::Call)?;
            emitter.write_u16(emitter.function_slot(self.func_index.unwrap_or(0)))?;
            return emitter.write_u8((args.len() + usize::from(self.is_method)) as u8);
        }

        for param in &self.parameters {
            param.emit(emitter)?;
        }
        emitter.write_op(ApicaBytecode::Call)?;
        emitter.write_u16(emitter.function_slot(self.func_index.unwrap_or(0)))?;
        emitter.write_u8(self.parameters.len() as u8)
    }
}