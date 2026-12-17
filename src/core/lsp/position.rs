use super::DocumentState;
use super::json::escape_json;
use crate::utils::diagnostic::{Severity, WarningCategory};
use crate::utils::position::Position;
use crate::utils::source::SourceText;

/// Converts a UTF-8 byte offset in `source` to a 0-based `(line, utf16_column)` pair.
pub fn byte_offset_to_utf16_pos(source: &SourceText, byte_offset: u32) -> (u32, u32) {
    let clamped = (byte_offset as usize).min(source.source.len());
    let line = source.line_at_offset(clamped as u32);
    let line_start = source.line_starts[line as usize] as usize;
    let slice = source.source.get(line_start..clamped).unwrap_or("");
    let utf16_col = slice.encode_utf16().count() as u32;
    (line, utf16_col)
}

/// Converts a 0-based `(line, utf16_column)` LSP position into a UTF-8 byte offset.
pub fn utf16_pos_to_byte_offset(source: &SourceText, line: u32, utf16_col: u32) -> Option<u32> {
    let line_pos = source.line_position(line)?;
    let line_str = source.line_text(line)?;

    let mut current_utf16 = 0u32;
    for (byte_idx, ch) in line_str.char_indices() {
        if current_utf16 >= utf16_col {
            return Some(line_pos.start + byte_idx as u32);
        }
        current_utf16 += ch.len_utf16() as u32;
    }
    Some(line_pos.end)
}

/// Formats an internal byte `Position` span as a JSON LSP `Range` object.
pub fn position_to_lsp_range_json(source: &SourceText, pos: Position) -> String {
    let (sl, sc) = byte_offset_to_utf16_pos(source, pos.start);
    let (el, ec) = byte_offset_to_utf16_pos(source, pos.end);
    format!(
        r#"{{"start":{{"line":{sl},"character":{sc}}},"end":{{"line":{el},"character":{ec}}}}}"#
    )
}

/// Serializes all compiler diagnostics of `doc` into a `textDocument/publishDiagnostics` notification.
pub fn build_diagnostics_json(uri: &str, doc: &DocumentState) -> String {
    let mut diags = Vec::with_capacity(doc.diagnostics.len());
    for d in &doc.diagnostics {
        let pos = d.position.unwrap_or_else(Position::empty);
        let range = position_to_lsp_range_json(&doc.source, pos);
        let sev = d.severity.lsp_severity();
        let msg = escape_json(&d.message);
        // Unused symbols are tagged `Unnecessary` (1) so editors fade them out.
        let tags = match WarningCategory::of(&d.message) {
            _ if d.severity == Severity::Error => "",
            WarningCategory::Unused if d.message.starts_with("Unused ") => r#","tags":[1]"#,
            WarningCategory::Deprecated => r#","tags":[2]"#,
            _ => "",
        };
        // The other places the message refers to, in the same document.
        let related: Vec<String> = d
            .related
            .iter()
            .map(|(position, note)| {
                format!(
                    r#"{{"location":{{"uri":"{}","range":{}}},"message":"{}"}}"#,
                    escape_json(uri),
                    position_to_lsp_range_json(&doc.source, *position),
                    escape_json(note)
                )
            })
            .collect();
        let related = if related.is_empty() {
            String::new()
        } else {
            format!(r#","relatedInformation":[{}]"#, related.join(","))
        };
        diags.push(format!(
            r#"{{"range":{range},"severity":{sev},"source":"apic","message":"{msg}"{tags}{related}}}"#
        ));
    }
    // The warning is on the condition: the code itself only gets a hint, which fades it out.
    for &code in &doc.unused_code {
        let range = position_to_lsp_range_json(&doc.source, code);
        diags.push(format!(
            r#"{{"range":{range},"severity":4,"source":"apic","message":"This code never runs","tags":[1]}}"#
        ));
    }
    format!(
        r#"{{"jsonrpc":"2.0","method":"textDocument/publishDiagnostics","params":{{"uri":"{}","diagnostics":[{}]}}}}"#,
        escape_json(uri),
        diags.join(",")
    )
}