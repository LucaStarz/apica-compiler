use std::io::Write;
use apica_common::bytecodes::TypeBytecode;
use apica_common::operations::convert;
use apica_common::results::Element;
use apica_common::utils::{InternalError, boolean_state};
use apica_common::values::Value;
use crate::core::analyzer::Analyzer;
use crate::core::emitter::Emitter;
use crate::core::lints::loops;
use crate::core::walk::span;
use crate::nodes::node::{Node, NodeContent, NodeInfo};
use crate::utils::indent::calculate_indent;
use crate::utils::token::TokenKind;

#[derive(Debug, Clone)]
pub struct NodeFor {
    pub init: Option<Box<Node>>,
    pub condition: Box<Node>,
    pub end: Option<Box<Node>>,
    pub body: Box<Node>,
    /// Whether the condition is already false the first time: the body never runs.
    pub never_runs: bool,
}

impl NodeFor {
    pub fn show(&self, indent: &str, io: &mut dyn Write) -> Result<(), InternalError> {
        writeln!(io, "{indent}NodeFor").map_err(|_| InternalError::WriteFailed)?;
        let mut indent_buf = [0u8; 512];
        let child_indent = calculate_indent(indent, &mut indent_buf);
        if let Some(init_n) = &self.init {
            init_n.show(child_indent, io)?;
        }
        self.condition.show(child_indent, io)?;
        if let Some(end_n) = &self.end {
            end_n.show(child_indent, io)?;
        }
        self.body.show(child_indent, io)
    }

    pub fn emit(&self, emitter: &mut Emitter) -> Result<(), InternalError> {
        if self.never_runs {
            return self.emit_initialization(emitter);
        }
        emitter.write_enter_scope()?;
        if let Some(init_stmt) = &self.init {
            emitter.emit_statement(init_stmt)?;
        }

        let parts: Vec<&Node> =
            [Some(&self.condition), Some(&self.body), self.end.as_ref()].into_iter().flatten().map(|part| &**part).collect();
        let hoisted = emitter.hoist_constants(&parts)?;
        let loop_start = emitter.current_offset();
        emitter.push_loop_with_deferred_continue();

        let exit_patches = emitter.emit_jumps(&self.condition, false)?;

        emitter.emit_statement(&self.body)?;
        emitter.set_loop_continue_target()?;
        if let Some(end_stmt) = &self.end {
            emitter.emit_statement(end_stmt)?;
        }

        emitter.emit_loop_back(loop_start)?;
        emitter.patch_jumps(exit_patches)?;
        emitter.end_hoisting(hoisted);
        emitter.pop_loop()?;
        emitter.write_exit_scope()
    }

    /// All that remains of a loop that never runs: its initialization, when it does something.
    fn emit_initialization(&self, emitter: &mut Emitter) -> Result<(), InternalError> {
        emitter.skip_dead_code(&self.body);
        let Some(init) = &self.init else {
            return Ok(());
        };
        if let NodeContent::VarConstDecl(decl) = &init.content
            && decl.expression.as_ref().is_none_or(|e| matches!(e.effective().content, NodeContent::Literal(_)))
        {
            return Ok(());
        }
        emitter.write_enter_scope()?;
        emitter.emit_statement(init)?;
        emitter.write_exit_scope()
    }

    /// Value of `node` before the first iteration, when it is known at compile time: the
    /// variable of the loop still has its initial value.
    fn first_value(node: &Node, variable: Option<(&str, &Value)>) -> Option<Value> {
        let node = node.effective();
        match &node.content {
            NodeContent::Literal(literal) => Some(literal.value.clone()),
            NodeContent::VarConstCall(call) => {
                variable.filter(|(name, _)| *name == call.name).map(|(_, value)| value.clone())
            }
            NodeContent::BinaryOp(op) => {
                let left = Self::first_value(&op.left, variable);
                let decides = match op.operator {
                    TokenKind::AmpersandAmpersand => Some(false),
                    TokenKind::PipePipe => Some(true),
                    TokenKind::EqualsEquals
                    | TokenKind::BangEquals
                    | TokenKind::Less
                    | TokenKind::LessEquals
                    | TokenKind::Greater
                    | TokenKind::GreaterEquals => None,
                    _ => return None,
                };
                let left = left?;
                if decides == Some(boolean_state(&left)) {
                    return Some(Value::Boolean(decides));
                }
                let right = Self::first_value(op.right.as_deref()?, variable)?;
                Analyzer::evaluate_binary(op.operator, &left, &right)?.ok()
            }
            _ => None,
        }
    }

    /// Name of the variable of the loop and its initial value, if it is known.
    fn initial_value(&self) -> Option<(&str, Value)> {
        let NodeContent::VarConstDecl(decl) = &self.init.as_ref()?.content else {
            return None;
        };
        let expression = decl.expression.as_ref()?;
        let NodeContent::Literal(literal) = &expression.effective().content else {
            return None;
        };
        let value = match &expression.info.coerce_to {
            Some(target) => convert(&Element::init(literal.value.clone()), target, false).ok()?.value,
            None => literal.value.clone(),
        };
        Some((&decl.name, value))
    }

    pub fn analyze(
        &mut self,
        info: &mut NodeInfo,
        analyzer: &mut Analyzer,
    ) -> Result<(), InternalError> {
        analyzer.push_scope();
        if let Some(init_stmt) = &mut self.init {
            analyzer.analyze_statement(init_stmt)?;
        }
        analyzer.forget_reassigned_in(&self.condition);
        analyzer.forget_reassigned_in(&self.body);
        if let Some(end_stmt) = &self.end {
            analyzer.forget_reassigned_in(end_stmt);
        }
        analyzer.analyze_condition(&mut self.condition)?;
        if let Some(end_stmt) = &mut self.end {
            analyzer.analyze_statement(end_stmt)?;
        }
        let initial = self.initial_value();
        let variable = initial.as_ref().map(|(name, value)| (*name, value));
        let first = Self::first_value(&self.condition, variable);
        self.never_runs = first.is_some_and(|value| !boolean_state(&value));
        let when_true = crate::core::analyzer::narrowing::non_null_facts(&self.condition, true);
        let never_runs = self.never_runs;
        analyzer.with_non_null(&when_true, |analyzer| {
            analyzer.analyze_branch(never_runs, |analyzer| analyzer.analyze_statement(&mut self.body))
        })?;
        if !self.never_runs {
            crate::core::lints::style::check_empty_loop(&self.condition, &self.body, analyzer);
        }
        if !self.never_runs && !crate::core::walk::is_empty_block(&self.body) {
            let parts: Vec<&Node> = [Some(&self.body), self.end.as_ref()].into_iter().flatten().map(|part| &**part).collect();
            loops::check_condition_changes(&self.condition, &parts, analyzer);
        }
        analyzer.pop_scope();

        if self.never_runs {
            let message = if self.condition.known_truth() == Some(false) {
                "This condition is always false: the loop never runs and is not compiled"
            } else {
                "This condition is false from the start: the loop never runs and is not compiled"
            };
            analyzer.report_warning(self.condition.position, message);
            analyzer.mark_unused_code(span(&self.body));
        }

        info.associated_type = Analyzer::make_simple_type(TypeBytecode::Null, true);
        Ok(())
    }
}