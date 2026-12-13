//! Comparisons whose result does not depend on the values, or is not reliable.

use apica_common::bytecodes::TypeBytecode;
use apica_common::operations::repr_type;
use apica_common::values::Value;
use crate::core::analyzer::Analyzer;
use crate::core::walk::{is_repeatable, is_same};
use crate::nodes::node::{Node, NodeContent};
use crate::nodes::operations::binary_op::NodeBinaryOperation;
use crate::utils::position::Position;
use crate::utils::token::TokenKind;

const ALWAYS_TRUE: &str = "This comparison is always true";
const ALWAYS_FALSE: &str = "This comparison is always false";
const WITH_ITSELF: &str = "it compares a value with itself";

/// Checks `op`, whose operands are analyzed. At most one warning.
pub fn check(op: &NodeBinaryOperation, pos: Position, analyzer: &mut Analyzer) {
    let Some(right) = op.right.as_deref() else {
        return;
    };
    let (left_value, right_value) = (literal(&op.left), literal(right));
    let is_logical = matches!(op.operator, TokenKind::AmpersandAmpersand | TokenKind::PipePipe);
    if !is_logical && !is_comparison(op.operator) {
        return;
    }
    if is_float_result(op, right) {
        let operator = if op.operator == TokenKind::EqualsEquals { "==" } else { "!=" };
        analyzer.report_warning(
            pos,
            format!(
                "`{operator}` is not reliable on a computed float (`0.1 + 0.2` is not `0.3`): compare the difference \
                 with a small value"
            ),
        );
        return;
    }
    if left_value.is_some() && right_value.is_some() {
        return;
    }

    let left_type = &op.left.effective().info.associated_type;
    if is_repeatable(&op.left) && is_same(&op.left, right) {
        let message = match op.operator {
            TokenKind::AmpersandAmpersand | TokenKind::PipePipe => "Both operands are the same".to_string(),
            // `NaN` is the only value different from itself.
            _ if matches!(left_type.kind, TypeBytecode::Float | TypeBytecode::Any) => return,
            TokenKind::EqualsEquals | TokenKind::LessEquals | TokenKind::GreaterEquals => {
                format!("{ALWAYS_TRUE}: {WITH_ITSELF}")
            }
            _ => format!("{ALWAYS_FALSE}: {WITH_ITSELF}"),
        };
        analyzer.report_warning(pos, message);
        return;
    }

    // `value == null`
    if matches!(op.operator, TokenKind::EqualsEquals | TokenKind::BangEquals) {
        let other = match (left_value, right_value) {
            (_, Some(value)) if value.is_null() => Some(&*op.left),
            (Some(value), _) if value.is_null() => Some(right),
            _ => None,
        };
        if let Some(other) = other {
            let other = &other.effective().info;
            let known = !other.is_void && !other.associated_type.is_nullable;
            if known && !matches!(other.associated_type.kind, TypeBytecode::Any | TypeBytecode::Null) {
                let message = if op.operator == TokenKind::EqualsEquals { ALWAYS_FALSE } else { ALWAYS_TRUE };
                let message = format!("{message}: a value of type {} is never null", repr_type(&other.associated_type));
                analyzer.report_warning(pos, message);
            }
            return;
        }
    }

    // The operands of `a && b` are checked on their own: only what they make together.
    if is_logical && [&*op.left, right].iter().any(|side| known_result(side, op.operator).is_some()) {
        return;
    }
    let result = if is_logical { known_chain(op) } else { known_comparison(op) };
    let message = match (is_logical, result) {
        (_, None) => return,
        (true, Some(true)) => "This condition is always true: its comparisons cover every value".to_string(),
        (true, Some(false)) => "This condition is always false: its comparisons exclude each other".to_string(),
        (false, Some(true)) => format!("{ALWAYS_TRUE}: a `uint` is never negative"),
        (false, Some(false)) => format!("{ALWAYS_FALSE}: a `uint` is never negative"),
    };
    analyzer.report_warning(pos, message);
}

