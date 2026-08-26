use std::default::Default;
use std::fs;
use std::io::Write;
use lsp_server::{Connection, Message, Notification, Request, Response, ResponseError};
use lsp_types::{ServerCapabilities, TextDocumentSyncCapability, TextDocumentSyncKind, Uri};
use crate::core::analyzer::analyze_node_tree;
use crate::core::compiler_context::CompilerContext;
use crate::core::emitter::Emitter;
use crate::core::optimizer::Optimizer;
use crate::core::parser::Parser;
use crate::nodes::node::NodeTrait;
use crate::utils::{constants, errors};
use crate::utils::diag::{Diagnostic, DiagnosticKind};
use crate::utils::options::ApicOptionKind;
use crate::utils::position::Position;

fn create_dir(path: &str, error: &str) -> bool {
    let exists = fs::exists(path);
    let result = match exists {
        Ok(exists) => if !exists {
            match fs::create_dir(path) {
                Ok(_) => true,
                Err(_) => false,
            }
        } else {
            true
        },

        Err(_) => false,
    };

    if !result {
        println!("\x1b[31m{}\x1b[0m", error);
    }

    result
}

pub fn init_apica_workdir() -> bool {
    if !create_dir("assets", errors::INT_ERROR_ASSETS_DIRECTORY) { return false; }
    if !create_dir("src", errors::INT_ERROR_SOURCES_DIRECTORY) { return false; }

    if let Ok(main_exists) = fs::exists("src/main.apc") && main_exists {

    } else {
        let mut main_file = match fs::File::create("src/main.apc") {
            Ok(file) => file,
            Err(_) => {
                println!("\x1b[31m{}\x1b[0m", errors::INT_ERROR_MAIN_FILE);
                return false;
            }
        };

        if let Err(_) = main_file.write_all(constants::APICA_MAIN_FILE_CONTENT.as_bytes()) {
            println!("\x1b[31m{}\x1b[0m", errors::INT_ERROR_MAIN_FILE);
            return false;
        }
    }

    println!("\x1b[32mapic : workdir initialized successfully!\x1b[0m");
    true
}

pub fn build_bytecode_file(context: &mut CompilerContext) -> bool {
    let filepath = match context.options.option(ApicOptionKind::SourcePath) {
        Some(path) => path,
        None => {
            println!("\x1b[31m{}\x1b[0m", errors::BLD_ERROR_NO_SOURCE);
            return false;
        }
    };

    let content = match fs::read_to_string(filepath) {
        Ok(content) => content,
        Err(err) => {
            println!("\x1b[31m{}: `{}` ({})\x1b[0m", errors::BLD_ERROR_READ_SOURCE, filepath, err);
            return false;
        }
    };

    // Create the node tree
    context.push_source(content);
    let mut root = {
        let mut parser = Parser::new(context);
        parser.parse()
    };

    // Optimize the node tree
    {
        let mut optimizer = Optimizer::new(context);
        root.optimize(&mut optimizer, Position::new());
    }

    // Analyze the node tree
    {
        analyze_node_tree(&mut root, context);
    }

    // Show nodes
    if !context.diagnostic_bag.has_errors() {
        if let Some(_) = context.options.option(ApicOptionKind::ShowNodes) {
            let mut indent = String::new();
            root.show(&mut indent, '\n');
        }
    }

    // Check if warnings as considered as errors
    if let Some(_) = context.options.option(ApicOptionKind::WarningsAsErrors) && context.diagnostic_bag.has_warnings() {
        context.diagnostic_bag.add(Diagnostic::simple_message(
            DiagnosticKind::Error,
            "apic error : warnings are considered as errors".into(),
        ));
    }

    // Emit the node tree
    {
        let output_path = if let Some(path) = context.options.option(ApicOptionKind::OutputPath) {
            path.to_string()
        } else {
            "out.apb".into()
        };

        let mut emitter = Emitter::new(context, output_path);
        root.emit_root(&mut emitter);
        emitter.process_result();
    }

    context.diagnostic_bag.show_all(&context.source);
    true
}

pub fn lsp_entrypoint() {
    let (connection, io_threads) = Connection::stdio();


    if connection.initialize(serde_json::to_value(lsp_initialize()).unwrap_or(serde_json::Value::Null)).is_err() {
        eprintln!("[apic-lsp]: Failed to initialize lsp connection");
    }

    lsp_mainloop(connection);
    io_threads.join().unwrap_or(());
}

fn lsp_initialize() -> ServerCapabilities {
    ServerCapabilities {
        text_document_sync: Some(
            TextDocumentSyncCapability::Kind(
                TextDocumentSyncKind::FULL
            )
        ),
        ..ServerCapabilities::default()
    }
}

fn lsp_mainloop(connection: Connection) {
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
            }
        },

        "exit" => std::process::exit(0),
        _ => {}
    }
}

fn lsp_request(connection: &Connection, request: Request) {
    match request.method.as_str() {
        _ => {
            let response = Response {
                id: request.id,
                response_result: Err(ResponseError {
                    code: -32601,
                    message: format!("Unknown method: {}", request.method),
                    data: None
                })
            };

            connection.sender.send(Message::Response(response)).unwrap_or(());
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