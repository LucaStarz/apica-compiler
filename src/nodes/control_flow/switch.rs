use std::io::Write;
use apica_common::bytecodes::{ApicaBytecode, SwitchKey, TypeBytecode};
use apica_common::operations::{equals, repr_type, repr_value};
use std::cmp::Ordering;
use crate::nodes::literals::literal::NodeLiteral;
use crate::utils::token::TokenKind;
use apica_common::results::Element;
use apica_common::utils::{InternalError, boolean_state};
use apica_common::values::{TypeValue, Value};
use crate::core::analyzer::Analyzer;
use crate::core::emitter::Emitter;
use crate::core::flow;
use crate::core::walk::span;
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
    /// Set by the analyzer: without a `default`, the cases handle every member of the
    /// enumeration.
    pub is_exhaustive: bool,
}

/// A case that can run.
struct LiveCase<'n> {
    /// Index in [`NodeSwitch::cases`].
    index: usize,
    /// The values to compare with the one of the `switch`.
    tested: Vec<&'n Node>,
    /// Whether the case runs even when none of them is equal.
    always: bool,
}

/// How two known values compare, when they can be.
fn compare_ordered(left: &Value, right: &Value) -> Option<Ordering> {
    let (left, right) = (Element::init(left.clone()), Element::init(right.clone()));
    let less = boolean_state(&apica_common::operations::less_than(&left, &right).ok()?.value);
    let equal = boolean_state(&equals(&left, &right).ok()?.value);
    Some(if less { Ordering::Less } else if equal { Ordering::Equal } else { Ordering::Greater })
}

