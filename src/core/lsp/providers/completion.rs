//! What the editor proposes while typing.

use std::collections::{HashMap, HashSet};
use apica_common::bytecodes::{SpecificationBytecode, TypeBytecode};
use apica_common::constants::errors as err;
use apica_common::constants::system::files::BUILTIN_PACKAGE_NAME;
use apica_common::values::{BUILTIN_TYPE_NAME, HandleType, TypeValue};
use crate::core::analyzer::{
    Analyzer, BUILTIN_ENUM_NAMES, EnumSymbol, ExportKind, ExportedItem, FunctionSymbol, Symbol,
};
use crate::core::docs::comment::BLOCK_COMMANDS;
use crate::core::lsp::DocumentState;
use crate::core::lsp::json::{escape_json, extract_json_string};
use crate::core::lsp::navigation::document_and_offset;
use crate::nodes::declarations::structure::MEMBER_SEPARATOR;
use crate::utils::constants::{
    ALL_BUILTIN_METHOD_NAMES, ALL_BUILTIN_NAMES, BUILTIN_CONSTANTS, ERROR_CONSTRUCTOR_NAME,
    lookup_builtin_function, lookup_builtin_method,
};
use crate::utils::position::Position;
use super::{builtin_enum_short_name, doc_comment, imported_doc, is_ident_byte};
use super::signatures::{
    ERROR_CONSTRUCTOR_DOC, builtin_constant_label, builtin_method_signature, builtin_signature,
    error_constructor_signature, user_signature,
};

