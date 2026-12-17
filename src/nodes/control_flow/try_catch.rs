use std::collections::HashSet;
use std::io::Write;
use std::rc::Rc;
use apica_common::bytecodes::{ApicaBytecode, BuiltinMethodBytecode, TypeBytecode};
use apica_common::utils::InternalError;
use apica_common::values::Value;
use crate::core::analyzer::Analyzer;
use crate::core::emitter::Emitter;
use crate::core::lints::branches;
use crate::nodes::node::{Node, NodeContent, NodeInfo};
use crate::utils::indent::calculate_indent;
use crate::utils::position::Position;

#[derive(Debug, Clone)]
pub struct CatchClause {
    pub catch_var: Option<String>,
    /// Position of the catch variable name in the source.
    pub var_position: Option<Position>,
    pub error_name: Option<String>,
    pub body: Box<Node>,
}

#[derive(Debug, Clone)]
pub struct NodeTryCatch {
    pub try_body: Box<Node>,
    pub catches: Vec<CatchClause>,
    pub finally_body: Option<Box<Node>>,
    /// Made from `defer statement`: the rest of the block, then the deferred statement as
    /// the `finally` body.
    pub deferred: bool,
}

impl NodeTryCatch {
    pub fn show(&self, indent: &str, io: &mut dyn Write) -> Result<(), InternalError> {
        writeln!(io, "{indent}NodeTryCatch<catches: {}>", self.catches.len())
            .map_err(|_| InternalError::WriteFailed)?;
        let mut indent_buf = [0u8; 512];
        let child_indent = calculate_indent(indent, &mut indent_buf);

        self.try_body.show(child_indent, io)?;
        for c in &self.catches {
            writeln!(
                io,
                "{child_indent}CatchClause<var: {}, error: {}>",
                c.catch_var.as_deref().unwrap_or("none"),
                c.error_name.as_deref().unwrap_or("any")
            )
                .map_err(|_| InternalError::WriteFailed)?;
            let mut clause_buf = [0u8; 512];
            let clause_indent = calculate_indent(child_indent, &mut clause_buf);
            c.body.show(clause_indent, io)?;
        }
        if let Some(fb) = &self.finally_body {
            fb.show(child_indent, io)?;
        }
        Ok(())
    }

    pub fn analyze(
        &mut self,
        pos: Position,
        info: &mut NodeInfo,
        analyzer: &mut Analyzer,
    ) -> Result<(), InternalError> {
        analyzer.push_scope();
        analyzer.analyze_statement(&mut self.try_body)?;
        analyzer.pop_scope();

        let mut has_catch_all = false;
        let mut seen_error_names = HashSet::new();

        for clause in &mut self.catches {
            if has_catch_all {
                analyzer.report_error(
                    clause.body.position,
                    "Unreachable catch clause after catch-all block",
                );
            }

            analyzer.push_scope();
            if let Some(err_name) = &clause.error_name {
                if err_name == "error" {
                    has_catch_all = true;
                } else if !seen_error_names.insert(err_name.clone()) {
                    analyzer.report_error(
                        clause.body.position,
                        format!("Duplicate catch clause for error `{err_name}`"),
                    );
                }
            } else {
                has_catch_all = true;
            }

            if let Some(var_name) = &clause.catch_var {
                let var_pos = clause.var_position.unwrap_or(pos);
                crate::core::lints::naming::check(crate::core::lints::naming::NameKind::Variable { holds_function: false }, var_name, var_pos, analyzer);
                analyzer.declare_symbol(
                    var_pos,
                    crate::core::analyzer::Symbol {
                        name: var_name.clone(),
                        is_const: true,
                        is_global: false,
                        is_parameter: false,
                        var_type: Analyzer::make_simple_type(TypeBytecode::Error, false),
                        const_value: None,
                        known_content: None,
                        position: var_pos,
                        used: true,
                        mutated: true,
                    },
                );
            }

            analyzer.analyze_statement(&mut clause.body)?;
            branches::check_catch(clause, analyzer);
            analyzer.pop_scope();
        }

        if let Some(fb) = &mut self.finally_body {
            analyzer.push_scope();
            analyzer.analyze_statement(fb)?;
            analyzer.pop_scope();
            report_jumps_out_of_finally(fb, self.deferred, analyzer);
        }

        info.associated_type = Analyzer::make_simple_type(TypeBytecode::Null, true);
        Ok(())
    }

