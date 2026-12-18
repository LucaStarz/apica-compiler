//! What shows when the cursor stays on a name.

use std::collections::HashMap;
use apica_common::bytecodes::{EntrypointBytecode, SpecificationBytecode, TypeBytecode};
use apica_common::constants::system::files::BUILTIN_PACKAGE_NAME;
use apica_common::values::{BUILTIN_TYPE_NAME, HandleType, Value};
use crate::core::analyzer::{EnumSymbol, Symbol};
use crate::core::lsp::DocumentState;
use crate::core::lsp::json::escape_json;
use crate::core::lsp::navigation::document_and_offset;
use crate::core::lsp::position::position_to_lsp_range_json;
use crate::nodes::declarations::structure::{MEMBER_SEPARATOR, display_name};
use crate::utils::constants::{
    ERROR_CONSTRUCTOR_NAME, lookup_builtin_constant, lookup_builtin_function, lookup_builtin_method,
    lookup_keyword,
};
use crate::utils::position::Position;
use crate::utils::token::TokenKind;
use super::{builtin_enum_name, doc_comment, imported_doc};
use super::completion::{ERROR_NAMES, trailing_word};
use super::signatures::{
    ERROR_CONSTRUCTOR_DOC, builtin_constant_label, builtin_method_signature, builtin_signature,
    error_constructor_signature, parameter_doc, user_signature,
};

fn code_block(code: &str) -> String {
    format!("```apica\n{code}\n```")
}

fn with_doc(code: String, doc: Option<String>) -> String {
    match doc {
        Some(d) => format!("{}\n\n{d}", code_block(&code)),
        None => code_block(&code),
    }
}

fn symbol_label(sym: &Symbol) -> String {
    if sym.is_parameter {
        return format!("(parameter) {}: {}", sym.name, sym.var_type);
    }
    let kw = if sym.is_const { "const" } else { "var" };
    let scope = match sym.is_global {
        true if sym.name.contains(MEMBER_SEPARATOR) => "static ",
        true => "global ",
        false => "",
    };
    let mut label = format!("{scope}{kw} {}: {}", display_name(&sym.name), sym.var_type);
    if let Some(value) = sym.const_value.as_ref().filter(|_| sym.is_const) {
        let repr = apica_common::operations::repr_value(value);
        match value {
            Value::String(_) => label.push_str(&format!(" = \"{repr}\"")),
            Value::Character(_) => label.push_str(&format!(" = '{repr}'")),
            _ => label.push_str(&format!(" = {repr}")),
        }
    }
    label
}

// ---------------------------------------------------------------------------
// Hover
// ---------------------------------------------------------------------------

/// Computes the LSP hover response JSON for the requested document position.
pub fn compute_hover(documents: &HashMap<String, DocumentState>, payload: &str) -> Option<String> {
    let (_, doc, offset) = document_and_offset(documents, payload)?;

    let (markdown, range) = if let Some(reference) = doc.reference_at(offset) {
        let markdown = if reference.is_function {
            let func = doc.function_declared_at(reference.declaration)?;
            let sig = user_signature(func, &doc.source);
            with_doc(format!("func {}", sig.label), doc_comment(doc, func.position))
        } else if let Some(sym) = doc.symbol_declared_at(reference.declaration) {
            let documentation = if sym.is_parameter {
                let function = doc.function_of_parameter(sym.position).and_then(|f| doc.documentation(f.position));
                parameter_doc(doc, function.as_ref(), &sym.name, sym.position)
            } else {
                doc_comment(doc, sym.position)
            };
            with_doc(symbol_label(sym), documentation)
        } else {
            enum_hover_at(doc, reference.declaration)
                .or_else(|| struct_hover_at(doc, reference.declaration))?
        };
        (markdown, reference.usage)
    } else {
        let tok = doc.token_at(offset)?;
        let text = doc.source.text_from(tok.position)?;
        let markdown = imported_item_hover(doc, tok.position, text)
            .or_else(|| hover_markdown_for_token(doc, tok.kind, text))?;
        (markdown, tok.position)
    };

    Some(format!(
        r#"{{"contents":{{"kind":"markdown","value":"{}"}},"range":{}}}"#,
        escape_json(&markdown),
        position_to_lsp_range_json(&doc.source, range)
    ))
}