/// The bounds of a range `case start..end:`, if `value` is one.
pub fn case_range(value: &Node) -> Option<(&Node, &Node)> {
    match &value.content {
        NodeContent::BinaryOp(op) if op.operator == TokenKind::DotDot => Some((&op.left, op.right.as_deref()?)),
        _ => None,
    }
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

    /// The cases that can run, in order. A value known to differ from the one of the `switch`
    /// is left out, and nothing is tested after a case that always matches.
    fn live_cases(&self) -> Vec<LiveCase<'_>> {
        let mut live = Vec::with_capacity(self.cases.len());
        for (index, case) in self.cases.iter().enumerate() {
            let mut tested = Vec::with_capacity(case.values.len());
            let mut always = false;
            for value in &case.values {
                match self.known_match(value) {
                    Some(false) => {}
                    Some(true) => {
                        always = true;
                        break;
                    }
                    None => tested.push(value),
                }
            }
            if always || !tested.is_empty() {
                live.push(LiveCase { index, tested, always });
            }
            if always {
                break;
            }
        }
        // The previous cases handle everything else: nothing is left to compare.
        if self.is_exhaustive
            && let Some(last) = live.last_mut()
            && last.tested.iter().all(|value| matches!(value.effective().content, NodeContent::Literal(_)))
        {
            last.tested.clear();
            last.always = true;
        }
        live
    }

    /// Bodies of the branches that can run, `default` included.
    pub fn live_bodies(&self) -> impl Iterator<Item = &Node> {
        let live = self.live_cases();
        let is_default_dead = live.last().is_some_and(|case| case.always);
        live.into_iter()
            .map(|case| &*self.cases[case.index].body)
            .chain(self.default_body.as_deref().filter(move |_| !is_default_dead))
    }

    /// Whether one of the branches runs, whatever the value.
    pub fn always_runs_a_branch(&self) -> bool {
        self.is_exhaustive || self.default_body.is_some() || self.live_cases().last().is_some_and(|case| case.always)
    }

    /// Whether a case value equals the one of the `switch`, when both are known.
    fn known_match(&self, case: &Node) -> Option<bool> {
        if let Some((start, end)) = case_range(case) {
            let (NodeContent::Literal(value), NodeContent::Literal(start), NodeContent::Literal(end)) =
                (&self.value.effective().content, &start.effective().content, &end.effective().content)
            else {
                return None;
            };
            let from = compare_ordered(&value.value, &start.value)?;
            let to = compare_ordered(&value.value, &end.value)?;
            return Some(from != Ordering::Less && to == Ordering::Less);
        }
        let (NodeContent::Literal(value), NodeContent::Literal(case)) =
            (&self.value.effective().content, &case.effective().content)
        else {
            return None;
        };
        let result = equals(&Element::init(value.value.clone()), &Element::init(case.value.clone())).ok()?;
        Some(boolean_state(&result.value))
    }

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

    /// Warns about the branches that never run because the value is known.
    fn report_dead_branches(&self, analyzer: &mut Analyzer) {
        let NodeContent::Literal(literal) = &self.value.effective().content else {
            return;
        };
        let live = self.live_cases();
        let is_default_dead = self.default_body.is_some() && live.last().is_some_and(|l| l.always);
        if live.len() == self.cases.len() && !is_default_dead {
            return;
        }
        let dead_cases = self.cases.iter().enumerate().filter(|(index, _)| !live.iter().any(|l| l.index == *index));
        let dead_default = self.default_body.iter().filter(|_| is_default_dead);
        for body in dead_cases.map(|(_, case)| &case.body).chain(dead_default) {
            analyzer.mark_unused_code(span(body));
        }
        if live.iter().all(|case| case.tested.is_empty()) {
            let outcome = match (live.first(), &self.default_body) {
                (Some(_), _) => "the other branches never run and are not compiled",
                (None, Some(_)) => "only `default` runs, the other branches are not compiled",
                (None, None) => "no branch ever runs, the `switch` is not compiled",
            };
            analyzer.report_warning(
                self.value.position,
                format!("The value of this `switch` is always `{}`: {outcome}", repr_value(&literal.value)),
            );
            return;
        }
        for (index, case) in self.cases.iter().enumerate() {
            if let Some(value) = case.values.first()
                && !live.iter().any(|l| l.index == index)
            {
                analyzer.report_warning(value.position, "This `case` never runs and is not compiled");
            }
        }
        if is_default_dead {
            analyzer.report_warning(
                self.value.position,
                "A `case` of this `switch` always matches: `default` never runs and is not compiled",
            );
        }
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

        let mut seen: Vec<(Value, Position)> = Vec::new();
        for case in &mut self.cases {
            for value in &mut case.values {
                if let NodeContent::BinaryOp(range) = &mut value.content
                    && range.operator == TokenKind::DotDot
                {
                    range.left.analyze(analyzer)?;
                    if let Some(end) = &mut range.right {
                        end.analyze(analyzer)?;
                    }
                    Self::check_case_range(value, &switch_type, analyzer);
                    continue;
                }
                value.analyze(analyzer)?;
                Self::check_case_value(value, &switch_type, &mut seen, analyzer);
            }
            case.body.analyze(analyzer)?;
        }
        if let Some(body) = &mut self.default_body {
            body.analyze(analyzer)?;
        }
        self.report_dead_branches(analyzer);
        self.check_members(&switch_type, analyzer);

        info.associated_type = Analyzer::make_simple_type(TypeBytecode::Null, true);
        Ok(())
    }

    /// A `switch` on an enumeration without `default` must handle each of its members, and
    /// null if the value can be null.
    fn check_members(&mut self, switch_type: &TypeValue, analyzer: &mut Analyzer) {
        const MAX_LISTED: usize = 5;
        let is_known = matches!(self.value.effective().content, NodeContent::Literal(_));
        if is_known {
            return;
        }
        let Some(enumeration) = switch_type.enum_name.as_deref().and_then(|name| analyzer.enums.get(name)) else {
            return;
        };
        // A flag also takes the combinations of its members: no `switch` handles them all.
        if enumeration.is_flag {
            return;
        }
        let handled: Vec<&Value> = self
            .cases
            .iter()
            .flat_map(|case| &case.values)
            .filter_map(|value| match &value.effective().content {
                NodeContent::Literal(literal) => Some(&literal.value),
                _ => None,
            })
            .collect();
        let mut missing: Vec<&str> = Vec::new();
        let mut values = Vec::new();
        for member in &enumeration.members {
            let value = Value::UnsignedInteger(Some(member.value));
            // Members with the same value are the same case.
            if !values.contains(&member.value) && !handled.iter().any(|h| Self::are_equal(h, &value)) {
                missing.push(&member.name);
            }
            values.push(member.value);
        }
        if switch_type.is_nullable && !handled.iter().any(|value| value.is_null()) {
            missing.push("null");
        }
        if let Some(default) = self.default_body.as_deref() {
            if missing.is_empty() {
                analyzer.report_warning(
                    default.position,
                    format!("This `default` never runs: the cases handle every value of {}", repr_type(switch_type)),
                );
            }
            return;
        }
        // Also when members are missing: that is the only error to report.
        self.is_exhaustive = true;
        if missing.is_empty() {
            return;
        }

        let mut listed: Vec<String> = missing.iter().take(MAX_LISTED).map(|name| format!("`{name}`")).collect();
        match missing.len().saturating_sub(MAX_LISTED) {
            0 => {}
            1 => listed.push("1 other".to_string()),
            others => listed.push(format!("{others} others")),
        }
        let last = listed.pop().unwrap_or_default();
        let (names, verb) = if listed.is_empty() {
            (last, "is")
        } else {
            (format!("{} and {last}", listed.join(", ")), "are")
        };
        analyzer.report_error(
            self.value.position,
            format!("This `switch` on {} has no `default`: {names} {verb} not handled", repr_type(switch_type)),
        );
    }

    fn are_equal(left: &Value, right: &Value) -> bool {
        equals(&Element::init(left.clone()), &Element::init(right.clone()))
            .is_ok_and(|result| result.value == Value::Boolean(Some(true)))
    }

    /// A case value must be comparable to the value of the `switch`, and a constant one
    /// must not repeat a previous case, which would always win.
    /// `case start..end:` needs numbers or characters, of the type of the `switch`.
    fn check_case_range(value: &Node, switch_type: &TypeValue, analyzer: &mut Analyzer) {
        let Some((start, end)) = case_range(value) else {
            return;
        };
        let is_ordered = |ty: &TypeValue| {
            ty.enum_name.is_none()
                && matches!(ty.kind, TypeBytecode::Int | TypeBytecode::UnsignedInt | TypeBytecode::Float | TypeBytecode::Char)
        };
        if switch_type.kind != TypeBytecode::Any && !is_ordered(switch_type) {
            analyzer.report_error(
                value.position,
                format!("A range in a `case` needs a `switch` on numbers or characters, not on {}", repr_type(switch_type)),
            );
            return;
        }
        for bound in [start, end] {
            let mut bound_type = bound.effective().info.associated_type.clone();
            bound_type.is_nullable = false;
            if !is_ordered(&bound_type) || !Analyzer::is_type_compatible(switch_type, &bound_type) {
                analyzer.report_error(
                    bound.position,
                    format!("A bound of type {} cannot limit a range of {}", repr_type(&bound_type), repr_type(switch_type)),
                );
                return;
            }
        }
        if let (NodeContent::Literal(from), NodeContent::Literal(to)) = (&start.effective().content, &end.effective().content)
            && compare_ordered(&from.value, &to.value).is_some_and(|order| order != Ordering::Less)
        {
            analyzer.report_warning(value.position, "This range is always empty: no value of the `switch` is in it");
        }
    }

    fn check_case_value(
        value: &Node,
        switch_type: &TypeValue,
        seen: &mut Vec<(Value, Position)>,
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
            if let Some((_, first)) = seen.iter().find(|(v, _)| Self::are_equal(v, &literal.value)) {
                analyzer.report_error_with(
                    position,
                    format!("Duplicate case value `{}`", repr_value(&literal.value)),
                    vec![(*first, "first handled here".to_string())],
                );
            } else {
                seen.push((literal.value.clone(), position));
            }
        }
    }
}
