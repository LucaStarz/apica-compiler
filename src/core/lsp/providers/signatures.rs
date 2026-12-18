//! The signatures of the functions, as the editor shows them.

use std::collections::HashMap;
use apica_common::bytecodes::TypeBytecode;
use apica_common::constants::system::files::BUILTIN_PACKAGE_NAME;
use apica_common::values::Value;
use crate::core::analyzer::{Analyzer, FunctionSymbol};
use crate::core::docs::comment::{DocComment, blocks_to_markdown};
use crate::core::lsp::DocumentState;
use crate::core::lsp::json::escape_json;
use crate::core::lsp::navigation::document_and_offset;
use crate::nodes::declarations::structure::display_name;
use crate::nodes::node::NodeContent;
use crate::utils::constants::{
    ERROR_CONSTRUCTOR_NAME, lookup_builtin_function, lookup_builtin_method,
};
use crate::utils::constants::builtin_functions::{
    BuiltinConstant, BuiltinFunctionInfo, ReturnDetail,
};
use crate::utils::constants::builtin_methods::BuiltinMethodInfo;
use crate::utils::position::Position;
use crate::utils::source::SourceText;
use crate::utils::token::TokenKind;
use super::{doc_comment, utf16_len};
use super::completion::{documentation_json, visible_symbols, written_structure};

// ---------------------------------------------------------------------------
// Signatures
// ---------------------------------------------------------------------------

/// A rendered signature and the byte span of each parameter inside it.
pub(super) struct Signature {
    pub(super) label: String,
    pub(super) params: Vec<(usize, usize)>,
    last_is_variadic: bool,
}

/// `.split(separator): list!`: the parameters of a builtin method, typed after its
/// receiver by the analyzer.
pub(super) fn builtin_method_signature(name: &str, info: &BuiltinMethodInfo) -> Signature {
    let mut label = format!(".{name}(");
    let mut params = Vec::new();
    for (i, param) in info.params.split(", ").filter(|p| !p.is_empty()).enumerate() {
        if i > 0 {
            label.push_str(", ");
        }
        let start = label.len();
        label.push_str(param);
        params.push((start, label.len()));
    }
    let bang = if info.is_nullable { "" } else { "!" };
    label.push_str(&format!("): {}{bang}", info.return_type.repr()));
    Signature { label, params, last_is_variadic: false }
}

/// Type shown for the parameters and result of a numeric builtin (`APICA::Min`).
const NUMBER_REPR: &str = "number";

/// `const APICA::PI: float! = 3.141592653589793`.
pub(super) fn builtin_constant_label(name: &str, constant: BuiltinConstant) -> String {
    format!("const {BUILTIN_PACKAGE_NAME}::{name}: {} = {}", constant.type_value(), constant.repr())
}

pub(super) fn builtin_signature(name: &str, info: &BuiltinFunctionInfo) -> Signature {
    let mut label = format!("{BUILTIN_PACKAGE_NAME}::{name}(");
    let mut params = Vec::new();
    for (i, p) in info.params.iter().enumerate() {
        if i > 0 {
            label.push_str(", ");
        }
        let start = label.len();
        if p.is_variadic {
            label.push_str(&format!("{}<{}>", p.name, p.param_type.repr()));
        } else {
            let repr = if info.return_detail == ReturnDetail::Numeric {
                format!("{NUMBER_REPR}!")
            } else if p.param_type == TypeBytecode::Reference {
                format!("reference<{NUMBER_REPR}!>!")
            } else {
                p.type_value().to_string()
            };
            label.push_str(&format!("{}: {repr}", p.name));
        }
        params.push((start, label.len()));
    }
    let returned = match info.return_detail {
        // `int`, `uint` or `float`, after the arguments.
        ReturnDetail::Numeric => format!("{NUMBER_REPR}!"),
        _ => info.return_type_value().to_string(),
    };
    label.push_str(&format!("): {returned}"));
    Signature {
        label,
        params,
        last_is_variadic: info.params.last().is_some_and(|p| p.is_variadic),
    }
}

pub(super) fn user_signature(func: &FunctionSymbol, source: &SourceText) -> Signature {
    let mut label = format!("{}(", display_name(&func.name));
    let mut params = Vec::new();
    for (i, p) in func.params.iter().enumerate() {
        if i > 0 {
            label.push_str(", ");
        }
        let start = label.len();
        if p.is_variadic {
            label.push_str(&format!("{}<{}>", p.name, p.param_type));
        } else {
            label.push_str(&format!("{}: {}", p.name, p.param_type));
        }
        if let Some(default) = &p.default_value {
            let text = source
                .text_from(default.position)
                .filter(|t| !t.is_empty())
                .map(str::to_string)
                .or_else(|| match &default.content {
                    NodeContent::Literal(lit) => Some(match &lit.value {
                        Value::Null => "null".to_string(),
                        other => apica_common::operations::repr_value(other),
                    }),
                    _ => None,
                });
            if let Some(text) = text {
                label.push_str(&format!(" = {text}"));
            }
        }
        params.push((start, label.len()));
    }
    label.push(')');
    if let Some(ret) = &func.return_type {
        label.push_str(&format!(": {ret}"));
    }
    Signature {
        label,
        params,
        last_is_variadic: func.params.last().is_some_and(|p| p.is_variadic),
    }
}