/// Hover of `name` in `Alias::name`.
fn imported_item_hover(doc: &DocumentState, position: Position, name: &str) -> Option<String> {
    let before = doc.source.text_from(Position::init(0, position.start))?;
    let alias = trailing_word(before.strip_suffix("::")?);
    let item = doc.imported_items.get(alias)?.iter().find(|i| i.name == name)?;
    Some(with_doc(item.detail.clone(), imported_doc(doc, alias, name)))
}

/// `enum Color { Blue = 0, Red = 35 }`, members listed on one line each.
fn enum_label(enumeration: &EnumSymbol) -> String {
    let members: Vec<String> = enumeration
        .members
        .iter()
        .map(|m| format!("    {} = {}", m.name, m.value))
        .collect();
    format!("enum {} {{\n{}\n}}", enumeration.name, members.join(",\n"))
}

/// `struct Vector2 { … }`: its attributes and the signatures of its methods.
fn struct_label(doc: &DocumentState, symbol: &crate::core::analyzer::structures::StructSymbol) -> String {
    let visibility = |public: bool| if public { "public" } else { "private" };
    let mut lines: Vec<String> = symbol
        .fields
        .iter()
        .map(|f| {
            format!(
                "    {} {} {}: {}",
                visibility(f.is_public),
                if f.is_const { "const" } else { "var" },
                f.name,
                f.field_type
            )
        })
        .collect();
    for member in symbol.statics.iter().filter(|member| !member.is_function) {
        if let Some(value_type) = &member.value_type {
            let keyword = if member.is_const { "const" } else { "var" };
            lines.push(format!("    {} static {keyword} {}: {value_type}", visibility(member.is_public), member.name));
        }
    }
    for ctor in &symbol.constructors {
        if let Some(func) = doc.functions.get(&ctor.function_key) {
            let sig = user_signature(func, &doc.source).label;
            let params = sig.split_once('(').map_or("", |(_, rest)| rest);
            lines.push(format!("    constructor({}", params.trim_end_matches(|c| c != ')')));
        }
    }
    let statics = symbol.statics.iter().map(|m| (&m.key, m.is_public, "static func", &m.name));
    let methods = symbol.methods.iter().map(|m| (&m.function_key, m.is_public, "func", &m.name));
    for (key, is_public, keyword, name) in statics.chain(methods) {
        if let Some(func) = doc.functions.get(key) {
            let sig = user_signature(func, &doc.source).label;
            let rest = sig.split_once('(').map_or("", |(_, rest)| rest);
            lines.push(format!("    {} {keyword} {name}({rest}", visibility(is_public)));
        }
    }
    format!("struct {} {{\n{}\n}}", symbol.plain_name(), lines.join("\n"))
}

/// Hover of a user structure or attribute declared at `declaration`.
fn struct_hover_at(doc: &DocumentState, declaration: Position) -> Option<String> {
    for symbol in doc.structs.values() {
        if symbol.name.contains("::") {
            continue;
        }
        if symbol.position == declaration {
            return Some(with_doc(struct_label(doc, symbol), doc_comment(doc, declaration)));
        }
        if let Some(field) = symbol.fields.iter().find(|f| f.position == declaration) {
            return Some(with_doc(
                format!("{}.{}: {}", symbol.plain_name(), field.name, field.field_type),
                doc_comment(doc, declaration),
            ));
        }
    }
    None
}

/// Hover of a user enumeration or enumeration member declared at `declaration`.
fn enum_hover_at(doc: &DocumentState, declaration: Position) -> Option<String> {
    for enumeration in doc.enums.values() {
        if enumeration.position == Some(declaration) {
            return Some(with_doc(enum_label(enumeration), doc_comment(doc, declaration)));
        }
        if let Some(member) = enumeration.members.iter().find(|m| m.position == Some(declaration)) {
            return Some(with_doc(
                format!("{}.{}: enum<{}>! = {}", enumeration.name, member.name, enumeration.name, member.value),
                doc_comment(doc, declaration),
            ));
        }
    }
    None
}

