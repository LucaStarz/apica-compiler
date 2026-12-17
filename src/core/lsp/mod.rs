pub mod json;
pub mod navigation;
pub mod position;
pub mod providers;
pub mod transport;

use crate::core::docs::comment::{Comments, DocComment};
use crate::core::docs::model::markdown_by_item;
use crate::core::analyzer::{EnumSymbol, ExportedItem, FunctionSymbol, Symbol, SymbolReference};
use crate::core::program::{Program, ProgramAnalysis};
use std::path::{Path, PathBuf};
use crate::core::lexer::Lexer;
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
    pub const ENUM: u8 = 10;
    pub const ENUM_MEMBER: u8 = 22;
    pub const METHOD: u8 = 6;
    pub const CONSTRUCTOR: u8 = 9;
    pub const FIELD: u8 = 8;
    pub const STRUCT: u8 = 23;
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
    /// Position of each comment, in order.
    pub comments: Vec<Position>,
    /// Every declared symbol (all scopes), in declaration order.
    pub declarations: Vec<Symbol>,
    /// Every resolved occurrence of a user symbol, declarations included.
    pub references: Vec<SymbolReference>,
    pub functions: HashMap<String, FunctionSymbol>,
    /// Enumerations by name, builtin ones (`APICA::Key`) included.
    pub enums: HashMap<String, EnumSymbol>,
    /// Structures by internal name.
    pub structs: HashMap<String, crate::core::structures::StructSymbol>,
    /// Items exported by each import of the document, by alias.
    pub imported_items: HashMap<String, Vec<ExportedItem>>,
    /// Documentation of the items of each import, by alias then by name.
    pub imported_docs: HashMap<String, HashMap<String, String>>,
    /// Path of the file of each import, by alias.
    pub import_paths: HashMap<String, String>,
    pub outline: Vec<OutlineItem>,
    pub diagnostics: Vec<Diagnostic>,
    /// Code that never runs.
    pub unused_code: Vec<Position>,
}

impl DocumentState {
    pub fn comments(&self) -> Comments<'_> {
        Comments::new(&self.source, &self.comments)
    }

    /// Documentation of the declaration whose name is at `name`.
    pub fn documentation(&self, name: Position) -> Option<DocComment> {
        self.comments().of_declaration(name)
    }

    /// Functions, constructors and methods of the document, without those of its imports.
    pub fn own_functions(&self) -> impl Iterator<Item = &FunctionSymbol> {
        self.functions.iter().filter(|(key, _)| !key.contains("::")).map(|(_, f)| f)
    }

    /// The function whose parameters hold `position`.
    fn function_of_parameter(&self, position: Position) -> Option<&FunctionSymbol> {
        let function = self
            .own_functions()
            .filter(|f| f.position.end <= position.start)
            .max_by_key(|f| f.position.start)?;
        // A lambda in its body has its own parameters.
        let is_in_body = self.tokens.iter().any(|t| {
            t.kind == TokenKind::LeftBrace
                && function.position.end <= t.position.start
                && t.position.start < position.start
        });
        (!is_in_body).then_some(function)
    }

    /// The declared variable / constant / parameter whose name sits at `declaration`.
    pub fn symbol_declared_at(&self, declaration: Position) -> Option<&Symbol> {
        self.declarations.iter().find(|s| s.position == declaration)
    }

    /// The user function whose name sits at `declaration`.
    pub fn function_declared_at(&self, declaration: Position) -> Option<&FunctionSymbol> {
        self.own_functions().find(|f| f.position == declaration)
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
    /// Root of the workspace, sent by the client in `initialize`: import paths are
    /// relative to it.
    pub project_root: Option<PathBuf>,
}

/// Local path of a `file://` URI.
pub fn uri_to_path(uri: &str) -> PathBuf {
    let raw = uri.strip_prefix("file://").unwrap_or(uri);
    let bytes = raw.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let hex = |offset: usize| bytes.get(i + offset).and_then(|&b| (b as char).to_digit(16));
        if let (b'%', Some(h), Some(l)) = (bytes[i], hex(1), hex(2)) {
            decoded.push((h * 16 + l) as u8);
            i += 3;
            continue;
        }
        decoded.push(bytes[i]);
        i += 1;
    }
    PathBuf::from(String::from_utf8_lossy(&decoded).into_owned())
}

