use std::io::Write;
use apica_common::bytecodes::{ApicaBytecode, TypeBytecode};
use apica_common::utils::InternalError;
use apica_common::values::TypeValue;
use crate::core::analyzer::{Analyzer, Symbol};
use crate::core::emitter::Emitter;
use crate::core::flow;
use crate::nodes::declarations::func_decl::FunctionParam;
use crate::nodes::node::{Node, NodeInfo};
use crate::utils::indent::calculate_indent;
use crate::utils::position::Position;
use crate::utils::type_spec::TypeSpec;

const LAMBDA_KEYWORD: &str = "lambda";

/// `lambda(params): type { body }`: an anonymous function used as a value.
///
/// A lambda does not capture anything: its body only sees its parameters, the
/// globals and the functions.
#[derive(Debug, Clone)]
pub struct NodeLambda {
    pub params: Vec<FunctionParam>,
    pub return_type: Option<TypeSpec>,
    pub body: Box<Node>,
    /// `function<return, param…>!` type, set by the analyzer.
    pub signature: Option<TypeValue>,
}

impl NodeLambda {
    pub fn show(&self, indent: &str, io: &mut dyn Write) -> Result<(), InternalError> {
        write!(io, "{indent}NodeLambda<params: (").map_err(|_| InternalError::WriteFailed)?;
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
        pos: Position,
        info: &mut NodeInfo,
        analyzer: &mut Analyzer,
    ) -> Result<(), InternalError> {
        let mut param_types = Vec::with_capacity(self.params.len());
        let mut has_variadic = false;
        for param in &self.params {
            if param.is_variadic {
                if has_variadic {
                    analyzer.report_error(
                        param.position,
                        "A lambda cannot have more than one variadic parameter",
                    );
                }
                has_variadic = true;
            }
            if let Some(default) = &param.default_value {
                analyzer.report_error(
                    default.position,
                    format!(
                        "Lambda parameter `{}` cannot have a default value: a function value \
                         is always called with every argument",
                        param.name
                    ),
                );
            }
            let resolved = analyzer.resolve_type(&param.param_type).unwrap_or_else(|| {
                analyzer.report_error(
                    param.position,
                    format!(
                        "Invalid type {} for lambda parameter `{}`{}",
                        param.param_type.repr(),
                        param.name,
                        analyzer.type_hint(&param.param_type)
                    ),
                );
                Analyzer::make_simple_type(TypeBytecode::Any, true)
            });
            param_types.push(if param.is_variadic {
                TypeValue::with_contained(TypeBytecode::List, false, vec![resolved])
            } else {
                resolved
            });
        }

        let return_type = self.return_type.as_ref().map(|rt| {
            analyzer.resolve_type(rt).unwrap_or_else(|| {
                analyzer.report_error(
                    pos,
                    format!("Invalid return type {} for lambda{}", rt.repr(), analyzer.type_hint(rt)),
                );
                Analyzer::make_simple_type(TypeBytecode::Any, true)
            })
        });
        let signature = Analyzer::function_type(return_type.as_ref(), param_types.iter().cloned());

        let outer = analyzer.enter_lambda(return_type);
        for (param, var_type) in self.params.iter().zip(param_types) {
            let holds_function = var_type.kind == TypeBytecode::Function;
            crate::core::lints::naming::check(crate::core::lints::naming::NameKind::Variable { holds_function }, &param.name, param.position, analyzer);
            analyzer.declare_symbol(
                param.position,
                Symbol {
                    name: param.name.clone(),
                    is_const: false,
                    is_global: false,
                    is_parameter: true,
                    var_type,
                    const_value: None,
                    known_content: None,
                    position: param.position,
                    used: false,
                    mutated: true,
                },
            );
        }
        self.body.analyze(analyzer)?;
        // The signature may impose a parameter that the lambda does not need: `_` says so.
        for param in &self.params {
            let scope = analyzer.current_scope;
            if let Some(symbol) = analyzer.scopes[scope].symbols.get_mut(&param.name) {
                let is_unused = !symbol.used && !param.name.starts_with('_');
                symbol.used = true;
                if is_unused {
                    analyzer.report_warning(
                        param.position,
                        format!("Unused parameter `{}` of this lambda: start its name with `_` if the signature requires it", param.name),
                    );
                }
            }
        }
        let keyword = Position::init(pos.start, pos.start + LAMBDA_KEYWORD.len() as u32);
        analyzer.check_returns("This lambda", keyword, &self.body);
        analyzer.exit_lambda(outer);

        info.associated_type = signature.clone();
        self.signature = Some(signature);
        Ok(())
    }

    pub fn emit(&self, emitter: &mut Emitter) -> Result<(), InternalError> {
        let Some(signature) = &self.signature else {
            return emitter.write_op(ApicaBytecode::LoadNull);
        };
        emitter.write_op(ApicaBytecode::Lambda)?;
        emitter.write_type_value(signature)?;
        let body_patch = emitter.emit_length_placeholder()?;

        let start = emitter.current_offset();
        let outer = emitter.enter_function_body();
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
        if flow::completes(&self.body) {
            emitter.write_op(ApicaBytecode::BlankReturn)?;
        }
        emitter.name_code(start, "lambda");
        emitter.exit_function_body(outer);

        emitter.patch_jump(body_patch)
    }
}
