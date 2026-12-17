use std::io::Write;
use apica_common::bytecodes::{ApicaBytecode, TypeBytecode};
use apica_common::utils::InternalError;
use crate::core::analyzer::Analyzer;
use crate::core::emitter::Emitter;
use crate::core::flow;
use crate::core::lints::{branches, style};
use crate::core::narrowing;
use crate::core::walk::span;
use crate::nodes::node::{Node, NodeInfo};
use crate::utils::indent::calculate_indent;

#[derive(Debug, Clone)]
pub struct NodeIfElse {
    pub condition: Box<Node>,
    pub if_body: Box<Node>,
    pub else_body: Option<Box<Node>>,
}

impl NodeIfElse {
    pub fn show(&self, indent: &str, io: &mut dyn Write) -> Result<(), InternalError> {
        writeln!(io, "{indent}NodeIfElse").map_err(|_| InternalError::WriteFailed)?;
        let mut indent_buf = [0u8; 512];
        let child_indent = calculate_indent(indent, &mut indent_buf);
        self.condition.show(child_indent, io)?;
        self.if_body.show(child_indent, io)?;
        if let Some(eb) = &self.else_body {
            eb.show(child_indent, io)?;
        }
        Ok(())
    }

    pub fn emit(&self, emitter: &mut Emitter) -> Result<(), InternalError> {
        if let Some(truth) = self.condition.known_truth() {
            let (live, dead) = if truth {
                (Some(&self.if_body), self.else_body.as_ref())
            } else {
                (self.else_body.as_ref(), Some(&self.if_body))
            };
            if let Some(body) = dead {
                emitter.skip_dead_code(body);
            }
            return live.map_or(Ok(()), |body| emitter.emit_statement(body));
        }

        let else_patches = emitter.emit_jumps(&self.condition, false)?;

        emitter.emit_statement(&self.if_body)?;
        if let Some(eb) = &self.else_body {
            let end_patch = if flow::completes(&self.if_body) {
                emitter.write_op(ApicaBytecode::Jump)?;
                Some(emitter.emit_jump_placeholder()?)
            } else {
                None
            };
            emitter.patch_jumps(else_patches)?;
            emitter.emit_statement(eb)?;
            if let Some(patch) = end_patch {
                emitter.patch_jump(patch)?;
            }
        } else {
            emitter.patch_jumps(else_patches)?;
        }
        Ok(())
    }

    pub fn analyze(
        &mut self,
        info: &mut NodeInfo,
        analyzer: &mut Analyzer,
    ) -> Result<(), InternalError> {
        let in_reported_chain = std::mem::take(&mut analyzer.in_needless_else_chain);
        analyzer.analyze_condition(&mut self.condition)?;
        let truth = self.condition.known_truth();
        let when_true = narrowing::non_null_facts(&self.condition, true);
        let when_false = narrowing::non_null_facts(&self.condition, false);
        analyzer.with_non_null(&when_true, |analyzer| {
            analyzer.analyze_branch(truth == Some(false), |analyzer| analyzer.analyze_statement(&mut self.if_body))
        })?;
        let if_leaves = !flow::completes(&self.if_body);
        if let Some(eb) = &mut self.else_body {
            analyzer.in_needless_else_chain = if_leaves && matches!(eb.content, crate::nodes::node::NodeContent::IfElse(_));
            analyzer.with_non_null(&when_false, |analyzer| {
                analyzer.analyze_branch(truth == Some(true), |analyzer| analyzer.analyze_statement(eb))
            })?;
        }
        // When one branch never reaches the code after the `if`, what the other branch
        // knows stays true after it, unless that branch may set the variable to null.
        let if_completes = flow::completes(&self.if_body);
        let else_completes = self.else_body.as_deref().is_none_or(flow::completes);
        let survivors = |facts: Vec<String>, branch: Option<&Node>| {
            let reassigned = branch.map(narrowing::reassigned_names).unwrap_or_default();
            facts.into_iter().filter(|name| !reassigned.contains(name)).collect::<Vec<_>>()
        };
        if !if_completes && else_completes {
            let facts = survivors(when_false, self.else_body.as_deref());
            analyzer.assume_non_null(&facts);
        } else if if_completes && !else_completes {
            let facts = survivors(when_true, Some(&self.if_body));
            analyzer.assume_non_null(&facts);
        }

        analyzer.in_needless_else_chain = false;
        branches::check_if(self, analyzer);
        if truth.is_none() {
            style::check_boolean_return(&self.condition, &self.if_body, self.else_body.as_deref(), analyzer);
            if let Some(eb) = self.else_body.as_deref()
                && if_leaves
                && flow::completes(eb)
                && !in_reported_chain
                && !branches_return_bools(&self.if_body, eb)
            {
                style::check_needless_else(eb, analyzer);
            }
        }
        let dead = match truth {
            Some(true) => self.else_body.as_deref(),
            Some(false) => Some(&*self.if_body),
            None => None,
        };
        if let Some(code) = dead.map(span) {
            analyzer.mark_unused_code(code);
        }
        match truth {
            Some(false) => analyzer.report_warning(
                self.condition.position,
                "This condition is always false: the `if` branch never runs and is not compiled",
            ),
            Some(true) if self.else_body.is_some() => analyzer.report_warning(
                self.condition.position,
                "This condition is always true: the `else` branch never runs and is not compiled",
            ),
            _ => {}
        }
        info.associated_type = Analyzer::make_simple_type(TypeBytecode::Null, true);
        Ok(())
    }
}
/// Whether both branches only return `true` or `false`: [`style::check_boolean_return`]
/// already reports them.
fn branches_return_bools(if_body: &Node, else_body: &Node) -> bool {
    let returns_bool = |body: &Node| {
        crate::core::walk::single_statement(body).is_some_and(|statement| {
            matches!(&statement.content, crate::nodes::node::NodeContent::Return(ret)
                if ret.expression.as_deref().is_some_and(|e| matches!(&e.content,
                    crate::nodes::node::NodeContent::Literal(l) if matches!(l.value, apica_common::values::Value::Boolean(Some(_))))))
        })
    };
    returns_bool(if_body) && returns_bool(else_body)
}