fn literal(node: &Node) -> Option<&Value> {
    match &node.effective().content {
        NodeContent::Literal(literal) => Some(&literal.value),
        _ => None,
    }
}

fn is_comparison(operator: TokenKind) -> bool {
    matches!(
        operator,
        TokenKind::EqualsEquals
            | TokenKind::BangEquals
            | TokenKind::Less
            | TokenKind::LessEquals
            | TokenKind::Greater
            | TokenKind::GreaterEquals
    )
}

/// Whether `op` is `==` or `!=` on the result of a calculation on floats that can be rounded.
/// `x % 1.0`, `x * 2` and `x / 8` are exact.
fn is_float_result(op: &NodeBinaryOperation, right: &Node) -> bool {
    let is_float = |node: &Node| node.effective().info.associated_type.kind == TypeBytecode::Float;
    let is_power_of_two = |node: &Node| {
        literal(node).and_then(Number::of).map(|number| number.as_f64().abs().log2()).is_some_and(|log| log.fract() == 0.0)
    };
    let is_calculation = |node: &Node| match &node.content {
        NodeContent::BinaryOp(inner) if is_float(node) => match inner.operator {
            TokenKind::Plus | TokenKind::Minus => true,
            TokenKind::Star => ![Some(&*inner.left), inner.right.as_deref()].into_iter().flatten().any(is_power_of_two),
            TokenKind::Slash => !inner.right.as_deref().is_some_and(is_power_of_two),
            _ => false,
        },
        _ => false,
    };
    matches!(op.operator, TokenKind::EqualsEquals | TokenKind::BangEquals)
        && (is_calculation(&op.left) || is_calculation(right))
        && ![&*op.left, right].iter().any(|side| literal(side).is_some_and(Value::is_null))
}

/// `variable operator literal`, the variable being on the left.
struct Bound<'n> {
    subject: &'n Node,
    operator: TokenKind,
    limit: Number,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Number {
    Whole(i128),
    Decimal(f64),
}

impl Number {
    fn of(value: &Value) -> Option<Self> {
        match value {
            Value::Integer(Some(value)) => Some(Self::Whole(i128::from(*value))),
            Value::UnsignedInteger(Some(value)) => Some(Self::Whole(i128::from(*value))),
            Value::Float(Some(value)) if value.is_finite() => Some(Self::Decimal(*value)),
            _ => None,
        }
    }

    fn as_f64(self) -> f64 {
        match self {
            Self::Whole(value) => value as f64,
            Self::Decimal(value) => value,
        }
    }
}

impl<'n> Bound<'n> {
    fn of(op: &'n NodeBinaryOperation) -> Option<Self> {
        let right = op.right.as_deref()?;
        if !is_comparison(op.operator) {
            return None;
        }
        let (subject, operator, limit) = match (literal(&op.left), literal(right)) {
            (None, Some(limit)) => (&*op.left, op.operator, limit),
            (Some(limit), None) => {
                let mirrored = match op.operator {
                    TokenKind::Less => TokenKind::Greater,
                    TokenKind::LessEquals => TokenKind::GreaterEquals,
                    TokenKind::Greater => TokenKind::Less,
                    TokenKind::GreaterEquals => TokenKind::LessEquals,
                    other => other,
                };
                (right, mirrored, limit)
            }
            _ => return None,
        };
        is_repeatable(subject).then_some(())?;
        Some(Self { subject, operator, limit: Number::of(limit)? })
    }

    fn accepts(&self, value: Number) -> bool {
        let order = match (value, self.limit) {
            (Number::Whole(value), Number::Whole(limit)) => Some(value.cmp(&limit)),
            (value, limit) => value.as_f64().partial_cmp(&limit.as_f64()),
        };
        order.is_some_and(|order| match self.operator {
            TokenKind::EqualsEquals => order.is_eq(),
            TokenKind::BangEquals => order.is_ne(),
            TokenKind::Less => order.is_lt(),
            TokenKind::LessEquals => order.is_le(),
            TokenKind::Greater => order.is_gt(),
            _ => order.is_ge(),
        })
    }
}

