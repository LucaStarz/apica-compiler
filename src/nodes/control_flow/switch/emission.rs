//! The bytecode of a `switch`: a chain of comparisons, or a table.

use apica_common::bytecodes::{ApicaBytecode, SwitchKey, TypeBytecode};
use apica_common::operations::equals;
use apica_common::results::Element;
use apica_common::utils::{InternalError, boolean_state};
use apica_common::values::{TypeValue, Value};
use crate::core::analyzer::flow;
use crate::core::emitter::Emitter;
use crate::nodes::literals::literal::NodeLiteral;
use crate::nodes::node::{Node, NodeContent};
use crate::utils::position::Position;
use crate::utils::token::TokenKind;
use super::{LiveCase, NodeSwitch, case_range};

impl NodeSwitch {
    /// Lowered to comparisons and forward jumps. `break` and `continue` in a branch act on
    /// the enclosing loop, so no loop is opened here.
    pub fn emit(&self, emitter: &mut Emitter) -> Result<(), InternalError> {
        let live = self.live_cases();
        for (index, case) in self.cases.iter().enumerate() {
            if !live.iter().any(|l| l.index == index) {
                emitter.skip_dead_code(&case.body);
            }
        }
        let default_body = match &self.default_body {
            Some(body) if live.last().is_some_and(|l| l.always) => {
                emitter.skip_dead_code(body);
                None
            }
            body => body.as_ref(),
        };

        // Nothing to compare: the branch is known.
        if matches!(self.value.effective().content, NodeContent::Literal(_))
            && live.iter().all(|case| case.tested.is_empty())
        {
            let body = live.first().map(|case| &self.cases[case.index].body).or(default_body);
            return body.map_or(Ok(()), |body| emitter.emit_statement(body));
        }

        if let Some(keys) = self.table_keys(&live, emitter) {
            return self.emit_table(&live, keys, default_body.map(|body| &**body), emitter);
        }

        self.value.emit(emitter)?;
        emitter.write_enter_scope()?;
        let stored = emitter.store_temporary()?;

        let mut end_patches = Vec::with_capacity(live.len());
        for (position, LiveCase { index, tested, always }) in live.iter().enumerate() {
            let mut body_patches = Vec::new();
            let mut next_case = None;
            let mut next_patches = Vec::new();
            for (i, value) in tested.iter().enumerate() {
                let is_last = i + 1 == tested.len() && !always;
                if let Some((start, end)) = case_range(value) {
                    // `null`, below the start or from the end on: not in the range.
                    let null = Node::create(NodeContent::Literal(NodeLiteral { value: Value::Null }), Position::empty());
                    let outside = [
                        emitter.emit_jump_on_equality(stored, &null, true)?,
                        emitter.emit_jump_on_comparison(stored, TokenKind::Less, start, true)?,
                        emitter.emit_jump_on_comparison(stored, TokenKind::GreaterEquals, end, true)?,
                    ];
                    if is_last {
                        next_patches.extend(outside);
                    } else {
                        emitter.write_op(ApicaBytecode::Jump)?;
                        body_patches.push(emitter.emit_jump_placeholder()?);
                        for patch in outside {
                            emitter.patch_jump(patch)?;
                        }
                    }
                } else if is_last {
                    next_case = Some(emitter.emit_jump_on_equality(stored, value, false)?);
                } else {
                    body_patches.push(emitter.emit_jump_on_equality(stored, value, true)?);
                }
            }
            for patch in body_patches {
                emitter.patch_jump(patch)?;
            }
            let body = &self.cases[*index].body;
            emitter.emit_statement(body)?;
            let is_last = position + 1 == live.len() && default_body.is_none();
            if !is_last && flow::completes(body) {
                emitter.write_op(ApicaBytecode::Jump)?;
                end_patches.push(emitter.emit_jump_placeholder()?);
            }
            if let Some(patch) = next_case {
                emitter.patch_jump(patch)?;
            }
            for patch in next_patches {
                emitter.patch_jump(patch)?;
            }
        }

        // Last whatever its place in the source: it runs when no case matched.
        if let Some(body) = default_body {
            emitter.emit_statement(body)?;
        }
        for patch in end_patches {
            emitter.patch_jump(patch)?;
        }
        emitter.write_exit_scope()
    }