/// Project root of a file when the client gave none: the nearest directory holding a
/// `src` directory (where `apic init` creates the workspace), or the file's directory.
fn guess_project_root(file: &Path) -> PathBuf {
    let dir = file.parent().unwrap_or(Path::new("."));
    dir.ancestors()
        .find(|d| d.join("src").is_dir())
        .unwrap_or(dir)
        .to_path_buf()
}

const SERVER_CAPABILITIES: &str = r#"{"positionEncoding":"utf-16","textDocumentSync":{"openClose":true,"change":1,"save":{"includeText":true}},"hoverProvider":true,"completionProvider":{"triggerCharacters":[":",".","<","@","\\"]},"signatureHelpProvider":{"triggerCharacters":["(",","],"retriggerCharacters":[")"]},"definitionProvider":true,"referencesProvider":true,"documentHighlightProvider":true,"documentSymbolProvider":true,"renameProvider":{"prepareProvider":true},"semanticTokensProvider":{"legend":{"tokenTypes":["type","function","variable","parameter","keyword","namespace","property"],"tokenModifiers":["readonly","declaration","defaultLibrary"]},"full":true}}"#;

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
                self.project_root = extract_json_string(payload, "rootUri")
                    .map(|uri| uri_to_path(&uri))
                    .or_else(|| extract_json_string(payload, "rootPath").map(PathBuf::from));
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
                if let Some(uri) = extract_json_string(payload, "uri")
                    && let Some(changes_pos) = payload.find("\"contentChanges\"")
                        && let Some(text) = extract_json_string(&payload[changes_pos..], "text") {
                            self.update_document(&uri, text, writer)?;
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

        let path = uri_to_path(uri);
        let project_root = self
            .project_root
            .clone()
            .unwrap_or_else(|| guess_project_root(&path));
        // Imported files open in the editor are read with their unsaved content.
        let open_files: HashMap<PathBuf, String> = self
            .documents
            .iter()
            .map(|(u, d)| (std::fs::canonicalize(uri_to_path(u)).unwrap_or_else(|_| uri_to_path(u)), d.source.source.clone()))
            .collect();
        let read = |p: &Path| open_files.get(p).cloned().or_else(|| std::fs::read_to_string(p).ok());
        let mut program = Program::load(&path, context.source.source.clone(), &project_root, &read);
        let analysis = program.analyze(false).ok();

        // Problems of an imported file are shown on its import.
        let failing_imports: Vec<(Position, String)> = {
            let main = program.main();
            main.imports
                .iter()
                .filter_map(|(alias, (module, _))| {
                    let module = (*module)?;
                    program.has_errors_within(module).then(|| {
                        (
                            main.import_positions.get(alias).copied().unwrap_or_else(Position::empty),
                            program.modules[module].display_path.clone(),
                        )
                    })
                })
                .collect()
        };
        let main = program.main_mut();
        for (position, display) in failing_imports {
            main.context.diagnostic_bag.add_diagnostic(crate::utils::diagnostic::Diagnostic {
                severity: crate::utils::diagnostic::Severity::Error,
                message: format!("`{display}` contains errors"),
                position: Some(position),
                related: Vec::new(),
            });
        }
        let main = program.modules.pop().expect("a program has a main file");
        let analysis = analysis.unwrap_or_else(|| ProgramAnalysis {
            declarations: Vec::new(),
            references: Vec::new(),
            functions: HashMap::new(),
            enums: HashMap::new(),
            structs: HashMap::new(),
            imported_items: HashMap::new(),
        });

        let outline = build_outline(&main.root, &main.context.source, &tokens);
        let state = DocumentState {
            source: main.context.source,
            tokens,
            comments: main.context.comments,
            imported_docs: main
                .imports
                .iter()
                .filter_map(|(alias, (m, _))| {
                    Some((alias.clone(), markdown_by_item(program.modules.get((*m)?)?).into_iter().collect()))
                })
                .collect(),
            declarations: analysis.declarations,
            references: analysis.references,
            functions: analysis.functions,
            enums: analysis.enums,
            structs: analysis.structs,
            imported_items: analysis.imported_items,
            import_paths: main
                .imports
                .iter()
                .filter_map(|(alias, (m, _))| Some((alias.clone(), program.modules.get((*m)?)?.display_path.clone())))
                .collect(),
            outline,
            unused_code: main.context.diagnostic_bag.unused_code,
            diagnostics: main.context.diagnostic_bag.diagnostics,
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

    // The static attributes precede the declaration of their structure.
    let mut statics = Vec::new();
    for node in &root.nodes {
        let pos = node.position;
        if let NodeContent::VarConstDecl(decl) = &node.content
            && let Some(member) = &decl.member
        {
            statics.push(OutlineItem {
                name: member.member_name.clone(),
                detail: if decl.is_const { "static const" } else { "static var" }.to_string(),
                kind: if decl.is_const { symbol_kind::CONSTANT } else { symbol_kind::FIELD },
                range: pos,
                selection: pos,
                children: Vec::new(),
            });
        }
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
                let kind = match decl.member.as_ref().map(|m| m.kind) {
                    Some(crate::nodes::declarations::structure::MemberKind::Constructor) => symbol_kind::CONSTRUCTOR,
                    Some(crate::nodes::declarations::structure::MemberKind::Method | crate::nodes::declarations::structure::MemberKind::Static) => symbol_kind::METHOD,
                    None => symbol_kind::FUNCTION,
                };
                items.push(OutlineItem {
                    name: crate::nodes::declarations::structure::display_name(&decl.name),
                    detail: format!("({})", params.join(", ")),
                    kind,
                    range: Position::init(pos.start, end),
                    selection: pos,
                    children: Vec::new(),
                });
            }
            NodeContent::StructDecl(decl) => {
                let end = block_end(tokens, pos.start).unwrap_or(pos.end);
                let children = decl
                    .fields
                    .iter()
                    .map(|field| {
                        let mut buf = Vec::new();
                        let _ = field.field_type.format(&mut buf);
                        OutlineItem {
                            name: field.name.clone(),
                            detail: String::from_utf8_lossy(&buf).into_owned(),
                            kind: symbol_kind::FIELD,
                            range: field.position,
                            selection: field.position,
                            children: Vec::new(),
                        }
                    });
                let children = statics.drain(..).chain(children).collect();
                items.push(OutlineItem {
                    name: decl.name.clone(),
                    detail: "struct".to_string(),
                    kind: symbol_kind::STRUCT,
                    range: Position::init(pos.start, end),
                    selection: pos,
                    children,
                });
            }
            NodeContent::EnumDecl(decl) => {
                let end = block_end(tokens, pos.start).unwrap_or(pos.end);
                let children = decl
                    .members
                    .iter()
                    .map(|member| OutlineItem {
                        name: member.name.clone(),
                        detail: String::new(),
                        kind: symbol_kind::ENUM_MEMBER,
                        range: member.position,
                        selection: member.position,
                        children: Vec::new(),
                    })
                    .collect();
                items.push(OutlineItem {
                    name: decl.name.clone(),
                    detail: "enum".to_string(),
                    kind: symbol_kind::ENUM,
                    range: Position::init(pos.start, end),
                    selection: pos,
                    children,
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

    #[test]
    fn lsp_enumerations() {
        let mut server = LspServer::new();
        let code = "enum Color { Blue, Red = 3 }\nentry init {\n    const c = Color.\n    APICA::Key.\n}\n";
        server.analyze_document("file:///n.apc", code.to_string());
        let at = |line: u32, character: u32| {
            format!(
                r#"{{"textDocument":{{"uri":"file:///n.apc"}},"position":{{"line":{line},"character":{character}}}}}"#
            )
        };
        let members = server.handle_completion(&at(2, 20));
        assert!(members.contains(r#""label":"Red""#) && !members.contains(r#""label":"length""#), "{members}");
        let keys = server.handle_completion(&at(3, 15));
        assert!(keys.contains(r#""label":"Space""#), "{keys}");

        let hover = server.handle_hover(&at(0, 6)).unwrap();
        assert!(hover.contains("Red = 3"), "{hover}");
        let symbols = compute_document_symbols(&server.documents, &at(0, 0)).unwrap();
        assert!(symbols.contains(r#""name":"Color""#), "{symbols}");

        let code = "entry init {\n    APICA::HourFormat.\n    APICA::SetSystemHourFormat()\n}\n";
        server.analyze_document("file:///n.apc", code.to_string());
        let formats = server.handle_completion(&at(1, 22));
        assert!(formats.contains(r#""label":"H12""#) && formats.contains(r#""label":"H24""#), "{formats}");
        let hover = server.handle_hover(&at(1, 12)).unwrap();
        assert!(hover.contains("H24 = 24"), "{hover}");
        let sig = compute_signature_help(&server.documents, &at(2, 31)).unwrap();
        assert!(sig.contains("hour_format: enum<APICA::HourFormat>!"), "{sig}");

        // Numeric builtins take and return a `number`; constants show their value.
        let code = "entry init {\n    APICA::Clamp()\n    APICA::LognInfo(APICA::PI)\n}\n";
        server.analyze_document("file:///n.apc", code.to_string());
        let sig = compute_signature_help(&server.documents, &at(1, 17)).unwrap();
        assert!(sig.contains("APICA::Clamp(value: number!, min: number!, max: number!): number!"), "{sig}");
        let hover = server.handle_hover(&at(2, 28)).unwrap();
        assert!(hover.contains("const APICA::PI: float! = 3.14159"), "{hover}");
    }

    #[test]
    fn lsp_structures() {
        let mut server = LspServer::new();
        let code = "struct Point {\n    public var x: int! = 0\n    private var y: int! = 0\n    constructor() {}\n    public func sum(): int! { return this.x + this. }\n}\nentry init {\n    const p = Point()\n    APICA::LognInfo(p.)\n}\n";
        server.analyze_document("file:///s.apc", code.to_string());
        let at = |line: u32, character: u32| {
            format!(
                r#"{{"textDocument":{{"uri":"file:///s.apc"}},"position":{{"line":{line},"character":{character}}}}}"#
            )
        };
        let outside = server.handle_completion(&at(8, 22));
        assert!(outside.contains(r#""label":"x""#) && outside.contains(r#""label":"sum""#), "{outside}");
        assert!(!outside.contains(r#""label":"y""#), "{outside}");
        let general = server.handle_completion(&at(7, 4));
        assert!(!general.contains("Point@"), "{general}");
        let inside = server.handle_completion(&at(4, 51));
        assert!(inside.contains(r#""label":"y""#), "{inside}");

        let hover = server.handle_hover(&at(0, 8)).unwrap();
        assert!(hover.contains("private var y: int!") && hover.contains("public func sum(): int!"), "{hover}");
        let symbols = compute_document_symbols(&server.documents, &at(0, 0)).unwrap();
        assert!(symbols.contains(r#""name":"Point""#) && symbols.contains(r#""name":"Point.sum""#), "{symbols}");
    }

    #[test]
    fn lsp_static_members() {
        let mut server = LspServer::new();
        let code = "struct Enemy {\n    /// The most life.\n    public static const MAX: int! = 3\n    private static var log: int! = 0\n    public constructor() { Enemy.log++ }\n    public static func spawn(count: int!): int! { return Enemy.log * count }\n}\nentry init {\n    APICA::LognInfo(Enemy.MAX, Enemy.spawn(2))\n}\n";
        server.analyze_document("file:///s.apc", code.to_string());
        let at = |line: u32, character: u32| {
            format!(
                r#"{{"textDocument":{{"uri":"file:///s.apc"}},"position":{{"line":{line},"character":{character}}}}}"#
            )
        };
        let outside = server.handle_completion(&at(8, 26));
        assert!(outside.contains(r#""label":"MAX""#) && outside.contains(r#""label":"spawn""#), "{outside}");
        assert!(outside.contains("The most life.") && !outside.contains(r#""label":"log""#), "{outside}");
        assert!(server.handle_completion(&at(5, 63)).contains(r#""label":"log""#));
        assert!(!server.handle_completion(&at(8, 4)).contains("Enemy@"));

        let hover = server.handle_hover(&at(8, 27)).unwrap();
        assert!(hover.contains("static const Enemy.MAX: int! = 3") && hover.contains("The most life."), "{hover}");
        let hover = server.handle_hover(&at(8, 33)).unwrap();
        assert!(hover.contains("public static const MAX: int!") && hover.contains("public static func spawn(count: int!): int!"), "{hover}");
        let signature = compute_signature_help(&server.documents, &at(8, 43)).unwrap();
        assert!(signature.contains("Enemy.spawn(count: int!): int!"), "{signature}");
        let symbols = compute_document_symbols(&server.documents, &at(0, 0)).unwrap();
        assert!(symbols.contains(r#""name":"MAX""#) && symbols.contains(r#""name":"Enemy.spawn""#), "{symbols}");
        // The declaration and the two uses.
        let references = compute_references(&server.documents, &at(3, 24)).unwrap_or_default();
        assert_eq!(references.matches("\"range\"").count(), 3, "{references}");

        let tokens = decoded_semantic_tokens(&server, "file:///s.apc", code);
        let kind_of = |line: u32, column: u32| tokens.iter().find(|t| t.0 == line && t.1 == column).map(|t| (t.2.as_str(), t.3));
        assert_eq!(kind_of(8, 20), Some(("Enemy", 0)));
        assert_eq!(kind_of(8, 26), Some(("MAX", 6)));
        assert_eq!(kind_of(8, 37), Some(("spawn", 1)));
        assert_eq!(kind_of(2, 4).or(kind_of(2, 11)), None);
    }

    /// Decodes `textDocument/semanticTokens/full` into `(line, column, text, type, modifiers)`.
    fn decoded_semantic_tokens(server: &LspServer, uri: &str, code: &str) -> Vec<(u32, u32, String, u32, u32)> {
        let out = server.handle_semantic_tokens(&format!(r#"{{"textDocument":{{"uri":"{uri}"}}}}"#));
        let inner = out.trim_start_matches(r#"{"data":["#).trim_end_matches("]}");
        let numbers: Vec<u32> = inner.split(',').filter(|n| !n.is_empty()).map(|n| n.parse().unwrap()).collect();
        let lines: Vec<&str> = code.lines().collect();
        let (mut line, mut column) = (0, 0);
        numbers
            .chunks(5)
            .map(|t| {
                if t[0] > 0 {
                    line += t[0];
                    column = t[1];
                } else {
                    column += t[1];
                }
                let text = lines[line as usize].chars().skip(column as usize).take(t[2] as usize).collect();
                (line, column, text, t[3], t[4])
            })
            .collect()
    }

    #[test]
    fn lsp_structures_semantic_tokens() {
        let mut server = LspServer::new();
        let code = "enum Kind { Flat }\nstruct Point {\n    public var x: int! = 0\n    private const k: enum<Kind>\n    constructor() { this.k = Kind.Flat }\n    public func sum(): int! { return this.x }\n}\nentry init {\n    const p: struct<Point>! = Point()\n    APICA::LognInfo(p.x, p.sum())\n}\n";
        server.analyze_document("file:///t.apc", code.to_string());
        let tokens = decoded_semantic_tokens(&server, "file:///t.apc", code);
        let kind_of = |line: u32, column: u32| {
            tokens
                .iter()
                .find(|t| t.0 == line && t.1 == column)
                .map(|t| (t.2.as_str(), t.3, t.4))
                .unwrap_or_else(|| panic!("no token at {line}:{column} in {tokens:?}"))
        };
        // Legend: type 0, function 1, property 6 / readonly 1, declaration 2, defaultLibrary 4.
        // Keywords are left to the grammar, like `var` and `func`.
        for (line, column) in [(0, 0), (1, 0), (2, 4), (3, 4), (4, 4), (4, 20), (5, 4)] {
            assert!(!tokens.iter().any(|t| t.0 == line && t.1 == column), "keyword token at {line}:{column}");
        }
        assert_eq!(kind_of(0, 5), ("Kind", 0, 2));
        assert_eq!(kind_of(0, 12), ("Flat", 6, 3));
        assert_eq!(kind_of(1, 7), ("Point", 0, 2));
        assert_eq!(kind_of(2, 15), ("x", 6, 2));
        assert_eq!(kind_of(3, 18), ("k", 6, 3));
        assert_eq!(kind_of(3, 21), ("enum", 0, 4));
        assert_eq!(kind_of(4, 25), ("k", 6, 1));
        assert_eq!(kind_of(4, 29), ("Kind", 0, 0));
        assert_eq!(kind_of(4, 34), ("Flat", 6, 1));
        assert_eq!(kind_of(5, 16), ("sum", 1, 2));
        assert_eq!(kind_of(8, 13), ("struct", 0, 4));
        assert_eq!(kind_of(8, 20), ("Point", 0, 0));
        assert_eq!(kind_of(8, 30), ("Point", 0, 0));
        assert_eq!(kind_of(9, 22), ("x", 6, 0));
        assert_eq!(kind_of(9, 27), ("sum", 1, 0));
    }

    #[test]
    fn lsp_fades_the_code_that_never_runs() {
        let mut server = LspServer::new();
        let code = "entry init {\n    if (false) {\n        APICA::LognInfo(1)\n    }\n    return\n    APICA::LognInfo(2)\n}\n";
        server.analyze_document("file:///a.apc", code.to_string());
        let published = position::build_diagnostics_json("file:///a.apc", &server.documents["file:///a.apc"]);
        let hint = |start: &str, end: &str| {
            let hint = format!(
                r#"{{"range":{{"start":{start},"end":{end}}},"severity":4,"source":"apic","message":"This code never runs","tags":[1]}}"#
            );
            assert!(published.contains(&hint), "{hint}\n{published}");
        };
        hint(r#"{"line":1,"character":15}"#, r#"{"line":3,"character":5}"#);
        hint(r#"{"line":5,"character":4}"#, r#"{"line":5,"character":22}"#);
    }

    #[test]
    fn lsp_imports_completion_and_diagnostics() {
        let root = crate::core::program::tests::temp_project(
            "lsp",
            &[
                ("src/lib.apc", "export func cos(x: float!): float! { return x }\nexport const PI: float! = 3.0\nfunc hidden() {}\n"),
                ("src/broken.apc", "export const X: int! = \"no\"\n"),
            ],
        );
        let mut server = LspServer::new();
        server.project_root = Some(root.clone());
        let uri = format!("file://{}", root.join("src/main.apc").display());
        let code = "import (\n    \"src/lib.apc\" as MathUtils,\n    \"src/broken.apc\" as Broken,\n)\nentry init {\n    const c = MathUtils::\n}\n";
        server.analyze_document(&uri, code.to_string());
        let at = |line: u32, character: u32| {
            format!(
                r#"{{"textDocument":{{"uri":"{uri}"}},"position":{{"line":{line},"character":{character}}}}}"#
            )
        };
        let items = server.handle_completion(&at(5, 25));
        assert!(items.contains(r#""label":"cos""#) && items.contains(r#""label":"PI""#), "{items}");
        assert!(!items.contains(r#""label":"hidden""#) && !items.contains(r#""label":"LogInfo""#), "{items}");

        let diagnostics: Vec<&str> = server.documents[&uri].diagnostics.iter().map(|d| d.message.as_str()).collect();
        assert!(diagnostics.contains(&"`src/broken.apc` contains errors"), "{diagnostics:?}");
        assert!(!diagnostics.iter().any(|d| d.contains("lib.apc")), "{diagnostics:?}");

        let hover = server.handle_hover(&at(1, 26)).unwrap();
        assert!(hover.contains("import \\\"src/lib.apc\\\" as MathUtils"), "{hover}");
        let _ = std::fs::remove_dir_all(root);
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
    fn lsp_documentation_comments() {
        let lib = "/// Cosine.\n/// @param x In radians.\nexport func cos(x: float!): float! { return x }\n";
        let root = crate::core::program::tests::temp_project("lsp-doc", &[("src/lib.apc", lib)]);
        let mut server = LspServer::new();
        server.project_root = Some(root.clone());
        let uri = format!("file://{}", root.join("src/main.apc").display());
        let code = "import \"src/lib.apc\" as Lib\n\
            /**\n * @brief Adds numbers.\n * @param a The first.\n * @param[in] \n * \\\n */\n\
            func add(a: int!, b: int! = 2): int! { return a + b }\n\
            struct Point {\n    public var x: int! = 0 ///< Across.\n}\n\
            entry init {\n    const p = Point()\n    const l = Lib::cos(1.0)\n    const s = add(1, 2)\n    p.x\n}\n\
            // an @ordinary comment\n";
        server.analyze_document(&uri, code.to_string());
        let at = |line: u32, character: u32| {
            format!(
                r#"{{"textDocument":{{"uri":"{uri}"}},"position":{{"line":{line},"character":{character}}}}}"#
            )
        };

        let hover = server.handle_hover(&at(14, 15)).unwrap();
        assert!(hover.contains("Adds numbers.") && hover.contains("- `a` — The first."), "{hover}");
        let hover = server.handle_hover(&at(7, 46)).unwrap();
        assert!(hover.contains("(parameter) a") && hover.contains("The first."), "{hover}");
        let hover = server.handle_hover(&at(13, 20)).unwrap();
        assert!(hover.contains("Cosine.") && hover.contains("In radians."), "{hover}");
        let hover = server.handle_hover(&at(9, 15)).unwrap();
        assert!(hover.contains("Across."), "{hover}");

        let signature = compute_signature_help(&server.documents, &at(14, 18)).unwrap();
        assert!(signature.contains(r#""label":[4,11],"documentation":{"kind":"markdown","value":"The first."}"#), "{signature}");
        assert!(signature.contains("Adds numbers.") && !signature.contains("**Parameters**"), "{signature}");

        assert!(server.handle_completion(&at(13, 19)).contains("Cosine."));
        assert!(server.handle_completion(&at(15, 6)).contains("Across."));

        // Inside the comments.
        let commands = server.handle_completion(&at(2, 4));
        assert!(commands.contains(r#""label":"param""#) && !commands.contains(r#""label":"while""#), "{commands}");
        assert!(commands.contains(r#""insertText":"code\n* ${0}\n* @endcode""#), "{commands}");
        let commands = server.handle_completion(&at(5, 4));
        assert!(commands.contains(r#""insertText":"code\n* ${0}\n* \\\\endcode""#), "{commands}");
        let params = server.handle_completion(&at(4, 14));
        assert!(params.contains(r#""label":"a""#) && params.contains(r#""label":"b""#), "{params}");
        assert_eq!(server.handle_completion(&at(17, 7)), "[]", "an ordinary comment");
        assert_eq!(server.handle_completion(&at(2, 12)), "[]", "text");
        let _ = std::fs::remove_dir_all(root);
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
        assert!(pkg.contains(r#""label":"LogInfo""#) && pkg.contains(r#""label":"Key""#));
        assert!(pkg.contains(r#""label":"HourFormat""#));
        assert!(pkg.contains(r#""label":"MouseButton""#) && pkg.contains(r#""label":"RandomInt""#));
        assert!(pkg.contains(r#""label":"PI""#) && pkg.contains(r#""label":"TAU""#));
        assert!(!pkg.contains(r#""label":"while""#));

        let method = server.handle_completion(&at(3, 6));
        assert!(method.contains(r#""label":"length""#));
        assert!(method.contains(r#""label":"split""#) && method.contains("(separator): list!"), "{method}");
        assert!(!method.contains(r#""label":"LogInfo""#));

        // Builtin methods show their parameters.
        let code = "entry init {\n    const s = \"a,b\"\n    s.replace()\n}\n";
        server.analyze_document("file:///c.apc", code.to_string());
        let sig = compute_signature_help(&server.documents, &at(2, 14)).unwrap();
        assert!(sig.contains(".replace(from, to): string!"), "{sig}");
        let hover = server.handle_hover(&at(2, 8)).unwrap();
        assert!(hover.contains("method .replace(from, to): string!"), "{hover}");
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

