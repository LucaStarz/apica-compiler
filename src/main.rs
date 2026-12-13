mod core;
mod nodes;
mod utils;

use crate::core::commands;
use crate::utils::constants::cmd;
use crate::utils::options::{ApicOptionKind, ApicOptions};
use apica_common::utils::InternalError;
use std::io::{self, BufWriter, Write};
use std::process::ExitCode;

fn handle_options(
    args: &[String],
    stdout: &mut dyn Write,
    stderr: &mut dyn Write,
) -> Result<u8, InternalError> {
    let options = ApicOptions::init(args);

    if let Some(err_msg) = options.option(ApicOptionKind::Bad) {
        writeln!(stdout, "{}", cmd::APIC_HELP_MESSAGE).map_err(|_| InternalError::WriteFailed)?;
        writeln!(stderr, "\x1b[31m{err_msg}\x1b[0m").map_err(|_| InternalError::WriteFailed)?;
        return Ok(1);
    }

    if options.has(ApicOptionKind::Help) {
        writeln!(stdout, "{}", cmd::APIC_HELP_MESSAGE).map_err(|_| InternalError::WriteFailed)?;
        return Ok(0);
    }

    if options.has(ApicOptionKind::Version) {
        writeln!(stdout, "apic {}", cmd::APIC_VERSION).map_err(|_| InternalError::WriteFailed)?;
        return Ok(0);
    }

    if options.has(ApicOptionKind::Init) {
        let ok = commands::init_apica_workdir(stdout, stderr)?;
        return Ok(if ok { 0 } else { 1 });
    }

    if options.has(ApicOptionKind::Build) {
        let ok = commands::build_bytecode_file(options, stdout, stderr)?;
        return Ok(if ok { 0 } else { 1 });
    }

    if options.has(ApicOptionKind::Doc) {
        let ok = commands::write_documentation(options, stdout, stderr)?;
        return Ok(if ok { 0 } else { 1 });
    }

    if options.has(ApicOptionKind::Pack) {
        let ok = commands::pack_distribuable(options, stdout, stderr)?;
        return Ok(if ok { 0 } else { 1 });
    }

    if options.has(ApicOptionKind::Lsp) {
        commands::lsp_entrypoint()?;
        return Ok(0);
    }

    Ok(1)
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().collect();
    let mut stdout = BufWriter::new(io::stdout().lock());
    let mut stderr = BufWriter::new(io::stderr().lock());

    let code = match handle_options(&args, &mut stdout, &mut stderr) {
        Ok(c) => c,
        Err(err) => {
            let _ = writeln!(stderr, "\x1b[31merror: An internal error occured: {err:?}\x1b[0m");
            1
        }
    };

    let _ = stdout.flush();
    let _ = stderr.flush();
    ExitCode::from(code)
}