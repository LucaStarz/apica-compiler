use self::core::commands::cmd::{build_bytecode_file, init_apica_workdir, lsp_entrypoint};
use crate::core::compiler_context::CompilerContext;
use crate::utils::constants::constants;
use crate::utils::options::ApicOptionKind;
use std::process::ExitCode;

pub mod utils;
pub mod core;
pub mod nodes;

fn main() -> ExitCode {
    let mut context = CompilerContext::new();

    // Error parsing apic options
    if let Some(error_option) = context.options.option(ApicOptionKind::Bad) {
        println!("\x1b[31m{}\x1b[0m", error_option);
        return ExitCode::FAILURE;
    }

    // Help
    if let Some(_) = context.options.option(ApicOptionKind::Help) {
        println!("{}", constants::APICA_HELP_MESSAGE);
        return ExitCode::SUCCESS;
    }

    // Version
    if let Some(_) = context.options.option(ApicOptionKind::Version) {
        println!("apic {}", env!("CARGO_PKG_VERSION"));
        return ExitCode::SUCCESS;
    }

    // Init workdir
    if let Some(_) = context.options.option(ApicOptionKind::Init) {
        return if init_apica_workdir() {
            ExitCode::SUCCESS
        } else {
            ExitCode::FAILURE
        }
    }

    // Build bytecode file
    if let Some(_) = context.options.option(ApicOptionKind::Build) {
        return if build_bytecode_file(&mut context) {
            ExitCode::SUCCESS
        } else {
            ExitCode::FAILURE
        }
    }

    // LSP
    if let Some(_) = context.options.option(ApicOptionKind::Lsp) {
        lsp_entrypoint();
        return ExitCode::SUCCESS;
    }

    ExitCode::FAILURE
}