/// Hover documentation for tokens that are not user symbols (builtins, keywords, literals…).
fn hover_markdown_for_token(doc: &DocumentState, kind: TokenKind, text: &str) -> Option<String> {
    if let Some(path) = doc.import_paths.get(text) {
        return Some(code_block(&format!("import \"{path}\" as {text}")));
    }
    if let Some(enumeration) = doc.enums.get(text).or_else(|| {
        builtin_enum_name(text).and_then(|name| doc.enums.get(name))
    }) {
        let doc_text = enumeration.position.and_then(|p| doc_comment(doc, p));
        return Some(with_doc(enum_label(enumeration), doc_text));
    }
    if let Some(info) = lookup_builtin_function(text) {
        return Some(code_block(&format!("func {}", builtin_signature(text, &info).label)));
    }
    if let Some(value) = lookup_builtin_constant(text) {
        return Some(code_block(&builtin_constant_label(text, value)));
    }
    if let Some(func) = doc.functions.get(text) {
        let sig = user_signature(func, &doc.source);
        return Some(with_doc(format!("func {}", sig.label), doc_comment(doc, func.position)));
    }
    if let Some(m_info) = lookup_builtin_method(text) {
        return Some(code_block(&format!("method {}", builtin_method_signature(text, &m_info).label)));
    }
    if text == ERROR_CONSTRUCTOR_NAME {
        let sig = error_constructor_signature(&doc.source);
        return Some(format!(
            "{}\n\n{ERROR_CONSTRUCTOR_DOC}\n\n{}",
            code_block(&format!("func {}", sig.label)),
            code_block("type error")
        ));
    }
    if text == BUILTIN_PACKAGE_NAME {
        return Some(code_block(&format!("package {BUILTIN_PACKAGE_NAME}")) + "\n\nBuiltin functions and constants of the Apica runtime.");
    }
    if let Some(ty) = TypeBytecode::from_name(text) {
        return Some(code_block(&format!("type {}", ty.repr())));
    }
    if text == BUILTIN_TYPE_NAME {
        let kinds: Vec<&str> = HandleType::ALL.iter().map(|h| h.name()).collect();
        return Some(
            code_block(&format!("type {BUILTIN_TYPE_NAME}<…>"))
                + &format!("\n\nA resource of the system ({}): a `uint` at runtime.", kinds.join(", ")),
        );
    }
    if ERROR_NAMES.contains(&text) {
        return Some(code_block(&format!("error {text}")));
    }
    if let Some(spec) = SpecificationBytecode::from_source_name(text) {
        let expected_ty = match spec {
            SpecificationBytecode::Title
            | SpecificationBytecode::Id
            | SpecificationBytecode::Version
            | SpecificationBytecode::Icon => "string!",
            SpecificationBytecode::LoggerActivation => "bool!",
            _ => "uint!",
        };
        return Some(code_block(&format!("spec {text}: {expected_ty}")));
    }
    if EntrypointBytecode::from_name(text).is_some() {
        return Some(code_block(&format!("entry {text}")));
    }
    if lookup_keyword(text).is_some() {
        return Some(code_block(&format!("keyword {text}")));
    }
    match kind {
        TokenKind::Integer | TokenKind::Binary | TokenKind::Octal | TokenKind::Hexadecimal => {
            Some(code_block(&format!("literal {text}: uint!")))
        }
        TokenKind::Decimal => Some(code_block(&format!("literal {text}: float!"))),
        TokenKind::Character => Some(code_block(&format!("literal {text}: char!"))),
        TokenKind::String | TokenKind::RawString | TokenKind::FormattedString => {
            Some(code_block("literal string!"))
        }
        _ => None,
    }
}
