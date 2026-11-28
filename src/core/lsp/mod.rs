pub mod json;
pub mod navigation;
pub mod position;
pub mod providers;
pub mod transport;

use crate::core::analyzer::{Analyzer, FunctionSymbol, Symbol, SymbolReference};
use crate::core::lexer::Lexer;
use crate::core::parser::Parser;
use crate::nodes::compound::NodeCompound;
use crate::nodes::node::NodeContent;
use crate::utils::context::Context;
use crate::utils::diagnostic::Diagnostic;
use crate::utils::position::Position;
use crate::utils::source::SourceText;
use crate::utils::token::{Token, TokenKind};
use apica_common::utils::InternalError;
use json::{escape_json, extract_json_raw_field, extract_json_string};
use navigation::{
    compute_definition, compute_document_highlight, compute_document_symbols,
    compute_prepare_rename, compute_references, compute_rename,
};
use position::build_diagnostics_json;
use providers::{compute_completion, compute_hover, compute_semantic_tokens, compute_signature_help};
use std::collections::HashMap;
use std::io::{self, BufReader, Write};
use transport::{read_rpc_message, send_rpc_error, send_rpc_raw, send_rpc_response};

/// LSP `SymbolKind` values used by the outline.
pub mod symbol_kind {
    pub const NAMESPACE: u8 = 3;
    pub const PROPERTY: u8 = 7;
    pub const FUNCTION: u8 = 12;
    pub const VARIABLE: u8 = 13;
    pub const CONSTANT: u8 = 14;
    pub const EVENT: u8 = 24;
}

/// One entry of the document outline (`textDocument/documentSymbol`).
#[derive(Debug, Clone)]
pub struct OutlineItem {
    pub name: String,
    pub detail: String,
    pub kind: u8,
    /// Whole span of the item (declaration and body).
    pub range: Position,
    /// Span of the item name.
    pub selection: Position,
    pub children: Vec<OutlineItem>,
}

/// Cached lexical, syntactic, and semantic analysis artifacts for an open document.
pub struct DocumentState {
    pub source: SourceText,
    pub tokens: Vec<Token>,
    /// Every declared symbol (all scopes), in declaration order.
    pub declarations: Vec<Symbol>,
    /// Every resolved occurrence of a user symbol, declarations included.
    pub references: Vec<SymbolReference>,
    pub functions: HashMap<String, FunctionSymbol>,
    pub outline: Vec<OutlineItem>,
    pub diagnostics: Vec<Diagnostic>,
}

impl DocumentState {
    /// The declared variable / constant / parameter whose name sits at `declaration`.
    pub fn symbol_declared_at(&self, declaration: Position) -> Option<&Symbol> {
        self.declarations.iter().find(|s| s.position == declaration)
    }

    /// The user function whose name sits at `declaration`.
    pub fn function_declared_at(&self, declaration: Position) -> Option<&FunctionSymbol> {
        self.functions.values().find(|f| f.position == declaration)
    }

    /// The symbol occurrence covering `offset` (cursor right after a name counts too).
    pub fn reference_at(&self, offset: u32) -> Option<SymbolReference> {
        self.references
            .iter()
            .find(|r| r.usage.start <= offset && offset < r.usage.end)
            .or_else(|| self.references.iter().find(|r| r.usage.end == offset))
            .copied()
    }

    /// All occurrences of the symbol declared at `declaration`, sorted by position.
    pub fn references_to(&self, declaration: Position) -> Vec<SymbolReference> {
        let mut refs: Vec<SymbolReference> = self
            .references
            .iter()
            .filter(|r| r.declaration == declaration)
            .copied()
            .collect();
        refs.sort_by_key(|r| r.usage.start);
        refs.dedup_by_key(|r| r.usage);
        refs
    }

    /// The token covering `offset`, or the identifier ending right at `offset`.
    pub fn token_at(&self, offset: u32) -> Option<&Token> {
        let real = |t: &&Token| t.kind != TokenKind::EndOfFile && t.kind != TokenKind::NewLine;
        self.tokens
            .iter()
            .filter(real)
            .find(|t| t.position.start <= offset && offset < t.position.end)
            .or_else(|| {
                self.tokens
                    .iter()
                    .filter(real)
                    .find(|t| t.kind == TokenKind::Identifier && t.position.end == offset)
            })
    }

    /// The top-level item (function, entrypoint, …) whose range contains `offset`.
    pub fn enclosing_item(&self, offset: u32) -> Option<&OutlineItem> {
        self.outline
            .iter()
            .find(|item| item.range.start <= offset && offset <= item.range.end)
    }
}

