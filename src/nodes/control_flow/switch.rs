use std::io::Write;
use apica_common::bytecodes::{ApicaBytecode, TypeBytecode};
use apica_common::operations::{equals, repr_type, repr_value};
use apica_common::results::Element;
use apica_common::utils::InternalError;
use apica_common::values::{TypeValue, Value};
use crate::core::analyzer::Analyzer;
use crate::core::emitter::Emitter;
use crate::nodes::node::{Node, NodeContent, NodeInfo};
use crate::utils::indent::calculate_indent;
use crate::utils::position::Position;

/// `case a, b:` and the statements it runs.
#[derive(Debug, Clone)]
pub struct SwitchCase {
    pub values: Vec<Node>,
    pub body: Box<Node>,
}

/// `switch (value) { case a, b: …  default: … }`. Exactly one branch runs, the first one
/// with an equal value, else `default`: a branch never falls through to the next one.
#[derive(Debug, Clone)]
pub struct NodeSwitch {
    pub value: Box<Node>,
    pub cases: Vec<SwitchCase>,
    pub default_body: Option<Box<Node>>,
}

impl NodeSwitch {
    /// Bodies of every branch, `default` included.
    pub fn bodies_mut(&mut self) -> impl Iterator<Item = &mut Node> {
        self.cases
            .iter_mut()
            .map(|case| &mut *case.body)
            .chain(self.default_body.as_deref_mut())
    }

    pub fn show(&self, indent: &str, io: &mut dyn Write) -> Result<(), InternalError> {
        writeln!(io, "{indent}NodeSwitch").map_err(|_| InternalError::WriteFailed)?;
        let mut indent_buf = [0u8; 512];
        let child_indent = calculate_indent(indent, &mut indent_buf);
        let mut branch_buf = [0u8; 512];
        let branch_indent = calculate_indent(child_indent, &mut branch_buf);

        self.value.show(child_indent, io)?;
        for case in &self.cases {
            writeln!(io, "{child_indent}SwitchCase<values: {}>", case.values.len())
                .map_err(|_| InternalError::WriteFailed)?;
            for value in &case.values {
                value.show(branch_indent, io)?;
            }
            case.body.show(branch_indent, io)?;
        }
        if let Some(body) = &self.default_body {
            writeln!(io, "{child_indent}SwitchDefault").map_err(|_| InternalError::WriteFailed)?;
            body.show(branch_indent, io)?;
        }
        Ok(())
    }

    /// Lowered to comparisons and forward jumps. `break` and `continue` in a branch act on
    /// the enclosing loop, so no loop is opened here.
    pub fn emit(&self, emitter: &mut Emitter) -> Result<(), InternalError> {
        self.value.emit(emitter)?;
        emitter.write_enter_scope()?;
        let stored = emitter.store_temporary()?;

        let mut end_patches = Vec::with_capacity(self.cases.len());
        for case in &self.cases {
            let mut body_patches = Vec::new();
            let mut next_case = None;
            for (i, value) in case.values.iter().enumerate() {
                emitter.write_op(if stored.is_global {
                    ApicaBytecode::LoadGlobal
                } else {
                    ApicaBytecode::LoadVar
                })?;
                emitter.write_u16(stored.slot)?;
                value.emit(emitter)?;
                emitter.write_op(ApicaBytecode::Equals)?;
                emitter.write_op(ApicaBytecode::JumpIfFalse)?;
                let next_value = emitter.emit_jump_placeholder()?;
                if i + 1 == case.values.len() {
                    next_case = Some(next_value);
                } else {
                    emitter.write_op(ApicaBytecode::Jump)?;
                    body_patches.push(emitter.emit_jump_placeholder()?);
                    emitter.patch_jump(next_value)?;
                }
            }
            for patch in body_patches {
                emitter.patch_jump(patch)?;
            }
            emitter.emit_statement(&case.body)?;
            emitter.write_op(ApicaBytecode::Jump)?;
            end_patches.push(emitter.emit_jump_placeholder()?);
            if let Some(patch) = next_case {
                emitter.patch_jump(patch)?;
            }
        }

        // Last whatever its place in the source: it runs when no case matched.
        if let Some(body) = &self.default_body {
            emitter.emit_statement(body)?;
        }
        for patch in end_patches {
            emitter.patch_jump(patch)?;
        }
        emitter.write_exit_scope()
    }

    pub fn analyze(
        &mut self,
        info: &mut NodeInfo,
        analyzer: &mut Analyzer,
    ) -> Result<(), InternalError> {
        self.value.analyze(analyzer)?;
        let value = self.value.effective();
        let switch_type = value.info.associated_type.clone();
        let is_literal = matches!(value.content, NodeContent::Literal(_));
        if value.info.is_void || switch_type.kind == TypeBytecode::Null && !is_literal {
            analyzer.report_error(self.value.position, "The expression of `switch` has no value");
        }

        let mut seen: Vec<Value> = Vec::new();
        for case in &mut self.cases {
            for value in &mut case.values {
                value.analyze(analyzer)?;
                Self::check_case_value(value, &switch_type, &mut seen, analyzer);
            }
            case.body.analyze(analyzer)?;
        }
        if let Some(body) = &mut self.default_body {
            body.analyze(analyzer)?;
        }

        info.associated_type = Analyzer::make_simple_type(TypeBytecode::Null, true);
        Ok(())
    }

    fn are_equal(left: &Value, right: &Value) -> bool {
        equals(&Element::init(left.clone()), &Element::init(right.clone()))
            .is_ok_and(|result| result.value == Value::Boolean(Some(true)))
    }

    /// A case value must be comparable to the value of the `switch`, and a constant one
    /// must not repeat a previous case, which would always win.
    fn check_case_value(
        value: &Node,
        switch_type: &TypeValue,
        seen: &mut Vec<Value>,
        analyzer: &mut Analyzer,
    ) {
        let position: Position = value.position;
        let case = value.effective();
        // Only what the value is matters, not whether it could also be null.
        let mut case_type = case.info.associated_type.clone();
        if case_type.kind != TypeBytecode::Null {
            case_type.is_nullable = false;
        }
        if !Analyzer::is_type_compatible(switch_type, &case_type) {
            analyzer.report_error(
                position,
                format!(
                    "Case value of type {} cannot match a `switch` on {}",
                    repr_type(&case_type),
                    repr_type(switch_type)
                ),
            );
            return;
        }
        if let NodeContent::Literal(literal) = &case.content {
            if seen.iter().any(|v| Self::are_equal(v, &literal.value)) {
                analyzer.report_error(
                    position,
                    format!("Duplicate case value `{}`", repr_value(&literal.value)),
                );
            } else {
                seen.push(literal.value.clone());
            }
        }
    }
}
