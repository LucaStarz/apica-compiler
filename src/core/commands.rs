use crate::core::analyzer::Analyzer;
use crate::core::emitter::Emitter;
use crate::core::parser::Parser;
use crate::utils::constants::cmd;
use crate::utils::context::Context;
use crate::utils::diagnostic::Severity;
use crate::utils::options::{ApicOptionKind, ApicOptions};
use apica_common::utils::InternalError;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::Path;
use apica_common::constants::files::{DEFAULT_MAIN_FILE_PATH, DEFAULT_OUTPUT_PATH};

fn create_directory(directory: &Path, stderr: &mut dyn Write) -> Result<bool, InternalError> {
    if let Err(err) = fs::create_dir_all(directory) {
        writeln!(
            stderr,
            "\x1b[31merror: Failed to create `{}` directory: {err}\x1b[0m",
            directory.display()
        )
            .map_err(|_| InternalError::WriteFailed)?;
        return Ok(false);
    }
    Ok(true)
}

fn write_file_if_missing(
    path: &Path,
    content: &str,
    stderr: &mut dyn Write,
) -> Result<bool, InternalError> {
    match OpenOptions::new().write(true).create_new(true).open(path) {
        Ok(mut file) => {
            if let Err(err) = file.write_all(content.as_bytes()) {
                writeln!(
                    stderr,
                    "\x1b[31merror: Failed to write into file `{}`: {err}\x1b[0m",
                    path.display()
                )
                    .map_err(|_| InternalError::WriteFailed)?;
                return Ok(false);
            }
            Ok(true)
        }
        Err(err) if err.kind() == std::io::ErrorKind::AlreadyExists => Ok(true),
        Err(err) => {
            writeln!(
                stderr,
                "\x1b[31merror: Failed to create file `{}`: {err}\x1b[0m",
                path.display()
            )
                .map_err(|_| InternalError::WriteFailed)?;
            Ok(false)
        }
    }
}

pub fn init_apica_workdir(
    stdout: &mut dyn Write,
    stderr: &mut dyn Write,
) -> Result<bool, InternalError> {
    if !create_directory(Path::new("src"), stderr)? {
        return Ok(false);
    }
    if !create_directory(Path::new("assets"), stderr)? {
        return Ok(false);
    }
    if !write_file_if_missing(
        Path::new("src/main.apc"),
        cmd::APIC_MAIN_SOURCE_FILE,
        stderr,
    )? {
        return Ok(false);
    }

    writeln!(stdout, "\x1b[32mapica workspace initialized successfully\x1b[0m")
        .map_err(|_| InternalError::WriteFailed)?;
    Ok(true)
}

pub fn build_bytecode_file(
    options: ApicOptions,
    stdout: &mut dyn Write,
    stderr: &mut dyn Write,
) -> Result<bool, InternalError> {
    let source_path = options
        .option(ApicOptionKind::SourcePath)
        .unwrap_or(DEFAULT_MAIN_FILE_PATH)
        .to_string();

    let code = match fs::read_to_string(&source_path) {
        Ok(c) => c,
        Err(err) => {
            writeln!(
                stderr,
                "\x1b[31merror: Failed to read file `{source_path}`: {err}\x1b[0m"
            )
                .map_err(|_| InternalError::WriteFailed)?;
            return Ok(false);
        }
    };

    let mut context = Context::init(code);
    let mut root = {
        let mut parser = Parser::init(&mut context);
        parser.parse()
    };

    {
        let mut analyzer = Analyzer::init(&mut context);
        analyzer.analyze_root(&mut root)?;
    }

    if options.has(ApicOptionKind::ShowNodes) {
        root.show("", stdout)?;
        writeln!(stdout).map_err(|_| InternalError::WriteFailed)?;
        stdout.flush().map_err(|_| InternalError::WriteFailed)?;
    }

    if options.has(ApicOptionKind::WarningsAsErrors) && context.diagnostic_bag.warning_count > 0 {
        for diag in &mut context.diagnostic_bag.diagnostics {
            if diag.severity == Severity::Warning {
                diag.severity = Severity::Error;
            }
        }
        
        context.diagnostic_bag.error_count += context.diagnostic_bag.warning_count;
        context.diagnostic_bag.warning_count = 0;
    }

    let has_errors = context.diagnostic_bag.error_count > 0;

    if !has_errors {
        let output_path_str = options
            .option(ApicOptionKind::OutputPath)
            .unwrap_or(DEFAULT_OUTPUT_PATH);
        let output_path = Path::new(output_path_str);

        if let Some(parent_dir) = output_path.parent() {
            if !parent_dir.as_os_str().is_empty() && !create_directory(parent_dir, stderr)? {
                return Ok(false);
            }
        }

        let mut emitter = Emitter::init();
        emitter.emit_root(&root)?;

        if let Err(err) = fs::write(output_path, &emitter.buffer) {
            writeln!(
                stderr,
                "\x1b[31merror: Failed to write output file `{output_path_str}`: {err}\x1b[0m"
            )
                .map_err(|_| InternalError::WriteFailed)?;
            return Ok(false);
        }
    }

    if !context.diagnostic_bag.diagnostics.is_empty() {
        context
            .diagnostic_bag
            .show_all(&context.source, stderr)?;
    }

    Ok(!has_errors)
}

