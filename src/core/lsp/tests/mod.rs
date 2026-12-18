mod language;
mod navigation;

use crate::core::lsp::json::escape_json;
use crate::core::lsp::position::{byte_offset_to_utf16_pos, utf16_pos_to_byte_offset};
use crate::utils::source::SourceText;
use super::LspServer;

#[test]
fn utf16_and_byte_offset_conversions_with_emoji_and_accents() {
    // 'é' = 2 UTF-8 bytes (1 UTF-16 code unit), '🦀' = 4 UTF-8 bytes (2 UTF-16 code units)
    let src = SourceText::init("// hé 🦀\nconst x: int = 42;");

    assert_eq!(byte_offset_to_utf16_pos(&src, 7), (0, 6));
    assert_eq!(byte_offset_to_utf16_pos(&src, 11), (0, 8));
    assert_eq!(utf16_pos_to_byte_offset(&src, 0, 6), Some(7));
    assert_eq!(utf16_pos_to_byte_offset(&src, 0, 8), Some(11));

    let line1_start = src.line_starts[1];
    assert_eq!(byte_offset_to_utf16_pos(&src, line1_start + 6), (1, 6));
    assert_eq!(
        utf16_pos_to_byte_offset(&src, 1, 6),
        Some(line1_start + 6)
    );
}

const SAMPLE: &str = r#"specs {
    id: "com.apica.test",
    title: "Test",
    version: "1.0.0"
}

// Adds one to `val`.
func compute(val: int, step: int = 1): int {
    return val + step
}

func other(): int! {
    const val: int! = 5
    return val
}

entry init {
    const my_const: int = compute(41)
    APICA::LogInfo(my_const, other())
    APICA::LogInfo($"value = {my_const}")
}
entry update {}
entry quit {}
"#;

fn request(line: u32, character: u32) -> String {
    format!(
        r#"{{"textDocument":{{"uri":"file:///a.apc"}},"position":{{"line":{line},"character":{character}}},"context":{{"includeDeclaration":true}},"newName":"renamed"}}"#
    )
}

fn server() -> LspServer {
    let mut server = LspServer::new();
    server.analyze_document("file:///a.apc", SAMPLE.to_string());
    server
}

#[test]
fn lsp_multi_documents_hover_and_completion() {
    let mut server = server();
    server.analyze_document("file:///b.apc", "var bad".to_string());

    assert_eq!(server.documents["file:///a.apc"].diagnostics.len(), 0);
    assert!(!server.documents["file:///b.apc"].diagnostics.is_empty());

    let hover_res = server.handle_hover(&request(17, 12)).unwrap();
    assert!(hover_res.contains("const my_const: int"), "{hover_res}");

    let hover_b_res = server.handle_hover(&request(18, 14)).unwrap();
    assert!(hover_b_res.contains("func APICA::LogInfo"), "{hover_b_res}");

    let hover_fn = server.handle_hover(&request(17, 27)).unwrap();
    assert!(hover_fn.contains("func compute(val: int, step: int = 1): int"), "{hover_fn}");
    assert!(hover_fn.contains("Adds one to"), "{hover_fn}");

    let comp_res = server.handle_completion(r#"{"uri":"file:///a.apc"}"#);
    assert!(comp_res.contains(r#""label":"compute""#));
    assert!(comp_res.contains(r#""label":"my_const""#));
    assert!(comp_res.contains(r#""label":"DrawSprite2DAt""#));
}

#[test]
fn lsp_full_message_round_trip() {
    let mut server = LspServer::new();
    let mut out = Vec::new();
    let open = format!(
        r#"{{"jsonrpc":"2.0","method":"textDocument/didOpen","params":{{"textDocument":{{"uri":"file:///d.apc","text":"{}"}}}}}}"#,
        escape_json(SAMPLE)
    );
    assert!(server.handle_message(r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}"#, &mut out).unwrap());
    assert!(server.handle_message(&open, &mut out).unwrap());
    let text = String::from_utf8(out).unwrap();
    assert!(text.contains("\"definitionProvider\":true"));
    assert!(text.contains("textDocument/publishDiagnostics"));
    assert!(!server.handle_message(r#"{"jsonrpc":"2.0","method":"exit"}"#, &mut Vec::new()).unwrap());
}
