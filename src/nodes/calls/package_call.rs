use std::io::Write;
use apica_common::bytecodes::{ApicaBytecode, BuiltinFunctionBytecode, TypeBytecode};
use apica_common::constants::files::BUILTIN_PACKAGE_NAME;
use apica_common::utils::InternalError;
use crate::core::analyzer::Analyzer;
use crate::core::emitter::Emitter;
use crate::nodes::node::{Node, NodeContent, NodeInfo};
use crate::utils::constants::lookup_builtin_function;
use crate::utils::indent::calculate_indent;

#[derive(Debug, Clone)]
pub struct NodePackageCall {
    pub package_name: String,
    pub next: Box<Node>,
    pub builtin_id: Option<BuiltinFunctionBytecode>,
}

impl NodePackageCall {
    /// Splits `A::B::name` into the aliases `["A", "B"]` and the node of `name`.
    pub fn flatten(&self) -> (Vec<String>, &Node) {
        let mut path = vec![self.package_name.clone()];
        let mut next = &*self.next;
        while let NodeContent::PackageCall(inner) = &next.content {
            path.push(inner.package_name.clone());
            next = &inner.next;
        }
        (path, next)
    }

    /// `Alias::name`: `name` exported by an imported file. The node is replaced by the
    /// same call or variable under its internal name (`src/maths/utils::cos`).
    fn analyze_imported(
        &mut self,
        info: &mut NodeInfo,
        analyzer: &mut Analyzer,
    ) -> Result<(), InternalError> {
        info.associated_type = Analyzer::make_simple_type(TypeBytecode::Any, true);
        let (path, inner) = self.flatten();
        let mut resolved = inner.clone();
        let name = match &mut resolved.content {
            NodeContent::FunctionCall(call) if call.callee.is_none() => &mut call.name,
            NodeContent::VarConstCall(var) => &mut var.name,
            _ => {
                analyzer.report_error(resolved.position, "Expected a name after `::`");
                return Ok(());
            }
        };
        match analyzer.resolve_imported_name(&path, name) {
            Ok(key) => *name = key,
            Err(message) => {
                if let Some(message) = message {
                    analyzer.report_error(resolved.position, message);
                }
                for param in self.parameters_mut() {
                    param.analyze(analyzer)?;
                }
                return Ok(());
            }
        }

        resolved.analyze(analyzer)?;
        info.associated_type = resolved.effective().info.associated_type.clone();
        info.is_void = resolved.effective().info.is_void;
        info.optimized_result = Some(Box::new(resolved));
        Ok(())
    }

    /// Arguments of the innermost call, analyzed even when the name cannot be resolved
    /// so that their own errors are still reported.
    fn parameters_mut(&mut self) -> &mut [Node] {
        match &mut self.next.content {
            NodeContent::PackageCall(inner) => inner.parameters_mut(),
            NodeContent::FunctionCall(call) => &mut call.parameters,
            _ => &mut [],
        }
    }

    pub fn show(&self, indent: &str, io: &mut dyn Write) -> Result<(), InternalError> {
        writeln!(io, "{indent}NodePackageCall<package: {}>", self.package_name)
            .map_err(|_| InternalError::WriteFailed)?;
        let mut indent_buf = [0u8; 512];
        self.next
            .show(calculate_indent(indent, &mut indent_buf), io)
    }

