use lsp_server::{Connection, Message, Notification, Request, Response, ResponseError};
use lsp_types::{CompletionItem, CompletionItemKind, CompletionOptions, SaveOptions, ServerCapabilities, TextDocumentSyncCapability, TextDocumentSyncKind, TextDocumentSyncOptions, TextDocumentSyncSaveOptions, Uri};
use crate::core::analyzer::analyze_node_tree;
use crate::core::compiler_context::CompilerContext;
use crate::core::emitter::Emitter;
use crate::core::optimizer::Optimizer;
use crate::core::parser::Parser;
use crate::nodes::node::NodeTrait;
use crate::utils::position::Position;

pub fn lsp_initialize() -> ServerCapabilities {
    ServerCapabilities {
        text_document_sync: Some(TextDocumentSyncCapability::Options(
            TextDocumentSyncOptions {
                open_close: Some(true),
                change: Some(TextDocumentSyncKind::FULL),
                save: Some(TextDocumentSyncSaveOptions::SaveOptions(
                    SaveOptions {
                        include_text: Some(true),
                    }
                )),
                will_save: None,
                will_save_wait_until: None,
            }
        )),
        completion_provider: Some(CompletionOptions::default()),

        ..ServerCapabilities::default()
    }
}

pub fn lsp_mainloop(connection: Connection) {
    for message in &connection.receiver {
        match message {
            Message::Request(request) => lsp_request(&connection, request),
            Message::Notification(notification) => lsp_notification(&connection, notification),
            Message::Response(_) => {},
        }
    }
}

fn lsp_notification(connection: &Connection, notification: Notification) {
    match notification.method.as_str() {
        "textDocument/didOpen" => {
            eprintln!("[apic-lsp]: handling `didOpen`");
            let params: lsp_types::DidOpenTextDocumentParams = match serde_json::from_value(notification.params) {
                Ok(params) => params,
                Err(_) => {
                    eprintln!("[apic-lsp]: Failed to deserialize `didOpen` parameters");
                    return;
                },
            };

            let uri = params.text_document.uri;
            let text = params.text_document.text;
            lsp_analyze_code(connection, text, uri);
        },

        "textDocument/didSave" => {
            eprintln!("[apic-lsp]: handling `didSave`");
            let params: lsp_types::DidSaveTextDocumentParams = match serde_json::from_value(notification.params) {
                Ok(params) => params,
                Err(_) => {
                    eprintln!("[apic-lsp]: Failed to deserialize `didSave` parameters");
                    return;
                },
            };

            if let Some(text) = params.text {
                let uri = params.text_document.uri;
                lsp_analyze_code(connection, text, uri);
            } else {
                eprintln!("[apic-lsp]: Failed to get `didSave` code");
            }
        },

        "exit" => std::process::exit(0),
        _ => {}
    }
}

fn lsp_request(connection: &Connection, request: Request) {
    match request.method.as_str() {
        "textDocument/completion" => {
            let result = lsp_provide_completion();
            let response = Response {
                id: request.id,
                response_result: Ok(serde_json::to_value(&result).unwrap_or_default()),
            };

            if connection.sender.send(Message::Response(response)).is_err() {
                eprintln!("[apic-lsp]: Failed to send `completion` response");
            }
        },

        _ => {
            let response = Response {
                id: request.id,
                response_result: Err(ResponseError {
                    code: -32601,
                    message: format!("Unknown method: {}", request.method),
                    data: None
                })
            };

            if connection.sender.send(Message::Response(response)).is_err() {
                eprintln!("[apic-lsp]: Failed to send response for unknown request");
            }
        }
    }
}

fn lsp_analyze_code(connection: &Connection, text: String, uri: Uri) {
    // File context
    let mut context = CompilerContext::new();
    context.push_source(text);

    // Parse the file's code
    let mut root = {
        let mut parser = Parser::new(&mut context);
        parser.parse()
    };

    // Optimize the node tree
    {
        let mut optimizer = Optimizer::new(&mut context);
        root.optimize(&mut optimizer, Position::new());
    }

    // Analyze the node tree
    {
        analyze_node_tree(&mut root, &mut context);
    }

    // Check bytecode generation
    {
        let mut emitter = Emitter::mock(&mut context);
        root.emit_root(&mut emitter);
    }

    // Send diagnostics
    context.diagnostic_bag.lsp_flush(&context.source, uri, connection);
}

fn lsp_provide_completion() -> Vec<CompletionItem> {
    vec![
        "var", "const",
        "func", "lambda",

        "if", "else",

        "while", "for",

        "break", "continue", "return",

        "true", "false", "null",

        "entry", "specs",

        "global",

        "as", "typeof"
    ].into_iter().map(|keyword| CompletionItem {
        label: keyword.into(),
        kind: Some(CompletionItemKind::KEYWORD),
        ..CompletionItem::default()
    }).collect()
}