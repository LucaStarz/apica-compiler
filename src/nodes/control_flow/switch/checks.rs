//! Checks of the cases.

use std::cmp::Ordering;
use apica_common::bytecodes::TypeBytecode;
use apica_common::operations::{equals, repr_type, repr_value};
use apica_common::results::Element;
use apica_common::utils::{InternalError, boolean_state};
use apica_common::values::{TypeValue, Value};
use crate::core::analyzer::Analyzer;
use crate::core::walk::span;
use crate::nodes::node::{Node, NodeContent, NodeInfo};
use crate::utils::position::Position;
use crate::utils::token::TokenKind;
use super::{NodeSwitch, case_range};

/// How two known values compare, when they can be.
pub(super) fn compare_ordered(left: &Value, right: &Value) -> Option<Ordering> {
    let (left, right) = (Element::init(left.clone()), Element::init(right.clone()));
    let less = boolean_state(&apica_common::operations::less_than(&left, &right).ok()?.value);
    let equal = boolean_state(&equals(&left, &right).ok()?.value);
    Some(if less { Ordering::Less } else if equal { Ordering::Equal } else { Ordering::Greater })
}

impl NodeSwitch {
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
