use self::core::commands::cmd::{build_bytecode_file, init_apica_workdir, lsp_entrypoint};
use crate::core::context::compiler_context::CompilerContext;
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

#[cfg(test)]
mod tests {
    use crate::core::analyzer::analyzer::Analyzer;
    use crate::core::context::compiler_context::CompilerContext;
    use crate::nodes::compound::NodeCompound;
    use crate::nodes::literal::NodeLiteral;
    use crate::nodes::node::{Node, NodeContent, NodeTrait};
    use crate::nodes::operations::binary::NodeBinaryOperation;
    use crate::utils::modifiers::optimization::OptimizedResultModifier;
    use crate::utils::position::Position;
    use crate::utils::token::TokenKind;
    use apica_common::bytecodes::types::ApicaTypeBytecode;
    use apica_common::values::f64::ValueF64;
    use apica_common::values::u64::ValueU64;
    use apica_common::values::value::Value;

    #[test]
    fn test_no_op() {
        let mut context = CompilerContext::new();
        let mut analyzer = Analyzer::new();

        let mut empty_compound = NodeCompound::new(vec![]);
        let info = empty_compound.analyze(&mut analyzer, &mut context, Position::new());

        const ERROR_MESSAGE: &str = "Empty compound should be optimized to no-op";
        assert!(info.optimized_result().is_some(), "{}", ERROR_MESSAGE);
        assert!(matches!(info.optimized_result().unwrap().content(), NodeContent::NoOp(_)), "{}", ERROR_MESSAGE);
        assert_eq!(*info.optimized_modifier(), OptimizedResultModifier::ALWAYS_NULL, "No-op should have modifier `ALWAYS_NULL`");
        assert_eq!(*info.associated_type(), ApicaTypeBytecode::Any, "No-op should have associated type `ANY`");
    }

    #[test]
    fn test_binary_op() {
        let mut context = CompilerContext::new();
        let mut analyzer = Analyzer::new();

        let mut binary = NodeBinaryOperation::new(
            TokenKind::Plus,
            Box::new(Node::new(
                NodeContent::Literal(NodeLiteral::new(Value::U64(ValueU64::with_value(12)))),
                Position::new(),
            )),
            Some(Box::new(Node::new(
                NodeContent::Literal(NodeLiteral::new(Value::F64(ValueF64::with_value(12.0)))),
                Position::new()
            ))),
        );

        let info = binary.analyze(&mut analyzer, &mut context, Position::new());

        const ERROR_MESSAGE: &str = "Binary operation of literals should be optimizer to a literal";
        assert!(info.optimized_result().is_some(), "{}", ERROR_MESSAGE);
        assert!(matches!(info.optimized_result().unwrap().content(), NodeContent::Literal(_)), "{}", ERROR_MESSAGE);
        assert_eq!(*info.optimized_modifier(), OptimizedResultModifier::LITERAL, "Binary optimized literal should have modifier `LITERAL`");
        assert_eq!(*info.associated_type(), ApicaTypeBytecode::F64, "Binary operation between u64 and f64 should have associated type `F64`");
    }
}