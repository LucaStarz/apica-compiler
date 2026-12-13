//! Hover, completion, signature help and semantic tokens.

use apica_common::values::{BUILTIN_TYPE_NAME, HandleType, TypeValue};
use super::DocumentState;
use super::json::{escape_json, extract_json_string};
use super::navigation::document_and_offset;
use super::position::{byte_offset_to_utf16_pos, position_to_lsp_range_json};
use crate::core::analyzer::{Analyzer, BUILTIN_ENUM_NAMES, EnumSymbol, ExportKind, ExportedItem, FunctionSymbol, Symbol};
use crate::nodes::declarations::structure::{CONSTRUCTOR_KEYWORD, PRIVATE_KEYWORD, PUBLIC_KEYWORD, THIS_NAME};
use crate::nodes::node::NodeContent;
use crate::utils::constants::{
    ALL_BUILTIN_METHOD_NAMES, ALL_BUILTIN_NAMES, BUILTIN_CONSTANTS, ERROR_CONSTRUCTOR_NAME,
    lookup_builtin_constant, lookup_builtin_function, lookup_builtin_method, lookup_keyword,
};
use crate::utils::constants::builtin_functions::{BuiltinConstant, BuiltinFunctionInfo, ReturnDetail};
use crate::utils::constants::builtin_methods::BuiltinMethodInfo;
use crate::utils::position::Position;
use crate::utils::source::SourceText;
use crate::utils::token::TokenKind;
use apica_common::bytecodes::{EntrypointBytecode, SpecificationBytecode, TypeBytecode};
use apica_common::constants::errors as err;
use apica_common::constants::files::BUILTIN_PACKAGE_NAME;
use apica_common::values::Value;
use std::collections::{HashMap, HashSet};

/// Runtime error names that can be caught with `catch (e: Name)`.
const ERROR_NAMES: &[&str] = &[
    err::NULL_OPERATION_ERROR,
    err::NULL_METHOD_ERROR,
    err::BINARY_OPERATION_ERROR,
    err::UNARY_OPERATION_ERROR,
    err::ZERO_DIVISION_ERROR,
    err::NEGATIVE_OPERAND_ERROR,
    err::NULLABILITY_ERROR,
    err::CONSTANT_MUTATION_ERROR,
    err::CONVERSION_ERROR,
    err::CONSTANT_ASSIGN_ERROR,
    err::INDEX_ERROR,
    err::INDEX_OUT_OF_BOUNDS_ERROR,
    err::KEY_ERROR,
    err::TYPE_ERROR,
    err::PERMISSION_DENIED_ERROR,
    err::DEREFERENCE_ERROR,
    err::CAST_ERROR,
    err::APP_LOAD_ERROR,
    err::APP_UNINSTALL_ERROR,
    err::ARGUMENT_ERROR,
    err::METHOD_ERROR,
    err::MEMBER_ACCESS_ERROR,
    err::INVALID_LANGUAGE_ERROR,
    err::DISTRIBUABLE_INSTALL_ERROR,
    err::FILE_ERROR,
    err::SERIALIZATION_ERROR,
];

/// Keywords the parser actually supports, with an optional snippet.
const KEYWORD_SNIPPETS: &[(&str, &str)] = &[
    ("var", "var ${1:name}: ${2:type} = ${0}"),
    ("const", "const ${1:name}: ${2:type} = ${0}"),
    ("global", "global "),
    ("func", "func ${1:name}(${2}) {\n\t${0}\n}"),
    ("lambda", "lambda(${1}) {\n\t${0}\n}"),
    ("enum", "enum ${1:Name} {\n\t${0}\n}"),
    ("struct", "struct ${1:Name} {\n\tpublic var ${2:name}: ${3:type}\n\n\tconstructor() {\n\t\t${0}\n\t}\n}"),
    ("constructor", "constructor(${1}) {\n\t${0}\n}"),
    ("public", "public "),
    ("private", "private "),
    ("this", "this"),
    ("import", "import (\n\t\"${1:src/file.apc}\" as ${2:Name},\n)"),
    ("export", "export "),
    ("entry", "entry ${1|init,update,quit|} {\n\t${0}\n}"),
    ("specs", "specs {\n\tid: \"${1}\",\n\ttitle: \"${2}\",\n\tversion: \"${3:1.0.0}\",\n}"),
    ("if", "if (${1}) {\n\t${0}\n}"),
    ("else", "else "),
    ("switch", "switch (${1}) {\n\tcase ${2}:\n\t\t${0}\n\tdefault:\n}"),
    ("case", "case ${1}:\n\t${0}"),
    ("default", "default:\n\t${0}"),
    ("while", "while (${1}) {\n\t${0}\n}"),
    ("for", "for (var ${1:i}: int! = 0; ${1:i} < ${2}; ${1:i}++) {\n\t${0}\n}"),
    ("foreach", "foreach (const ${1:item} in ${2:collection}) {\n\t${0}\n}"),
    ("break", "break"),
    ("continue", "continue"),
    ("return", "return"),
    ("try", "try {\n\t${1}\n} catch (${2:e}: ${3:error}) {\n\t${0}\n}"),
    ("catch", "catch (${1:e}: ${2:error}) {\n\t${0}\n}"),
    ("finally", "finally {\n\t${0}\n}"),
    ("throw", "throw "),
    ("as", "as "),
    ("typeof", "typeof<${1}>"),
    ("true", "true"),
    ("false", "false"),
    ("null", "null"),
];

