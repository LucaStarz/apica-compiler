//! Checks of a call.

use apica_common::bytecodes::TypeBytecode;
use apica_common::utils::InternalError;
use apica_common::values::TypeValue;
use crate::core::analyzer::Analyzer;
use crate::nodes::calls::var_const_call::NodeVarConstCall;
use crate::nodes::declarations::structure::{MEMBER_SEPARATOR, display_name};
use crate::nodes::node::{Node, NodeContent, NodeInfo};
use crate::utils::suggest;
use crate::utils::constants::ERROR_CONSTRUCTOR_NAME;
use crate::utils::position::Position;
use super::NodeFunctionCall;
use super::arguments::{CompiledArg, spread_item};

impl NodeFunctionCall {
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
                if self.parameters.iter().any(|p| matches!(&p.content, NodeContent::Parameter(p) if p.spread)) {
                    analyzer.report_error(pos, "`...` cannot give the arguments of a structure: they choose its constructor");
                }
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
        // `...values` for the parameters from the first index to the second.
        let mut spread: Option<(usize, usize, Node)> = None;
        let argument_count = self.parameters.len();

        for (argument_index, param_node) in self.parameters.iter().enumerate() {
            let NodeContent::Parameter(param) = &param_node.content else {
                continue;
            };
            if param.spread {
                while next_positional < func_sym.params.len()
                    && !func_sym.params[next_positional].is_variadic
                    && slots[next_positional].is_some()
                {
                    next_positional += 1;
                }
                let element = param.element_type(analyzer);
                let Some(fp) = func_sym.params.get(next_positional) else {
                    analyzer.report_error(
                        param_node.position,
                        format!("Too many arguments in call to `{}`", display_name(&self.name)),
                    );
                    continue;
                };
                if fp.is_variadic {
                    if !Analyzer::is_type_compatible(&fp.param_type, &element) {
                        analyzer.report_error(
                            param_node.position,
                            format!(
                                "`...` gives elements of type {} where `{}` in `{}` expects {}",
                                apica_common::operations::repr_type(&element),
                                fp.name,
                                display_name(&self.name),
                                apica_common::operations::repr_type(&fp.param_type)
                            ),
                        );
                    }
                    variadic_items.push(spread_item(&param.expression));
                    continue;
                }
                // The other parameters before the variadic one, if any.
                let end = func_sym.params.iter().position(|fp| fp.is_variadic).unwrap_or(func_sym.params.len());
                if argument_index + 1 != argument_count || slots[next_positional..end].iter().any(Option::is_some) {
                    analyzer.report_error(
                        param_node.position,
                        "`...` gives the last arguments: nothing can follow it, except for a variadic parameter",
                    );
                    continue;
                }
                // The first parameter that does not take the elements.
                if let Some(fp) = func_sym.params[next_positional..end].iter().find(|fp| !Analyzer::is_type_compatible(&fp.param_type, &element)) {
                    analyzer.report_error(
                        param_node.position,
                        format!(
                            "`...` gives elements of type {} where `{}` in `{}` expects {}",
                            apica_common::operations::repr_type(&element),
                            fp.name,
                            display_name(&self.name),
                            apica_common::operations::repr_type(&fp.param_type)
                        ),
                    );
                }
                spread = Some((next_positional, end, (*param.expression).clone()));
                next_positional = end;
                continue;
            }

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
            if let Some((start, end, list)) = &spread
                && (*start..*end).contains(&idx)
            {
                if idx == *start {
                    let types = func_sym.params[*start..*end].iter().map(|fp| fp.param_type.clone()).collect();
                    final_args.push(CompiledArg::Spread { list: Box::new(list.clone()), types });
                }
                continue;
            }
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
    /// after the analysis (see [`crate::core::optimizer::simplify`]).
    fn compute_const_call(&self, pos: Position, info: &mut NodeInfo, analyzer: &mut Analyzer) {
        use crate::core::optimizer::const_eval::{self, Failure, MAX_DEPTH, MAX_STEPS};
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
                if crate::core::optimizer::folding::is_writable(&value) {
                    crate::core::optimizer::folding::replace(info, value, pos);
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
            if param.spread {
                // The last arguments.
                let element = param.element_type(analyzer);
                if idx + 1 != self.parameters.len() || idx >= params.len() {
                    analyzer.report_error(
                        param_node.position,
                        "`...` gives the last arguments of a function value: nothing can follow it",
                    );
                    continue;
                }
                if let Some((offset, expected)) = params[idx..].iter().enumerate().find(|(_, expected)| !Analyzer::is_type_compatible(expected, &element)) {
                    analyzer.report_error(
                        param_node.position,
                        format!(
                            "Argument {} of {callee_name} expects {}, but `...` gives {}",
                            idx + offset + 1,
                            apica_common::operations::repr_type(expected),
                            apica_common::operations::repr_type(&element)
                        ),
                    );
                }
                args.push(CompiledArg::Spread { list: param.expression.clone(), types: params[idx..].to_vec() });
                continue;
            }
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

        let given: usize = args.iter().map(CompiledArg::count).sum();
        if given < params.len() && self.parameters.len() < params.len() {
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
}