    pub fn emit(&self, emitter: &mut Emitter) -> Result<(), InternalError> {
        let finally_body = self.finally_body.as_ref().map(|body| Rc::new((**body).clone()));
        emitter.write_op(ApicaBytecode::TryBegin)?;
        let catch_dispatch_patch = emitter.emit_length_placeholder()?;

        emitter.push_try(finally_body.clone());
        emitter.emit_statement(&self.try_body)?;
        emitter.pop_try();

        emitter.write_op(ApicaBytecode::TryEnd)?;
        emitter.write_op(ApicaBytecode::Jump)?;
        let end_all_patch = emitter.emit_jump_placeholder()?;

        emitter.patch_jump(catch_dispatch_patch)?;

        let mut end_patches = Vec::with_capacity(self.catches.len());
        let mut guard_patches = Vec::new();
        for clause in &self.catches {
            let mut next_clause_patch = None;

            if let Some(err_name) = &clause.error_name
                && err_name != "error" {
                    emitter.write_op(ApicaBytecode::Dup)?;
                    emitter.write_op(ApicaBytecode::BuiltinMethodCall)?;
                    emitter.write_u32(BuiltinMethodBytecode::Name as u32)?;
                    emitter.write_value(&Value::string(err_name.as_str()))?;
                    emitter.write_op(ApicaBytecode::Equals)?;
                    emitter.write_op(ApicaBytecode::JumpIfFalse)?;
                    next_clause_patch = Some(emitter.emit_jump_placeholder()?);
                }

            emitter.write_enter_scope()?;
            if let Some(var_name) = &clause.catch_var {
                let entry = emitter.declare_variable(var_name);
                emitter.write_op(ApicaBytecode::DeclareConst)?;
                emitter.write_u16(entry.slot)?;
                emitter.write_bool(false)?;
            } else {
                emitter.write_op(ApicaBytecode::Pop)?;
            }

            // An error thrown by the clause also goes through `finally`.
            if finally_body.is_some() {
                emitter.write_op(ApicaBytecode::TryBegin)?;
                guard_patches.push(emitter.emit_length_placeholder()?);
                emitter.push_try(finally_body.clone());
                emitter.emit_statement(&clause.body)?;
                emitter.pop_try();
                emitter.write_op(ApicaBytecode::TryEnd)?;
            } else {
                emitter.emit_statement(&clause.body)?;
            }
            emitter.write_exit_scope()?;

            emitter.write_op(ApicaBytecode::Jump)?;
            end_patches.push(emitter.emit_jump_placeholder()?);

            if let Some(patch) = next_clause_patch {
                emitter.patch_jump(patch)?;
            }
        }

        for patch in guard_patches {
            emitter.patch_jump(patch)?;
        }

        // No clause matched, or one threw: run `finally`, then rethrow. The error is parked in a hidden
        // local because statements of the `finally` body may leave values on the stack.
        if let Some(fb) = &self.finally_body {
            emitter.write_enter_scope()?;
            let pending = emitter.declare_variable("\0pending_error");
            emitter.write_op(ApicaBytecode::DeclareConst)?;
            emitter.write_u16(pending.slot)?;
            emitter.write_bool(pending.is_global)?;
            emitter.emit_statement(fb)?;
            emitter.write_op(if pending.is_global {
                ApicaBytecode::LoadGlobal
            } else {
                ApicaBytecode::LoadVar
            })?;
            emitter.write_u16(pending.slot)?;
            emitter.write_exit_scope()?;
        }
        emitter.write_op(ApicaBytecode::Throw)?;

        emitter.patch_jump(end_all_patch)?;
        for patch in end_patches {
            emitter.patch_jump(patch)?;
        }

        if let Some(fb) = &self.finally_body {
            emitter.emit_statement(fb)?;
        }
        Ok(())
    }
}
/// Reports the `break` and `continue` of a `finally` body that leave it for an enclosing loop:
/// they would cancel the error being thrown, or the `return` in progress. A deferred statement
/// cannot `return` either.
fn report_jumps_out_of_finally(node: &Node, deferred: bool, analyzer: &mut Analyzer) {
    match &node.content {
        NodeContent::Break | NodeContent::Continue => {
            let keyword = if matches!(node.content, NodeContent::Break) { "break" } else { "continue" };
            let message = match deferred {
                true => format!("`{keyword}` cannot leave a deferred statement: it runs when the block ends"),
                false => format!("`{keyword}` cannot leave a `finally` block: it would cancel the error or the `return` in progress"),
            };
            analyzer.report_error(node.position, message);
        }
        NodeContent::Return(_) if deferred => {
            analyzer.report_error(node.position, "`return` cannot leave a deferred statement: it runs when the block ends");
        }
        // Their own `break` and `continue` stay inside them.
        NodeContent::While(_) | NodeContent::For(_) | NodeContent::Foreach(_) if !deferred => {}
        NodeContent::Lambda(_) => {}
        NodeContent::While(_) | NodeContent::For(_) | NodeContent::Foreach(_) => {
            crate::core::walk::written_children(node, &mut |child| report_returns(child, analyzer));
        }
        _ => crate::core::walk::written_children(node, &mut |child| report_jumps_out_of_finally(child, deferred, analyzer)),
    }
}

/// Reports the `return` statements of a loop inside a deferred statement.
fn report_returns(node: &Node, analyzer: &mut Analyzer) {
    match &node.content {
        NodeContent::Return(_) => {
            analyzer.report_error(node.position, "`return` cannot leave a deferred statement: it runs when the block ends");
        }
        NodeContent::Lambda(_) => {}
        _ => crate::core::walk::written_children(node, &mut |child| report_returns(child, analyzer)),
    }
}