// LSP CompletionItemKind values.
const CK_METHOD: u8 = 2;
const CK_FUNCTION: u8 = 3;
const CK_VARIABLE: u8 = 6;
const CK_MODULE: u8 = 9;
const CK_PROPERTY: u8 = 10;
const CK_KEYWORD: u8 = 14;
const CK_SNIPPET: u8 = 15;
const CK_CONSTANT: u8 = 21;
const CK_ENUM: u8 = 13;
const CK_ENUM_MEMBER: u8 = 20;
const CK_TYPE: u8 = 25;
const CK_STRUCT: u8 = 22;

fn is_ident_byte(c: u8) -> bool {
    c.is_ascii_alphanumeric() || c == b'_' || c >= 0x80
}

// ---------------------------------------------------------------------------
// Signatures
// ---------------------------------------------------------------------------

/// A rendered signature and the byte span of each parameter inside it.
struct Signature {
    label: String,
    params: Vec<(usize, usize)>,
    last_is_variadic: bool,
}

/// `enum<APICA::Key>` for an enumeration, `builtin<font>` for a handle, the name of
/// `kind` otherwise.
fn builtin_type_repr(kind: TypeBytecode, enum_name: Option<&str>, handle: Option<HandleType>) -> String {
    match (enum_name, handle) {
        (Some(name), _) => format!("enum<{name}>"),
        (None, Some(handle)) => TypeValue::handle(handle, true).to_string(),
        (None, None) => kind.repr().to_string(),
    }
}

/// Returned type of a builtin function, `list<string!>` included.
fn builtin_return_repr(info: &BuiltinFunctionInfo) -> String {
    match info.return_detail {
        ReturnDetail::Plain => info.return_type.repr().to_string(),
        ReturnDetail::Enumeration(name) => format!("enum<{name}>"),
        ReturnDetail::Handle(handle) => TypeValue::handle(handle, true).to_string(),
        ReturnDetail::StringList => format!("{}<string!>", info.return_type.repr()),
        ReturnDetail::Structure(name) => format!("struct<{name}>"),
        ReturnDetail::StructList(name) => format!("{}<struct<{name}>!>", info.return_type.repr()),
        // `int`, `uint` or `float`, after the arguments.
        ReturnDetail::Numeric => NUMBER_REPR.to_string(),
    }
}

/// `.split(separator): list!`: the parameters of a builtin method, typed after its
/// receiver by the analyzer.
fn builtin_method_signature(name: &str, info: &BuiltinMethodInfo) -> Signature {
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
fn builtin_constant_label(name: &str, constant: BuiltinConstant) -> String {
    format!("const {BUILTIN_PACKAGE_NAME}::{name}: {} = {}", constant.type_value(), constant.repr())
}

fn builtin_signature(name: &str, info: &BuiltinFunctionInfo) -> Signature {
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
            let bang = if p.is_nullable { "" } else { "!" };
            let repr = if info.return_detail == ReturnDetail::Numeric {
                NUMBER_REPR.to_string()
            } else {
                match p.element {
                    Some(element) => format!("{}<{}!>", p.param_type.repr(), element.repr()),
                    None => builtin_type_repr(p.param_type, p.enum_name, p.handle),
                }
            };
            label.push_str(&format!("{}: {repr}{bang}", p.name));
        }
        params.push((start, label.len()));
    }
    let ret_bang = if info.is_nullable { "" } else { "!" };
    label.push_str(&format!("): {}{ret_bang}", builtin_return_repr(info)));
    Signature {
        label,
        params,
        last_is_variadic: info.params.last().is_some_and(|p| p.is_variadic),
    }
}

fn user_signature(func: &FunctionSymbol, source: &SourceText) -> Signature {
    let mut label = format!("{}(", crate::nodes::declarations::structure::display_function_name(&func.name));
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

const ERROR_CONSTRUCTOR_DOC: &str = "Creates an `error` value to `throw`. \
`catch (e: Name)` catches it when `Name` equals `name`; `e.details()` returns `details`.";

/// Signature of the builtin `error(name, details)` constructor.
fn error_constructor_signature(source: &SourceText) -> Signature {
    user_signature(&Analyzer::error_constructor(), source)
}

/// `//` comment lines placed right above the line holding `position`.
fn doc_comment(source: &SourceText, position: Position) -> Option<String> {
    let line = source.line_at_offset(position.start);
    let mut lines = Vec::new();
    for l in (0..line).rev() {
        let text = source.line_text(l)?.trim();
        let Some(comment) = text.strip_prefix("//") else {
            break;
        };
        lines.push(comment.trim().to_string());
    }
    if lines.is_empty() {
        return None;
    }
    lines.reverse();
    Some(lines.join("\n"))
}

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
    let scope = if sym.is_global { "global " } else { "" };
    let mut label = format!("{scope}{kw} {}: {}", sym.name, sym.var_type);
    if let Some(value) = &sym.const_value {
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
            with_doc(format!("func {}", sig.label), doc_comment(&doc.source, func.position))
        } else if let Some(sym) = doc.symbol_declared_at(reference.declaration) {
            with_doc(symbol_label(sym), doc_comment(&doc.source, sym.position))
        } else {
            enum_hover_at(doc, reference.declaration)
                .or_else(|| struct_hover_at(doc, reference.declaration))?
        };
        (markdown, reference.usage)
    } else {
        let tok = doc.token_at(offset)?;
        let text = doc.source.text_from(tok.position)?;
        (hover_markdown_for_token(doc, tok.kind, text)?, tok.position)
    };

    Some(format!(
        r#"{{"contents":{{"kind":"markdown","value":"{}"}},"range":{}}}"#,
        escape_json(&markdown),
        position_to_lsp_range_json(&doc.source, range)
    ))
}

