//! The language server: reads the messages of the editor and answers them.

use std::io;
use std::collections::HashMap;
use std::io::{BufReader, Write};
use std::path::{Path, PathBuf};
use apica_common::utils::InternalError;
use crate::core::docs::model::markdown_by_item;
use crate::core::lsp::json::{escape_json, extract_json_raw_field, extract_json_string};
use crate::core::lsp::navigation::{
    compute_definition, compute_document_highlight, compute_document_symbols,
    compute_prepare_rename, compute_references, compute_rename,
};
use crate::core::lsp::position::build_diagnostics_json;
use crate::core::lsp::providers::{
    compute_completion, compute_hover, compute_semantic_tokens, compute_signature_help,
};
use crate::core::lsp::transport::{
    read_rpc_message, send_rpc_error, send_rpc_raw, send_rpc_response,
};
use crate::core::program::{Program, ProgramAnalysis};
use crate::core::syntax::lexer::Lexer;
use crate::utils::context::Context;
use crate::utils::position::Position;
use crate::utils::token::TokenKind;
use super::document::DocumentState;
use super::outline::build_outline;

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
