//! Symbol navigation: definition, references, highlights, rename and document outline.

use super::json::{escape_json, extract_json_raw_field, extract_json_string, extract_json_u32};
use super::position::{position_to_lsp_range_json, utf16_pos_to_byte_offset};
use super::{DocumentState, OutlineItem};
use crate::utils::constants::lookup_keyword;
use apica_common::bytecodes::TypeBytecode;
use std::collections::HashMap;

/// Resolves the document and the byte offset of the `position` of an LSP request.
pub fn document_and_offset<'a>(
    documents: &'a HashMap<String, DocumentState>,
    payload: &str,
) -> Option<(String, &'a DocumentState, u32)> {
    let uri = extract_json_string(payload, "uri")?;
    let doc = documents.get(&uri)?;
    let pos_idx = payload.find("\"position\"")?;
    let line = extract_json_u32(&payload[pos_idx..], "line")?;
    let character = extract_json_u32(&payload[pos_idx..], "character")?;
    let offset = utf16_pos_to_byte_offset(&doc.source, line, character)?;
    Some((uri, doc, offset))
}

fn location_json(uri: &str, doc: &DocumentState, pos: crate::utils::position::Position) -> String {
    format!(
        r#"{{"uri":"{}","range":{}}}"#,
        escape_json(uri),
        position_to_lsp_range_json(&doc.source, pos)
    )
}

/// `textDocument/definition`: location of the declaration of the symbol under the cursor.
pub fn compute_definition(
    documents: &HashMap<String, DocumentState>,
    payload: &str,
) -> Option<String> {
    let (uri, doc, offset) = document_and_offset(documents, payload)?;
    let reference = doc.reference_at(offset)?;
    Some(location_json(&uri, doc, reference.declaration))
}

/// `textDocument/references`: every occurrence of the symbol under the cursor.
pub fn compute_references(
    documents: &HashMap<String, DocumentState>,
    payload: &str,
) -> Option<String> {
    let (uri, doc, offset) = document_and_offset(documents, payload)?;
    let reference = doc.reference_at(offset)?;
    let include_declaration =
        extract_json_raw_field(payload, "includeDeclaration").is_none_or(|v| v == "true");

    let locations: Vec<String> = doc
        .references_to(reference.declaration)
        .into_iter()
        .filter(|r| include_declaration || r.usage != r.declaration)
        .map(|r| location_json(&uri, doc, r.usage))
        .collect();
    Some(format!("[{}]", locations.join(",")))
}

/// `textDocument/documentHighlight`: occurrences of the symbol under the cursor in this
/// document. The declaration is reported as a write (3), other uses as reads (2).
pub fn compute_document_highlight(
    documents: &HashMap<String, DocumentState>,
    payload: &str,
) -> Option<String> {
    let (_, doc, offset) = document_and_offset(documents, payload)?;
    let reference = doc.reference_at(offset)?;
    let highlights: Vec<String> = doc
        .references_to(reference.declaration)
        .into_iter()
        .map(|r| {
            let kind = if r.usage == r.declaration { 3 } else { 2 };
            format!(
                r#"{{"range":{},"kind":{kind}}}"#,
                position_to_lsp_range_json(&doc.source, r.usage)
            )
        })
        .collect();
    Some(format!("[{}]", highlights.join(",")))
}

/// `textDocument/prepareRename`: range of the user symbol under the cursor, or `None`
/// when the cursor is not on a renamable symbol (builtins, keywords, literals…).
pub fn compute_prepare_rename(
    documents: &HashMap<String, DocumentState>,
    payload: &str,
) -> Option<String> {
    let (_, doc, offset) = document_and_offset(documents, payload)?;
    let reference = doc.reference_at(offset)?;
    let placeholder = doc.source.text_from(reference.usage)?;
    Some(format!(
        r#"{{"range":{},"placeholder":"{}"}}"#,
        position_to_lsp_range_json(&doc.source, reference.usage),
        escape_json(placeholder)
    ))
}

/// Whether `name` can be used as an Apica identifier.
fn is_valid_identifier(name: &str) -> bool {
    let mut bytes = name.bytes();
    let Some(first) = bytes.next() else {
        return false;
    };
    let is_part = |c: u8| c.is_ascii_alphanumeric() || c == b'_' || c >= 0x80;
    !first.is_ascii_digit()
        && is_part(first)
        && bytes.all(is_part)
        && lookup_keyword(name).is_none()
        && TypeBytecode::from_name(name).is_none()
}

/// `textDocument/rename`: a `WorkspaceEdit` renaming every occurrence of the symbol.
pub fn compute_rename(
    documents: &HashMap<String, DocumentState>,
    payload: &str,
) -> Result<String, String> {
    let (uri, doc, offset) =
        document_and_offset(documents, payload).ok_or("No document at this position")?;
    let reference = doc
        .reference_at(offset)
        .ok_or("Only user-defined symbols can be renamed")?;
    let new_name = extract_json_string(payload, "newName").ok_or("Missing new name")?;
    if !is_valid_identifier(&new_name) {
        return Err(format!("`{new_name}` is not a valid identifier"));
    }

    let edits: Vec<String> = doc
        .references_to(reference.declaration)
        .into_iter()
        .map(|r| {
            format!(
                r#"{{"range":{},"newText":"{}"}}"#,
                position_to_lsp_range_json(&doc.source, r.usage),
                escape_json(&new_name)
            )
        })
        .collect();
    Ok(format!(
        r#"{{"changes":{{"{}":[{}]}}}}"#,
        escape_json(&uri),
        edits.join(",")
    ))
}

fn outline_item_json(doc: &DocumentState, item: &OutlineItem) -> String {
    let children: Vec<String> = item
        .children
        .iter()
        .map(|c| outline_item_json(doc, c))
        .collect();
    format!(
        r#"{{"name":"{}","detail":"{}","kind":{},"range":{},"selectionRange":{},"children":[{}]}}"#,
        escape_json(&item.name),
        escape_json(&item.detail),
        item.kind,
        position_to_lsp_range_json(&doc.source, item.range),
        position_to_lsp_range_json(&doc.source, item.selection),
        children.join(",")
    )
}

/// `textDocument/documentSymbol`: hierarchical outline of specs, functions, entrypoints
/// and globals.
pub fn compute_document_symbols(
    documents: &HashMap<String, DocumentState>,
    payload: &str,
) -> Option<String> {
    let uri = extract_json_string(payload, "uri")?;
    let doc = documents.get(&uri)?;
    let items: Vec<String> = doc
        .outline
        .iter()
        .map(|item| outline_item_json(doc, item))
        .collect();
    Some(format!("[{}]", items.join(",")))
}