/// Full name of the builtin enumeration written `short` inside the `APICA` package
/// (`Key` → `APICA::Key`).
fn builtin_enum_name(short: &str) -> Option<&'static str> {
    BUILTIN_ENUM_NAMES.iter().copied().find(|name| builtin_enum_short_name(name) == short)
}

/// `Key` for `APICA::Key`.
fn builtin_enum_short_name(name: &str) -> &str {
    name.rsplit("::").next().unwrap_or(name)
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
fn struct_label(doc: &DocumentState, symbol: &crate::core::structures::StructSymbol) -> String {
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
    for ctor in &symbol.constructors {
        if let Some(func) = doc.functions.get(&ctor.function_key) {
            let sig = user_signature(func, &doc.source).label;
            let params = sig.split_once('(').map_or("", |(_, rest)| rest);
            lines.push(format!("    constructor({}", params.trim_end_matches(|c| c != ')')));
        }
    }
    for method in &symbol.methods {
        if let Some(func) = doc.functions.get(&method.function_key) {
            let sig = user_signature(func, &doc.source).label;
            let rest = sig.split_once('(').map_or("", |(_, rest)| rest);
            lines.push(format!("    {} func {}({rest}", visibility(method.is_public), method.name));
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
            return Some(with_doc(struct_label(doc, symbol), doc_comment(&doc.source, declaration)));
        }
        if let Some(field) = symbol.fields.iter().find(|f| f.position == declaration) {
            return Some(with_doc(
                format!("{}.{}: {}", symbol.plain_name(), field.name, field.field_type),
                doc_comment(&doc.source, declaration),
            ));
        }
    }
    None
}

/// Hover of a user enumeration or enumeration member declared at `declaration`.
fn enum_hover_at(doc: &DocumentState, declaration: Position) -> Option<String> {
    for enumeration in doc.enums.values() {
        if enumeration.position == Some(declaration) {
            return Some(with_doc(enum_label(enumeration), doc_comment(&doc.source, declaration)));
        }
        if let Some(member) = enumeration.members.iter().find(|m| m.position == Some(declaration)) {
            return Some(with_doc(
                format!("{}.{}: enum<{}>! = {}", enumeration.name, member.name, enumeration.name, member.value),
                doc_comment(&doc.source, declaration),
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
        let doc_text = enumeration.position.and_then(|p| doc_comment(&doc.source, p));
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
        return Some(with_doc(format!("func {}", sig.label), doc_comment(&doc.source, func.position)));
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

// ---------------------------------------------------------------------------
// Completion
// ---------------------------------------------------------------------------

struct Completion {
    label: String,
    kind: u8,
    detail: String,
    documentation: Option<String>,
    snippet: Option<String>,
}

impl Completion {
    fn new(label: impl Into<String>, kind: u8, detail: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            kind,
            detail: detail.into(),
            documentation: None,
            snippet: None,
        }
    }

    fn snippet(mut self, snippet: impl Into<String>) -> Self {
        self.snippet = Some(snippet.into());
        self
    }

    fn documentation(mut self, doc: Option<String>) -> Self {
        self.documentation = doc;
        self
    }

    fn to_json(&self) -> String {
        let mut json = format!(
            r#"{{"label":"{}","kind":{}"#,
            escape_json(&self.label),
            self.kind
        );
        if !self.detail.is_empty() {
            json.push_str(&format!(r#","detail":"{}""#, escape_json(&self.detail)));
        }
        if let Some(doc) = &self.documentation {
            json.push_str(&format!(
                r#","documentation":{{"kind":"markdown","value":"{}"}}"#,
                escape_json(doc)
            ));
        }
        if let Some(snippet) = &self.snippet {
            json.push_str(&format!(
                r#","insertText":"{}","insertTextFormat":2"#,
                escape_json(snippet)
            ));
        }
        json.push('}');
        json
    }
}

/// What kind of item the cursor position expects.
#[derive(Debug, PartialEq, Eq)]
enum CompletionContext {
    /// After `APICA::`.
    Package,
    /// After `Alias::`, where `Alias` imports a file.
    Import(String),
    /// After `value.`.
    Method,
    /// After `Name.` where `Name` is an enumeration (`APICA::Key.` included).
    EnumMember(String),
    /// After `instance.`: the attributes and methods of a structure, private ones
    /// included when the instance is `this`.
    StructMember(String, bool),
    /// After `:` in a declaration, `<` of a generic, or `as`.
    Type,
    /// After `builtin<`: the resources of the system.
    BuiltinType,
    /// A field name inside `specs { … }`.
    Specification,
    General,
}

fn trailing_word(text: &str) -> &str {
    let start = text
        .bytes()
        .rposition(|c| !is_ident_byte(c))
        .map_or(0, |i| i + 1);
    &text[start..]
}

fn detect_context(doc: &DocumentState, before: &str, offset: u32) -> CompletionContext {
    let head = &before[..before.len() - trailing_word(before).len()];
    if let Some(owner) = head.strip_suffix("::") {
        let alias = trailing_word(owner);
        if doc.imported_items.contains_key(alias) {
            return CompletionContext::Import(alias.to_string());
        }
        return CompletionContext::Package;
    }
    if head.ends_with('.') && !head.ends_with("..") {
        let owner_text = &head[..head.len() - 1];
        let owner = trailing_word(owner_text);
        let qualified = format!(
            "{}{owner}",
            if owner_text[..owner_text.len() - owner.len()].ends_with("APICA::") { "APICA::" } else { "" }
        );
        if doc.enums.contains_key(&qualified) {
            return CompletionContext::EnumMember(qualified);
        }
        if let Some(sym) = visible_symbols(doc, Some(offset)).into_iter().rev().find(|s| s.name == owner)
            && let Some(key) = Analyzer::struct_of_type(&sym.var_type)
        {
            return CompletionContext::StructMember(key.to_string(), owner == "this");
        }
        let prev = head[..head.len() - 1].bytes().last();
        if !prev.is_some_and(|c| c.is_ascii_digit()) {
            return CompletionContext::Method;
        }
    }

    let trimmed = head.trim_end();
    if in_specs_block(doc, offset) && (trimmed.ends_with('{') || trimmed.ends_with(',')) {
        return CompletionContext::Specification;
    }
    if trailing_word(trimmed) == "as" {
        return CompletionContext::Type;
    }
    if let Some(rest) = trimmed.strip_suffix('<') {
        let word = trailing_word(rest.trim_end());
        if word == BUILTIN_TYPE_NAME {
            return CompletionContext::BuiltinType;
        }
        if word == "typeof" || word == "enum" || word == "struct" || TypeBytecode::from_name(word).is_some() {
            return CompletionContext::Type;
        }
    }
    if let Some(rest) = trimmed.strip_suffix(':') {
        if rest.ends_with(':') {
            return CompletionContext::General;
        }
        let rest = rest.trim_end();
        if rest.ends_with(')') {
            // Return type: `func name(...):`
            return CompletionContext::Type;
        }
        let name = trailing_word(rest);
        if !name.is_empty() {
            let before_name = rest[..rest.len() - name.len()].trim_end();
            let keyword = trailing_word(before_name);
            if keyword == "var"
                || keyword == "const"
                || before_name.ends_with('(')
                || before_name.ends_with(',')
            {
                return CompletionContext::Type;
            }
        }
    }
    CompletionContext::General
}

fn in_specs_block(doc: &DocumentState, offset: u32) -> bool {
    doc.outline.iter().any(|item| {
        item.name == "specs" && item.selection.end < offset && offset < item.range.end
    })
}

fn package_items(items: &mut Vec<Completion>) {
    for &name in ALL_BUILTIN_NAMES {
        if let Some(info) = lookup_builtin_function(name) {
            let sig = builtin_signature(name, &info);
            items.push(
                Completion::new(name, CK_FUNCTION, sig.label).snippet(format!("{name}(${{0}})")),
            );
        }
    }
    for &name in BUILTIN_ENUM_NAMES {
        items.push(Completion::new(builtin_enum_short_name(name), CK_ENUM, format!("enum {name}")));
    }
    for &(name, value) in BUILTIN_CONSTANTS {
        items.push(Completion::new(name, CK_CONSTANT, builtin_constant_label(name, value)));
    }
}

fn imported_item_completion(item: &ExportedItem) -> Completion {
    let kind = match item.kind {
        ExportKind::Variable => CK_VARIABLE,
        ExportKind::Constant => CK_CONSTANT,
        ExportKind::Function => CK_FUNCTION,
        ExportKind::Enumeration => CK_ENUM,
        ExportKind::Structure => CK_STRUCT,
        ExportKind::Import => CK_MODULE,
    };
    let completion = Completion::new(&item.name, kind, &item.detail);
    match item.kind {
        ExportKind::Function => completion.snippet(format!("{}(${{0}})", item.name)),
        ExportKind::Import => completion.snippet(format!("{}::", item.name)),
        _ => completion,
    }
}

fn enum_member_items(items: &mut Vec<Completion>, enumeration: &EnumSymbol) {
    for member in &enumeration.members {
        items.push(Completion::new(
            &member.name,
            CK_ENUM_MEMBER,
            format!("enum<{}>! = {}", enumeration.name, member.value),
        ));
    }
}

fn struct_member_items(
    items: &mut Vec<Completion>,
    doc: &DocumentState,
    symbol: &crate::core::structures::StructSymbol,
    with_private: bool,
) {
    for field in symbol.fields.iter().filter(|f| f.is_public || with_private) {
        items.push(Completion::new(&field.name, CK_PROPERTY, field.field_type.to_string()));
    }
    for method in symbol.methods.iter().filter(|m| m.is_public || with_private) {
        let detail = doc
            .functions
            .get(&method.function_key)
            .map(|f| user_signature(f, &doc.source).label)
            .unwrap_or_default();
        items.push(
            Completion::new(&method.name, CK_METHOD, detail).snippet(format!("{}(${{0}})", method.name)),
        );
    }
}

fn method_items(items: &mut Vec<Completion>) {
    for &name in ALL_BUILTIN_METHOD_NAMES {
        if let Some(info) = lookup_builtin_method(name) {
            let label = builtin_method_signature(name, &info).label;
            let detail = label.strip_prefix(&format!(".{name}")).unwrap_or(&label).to_string();
            let snippet = if info.params.is_empty() { format!("{name}()") } else { format!("{name}(${{0}})") };
            items.push(Completion::new(name, CK_METHOD, detail).snippet(snippet));
        }
    }
}

fn type_items(items: &mut Vec<Completion>, doc: Option<&DocumentState>) {
    items.push(Completion::new("enum", CK_TYPE, "type").snippet("enum<${1}>"));
    for name in doc.iter().flat_map(|d| d.enums.keys()) {
        items.push(Completion::new(name, CK_ENUM, "enum"));
    }
    items.push(Completion::new("struct", CK_TYPE, "type").snippet("struct<${1}>"));
    for name in doc.iter().flat_map(|d| d.structs.keys()).filter(|n| !n.contains("::")) {
        items.push(Completion::new(name, CK_STRUCT, "struct"));
    }
    for ty in TypeBytecode::SOURCE_NAMEABLE {
        let name = ty.repr();
        let item = Completion::new(name, CK_TYPE, "type");
        items.push(match ty {
            TypeBytecode::List | TypeBytecode::Reference => {
                item.snippet(format!("{name}<${{1}}>"))
            }
            TypeBytecode::Dict => item.snippet(format!("{name}<${{1}}, ${{2}}>")),
            _ => item,
        });
    }
    items.push(Completion::new(BUILTIN_TYPE_NAME, CK_TYPE, "type").snippet(format!("{BUILTIN_TYPE_NAME}<${{1}}>")));
    for &name in ERROR_NAMES {
        items.push(Completion::new(name, CK_TYPE, "error"));
    }
}

fn specification_items(items: &mut Vec<Completion>) {
    for spec in SpecificationBytecode::SOURCE_FIELDS {
        let Some(name) = spec.source_name() else {
            continue;
        };
        let (detail, snippet) = match spec {
            SpecificationBytecode::Title
            | SpecificationBytecode::Id
            | SpecificationBytecode::Version
            | SpecificationBytecode::Icon => ("string!", format!("{name}: \"${{1}}\"")),
            SpecificationBytecode::LoggerActivation => {
                ("bool!", format!("{name}: ${{1|true,false|}}"))
            }
            _ => ("uint!", format!("{name}: ${{1}}")),
        };
        items.push(Completion::new(name, CK_PROPERTY, detail).snippet(snippet));
    }
}

/// Symbols visible at `offset`: globals, plus locals declared earlier in the same
/// top-level item. `None` lists every declaration.
fn visible_symbols(doc: &DocumentState, offset: Option<u32>) -> Vec<&Symbol> {
    let enclosing = offset.and_then(|o| doc.enclosing_item(o)).map(|item| item.range);
    let mut by_name: HashMap<&str, &Symbol> = HashMap::new();
    for sym in &doc.declarations {
        let visible = match offset {
            None => true,
            Some(o) => {
                sym.is_global
                    || (sym.position.end <= o
                        && enclosing.is_some_and(|r| r.start <= sym.position.start))
            }
        };
        if visible {
            by_name.insert(sym.name.as_str(), sym);
        }
    }
    let mut symbols: Vec<&Symbol> = by_name.into_values().collect();
    symbols.sort_by_key(|s| s.position.start);
    symbols
}

fn general_items(items: &mut Vec<Completion>, doc: Option<&DocumentState>, offset: Option<u32>) {
    for &(kw, snippet) in KEYWORD_SNIPPETS {
        let kind = if snippet.contains('$') { CK_SNIPPET } else { CK_KEYWORD };
        items.push(Completion::new(kw, kind, "keyword").snippet(snippet));
    }
    if let Some(doc) = doc {
        items.push(
            Completion::new(
                ERROR_CONSTRUCTOR_NAME,
                CK_FUNCTION,
                error_constructor_signature(&doc.source).label,
            )
            .documentation(Some(ERROR_CONSTRUCTOR_DOC.to_string()))
            .snippet("error(\"${1:Name}\", ${2:details})"),
        );
    }
    items.push(Completion::new(BUILTIN_PACKAGE_NAME, CK_MODULE, "package").snippet(format!("{BUILTIN_PACKAGE_NAME}::")));
    type_items(items, doc);

    // Builtins are listed too so they can be found without typing `APICA::` first.
    for &name in ALL_BUILTIN_NAMES {
        items.push(Completion::new(name, CK_FUNCTION, format!("{BUILTIN_PACKAGE_NAME}::{name}")));
    }

    let Some(doc) = doc else {
        return;
    };
    let mut seen = HashSet::new();
    // Constructors and methods are reached through their structure, not by name.
    let mut functions: Vec<&FunctionSymbol> = doc
        .functions
        .values()
        .filter(|f| !f.name.contains(crate::nodes::declarations::structure::MEMBER_SEPARATOR))
        .collect();
    functions.sort_by_key(|f| f.position.start);
    for func in functions {
        seen.insert(func.name.as_str());
        let sig = user_signature(func, &doc.source);
        items.push(
            Completion::new(&func.name, CK_FUNCTION, sig.label)
                .documentation(doc_comment(&doc.source, func.position))
                .snippet(format!("{}(${{0}})", func.name)),
        );
    }
    for sym in visible_symbols(doc, offset) {
        if !seen.insert(sym.name.as_str()) {
            continue;
        }
        let kind = if sym.is_const { CK_CONSTANT } else { CK_VARIABLE };
        items.push(Completion::new(&sym.name, kind, sym.var_type.to_string()));
    }
}

/// Builds the completion list for the cursor position, filtered by context.
pub fn compute_completion(documents: &HashMap<String, DocumentState>, payload: &str) -> String {
    let mut items = Vec::new();

    match document_and_offset(documents, payload) {
        Some((_, doc, offset)) => {
            let before = doc
                .source
                .text_from(Position::init(0, offset))
                .unwrap_or("");
            match detect_context(doc, before, offset) {
                CompletionContext::Package => package_items(&mut items),
                CompletionContext::Import(alias) => {
                    for item in doc.imported_items.get(&alias).into_iter().flatten() {
                        items.push(imported_item_completion(item));
                    }
                }
                CompletionContext::Method => method_items(&mut items),
                CompletionContext::EnumMember(name) => {
                    if let Some(enumeration) = doc.enums.get(&name) {
                        enum_member_items(&mut items, enumeration);
                    }
                }
                CompletionContext::StructMember(key, with_private) => {
                    if let Some(symbol) = doc.structs.get(&key) {
                        struct_member_items(&mut items, doc, symbol, with_private);
                    }
                }
                CompletionContext::Type => type_items(&mut items, Some(doc)),
                CompletionContext::BuiltinType => {
                    for handle in HandleType::ALL {
                        items.push(Completion::new(handle.name(), CK_TYPE, format!("type {}", TypeValue::handle(handle, true))));
                    }
                }
                CompletionContext::Specification => specification_items(&mut items),
                CompletionContext::General => general_items(&mut items, Some(doc), Some(offset)),
            }
        }
        None => {
            let doc = extract_json_string(payload, "uri").and_then(|uri| documents.get(&uri));
            general_items(&mut items, doc, None);
            package_items(&mut items);
            method_items(&mut items);
        }
    }

    let json: Vec<String> = items.iter().map(Completion::to_json).collect();
    format!("[{}]", json.join(","))
}

// ---------------------------------------------------------------------------
// Signature help
// ---------------------------------------------------------------------------

fn utf16_len(s: &str) -> usize {
    s.encode_utf16().count()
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

    let (sig, documentation) = if before == Some(TokenKind::DoubleColon) {
        let info = lookup_builtin_function(name)?;
        (builtin_signature(name, &info), None)
    } else if before == Some(TokenKind::Dot) {
        let info = lookup_builtin_method(name)?;
        (builtin_method_signature(name, &info), None)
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
            doc_comment(&doc.source, sym.position),
        )
    } else {
        let func = doc.functions.get(name)?;
        (
            user_signature(func, &doc.source),
            doc_comment(&doc.source, func.position),
        )
    };

    let mut active = commas;
    if sig.last_is_variadic && !sig.params.is_empty() {
        active = active.min(sig.params.len() - 1);
    }

    let params: Vec<String> = sig
        .params
        .iter()
        .map(|&(start, end)| {
            let s = utf16_len(&sig.label[..start]);
            let e = utf16_len(&sig.label[..end]);
            format!(r#"{{"label":[{s},{e}]}}"#)
        })
        .collect();
    let documentation = documentation
        .map(|d| format!(r#","documentation":{{"kind":"markdown","value":"{}"}}"#, escape_json(&d)))
        .unwrap_or_default();

    Some(format!(
        r#"{{"signatures":[{{"label":"{}"{documentation},"parameters":[{}]}}],"activeSignature":0,"activeParameter":{active}}}"#,
        escape_json(&sig.label),
        params.join(",")
    ))
}

// ---------------------------------------------------------------------------
// Semantic tokens
// ---------------------------------------------------------------------------

// Legend indices (see `SERVER_CAPABILITIES`).
const ST_TYPE: u32 = 0;
const ST_FUNCTION: u32 = 1;
const ST_VARIABLE: u32 = 2;
const ST_PARAMETER: u32 = 3;
const ST_KEYWORD: u32 = 4;
const ST_NAMESPACE: u32 = 5;
const ST_PROPERTY: u32 = 6;

const MOD_READONLY: u32 = 1;
const MOD_DECLARATION: u32 = 2;
const MOD_DEFAULT_LIBRARY: u32 = 4;

/// Computes LSP semantic tokens (`textDocument/semanticTokens/full`).
///
/// User symbols are classified from the analyzer's resolved references (so shadowed
/// names, parameters and constants are told apart, including inside formatted strings);
/// remaining identifiers fall back to builtin / type heuristics.
pub fn compute_semantic_tokens(
    documents: &HashMap<String, DocumentState>,
    payload: &str,
) -> String {
    let empty = r#"{"data":[]}"#.to_string();
    let Some(uri) = extract_json_string(payload, "uri") else {
        return empty;
    };
    let Some(doc) = documents.get(&uri) else {
        return empty;
    };

    // (span, token type, modifiers)
    let mut entries: Vec<(Position, u32, u32)> = Vec::new();
    let mut covered = HashSet::new();

    // Declarations of the structures and enumerations of this file (imported ones live in
    // another file: their positions mean nothing here).
    let mut member_declarations: HashMap<Position, (u32, u32)> = HashMap::new();
    for structure in doc.structs.values().filter(|s| !s.name.contains("::")) {
        member_declarations.insert(structure.position, (ST_TYPE, 0));
        for field in &structure.fields {
            let readonly = if field.is_const { MOD_READONLY } else { 0 };
            member_declarations.insert(field.position, (ST_PROPERTY, readonly));
        }
    }
    for enumeration in doc.enums.values().filter(|e| !e.name.contains("::")) {
        if let Some(position) = enumeration.position {
            member_declarations.insert(position, (ST_TYPE, 0));
        }
        for member in &enumeration.members {
            if let Some(position) = member.position {
                member_declarations.insert(position, (ST_PROPERTY, MOD_READONLY));
            }
        }
    }

    let kind_before = |pos: Position| {
        doc.tokens
            .iter()
            .position(|t| t.position == pos)
            .and_then(|i| i.checked_sub(1))
            .map(|i| doc.tokens[i].kind)
    };

    for r in &doc.references {
        if covered.contains(&r.usage) {
            continue;
        }
        let declaration = if r.usage == r.declaration { MOD_DECLARATION } else { 0 };
        let text = doc.source.text_from(r.usage).unwrap_or_default();
        let classified = if text == THIS_NAME && !r.is_function {
            Some((ST_KEYWORD, 0))
        } else if r.is_function {
            // `constructor(…) {…}` inside a structure declares the constructor.
            if text == CONSTRUCTOR_KEYWORD && declaration != 0 && kind_before(r.usage) != Some(TokenKind::Func) {
                Some((ST_KEYWORD, 0))
            } else {
                Some((ST_FUNCTION, declaration))
            }
        } else if let Some(sym) = doc.symbol_declared_at(r.declaration) {
            let ty = if sym.is_parameter { ST_PARAMETER } else { ST_VARIABLE };
            let readonly = if sym.is_const { MOD_READONLY } else { 0 };
            Some((ty, declaration | readonly))
        } else {
            member_declarations.get(&r.declaration).map(|&(ty, mods)| (ty, declaration | mods))
        };
        // Unclassified occurrences are left to the heuristics below.
        if let Some((ty, mods)) = classified {
            covered.insert(r.usage);
            entries.push((r.usage, ty, mods));
        }
    }

    let specs_range = doc
        .outline
        .iter()
        .find(|item| item.name == "specs")
        .map(|item| item.range);

    for (idx, tok) in doc.tokens.iter().enumerate() {
        let prev_kind = idx.checked_sub(1).and_then(|i| doc.tokens.get(i)).map(|t| t.kind);
        let next_kind = doc.tokens.get(idx + 1).map(|t| t.kind);

        // `struct Name` / `enum Name` declare a type, `struct<…>` / `enum<…>` name one.
        if matches!(tok.kind, TokenKind::Struct | TokenKind::Enum) {
            let classified = if next_kind == Some(TokenKind::Less) {
                (ST_TYPE, MOD_DEFAULT_LIBRARY)
            } else {
                (ST_KEYWORD, 0)
            };
            entries.push((tok.position, classified.0, classified.1));
            continue;
        }
        if tok.kind != TokenKind::Identifier || covered.contains(&tok.position) {
            continue;
        }
        let Some(text) = doc.source.text_from(tok.position) else {
            continue;
        };
        // Item of an imported file: `Alias::Name`.
        let imported = (prev_kind == Some(TokenKind::DoubleColon) && idx >= 2)
            .then(|| doc.source.text_from(doc.tokens[idx - 2].position))
            .flatten()
            .and_then(|alias| doc.imported_items.get(alias))
            .and_then(|items| items.iter().find(|item| item.name == text));

        let classified = if text == BUILTIN_PACKAGE_NAME && next_kind == Some(TokenKind::DoubleColon)
        {
            Some((ST_NAMESPACE, MOD_DEFAULT_LIBRARY))
        } else if doc.import_paths.contains_key(text)
            && (next_kind == Some(TokenKind::DoubleColon) || prev_kind == Some(TokenKind::As))
        {
            Some((ST_NAMESPACE, 0))
        } else if let Some(item) = imported {
            Some(match item.kind {
                ExportKind::Function => (ST_FUNCTION, 0),
                ExportKind::Enumeration | ExportKind::Structure => (ST_TYPE, 0),
                ExportKind::Variable => (ST_VARIABLE, 0),
                ExportKind::Constant => (ST_VARIABLE, MOD_READONLY),
                ExportKind::Import => (ST_NAMESPACE, 0),
            })
        } else if prev_kind == Some(TokenKind::DoubleColon) && builtin_enum_name(text).is_some() {
            Some((ST_TYPE, MOD_DEFAULT_LIBRARY))
        } else if prev_kind == Some(TokenKind::Dot)
            && idx >= 2
            && doc.source.text_from(doc.tokens[idx - 2].position).and_then(builtin_enum_name).is_some()
        {
            Some((ST_PROPERTY, MOD_READONLY | MOD_DEFAULT_LIBRARY))
        } else if doc.enums.get(text).is_some_and(|e| e.position.is_some())
            || doc.structs.contains_key(text)
        {
            Some((ST_TYPE, 0))
        } else if prev_kind == Some(TokenKind::Entrypoint) {
            Some((ST_FUNCTION, MOD_DECLARATION))
        } else if (prev_kind == Some(TokenKind::DoubleColon) && lookup_builtin_function(text).is_some())
            || (prev_kind == Some(TokenKind::Dot) && lookup_builtin_method(text).is_some())
            || (text == ERROR_CONSTRUCTOR_NAME && next_kind == Some(TokenKind::LeftParenthesis))
        {
            Some((ST_FUNCTION, MOD_DEFAULT_LIBRARY))
        } else if TypeBytecode::from_name(text).is_some()
            || ERROR_NAMES.contains(&text)
            || text == BUILTIN_TYPE_NAME && next_kind == Some(TokenKind::Less)
            // `font` in `builtin<font>`, not a variable of the same name.
            || HandleType::from_name(text).is_some()
                && prev_kind == Some(TokenKind::Less)
                && idx >= 2
                && doc.source.text_from(doc.tokens[idx - 2].position) == Some(BUILTIN_TYPE_NAME)
        {
            Some((ST_TYPE, MOD_DEFAULT_LIBRARY))
        } else if next_kind == Some(TokenKind::Colon)
            && specs_range.is_some_and(|r| r.start <= tok.position.start && tok.position.end <= r.end)
        {
            Some((ST_PROPERTY, 0))
        } else if (text == PUBLIC_KEYWORD || text == PRIVATE_KEYWORD)
            && matches!(next_kind, Some(TokenKind::Var | TokenKind::Const | TokenKind::Func))
        {
            // Visibility of a structure member.
            Some((ST_KEYWORD, 0))
        } else if text == CONSTRUCTOR_KEYWORD
            && next_kind == Some(TokenKind::LeftParenthesis)
            && !matches!(prev_kind, Some(TokenKind::Func | TokenKind::Dot | TokenKind::DoubleColon))
        {
            // Constructor whose declaration could not be analyzed.
            Some((ST_KEYWORD, 0))
        } else if text == THIS_NAME {
            Some((ST_KEYWORD, 0))
        } else if prev_kind == Some(TokenKind::Dot) {
            // Member of an instance whose structure is in another file (`p.x`, `p.move()`).
            if next_kind == Some(TokenKind::LeftParenthesis) {
                Some((ST_FUNCTION, 0))
            } else {
                Some((ST_PROPERTY, 0))
            }
        } else {
            None
        };

        if let Some((ty, mods)) = classified {
            entries.push((tok.position, ty, mods));
        }
    }

    // Keywords keep the scope the editor's grammar gives them, like `var` or `func`: they are
    // only classified above so that no heuristic colours them as something else.
    entries.retain(|&(_, ty, _)| ty != ST_KEYWORD);
    entries.sort_by_key(|(pos, _, _)| pos.start);

    let mut data: Vec<u32> = Vec::with_capacity(entries.len() * 5);
    let (mut prev_line, mut prev_col) = (0u32, 0u32);
    for (pos, ty, mods) in entries {
        let (line, col) = byte_offset_to_utf16_pos(&doc.source, pos.start);
        let (end_line, end_col) = byte_offset_to_utf16_pos(&doc.source, pos.end);
        if end_line != line || end_col <= col {
            continue;
        }
        let delta_line = line - prev_line;
        let delta_start = if delta_line == 0 { col - prev_col } else { col };
        data.extend_from_slice(&[delta_line, delta_start, end_col - col, ty, mods]);
        prev_line = line;
        prev_col = col;
    }

    let serialized: Vec<String> = data.iter().map(u32::to_string).collect();
    format!(r#"{{"data":[{}]}}"#, serialized.join(","))
}
