//! Definitions, references, symbols.

use crate::core::lsp::navigation::{
    compute_definition, compute_document_symbols, compute_prepare_rename, compute_references,
    compute_rename,
};
use crate::core::lsp::providers::compute_signature_help;
use super::{request, server};
use super::super::LspServer;

#[test]
fn lsp_hover_resolves_shadowed_names_by_scope() {
    let server = server();
    // `val` parameter of `compute` (int) vs local constant `val` in `other` (int!).
    let param = server.handle_hover(&request(8, 12)).unwrap();
    assert!(param.contains("(parameter) val: int\\n"), "{param}");
    let local = server.handle_hover(&request(13, 12)).unwrap();
    assert!(local.contains("const val: int!"), "{local}");
}

#[test]
fn lsp_definition_references_and_rename() {
    let server = server();
    let docs = &server.documents;

    let def = compute_definition(docs, &request(17, 27)).unwrap();
    assert!(def.contains(r#""start":{"line":7,"character":5}"#), "{def}");

    // `my_const` appears in its declaration, a call argument and a formatted string.
    let refs = compute_references(docs, &request(17, 12)).unwrap();
    assert_eq!(refs.matches("\"uri\"").count(), 3, "{refs}");

    let rename = compute_rename(docs, &request(17, 12)).unwrap();
    assert_eq!(rename.matches("\"newText\":\"renamed\"").count(), 3, "{rename}");

    assert!(compute_prepare_rename(docs, &request(18, 14)).is_none());
    let bad =
        r#"{"textDocument":{"uri":"file:///a.apc"},"position":{"line":17,"character":12},"newName":"while"}"#.to_string();
    assert!(compute_rename(docs, &bad).is_err());
}

#[test]
fn lsp_document_symbols_and_signature_help() {
    let server = server();
    let docs = &server.documents;

    let symbols = compute_document_symbols(docs, &request(0, 0)).unwrap();
    for name in ["specs", "compute", "other", "entry init", "entry update", "entry quit"] {
        assert!(symbols.contains(&format!("\"name\":\"{name}\"")), "{name}: {symbols}");
    }

    // Cursor right after `compute(` on line 17.
    let sig = compute_signature_help(docs, &request(17, 34)).unwrap();
    assert!(sig.contains("compute(val: int, step: int = 1): int"), "{sig}");
    assert!(sig.contains("\"activeParameter\":0"), "{sig}");
}

#[test]
fn lsp_signature_help_for_function_values() {
    let mut server = LspServer::new();
    let code = "func square(x: int!): int! { return x * x }\nentry init {\n    const f: function<int!, int!, bool> = lambda(a: int!, b: bool): int! { return a }\n    f(1, \n}\n";
    server.analyze_document("file:///f.apc", code.to_string());
    let at = r#"{"textDocument":{"uri":"file:///f.apc"},"position":{"line":3,"character":9}}"#;
    let sig = compute_signature_help(&server.documents, at).unwrap();
    assert!(sig.contains("f(int!, bool): int!"), "{sig}");
    assert!(sig.contains("\"activeParameter\":1"), "{sig}");
}