/// `uint >= 0`
fn known_comparison(op: &NodeBinaryOperation) -> Option<bool> {
    let bound = Bound::of(op)?;
    let is_uint = bound.subject.effective().info.associated_type.kind == TypeBytecode::UnsignedInt;
    (is_uint && matches!(bound.limit, Number::Whole(_))).then(|| result_of(&[bound], true)).flatten()
}

fn known_result(node: &Node, operator: TokenKind) -> Option<bool> {
    match &node.content {
        NodeContent::BinaryOp(op) if op.operator == operator => known_chain(op),
        NodeContent::BinaryOp(op) => known_comparison(op),
        _ => None,
    }
}

/// `x > 5 && x < 2` is always false, `x != 1 || x != 2` always true.
fn known_chain(op: &NodeBinaryOperation) -> Option<bool> {
    let is_and = op.operator == TokenKind::AmpersandAmpersand;
    let mut bounds = Vec::new();
    collect(op, op.operator, &mut bounds);
    while let Some(first) = bounds.pop() {
        let (mut group, others): (Vec<Bound>, Vec<Bound>) =
            bounds.into_iter().partition(|other| is_same(first.subject, other.subject));
        bounds = others;
        group.push(first);
        if group.len() > 1 && result_of(&group, is_and) == Some(!is_and) {
            return Some(!is_and);
        }
    }
    None
}

fn collect<'n>(op: &'n NodeBinaryOperation, operator: TokenKind, bounds: &mut Vec<Bound<'n>>) {
    for side in [Some(&*op.left), op.right.as_deref()].into_iter().flatten() {
        if let NodeContent::BinaryOp(inner) = &side.content {
            if inner.operator == operator {
                collect(inner, operator, bounds);
            } else {
                bounds.extend(Bound::of(inner));
            }
        }
    }
}

/// Result of comparisons of one variable joined by `&&` (or `||`), when it is the same for
/// every value. It can only change around the limits: trying the values next to them is enough.
fn result_of(bounds: &[Bound], is_and: bool) -> Option<bool> {
    let kind = bounds.first()?.subject.effective().info.associated_type.kind;
    let mut samples: Vec<Number> = Vec::new();
    match kind {
        TypeBytecode::Int | TypeBytecode::UnsignedInt => {
            for bound in bounds {
                let Number::Whole(limit) = bound.limit else {
                    return None;
                };
                let around = [limit - 1, limit, limit + 1];
                samples.extend(around.map(Number::Whole));
            }
            let range = if kind == TypeBytecode::Int {
                i128::from(i64::MIN)..=i128::from(i64::MAX)
            } else {
                samples.push(Number::Whole(0));
                0..=i128::from(u64::MAX)
            };
            samples.retain(|sample| matches!(sample, Number::Whole(value) if range.contains(value)));
        }
        TypeBytecode::Float => {
            let mut limits: Vec<f64> = bounds.iter().map(|bound| bound.limit.as_f64()).collect();
            limits.sort_by(f64::total_cmp);
            let (first, last) = (*limits.first()?, *limits.last()?);
            samples.extend(limits.windows(2).map(|pair| Number::Decimal(pair[0] / 2.0 + pair[1] / 2.0)));
            samples.extend(limits.iter().copied().map(Number::Decimal));
            samples.extend([f64::NEG_INFINITY, first - 1.0, last + 1.0, f64::INFINITY].map(Number::Decimal));
        }
        _ => return None,
    }
    let mut results = samples.iter().map(|&sample| {
        if is_and {
            bounds.iter().all(|bound| bound.accepts(sample))
        } else {
            bounds.iter().any(|bound| bound.accepts(sample))
        }
    });
    let first = results.next()?;
    results.all(|result| result == first).then_some(first)
}