/// Zero-dependency JSON-RPC 2.0 Language Server for Apica (`.apc`) source files.
#[derive(Default)]
pub struct LspServer {
    pub documents: HashMap<String, DocumentState>,
    pub shutdown_requested: bool,
}

const SERVER_CAPABILITIES: &str = r#"{"positionEncoding":"utf-16","textDocumentSync":{"openClose":true,"change":1,"save":{"includeText":true}},"hoverProvider":true,"completionProvider":{"triggerCharacters":[":",".","<"]},"signatureHelpProvider":{"triggerCharacters":["(",","],"retriggerCharacters":[")"]},"definitionProvider":true,"referencesProvider":true,"documentHighlightProvider":true,"documentSymbolProvider":true,"renameProvider":{"prepareProvider":true},"semanticTokensProvider":{"legend":{"tokenTypes":["type","function","variable","parameter","keyword","namespace","property"],"tokenModifiers":["readonly","declaration","defaultLibrary"]},"full":true}}"#;

impl LspServer {
    pub fn new() -> Self {
        Self::default()
    }

    /// Runs the main stdio JSON-RPC message loop until the client sends `exit` or closes stdin.
    pub fn run(&mut self) -> Result<(), InternalError> {
        let stdin = io::stdin();
        let mut reader = BufReader::new(stdin.lock());
        let stdout = io::stdout();
        let mut writer = stdout.lock();

        while let Some(payload) = read_rpc_message(&mut reader)? {
            if !self.handle_message(&payload, &mut writer)? {
                break;
            }
        }
        Ok(())
    }

    /// Handles one JSON-RPC message. Returns `false` when the server must stop.
    pub fn handle_message(
        &mut self,
        payload: &str,
        writer: &mut dyn Write,
    ) -> Result<bool, InternalError> {
        let Some(method) = extract_json_string(payload, "method") else {
            return Ok(true);
        };
        let id_raw = extract_json_raw_field(payload, "id");
        let id = id_raw.clone().unwrap_or_else(|| "0".to_string());

        match method.as_str() {
            "initialize" => {
                let result = format!(
                    r#"{{"capabilities":{SERVER_CAPABILITIES},"serverInfo":{{"name":"apic-lsp","version":"{}"}}}}"#,
                    env!("CARGO_PKG_VERSION")
                );
                send_rpc_response(writer, &id, &result)?;
            }
            "initialized" | "$/cancelRequest" | "$/setTrace" => {}
            "shutdown" => {
                self.shutdown_requested = true;
                send_rpc_response(writer, &id, "null")?;
            }
            "exit" => return Ok(false),

            "textDocument/didOpen" | "textDocument/didSave" => {
                if let (Some(uri), Some(text)) = (
                    extract_json_string(payload, "uri"),
                    extract_json_string(payload, "text"),
                ) {
                    self.update_document(&uri, text, writer)?;
                }
            }
            "textDocument/didChange" => {
                if let Some(uri) = extract_json_string(payload, "uri") {
                    if let Some(changes_pos) = payload.find("\"contentChanges\"") {
                        if let Some(text) = extract_json_string(&payload[changes_pos..], "text") {
                            self.update_document(&uri, text, writer)?;
                        }
                    }
                }
            }
            "textDocument/didClose" => {
                if let Some(uri) = extract_json_string(payload, "uri") {
                    self.documents.remove(&uri);
                    let notif = format!(
                        r#"{{"jsonrpc":"2.0","method":"textDocument/publishDiagnostics","params":{{"uri":"{}","diagnostics":[]}}}}"#,
                        escape_json(&uri)
                    );
                    send_rpc_raw(writer, &notif)?;
                }
            }

            "textDocument/hover" => {
                let res = self.handle_hover(payload).unwrap_or_else(|| "null".to_string());
                send_rpc_response(writer, &id, &res)?;
            }
            "textDocument/completion" => {
                send_rpc_response(writer, &id, &self.handle_completion(payload))?;
            }
            "textDocument/signatureHelp" => {
                let res = compute_signature_help(&self.documents, payload)
                    .unwrap_or_else(|| "null".to_string());
                send_rpc_response(writer, &id, &res)?;
            }
            "textDocument/definition" => {
                let res = compute_definition(&self.documents, payload)
                    .unwrap_or_else(|| "null".to_string());
                send_rpc_response(writer, &id, &res)?;
            }
            "textDocument/references" => {
                let res = compute_references(&self.documents, payload)
                    .unwrap_or_else(|| "null".to_string());
                send_rpc_response(writer, &id, &res)?;
            }
            "textDocument/documentHighlight" => {
                let res = compute_document_highlight(&self.documents, payload)
                    .unwrap_or_else(|| "null".to_string());
                send_rpc_response(writer, &id, &res)?;
            }
            "textDocument/documentSymbol" => {
                let res = compute_document_symbols(&self.documents, payload)
                    .unwrap_or_else(|| "[]".to_string());
                send_rpc_response(writer, &id, &res)?;
            }
            "textDocument/prepareRename" => {
                let res = compute_prepare_rename(&self.documents, payload)
                    .unwrap_or_else(|| "null".to_string());
                send_rpc_response(writer, &id, &res)?;
            }
            "textDocument/rename" => match compute_rename(&self.documents, payload) {
                Ok(res) => send_rpc_response(writer, &id, &res)?,
                Err(msg) => send_rpc_error(writer, &id, -32602, &msg)?,
            },
            "textDocument/semanticTokens/full" => {
                send_rpc_response(writer, &id, &self.handle_semantic_tokens(payload))?;
            }

            _ => {
                // Return MethodNotFound (-32601) for any unknown request carrying an `id`.
                if let Some(id) = id_raw {
                    send_rpc_error(writer, &id, -32601, "Method not found")?;
                }
            }
        }
        Ok(true)
    }

