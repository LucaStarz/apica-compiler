mod builtins;
mod emission;
mod language;
mod lints;
mod types;

use crate::core::analyzer::Analyzer;
use crate::core::emitter::Emitter;
use crate::core::syntax::parser::Parser;
use crate::utils::context::Context;
use crate::utils::diagnostic::Severity;

fn analyzer_errors(body: &str) -> Vec<String> {
    let code = format!(
        "specs {{ id: \"a\", title: \"a\", version: \"1\" }}\n{body}\nentry update {{}}\nentry quit {{}}\n"
    );
    let mut context = Context::init(code);
    let mut root = {
        let mut parser = Parser::init(&mut context);
        parser.parse()
    };
    Analyzer::init(&mut context).analyze_root(&mut root).unwrap();
    context
        .diagnostic_bag
        .diagnostics
        .iter()
        .filter(|d| d.severity == Severity::Error)
        .map(|d| d.message.clone())
        .collect()
}

/// Errors of a program whose `specs` block holds `specs` besides the required ones.
fn errors_with_specs(specs: &str) -> Vec<String> {
    let code = format!(
        "specs {{ id: \"a\", title: \"a\", version: \"1\", {specs} }}\nentry init {{}}\nentry update {{}}\nentry quit {{}}\n"
    );
    let mut context = Context::init(code);
    let mut root = {
        let mut parser = Parser::init(&mut context);
        parser.parse()
    };
    Analyzer::init(&mut context).analyze_root(&mut root).unwrap();
    context
        .diagnostic_bag
        .diagnostics
        .iter()
        .filter(|d| d.severity == Severity::Error)
        .map(|d| d.message.clone())
        .collect()
}

/// Errors and warnings of a program, `E:` and `W:` before their messages. Those about unused
/// names are left out.
fn diagnostics(code: &str) -> Vec<String> {
    let mut context = Context::init(code.to_string());
    let mut root = Parser::init(&mut context).parse();
    let mut analyzer = Analyzer::init(&mut context);
    analyzer.require_program_structure = false;
    analyzer.analyze_root(&mut root).unwrap();
    let name = |severity| if severity == Severity::Error { "E" } else { "W" };
    let messages = context.diagnostic_bag.diagnostics.iter().filter(|d| !d.message.starts_with("Unused"));
    messages.map(|d| format!("{}: {}", name(d.severity), d.message)).collect()
}

fn assert_diagnostics(code: &str, expected: &[&str]) {
    let found = diagnostics(code);
    assert!(
        found.len() == expected.len()
            && found.iter().zip(expected).all(|(f, e)| f[..2] == e[..2] && f.contains(e[2..].trim())),
        "{code}\n{found:#?}"
    );
}

fn program(functions: &str, body: &str) -> Vec<u8> {
    compile(&format!(
        "specs {{ id: \"a\", title: \"a\", version: \"1\" }}\n{functions}\nentry init {{\n{body}\n}}\nentry update {{}}\nentry quit {{}}\n"
    ))
}

fn analyzer_warnings(code: &str) -> Vec<String> {
    let mut context = Context::init(code.to_string());
    let mut root = Parser::init(&mut context).parse();
    let mut analyzer = Analyzer::init(&mut context);
    analyzer.require_program_structure = false;
    analyzer.analyze_root(&mut root).unwrap();
    context.diagnostic_bag.diagnostics.iter().map(|d| d.message.clone()).collect()
}

fn compile(code: &str) -> Vec<u8> {
    let mut context = Context::init(code);
    let mut root = Parser::init(&mut context).parse();
    Analyzer::init(&mut context).analyze_root(&mut root).unwrap();
    let mut emitter = Emitter::init();
    emitter.emit_root(&root).unwrap();
    emitter.buffer
}

/// Whether one of the warnings of `code` contains `part`.
fn warns(code: &str, part: &str) -> bool {
    analyzer_warnings(code).iter().any(|w| w.contains(part))
}

/// Bytecode of a program, and the emitter that wrote it; `release` as with `--release`.
fn compile_with(code: &str, release: bool) -> (Vec<u8>, usize) {
    let mut context = Context::init(code);
    let mut root = Parser::init(&mut context).parse();
    let mut analyzer = Analyzer::init(&mut context);
    analyzer.release = release;
    analyzer.analyze_root(&mut root).unwrap();
    let mut emitter = Emitter::init();
    emitter.emit_root(&root).unwrap();
    (emitter.buffer, emitter.threaded_jumps)
}