/// Runtime error names that can be caught with `catch (e: Name)`.
pub(super) const ERROR_NAMES: &[&str] = &[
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
    ("static", "static "),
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
    ("do", "do {\n\t${0}\n} while (${1})"),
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

// ---------------------------------------------------------------------------
// Completion
// ---------------------------------------------------------------------------

struct Completion {
    pub(super) label: String,
    pub(super) kind: u8,
    pub(super) detail: String,
    pub(super) documentation: Option<String>,
    snippet: Option<String>,
}

impl Completion {
    pub(super) fn new(label: impl Into<String>, kind: u8, detail: impl Into<String>) -> Self {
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

    pub(super) fn documentation(mut self, doc: Option<String>) -> Self {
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
    /// After `Name.` where `Name` is a structure: its static members, private ones included
    /// inside the structure.
    StaticMember(String, bool),
    /// After `:` in a declaration, `<` of a generic, or `as`.
    Type,
    /// After `builtin<`: the resources of the system.
    BuiltinType,
    /// A field name inside `specs { … }`.
    Specification,
    General,
}

pub(super) fn trailing_word(text: &str) -> &str {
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
        if let Some(key) = written_structure(doc, owner_text) {
            let is_inside = doc.enclosing_item(offset).is_some_and(|item| item.name == owner);
            return CompletionContext::StaticMember(key, is_inside);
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

/// Internal name of the structure whose name ends `text`: `Enemy`, or `Alias::Enemy`.
pub(super) fn written_structure(doc: &DocumentState, text: &str) -> Option<String> {
    let name = trailing_word(text);
    let key = match text[..text.len() - name.len()].strip_suffix("::") {
        Some(before) => {
            let path = doc.import_paths.get(trailing_word(before))?;
            format!("{}::{name}", path.strip_suffix(".apc").unwrap_or(path))
        }
        None => name.to_string(),
    };
    doc.structs.contains_key(&key).then_some(key)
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
        ExportKind::TypeAlias => CK_TYPE,
        ExportKind::Import => CK_MODULE,
    };
    let completion = Completion::new(&item.name, kind, &item.detail);
    match item.kind {
        ExportKind::Function => completion.snippet(format!("{}(${{0}})", item.name)),
        ExportKind::Import => completion.snippet(format!("{}::", item.name)),
        _ => completion,
    }
}

fn enum_member_items(items: &mut Vec<Completion>, doc: &DocumentState, enumeration: &EnumSymbol) {
    for member in &enumeration.members {
        items.push(Completion::new(
            &member.name,
            CK_ENUM_MEMBER,
            format!("enum<{}>! = {}", enumeration.name, member.value),
        )
        .documentation(member.position.and_then(|p| doc_comment(doc, p))));
    }
}

fn struct_member_items(
    items: &mut Vec<Completion>,
    doc: &DocumentState,
    symbol: &crate::core::analyzer::structures::StructSymbol,
    with_private: bool,
) {
    // The positions of an imported structure are those of another file.
    let is_imported = symbol.name.contains("::");
    let field_doc = |position| if is_imported { None } else { doc_comment(doc, position) };
    for field in symbol.fields.iter().filter(|f| f.is_public || with_private) {
        items.push(
            Completion::new(&field.name, CK_PROPERTY, field.field_type.to_string())
                .documentation(field_doc(field.position)),
        );
    }
    for method in symbol.methods.iter().filter(|m| m.is_public || with_private) {
        let function = doc.functions.get(&method.function_key);
        let detail = function
            .map(|f| user_signature(f, &doc.source).label)
            .unwrap_or_default();
        items.push(
            Completion::new(&method.name, CK_METHOD, detail)
                .documentation(function.and_then(|f| field_doc(f.position)))
                .snippet(format!("{}(${{0}})", method.name)),
        );
    }
}

fn static_member_items(
    items: &mut Vec<Completion>,
    doc: &DocumentState,
    symbol: &crate::core::analyzer::structures::StructSymbol,
    with_private: bool,
) {
    for member in symbol.statics.iter().filter(|m| m.is_public || with_private) {
        let documentation = if symbol.name.contains("::") { None } else { doc_comment(doc, member.position) };
        let item = if member.is_function {
            let function = doc.functions.get(&member.key);
            let detail = function.map(|f| user_signature(f, &doc.source).label).unwrap_or_default();
            Completion::new(&member.name, CK_METHOD, detail).snippet(format!("{}(${{0}})", member.name))
        } else {
            let kind = if member.is_const { CK_CONSTANT } else { CK_PROPERTY };
            let detail = member.value_type.as_ref().map(|ty| ty.to_string()).unwrap_or_default();
            Completion::new(&member.name, kind, detail)
        };
        items.push(item.documentation(documentation));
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
            TypeBytecode::List | TypeBytecode::Reference | TypeBytecode::Set => {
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
pub(super) fn visible_symbols(doc: &DocumentState, offset: Option<u32>) -> Vec<&Symbol> {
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
        .filter(|f| !f.name.contains(MEMBER_SEPARATOR))
        .collect();
    functions.sort_by_key(|f| f.position.start);
    for func in functions {
        seen.insert(func.name.as_str());
        let sig = user_signature(func, &doc.source);
        items.push(
            Completion::new(&func.name, CK_FUNCTION, sig.label)
                .documentation(doc_comment(doc, func.position))
                .snippet(format!("{}(${{0}})", func.name)),
        );
    }
    for sym in visible_symbols(doc, offset) {
        if sym.name.contains(MEMBER_SEPARATOR) || !seen.insert(sym.name.as_str()) {
            continue;
        }
        let kind = if sym.is_const { CK_CONSTANT } else { CK_VARIABLE };
        items.push(
            Completion::new(&sym.name, kind, sym.var_type.to_string()).documentation(doc_comment(doc, sym.position)),
        );
    }
}

/// Completion inside a comment: the commands after `@` or `\\`, and the parameters of the
/// documented function after `@param`.
fn doc_comment_items(items: &mut Vec<Completion>, doc: &DocumentState, comment: Position, offset: u32) {
    let before = doc.source.text_from(Position::init(comment.start, offset)).unwrap_or("");
    let line = before.rsplit('\n').next().unwrap_or("");
    let head = &line[..line.len() - trailing_word(line).len()];

    if let Some(marker) = head.chars().next_back().filter(|c| matches!(c, '@' | '\\')) {
        // `me@example.com` is not a command.
        if head[..head.len() - 1].ends_with(|c: char| !c.is_whitespace() && !matches!(c, '*' | '/' | '!' | '<')) {
            return;
        }
        // The lines a snippet adds stay in the comment.
        let margin = if before.starts_with("//") {
            format!("\n{} ", &before[..3])
        } else if line.trim_start().starts_with("/*") {
            "\n * ".to_string()
        } else if line.trim_start().starts_with('*') {
            "\n* ".to_string()
        } else {
            "\n".to_string()
        };
        for &(name, snippet, description) in BLOCK_COMMANDS {
            let snippet = snippet.replace('\n', &margin).replace('@', if marker == '@' { "@" } else { "\\\\" });
            items.push(Completion::new(name, CK_KEYWORD, description).snippet(snippet));
        }
        return;
    }

    let command = head.trim_end();
    let command = command.strip_suffix(']').and_then(|c| c.rsplit_once('[')).map_or(command, |(c, _)| c);
    if command.len() == head.len() || !(command.ends_with("@param") || command.ends_with("\\param")) {
        return;
    }
    let Some(function) =
        doc.own_functions().filter(|f| f.position.start >= comment.end).min_by_key(|f| f.position.start)
    else {
        return;
    };
    let gap = doc.source.text_from(Position::init(comment.end, function.position.start)).unwrap_or("");
    if gap.contains(['{', '}', '=']) {
        return;
    }
    for param in &function.params {
        items.push(Completion::new(&param.name, CK_VARIABLE, param.param_type.to_string()));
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
            let comments = doc.comments();
            if comments.comment_at(offset).is_some() || before.ends_with(['@', '\\']) {
                if let Some(comment) = comments.doc_comment_at(offset) {
                    doc_comment_items(&mut items, doc, comment, offset);
                }
                return completion_json(&items);
            }
            match detect_context(doc, before, offset) {
                CompletionContext::Package => package_items(&mut items),
                CompletionContext::Import(alias) => {
                    for item in doc.imported_items.get(&alias).into_iter().flatten() {
                        items.push(imported_item_completion(item).documentation(imported_doc(doc, &alias, &item.name)));
                    }
                }
                CompletionContext::Method => method_items(&mut items),
                CompletionContext::EnumMember(name) => {
                    if let Some(enumeration) = doc.enums.get(&name) {
                        enum_member_items(&mut items, doc, enumeration);
                    }
                }
                CompletionContext::StructMember(key, with_private) => {
                    if let Some(symbol) = doc.structs.get(&key) {
                        struct_member_items(&mut items, doc, symbol, with_private);
                    }
                }
                CompletionContext::StaticMember(key, with_private) => {
                    if let Some(symbol) = doc.structs.get(&key) {
                        static_member_items(&mut items, doc, symbol, with_private);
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

    completion_json(&items)
}

fn completion_json(items: &[Completion]) -> String {
    let json: Vec<String> = items.iter().map(Completion::to_json).collect();
    format!("[{}]", json.join(","))
}

// ---------------------------------------------------------------------------
// Signature help
// ---------------------------------------------------------------------------

pub(super) fn documentation_json(text: Option<&str>) -> String {
    text.map(|d| format!(r#","documentation":{{"kind":"markdown","value":"{}"}}"#, escape_json(d)))
        .unwrap_or_default()
}