    /// Runs lexing, parsing, and semantic analysis on `text` and caches the resulting state.
    pub fn analyze_document(&mut self, uri: &str, text: String) {
        let mut context = Context::init(text);

        let mut tokens = Vec::new();
        {
            let mut lexer = Lexer::init(&mut context);
            loop {
                let tok = lexer.lex();
                let is_eof = tok.kind == TokenKind::EndOfFile;
                tokens.push(tok);
                if is_eof {
                    break;
                }
            }
        }
        // Clear initial lexer diagnostics because `Parser::init` runs its own lexing pass.
        context.diagnostic_bag.clear();

        let mut root = {
            let mut parser = Parser::init(&mut context);
            parser.parse()
        };

        let (declarations, references, functions) = {
            let mut analyzer = Analyzer::init(&mut context);
            let _ = analyzer.analyze_root(&mut root);
            (analyzer.declarations, analyzer.references, analyzer.functions)
        };

        let outline = build_outline(&root, &context.source, &tokens);
        let state = DocumentState {
            source: context.source,
            tokens,
            declarations,
            references,
            functions,
            outline,
            diagnostics: context.diagnostic_bag.diagnostics,
        };
        self.documents.insert(uri.to_string(), state);
    }

    /// Re-analyzes `uri` and pushes updated diagnostics to the LSP client.
    fn update_document(
        &mut self,
        uri: &str,
        text: String,
        writer: &mut dyn Write,
    ) -> Result<(), InternalError> {
        self.analyze_document(uri, text);
        if let Some(doc) = self.documents.get(uri) {
            let diag_json = build_diagnostics_json(uri, doc);
            send_rpc_raw(writer, &diag_json)?;
        }
        Ok(())
    }

    pub fn handle_hover(&self, payload: &str) -> Option<String> {
        compute_hover(&self.documents, payload)
    }

    pub fn handle_completion(&self, payload: &str) -> String {
        compute_completion(&self.documents, payload)
    }

    pub fn handle_semantic_tokens(&self, payload: &str) -> String {
        compute_semantic_tokens(&self.documents, payload)
    }
}

/// End offset of the `}` closing the block that starts at or after `from`.
fn block_end(tokens: &[Token], from: u32) -> Option<u32> {
    let mut depth = 0u32;
    for tok in tokens.iter().filter(|t| t.position.start >= from) {
        match tok.kind {
            TokenKind::LeftBrace => depth += 1,
            TokenKind::RightBrace => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    return Some(tok.position.end);
                }
            }
            _ => {}
        }
    }
    None
}

