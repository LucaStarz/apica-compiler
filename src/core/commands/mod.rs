
use crate::core::docs::html;
use crate::core::docs::model::{Documentation, check_documentation};
use crate::core::program::Program;
use crate::utils::constants::cmd;
use crate::utils::options::{ApicOptionKind, ApicOptions};
use apica_common::bytecodes::format::compress;
use apica_common::utils::InternalError;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::Path;
use crate::core::distribuable;
use apica_common::constants::system::files::{
    DEFAULT_MAIN_FILE_PATH, DEFAULT_OUTPUT_PATH, DISTRIBUABLE_EXTENSION,
};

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

/// Loads the file given by `-i` and those it imports. `None` when it cannot be read.
fn load_program(options: &ApicOptions, stderr: &mut dyn Write) -> Result<Option<Program>, InternalError> {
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
            return Ok(None);
        }
    };

    // Import paths are relative to the project root: the directory the compiler runs from.
    let project_root = std::env::current_dir().unwrap_or_else(|_| Path::new(".").to_path_buf());
    Ok(Some(Program::load_with(
        Path::new(&source_path),
        code,
        &project_root,
        &|path| fs::read_to_string(path).ok(),
        options.has(ApicOptionKind::Release),
    )))
}

/// Shows the problems of every file, then their count.
fn show_diagnostics(program: &Program, stderr: &mut dyn Write) -> Result<(), InternalError> {
    let mut shown_any = false;
    for module in &program.modules {
        let bag = &module.context.diagnostic_bag;
        if bag.diagnostics.is_empty() {
            continue;
        }
        if shown_any {
            writeln!(stderr).map_err(|_| InternalError::WriteFailed)?;
        }
        if program.modules.len() > 1 {
            writeln!(stderr, "\x1b[1m--> {}\x1b[0m", module.display_path)
                .map_err(|_| InternalError::WriteFailed)?;
        }
        bag.show_diagnostics(&module.context.source, stderr)?;
        shown_any = true;
    }
    if shown_any {
        writeln!(
            stderr,
            "\n\x1b[4m{} errors, {} warnings\x1b[0m",
            program.error_count(),
            program.warning_count()
        )
            .map_err(|_| InternalError::WriteFailed)?;
    }
    Ok(())
}

/// Writes a file made by a command, and creates its directory.
fn write_output(path: &Path, content: &[u8], stderr: &mut dyn Write) -> Result<bool, InternalError> {
    if let Some(parent_dir) = path.parent()
        && !parent_dir.as_os_str().is_empty()
        && !create_directory(parent_dir, stderr)?
    {
        return Ok(false);
    }
    if let Err(err) = fs::write(path, content) {
        writeln!(stderr, "\x1b[31merror: Failed to write output file `{}`: {err}\x1b[0m", path.display())
            .map_err(|_| InternalError::WriteFailed)?;
        return Ok(false);
    }
    Ok(true)
}

pub fn build_bytecode_file(
    options: ApicOptions,
    stdout: &mut dyn Write,
    stderr: &mut dyn Write,
) -> Result<bool, InternalError> {
    let Some(mut program) = load_program(&options, stderr)? else {
        return Ok(false);
    };
    program.analyze(true)?;

    if options.has(ApicOptionKind::ShowNodes) {
        for module in &program.modules {
            if program.modules.len() > 1 {
                writeln!(stdout, "MODULE {}", module.display_path)
                    .map_err(|_| InternalError::WriteFailed)?;
            }
            module.root.show("", stdout)?;
            writeln!(stdout).map_err(|_| InternalError::WriteFailed)?;
        }
        stdout.flush().map_err(|_| InternalError::WriteFailed)?;
    }

    if options.has(ApicOptionKind::WarningsAsErrors) {
        for module in &mut program.modules {
            module.context.diagnostic_bag.promote_warnings();
        }
    }

    let has_errors = program.error_count() > 0;

    if !has_errors {
        let output_path = Path::new(options.option(ApicOptionKind::OutputPath).unwrap_or(DEFAULT_OUTPUT_PATH));
        // A release build leaves out the debug information too.
        let with_debug_info = !options.has(ApicOptionKind::NoDebugInfo) && !options.has(ApicOptionKind::Release);
        let bytecode = compress(program.emit(with_debug_info)?);
        if !write_output(output_path, &bytecode, stderr)? {
            return Ok(false);
        }
    }

    show_diagnostics(&program, stderr)?;
    Ok(!has_errors)
}

