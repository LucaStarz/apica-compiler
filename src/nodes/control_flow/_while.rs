use std::io::Write;
use apica_common::bytecodes::TypeBytecode;
use apica_common::utils::InternalError;
use crate::core::analyzer::Analyzer;
use crate::core::emitter::Emitter;
use crate::core::flow;
use crate::core::lints::loops;
use crate::core::walk::{contains, span};
use crate::nodes::node::{Node, NodeContent, NodeInfo};
use crate::utils::indent::calculate_indent;

/// `while (condition) body`, or `do body while (condition)`.
#[derive(Debug, Clone)]
pub struct NodeWhile {
    pub condition: Box<Node>,
    pub body: Box<Node>,
    /// Whether the condition is tested after the body, which always runs once: `do … while`.
    pub tests_after: bool,
}

impl NodeWhile {
    pub fn show(&self, indent: &str, io: &mut dyn Write) -> Result<(), InternalError> {
        let name = if self.tests_after { "NodeDoWhile" } else { "NodeWhile" };
        writeln!(io, "{indent}{name}").map_err(|_| InternalError::WriteFailed)?;
        let mut indent_buf = [0u8; 512];
        let child_indent = calculate_indent(indent, &mut indent_buf);
        self.condition.show(child_indent, io)?;
        self.body.show(child_indent, io)
    }

    pub fn emit(&self, emitter: &mut Emitter) -> Result<(), InternalError> {
        if self.tests_after {
            return self.emit_tested_after(emitter);
        }
        if self.never_runs() {
            emitter.skip_dead_code(&self.body);
            return Ok(());
        }
        let hoisted = emitter.hoist_constants(&[&self.condition, &self.body])?;
        let loop_start = emitter.current_offset();
        emitter.push_loop(loop_start);
        let exit_patches = emitter.emit_jumps(&self.condition, false)?;
        emitter.emit_statement(&self.body)?;
        if flow::completes(&self.body) {
            emitter.emit_loop_back(loop_start)?;
        }

        emitter.patch_jumps(exit_patches)?;
        emitter.end_hoisting(hoisted);
        emitter.pop_loop()
    }

    fn emit_tested_after(&self, emitter: &mut Emitter) -> Result<(), InternalError> {
        let truth = self.condition.known_truth();
        // Without anything to repeat, only `break` and `continue` need the loop.
        let hoisted = match truth {
            Some(false) => None,
            _ => Some(emitter.hoist_constants(&[&self.body, &self.condition])?),
        };
        let loop_start = emitter.current_offset();
        emitter.push_loop_with_deferred_continue();
        emitter.emit_statement(&self.body)?;
        emitter.set_loop_continue_target()?;
        if self.reaches_test() && truth != Some(false) {
            let exit_patches = emitter.emit_jumps(&self.condition, false)?;
            emitter.emit_loop_back(loop_start)?;
            emitter.patch_jumps(exit_patches)?;
        }
        if let Some(outer) = hoisted {
            emitter.end_hoisting(outer);
        }
        emitter.pop_loop()
    }

    /// Whether the condition is already known to be false before the body.
    pub fn never_runs(&self) -> bool {
        !self.tests_after && self.condition.known_truth() == Some(false)
    }

    /// Whether the end of the body, where a `do … while` tests its condition, can be reached.
    pub fn reaches_test(&self) -> bool {
        flow::completes(&self.body) || contains(&self.body, &mut |node| matches!(node.content, NodeContent::Continue))
    }

    pub fn analyze(
        &mut self,
        info: &mut NodeInfo,
        analyzer: &mut Analyzer,
    ) -> Result<(), InternalError> {
        analyzer.forget_reassigned_in(&self.condition);
        analyzer.forget_reassigned_in(&self.body);
        if self.tests_after {
            return self.analyze_tested_after(info, analyzer);
        }
        analyzer.analyze_condition(&mut self.condition)?;
        let never_runs = self.never_runs();
        let when_true = crate::core::narrowing::non_null_facts(&self.condition, true);
        analyzer.with_non_null(&when_true, |analyzer| {
            analyzer.analyze_branch(never_runs, |analyzer| analyzer.analyze_statement(&mut self.body))
        })?;

        crate::core::lints::style::check_empty_loop(&self.condition, &self.body, analyzer);
        if !crate::core::walk::is_empty_block(&self.body) {
            loops::check_condition_changes(&self.condition, &[&self.body], analyzer);
        }
        if never_runs {
            analyzer.mark_unused_code(span(&self.body));
            analyzer.report_warning(
                self.condition.position,
                "This condition is always false: the loop never runs and is not compiled",
            );
        }
        info.associated_type = Analyzer::make_simple_type(TypeBytecode::Null, true);
        Ok(())
    }

    fn analyze_tested_after(&mut self, info: &mut NodeInfo, analyzer: &mut Analyzer) -> Result<(), InternalError> {
        analyzer.analyze_statement(&mut self.body)?;
        analyzer.analyze_condition(&mut self.condition)?;
        crate::core::lints::style::check_empty_loop(&self.condition, &self.body, analyzer);
        info.associated_type = Analyzer::make_simple_type(TypeBytecode::Null, true);
        if !self.reaches_test() {
            analyzer.mark_unused_code(span(&self.condition));
            analyzer.report_warning(
                self.condition.position,
                "This condition is never tested: the body of the loop always leaves it before",
            );
        } else if self.condition.known_truth() == Some(false) {
            analyzer.report_warning(
                self.condition.position,
                "This condition is always false: the loop runs only once",
            );
        } else {
            loops::check_condition_changes(&self.condition, &[&self.body], analyzer);
        }
        Ok(())
    }
}