    pub fn analyze(
        &mut self,
        info: &mut NodeInfo,
        analyzer: &mut Analyzer,
    ) -> Result<(), InternalError> {
        let next_pos = self.next.position;
        if self.package_name == BUILTIN_PACKAGE_NAME {
            if let NodeContent::FunctionCall(fn_call) = &mut self.next.content {
                for param in &mut fn_call.parameters {
                    param.analyze(analyzer)?;
                }

                let Some(b_info) = lookup_builtin_function(&fn_call.name) else {
                    analyzer.report_error(
                        next_pos,
                        format!("Unknown builtin function `APICA::{}`", fn_call.name),
                    );
                    info.associated_type = Analyzer::make_simple_type(TypeBytecode::Any, true);
                    return Ok(());
                };

                self.builtin_id = Some(b_info.bytecode);
                let is_variadic = b_info.params.first().is_some_and(|p| p.is_variadic);

                if !is_variadic && fn_call.parameters.len() != b_info.params.len() {
                    analyzer.report_error(
                        next_pos,
                        format!(
                            "Builtin function `APICA::{}` expects {} argument(s), got {}",
                            fn_call.name,
                            b_info.params.len(),
                            fn_call.parameters.len()
                        ),
                    );
                } else if !is_variadic && !b_info.params.is_empty() {
                    let mut ordered: Vec<Option<Node>> = vec![None; b_info.params.len()];
                    let mut valid_mapping = true;

                    for (idx, param_node) in fn_call.parameters.iter().enumerate() {
                        let NodeContent::Parameter(param) = &param_node.content else {
                            continue;
                        };
                        let target_idx = if let Some(arg_name) = &param.name {
                            match b_info.params.iter().position(|p| p.name == *arg_name) {
                                Some(i) => i,
                                None => {
                                    analyzer.report_error(
                                        param_node.position,
                                        format!(
                                            "Unknown parameter `{arg_name}` for builtin `APICA::{}`",
                                            fn_call.name
                                        ),
                                    );
                                    valid_mapping = false;
                                    continue;
                                }
                            }
                        } else {
                            idx
                        };

                        if ordered[target_idx].is_some() {
                            analyzer.report_error(
                                param_node.position,
                                format!(
                                    "Duplicate argument for parameter `{}` in `APICA::{}`",
                                    b_info.params[target_idx].name, fn_call.name
                                ),
                            );
                            valid_mapping = false;
                            continue;
                        }

                        let expected_param = &b_info.params[target_idx];
                        let expected_type = expected_param.type_value();
                        let actual_type = &param.expression.effective().info.associated_type;

                        if !Analyzer::is_type_compatible(&expected_type, actual_type) {
                            analyzer.report_error(
                                param_node.position,
                                format!(
                                    "Parameter `{}` of `APICA::{}` expects {}, got {}",
                                    expected_param.name,
                                    fn_call.name,
                                    apica_common::operations::repr_type(&expected_type),
                                    apica_common::operations::repr_type(actual_type)
                                ),
                            );
                        }

                        ordered[target_idx] = Some(param_node.clone());
                    }

                    if valid_mapping {
                        fn_call.parameters = ordered.into_iter().map(|o| o.unwrap()).collect();
                    }
                }

                let ret_type = b_info.return_type_value();
                self.next.info.associated_type = ret_type.clone();
                info.associated_type = ret_type;
                return Ok(());
            }

            if let NodeContent::VarConstCall(vc) = &self.next.content {
                let full_name = format!("{BUILTIN_PACKAGE_NAME}::{}", vc.name);
                let message = if let Some(enumeration) = analyzer.enums.get(&full_name) {
                    let example = enumeration.members.first().map_or("", |m| m.name.as_str());
                    format!("Enumeration `{full_name}` is not a value: use one of its members, such as `{full_name}.{example}`")
                } else {
                    format!("Unknown builtin constant `{full_name}`")
                };
                analyzer.report_error(next_pos, message);
                info.associated_type = Analyzer::make_simple_type(TypeBytecode::Any, true);
                return Ok(());
            }
        }

        self.analyze_imported(info, analyzer)
    }

    pub fn emit(&self, emitter: &mut Emitter) -> Result<(), InternalError> {
        if let Some(id) = self.builtin_id {
            if let NodeContent::FunctionCall(fn_call) = &self.next.content {
                for param in &fn_call.parameters {
                    param.emit(emitter)?;
                }
                emitter.write_op(ApicaBytecode::BuiltinFunctionCall)?;
                emitter.write_u32(id as u32)?;
                return emitter.write_u8(fn_call.parameters.len() as u8);
            }
        }

        emitter.write_op(ApicaBytecode::MemberAccess)?;
        emitter.write_string(&self.package_name)?;
        self.next.emit(emitter)
    }
}