/// Builds the document outline from the top-level declarations of the AST.
fn build_outline(root: &NodeCompound, source: &SourceText, tokens: &[Token]) -> Vec<OutlineItem> {
    let text = |pos: Position| source.text_from(pos).unwrap_or("").to_string();
    let mut items = Vec::new();

    for node in &root.nodes {
        let pos = node.position;
        match &node.content {
            NodeContent::Specifications(specs) => {
                let end = block_end(tokens, pos.start).unwrap_or(pos.end);
                let children = specs
                    .specs
                    .iter()
                    .filter_map(|spec| match &spec.content {
                        NodeContent::Data(data) => Some(OutlineItem {
                            name: data.specification.source_name().unwrap_or("?").to_string(),
                            detail: String::new(),
                            kind: symbol_kind::PROPERTY,
                            range: spec.position,
                            selection: spec.position,
                            children: Vec::new(),
                        }),
                        _ => None,
                    })
                    .collect();
                items.push(OutlineItem {
                    name: "specs".to_string(),
                    detail: String::new(),
                    kind: symbol_kind::NAMESPACE,
                    range: Position::init(pos.start, end),
                    selection: pos,
                    children,
                });
            }
            NodeContent::FunctionDecl(decl) => {
                let end = decl.body.position.end.max(pos.end);
                let params: Vec<String> = decl
                    .params
                    .iter()
                    .map(|p| {
                        let mut buf = Vec::new();
                        let _ = p.param_type.format(&mut buf);
                        format!("{}: {}", p.name, String::from_utf8_lossy(&buf))
                    })
                    .collect();
                items.push(OutlineItem {
                    name: decl.name.clone(),
                    detail: format!("({})", params.join(", ")),
                    kind: symbol_kind::FUNCTION,
                    range: Position::init(pos.start, end),
                    selection: pos,
                    children: Vec::new(),
                });
            }
            NodeContent::Entrypoint(entry) => {
                let end = entry.body.position.end.max(pos.end);
                items.push(OutlineItem {
                    name: format!("entry {}", text(pos)),
                    detail: String::new(),
                    kind: symbol_kind::EVENT,
                    range: Position::init(pos.start, end),
                    selection: pos,
                    children: Vec::new(),
                });
            }
            NodeContent::GlobalScope(global) => {
                if let NodeContent::VarConstDecl(decl) = &global.contained.content {
                    let name_pos = global.contained.position;
                    items.push(OutlineItem {
                        name: decl.name.clone(),
                        detail: if decl.is_const { "global const" } else { "global var" }
                            .to_string(),
                        kind: if decl.is_const {
                            symbol_kind::CONSTANT
                        } else {
                            symbol_kind::VARIABLE
                        },
                        range: Position::init(pos.start, name_pos.end),
                        selection: name_pos,
                        children: Vec::new(),
                    });
                }
            }
            _ => {}
        }
    }
    items
}

#[cfg(test)]
mod tests {
    use super::position::{byte_offset_to_utf16_pos, utf16_pos_to_byte_offset};
    use super::*;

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
        let bad = format!(
            r#"{{"textDocument":{{"uri":"file:///a.apc"}},"position":{{"line":17,"character":12}},"newName":"while"}}"#
        );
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
    fn lsp_error_constructor_support() {
        let mut server = LspServer::new();
        let code = "entry init {\n    throw error(\"Oops\", \"x\")\n}\n";
        server.analyze_document("file:///e.apc", code.to_string());
        let at = |line: u32, character: u32| {
            format!(
                r#"{{"textDocument":{{"uri":"file:///e.apc"}},"position":{{"line":{line},"character":{character}}}}}"#
            )
        };
        let hover = server.handle_hover(&at(1, 12)).unwrap();
        assert!(hover.contains("func error(name: string!, details: string = null): error!"), "{hover}");

        let sig = compute_signature_help(&server.documents, &at(1, 23)).unwrap();
        assert!(sig.contains("\"activeParameter\":1"), "{sig}");

        let completion = server.handle_completion(&at(1, 4));
        assert!(completion.contains(r#""label":"error""#));
    }

    #[test]
    fn lsp_context_aware_completion() {
        let mut server = LspServer::new();
        let code = "entry init {\n    APICA::\n    const s = \"a\"\n    s.\n}\n";
        server.analyze_document("file:///c.apc", code.to_string());
        let at = |line: u32, character: u32| {
            format!(
                r#"{{"textDocument":{{"uri":"file:///c.apc"}},"position":{{"line":{line},"character":{character}}}}}"#
            )
        };

        let pkg = server.handle_completion(&at(1, 11));
        assert!(pkg.contains(r#""label":"LogInfo""#) && pkg.contains(r#""label":"KEY_SPACE""#));
        assert!(!pkg.contains(r#""label":"while""#));

        let method = server.handle_completion(&at(3, 6));
        assert!(method.contains(r#""label":"length""#));
        assert!(!method.contains(r#""label":"LogInfo""#));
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
}