    /// The keys of a `SwitchTable` for the live cases: for each case, its values, written as
    /// the key kind asks. `None` when a comparison chain is needed (ranges, values that are
    /// not constants, of another type) or is as fast (a few values).
    fn table_keys(&self, live: &[LiveCase], emitter: &mut Emitter) -> Option<(SwitchKey, Vec<Vec<Vec<u8>>>)> {
        /// Fewer values are compared one after the other as fast.
        const MIN_TABLE_KEYS: usize = 4;
        let switch_type = &self.value.effective().info.associated_type;
        let kind = match switch_type.kind {
            TypeBytecode::Int => SwitchKey::Int,
            TypeBytecode::UnsignedInt => SwitchKey::UnsignedInt,
            TypeBytecode::Char => SwitchKey::Char,
            TypeBytecode::String => SwitchKey::Text,
            _ => return None,
        };
        let target = TypeValue::new(switch_type.kind, false);
        if live.iter().map(|case| case.tested.len()).sum::<usize>() < MIN_TABLE_KEYS {
            return None;
        }
        let mut cases = Vec::with_capacity(live.len());
        for case in live {
            let mut keys = Vec::with_capacity(case.tested.len());
            for value in &case.tested {
                let NodeContent::Literal(literal) = &value.effective().content else { return None };
                // The key the value is equal to, of the kind of the switch.
                let key = apica_common::operations::convert(&Element::init(literal.value.clone()), &target, true).ok()?;
                if !boolean_state(&equals(&key, &Element::init(literal.value.clone())).ok()?.value) {
                    return None;
                }
                keys.push(match key.value {
                    Value::Integer(Some(v)) => v.to_le_bytes().to_vec(),
                    Value::UnsignedInteger(Some(v)) => v.to_le_bytes().to_vec(),
                    Value::Character(Some(v)) => v.to_le_bytes().to_vec(),
                    Value::String(Some(text)) => emitter.intern(&text)?.to_le_bytes().to_vec(),
                    _ => return None,
                });
            }
            cases.push(keys);
        }
        Some((kind, cases))
    }

    /// `SwitchTable`, then the bodies in order, `default` (or the case that always matches)
    /// last.
    fn emit_table(
        &self,
        live: &[LiveCase],
        (kind, keys): (SwitchKey, Vec<Vec<Vec<u8>>>),
        default_body: Option<&Node>,
        emitter: &mut Emitter,
    ) -> Result<(), InternalError> {
        let Some(table) = emitter.next_switch_table() else {
            return Err(InternalError::LimitExceeded);
        };
        let count: usize = keys.iter().map(Vec::len).sum();
        let count = u16::try_from(count).map_err(|_| InternalError::LimitExceeded)?;
        self.value.emit(emitter)?;
        emitter.write_op(ApicaBytecode::SwitchTable)?;
        emitter.write_u16(table)?;
        emitter.write_u8(kind as u8)?;
        emitter.write_u16(count)?;
        let mut sites: Vec<Vec<u64>> = Vec::with_capacity(keys.len());
        for case in &keys {
            let mut case_sites = Vec::with_capacity(case.len());
            for key in case {
                for &byte in key {
                    emitter.write_u8(byte)?;
                }
                case_sites.push(emitter.current_offset());
                emitter.write_u32(0)?;
            }
            sites.push(case_sites);
        }
        let default_site = emitter.current_offset();
        emitter.write_u32(0)?;
        let base = emitter.current_offset();

        let mut end_patches = Vec::with_capacity(live.len());
        let mut default_done = false;
        for (position, (case, case_sites)) in live.iter().zip(&sites).enumerate() {
            for &site in case_sites {
                emitter.patch_table_entry(site, base);
            }
            // A case that matches everything is the default.
            if case.always {
                emitter.patch_table_entry(default_site, base);
                default_done = true;
            }
            let body = &self.cases[case.index].body;
            emitter.emit_statement(body)?;
            let is_last = position + 1 == live.len() && default_body.is_none();
            if !is_last && flow::completes(body) {
                emitter.write_op(ApicaBytecode::Jump)?;
                end_patches.push(emitter.emit_jump_placeholder()?);
            }
        }
        if !default_done {
            emitter.patch_table_entry(default_site, base);
            if let Some(body) = default_body {
                emitter.emit_statement(body)?;
            }
        }
        for patch in end_patches {
            emitter.patch_jump(patch)?;
        }
        Ok(())
    }
}
