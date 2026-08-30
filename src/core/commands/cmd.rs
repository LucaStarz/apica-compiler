use crate::core::analyzer::extract::analyze_and_extract;
use crate::core::commands::lsp::{lsp_initialize, lsp_mainloop};
use crate::core::compiler_context::CompilerContext;
use crate::core::emitter::Emitter;
use crate::core::optimizer::Optimizer;
use crate::core::parser::Parser;
use crate::nodes::node::NodeTrait;
use crate::utils::diag::{Diagnostic, DiagnosticKind};
use crate::utils::options::ApicOptionKind;
use crate::utils::position::Position;
use crate::utils::constants::{constants, errors};
use lsp_server::Connection;
use std::fs;
use std::io::Write;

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

    // Analyze the node tree
    analyze_and_extract(&mut root, context);
    
    // Optimize the node tree
    {
        let mut optimizer = Optimizer::new(context);
        root.optimize(&mut optimizer, Position::new());
    }

    // Show nodes
    if !context.diagnostic_bag.has_errors() {
        if let Some(_) = context.options.option(ApicOptionKind::ShowNodes) {
            let mut indent = String::new();
            root.show(&mut indent, '\n');
            println!();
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
    if context.diagnostic_bag.has_errors() {
        let mut emitter = Emitter::mock();
        root.emit_root(&mut emitter, context);
    } else {
        let output_path = if let Some(path) = context.options.option(ApicOptionKind::OutputPath) {
            path.to_string()
        } else {
            "out.apb".into()
        };

        let mut emitter = Emitter::new(context, output_path);
        root.emit_root(&mut emitter, context);
        emitter.process_result(context);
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