pub fn lsp_entrypoint() -> Result<(), InternalError> {
    let mut server = crate::core::lsp::LspServer::new();
    server.run()
}

#[cfg(test)]
mod tests {
    use super::*;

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

    #[test]
    fn throw_accepts_only_errors() {
        assert!(analyzer_errors("entry init { throw error(\"MyError\", \"details\") }").is_empty());
        assert!(analyzer_errors("entry init { throw error(\"MyError\") }").is_empty());

        for bad in ["\"text\"", "42", "null", "[1]"] {
            let errors = analyzer_errors(&format!("entry init {{ throw {bad} }}"));
            assert!(
                errors.iter().any(|e| e.starts_with("`throw` expects an <error>")),
                "throw {bad}: {errors:?}"
            );
        }
    }

    #[test]
    fn error_constructor_checks_arguments() {
        let check = |args: &str| analyzer_errors(&format!("entry init {{ const e = error({args})\nthrow e }}"));
        assert!(check("\"A\", null").is_empty());
        assert!(check("name: \"A\", details: \"d\"").is_empty());
        assert!(!check("").is_empty(), "missing name");
        assert!(!check("1").is_empty(), "name must be a string");
        assert!(!check("null").is_empty(), "name must not be null");
        assert!(!check("\"A\", \"b\", \"c\"").is_empty(), "too many arguments");

        let reserved = analyzer_errors("func error(): int! { return 1 }\nentry init {}");
        assert!(reserved.iter().any(|e| e.contains("builtin type name")), "{reserved:?}");
    }

    #[test]
    fn literal_casts_are_checked_at_compile_time() {
        assert!(analyzer_errors("entry init { APICA::LognInfo(3.9 as int, 'A' as uint!, 1 as string) }").is_empty());
        let errors = analyzer_errors("entry init { APICA::LognInfo(\"12\" as int) }");
        assert!(errors.iter().any(|e| e == "Cannot convert `12` to <int>"), "{errors:?}");
    }

    fn compile(code: &str) -> Vec<u8> {
        let mut context = Context::init(code);
        let mut root = Parser::init(&mut context).parse();
        Analyzer::init(&mut context).analyze_root(&mut root).unwrap();
        let mut emitter = Emitter::init();
        emitter.emit_root(&root).unwrap();
        emitter.buffer
    }

    #[test]
    fn calls_use_the_index_of_emitted_functions() {
        // `unused` is not emitted, so `used` is the first function the VM sees.
        let code = "specs { id: \"a\", title: \"a\", version: \"1\" }\nfunc unused(): int! { return 1 }\nfunc used(): int! { return 2 }\nentry init { APICA::LognInfo(used()) }\nentry update {}\nentry quit {}\n";
        let bytecode = compile(code);
        let call = apica_common::bytecodes::ApicaBytecode::Call as u8;
        let pos = bytecode.iter().position(|&b| b == call).expect("a Call opcode");
        assert_eq!(&bytecode[pos + 1..pos + 4], &[0, 0, 0], "Call must target function 0 with 0 args");
    }

    #[test]
    fn error_constructor_emits_build_error() {
        let code = "specs { id: \"a\", title: \"a\", version: \"1\" }\nentry init { throw error(\"E\", \"d\") }\nentry update {}\nentry quit {}\n";
        let mut context = Context::init(code);
        let mut root = Parser::init(&mut context).parse();
        Analyzer::init(&mut context).analyze_root(&mut root).unwrap();
        let mut emitter = Emitter::init();
        emitter.emit_root(&root).unwrap();
        let build_error = apica_common::bytecodes::ApicaBytecode::BuildError as u8;
        let throw = apica_common::bytecodes::ApicaBytecode::Throw as u8;
        assert!(
            emitter.buffer.windows(2).any(|w| w == [build_error, throw]),
            "expected BuildError followed by Throw"
        );
    }

    #[test]
    fn full_pipeline_compiles_valid_program_to_bytecode() {
        let code = r#"
specs {
    id: "com.apica.demo",
    title: "Demo",
    version: "0.1.0"
}

func add(a: int, b: int = 10): int {
    return a + b
}

entry init {
    const x = 2 + 3 * 4
    var y = add(x)
    APICA::LognInfo("Result:", y)
}

entry update {}
entry quit {}
"#;
        let mut context = Context::init(code);
        let mut root = {
            let mut parser = Parser::init(&mut context);
            parser.parse()
        };
        {
            let mut analyzer = Analyzer::init(&mut context);
            analyzer.analyze_root(&mut root).unwrap();
        }
        assert_eq!(context.diagnostic_bag.error_count, 0);

        let mut emitter = Emitter::init();
        emitter.emit_root(&root).unwrap();
        assert!(emitter.buffer.len() > 8);
        assert_eq!(*emitter.buffer.last().unwrap(), 0x00); // ApicaBytecode::Halt
    }
}