/// `apic doc [-i <main.apc>] [-o <path.html>]`: writes the documentation of a program, all
/// its files included, into one HTML page. The main file can also be a library, without
/// `specs` nor entrypoints. Code that does not compile is refused; the only warnings are those
/// about the documentation.
pub fn write_documentation(
    options: ApicOptions,
    stdout: &mut dyn Write,
    stderr: &mut dyn Write,
) -> Result<bool, InternalError> {
    let Some(mut program) = load_program(&options, stderr)? else {
        return Ok(false);
    };
    let analysis = program.analyze(false)?;
    if program.error_count() == 0 {
        for module in &mut program.modules {
            module.context.diagnostic_bag.clear();
            check_documentation(module);
            if options.has(ApicOptionKind::WarningsAsErrors) {
                module.context.diagnostic_bag.promote_warnings();
            }
        }
    }
    show_diagnostics(&program, stderr)?;
    if program.error_count() > 0 {
        return Ok(false);
    }

    let documentation = Documentation::of_program(&program, &analysis);
    let path = Path::new(options.option(ApicOptionKind::OutputPath).unwrap_or(cmd::DEFAULT_DOCUMENTATION_PATH));
    if !write_output(path, html::render(&documentation).as_bytes(), stderr)? {
        return Ok(false);
    }
    writeln!(stdout, "\x1b[32mdocumentation of {} file(s) written to `{}`\x1b[0m", documentation.files.len(), path.display())
        .map_err(|_| InternalError::WriteFailed)?;
    Ok(true)
}

pub fn lsp_entrypoint() -> Result<(), InternalError> {
    let mut server = crate::core::lsp::LspServer::new();
    server.run()
}

/// `apic pack -i <file.apb> [-a "dir1;dir2"] [-o <path/NAME.apd>]`: packages a bytecode
/// file and its asset directories into an Apica Distribuable. The output defaults to the
/// input with the `.apd` extension.
pub fn pack_distribuable(
    options: ApicOptions,
    stdout: &mut dyn Write,
    stderr: &mut dyn Write,
) -> Result<bool, InternalError> {
    let Some(input) = options.option(ApicOptionKind::SourcePath) else {
        writeln!(stderr, "\x1b[31merror: `apic pack` requires an input bytecode file: `-i <file.apb>`\x1b[0m")
            .map_err(|_| InternalError::WriteFailed)?;
        return Ok(false);
    };
    let input = Path::new(input);
    let output = match options.option(ApicOptionKind::OutputPath) {
        Some(path) => Path::new(path).to_path_buf(),
        None => input.with_extension(DISTRIBUABLE_EXTENSION),
    };

    match distribuable::pack(input, &options.asset_directories(), &output) {
        Ok(summary) => {
            writeln!(
                stdout,
                "\x1b[32mpacked `{}`: application `{}`, {} asset file(s){}\x1b[0m",
                output.display(),
                summary.app_name,
                summary.asset_files,
                if summary.asset_directories.is_empty() {
                    String::new()
                } else {
                    format!(" in {}", summary.asset_directories.join(", "))
                }
            )
            .map_err(|_| InternalError::WriteFailed)?;
            Ok(true)
        }
        Err(err) => {
            writeln!(stderr, "\x1b[31merror: {err}\x1b[0m").map_err(|_| InternalError::WriteFailed)?;
            Ok(false)
        }
    }
}

#[cfg(test)]
mod tests;
