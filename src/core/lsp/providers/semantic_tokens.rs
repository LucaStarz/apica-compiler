//! The colours of the names.

use std::collections::{HashMap, HashSet};
use apica_common::bytecodes::TypeBytecode;
use apica_common::constants::system::files::BUILTIN_PACKAGE_NAME;
use apica_common::values::{BUILTIN_TYPE_NAME, HandleType};
use crate::core::analyzer::ExportKind;
use crate::core::lsp::DocumentState;
use crate::core::lsp::json::extract_json_string;
use crate::core::lsp::position::byte_offset_to_utf16_pos;
use crate::nodes::declarations::structure::{
    CONSTRUCTOR_KEYWORD, MEMBER_SEPARATOR, PRIVATE_KEYWORD, PUBLIC_KEYWORD, STATIC_KEYWORD,
    THIS_NAME,
};
use crate::utils::constants::{
    ERROR_CONSTRUCTOR_NAME, lookup_builtin_function, lookup_builtin_method,
};
use crate::utils::position::Position;
use crate::utils::token::TokenKind;
use super::builtin_enum_name;
use super::completion::ERROR_NAMES;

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
            let ty = match sym.is_parameter {
                true => ST_PARAMETER,
                false if sym.name.contains(MEMBER_SEPARATOR) => ST_PROPERTY,
                false => ST_VARIABLE,
            };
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
                ExportKind::Enumeration | ExportKind::Structure | ExportKind::TypeAlias => (ST_TYPE, 0),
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
            && (matches!(next_kind, Some(TokenKind::Var | TokenKind::Const | TokenKind::Func))
                || doc.tokens.get(idx + 1).and_then(|t| doc.source.text_from(t.position)) == Some(STATIC_KEYWORD))
            || text == STATIC_KEYWORD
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