/// Signature of a call through a variable of type `function<return, param…>`: the
/// parameters have no names, only types.
fn function_value_signature(name: &str, signature: &apica_common::values::TypeValue) -> Option<Signature> {
    let (return_type, params) = signature.contained.split_first()?;
    let mut label = format!("{name}(");
    let mut spans = Vec::with_capacity(params.len());
    for (i, p) in params.iter().enumerate() {
        if i > 0 {
            label.push_str(", ");
        }
        let start = label.len();
        label.push_str(&p.to_string());
        spans.push((start, label.len()));
    }
    label.push(')');
    if return_type.kind != TypeBytecode::Null {
        label.push_str(&format!(": {return_type}"));
    }
    Some(Signature {
        label,
        params: spans,
        last_is_variadic: false,
    })
}

pub(super) const ERROR_CONSTRUCTOR_DOC: &str = "Creates an `error` value to `throw`. \
`catch (e: Name)` catches it when `Name` equals `name`; `e.details()` returns `details`.";

/// Signature of the builtin `error(name, details)` constructor.
pub(super) fn error_constructor_signature(source: &SourceText) -> Signature {
    user_signature(&Analyzer::error_constructor(), source)
}

pub(super) fn parameter_doc(doc: &DocumentState, function: Option<&DocComment>, name: &str, position: Position) -> Option<String> {
    let in_function = function
        .and_then(|d| d.param(name))
        .map(|p| blocks_to_markdown(&p.text))
        .filter(|text| !text.is_empty());
    in_function.or_else(|| doc_comment(doc, position))
}

/// `textDocument/signatureHelp`: signature of the call surrounding the cursor and the
/// index of the argument being typed.
pub fn compute_signature_help(
    documents: &HashMap<String, DocumentState>,
    payload: &str,
) -> Option<String> {
    let (_, doc, offset) = document_and_offset(documents, payload)?;
    let tokens: Vec<_> = doc
        .tokens
        .iter()
        .filter(|t| t.position.end <= offset && t.kind != TokenKind::NewLine)
        .collect();

    let mut depth = 0u32;
    let mut commas = 0usize;
    let mut open_idx = None;
    for (i, tok) in tokens.iter().enumerate().rev() {
        match tok.kind {
            TokenKind::RightParenthesis | TokenKind::RightBracket => depth += 1,
            TokenKind::LeftBracket => {
                if depth == 0 {
                    // The cursor is inside a list literal argument.
                    commas = 0;
                } else {
                    depth -= 1;
                }
            }
            TokenKind::LeftParenthesis => {
                if depth == 0 {
                    open_idx = Some(i);
                    break;
                }
                depth -= 1;
            }
            TokenKind::Comma if depth == 0 => commas += 1,
            TokenKind::LeftBrace | TokenKind::RightBrace => return None,
            _ => {}
        }
    }

    let open_idx = open_idx?;
    let name_tok = tokens.get(open_idx.checked_sub(1)?)?;
    if name_tok.kind != TokenKind::Identifier {
        return None;
    }
    let name = doc.source.text_from(name_tok.position)?;
    let before = open_idx.checked_sub(2).and_then(|i| tokens.get(i)).map(|t| t.kind);

    let mut param_docs: Vec<Option<String>> = Vec::new();
    let (sig, documentation) = if before == Some(TokenKind::DoubleColon) {
        let info = lookup_builtin_function(name)?;
        (builtin_signature(name, &info), None)
    } else if before == Some(TokenKind::Dot) {
        // `Structure.function(`
        let start = tokens[open_idx - 2].position.start;
        let owner = doc.source.text_from(Position::init(0, start)).and_then(|text| written_structure(doc, text));
        let member = owner.and_then(|key| doc.structs.get(&key)).and_then(|symbol| symbol.static_member(name));
        if let Some(function) = member.and_then(|member| doc.functions.get(&member.key)) {
            let is_imported = function.name.contains("::");
            (user_signature(function, &doc.source), if is_imported { None } else { doc_comment(doc, function.position) })
        } else {
            let info = lookup_builtin_method(name)?;
            (builtin_method_signature(name, &info), None)
        }
    } else if name == ERROR_CONSTRUCTOR_NAME {
        (
            error_constructor_signature(&doc.source),
            Some(ERROR_CONSTRUCTOR_DOC.to_string()),
        )
    } else if let Some(sym) = visible_symbols(doc, Some(offset))
        .into_iter()
        .find(|s| s.name == name)
    {
        // A variable shadows a function of the same name.
        if sym.var_type.kind != TypeBytecode::Function {
            return None;
        }
        (
            function_value_signature(name, &sym.var_type)?,
            doc_comment(doc, sym.position),
        )
    } else {
        let func = doc.functions.get(name)?;
        let documentation = doc.documentation(func.position);
        param_docs = func
            .params
            .iter()
            .map(|p| {
                documentation
                    .as_ref()
                    .and_then(|d| d.param(&p.name))
                    .map(|p| blocks_to_markdown(&p.text))
                    .filter(|text| !text.is_empty())
            })
            .collect();
        (
            user_signature(func, &doc.source),
            documentation.map(|d| d.to_markdown_without_params()).filter(|d| !d.is_empty()),
        )
    };

    let mut active = commas;
    if sig.last_is_variadic && !sig.params.is_empty() {
        active = active.min(sig.params.len() - 1);
    }

    let params: Vec<String> = sig
        .params
        .iter()
        .enumerate()
        .map(|(i, &(start, end))| {
            let s = utf16_len(&sig.label[..start]);
            let e = utf16_len(&sig.label[..end]);
            let documentation = documentation_json(param_docs.get(i).and_then(|d| d.as_deref()));
            format!(r#"{{"label":[{s},{e}]{documentation}}}"#)
        })
        .collect();
    let documentation = documentation_json(documentation.as_deref());

    Some(format!(
        r#"{{"signatures":[{{"label":"{}"{documentation},"parameters":[{}]}}],"activeSignature":0,"activeParameter":{active}}}"#,
        escape_json(&sig.label),
        params.join(",")
    ))
}
