//! Operators applied to types that do not support them, which would always throw at runtime:
//! `V() + V()` on structures, `"a" < "b"`, `Color.Red == Shape.Circle`…
//!
//! The rules follow the operations of the runtime (`apica_common::operations`). Values of an
//! unknown type (`any`) and `null` are left to the other checks.

use apica_common::bytecodes::TypeBytecode;
use apica_common::operations::repr_type;
use apica_common::values::TypeValue;
use crate::core::analyzer::Analyzer;
use crate::utils::position::Position;
use crate::utils::token::TokenKind;

/// `int`, `uint`, `float`, `bool` and `char`: every arithmetic operator mixes them.
fn is_scalar(kind: TypeBytecode) -> bool {
    matches!(
        kind,
        TypeBytecode::Int | TypeBytecode::UnsignedInt | TypeBytecode::Float | TypeBytecode::Bool | TypeBytecode::Char
    )
}

/// The integers of a shift or of a repetition count: scalars but `float`.
fn is_integral(kind: TypeBytecode) -> bool {
    is_scalar(kind) && kind != TypeBytecode::Float
}

/// How `op` is written.
fn symbol(op: TokenKind) -> &'static str {
    use TokenKind as T;
    match op {
        T::Plus => "+",
        T::Minus => "-",
        T::Star => "*",
        T::Slash => "/",
        T::Percent => "%",
        T::LeftShift => "<<",
        T::RightShift => ">>",
        T::Ampersand => "&",
        T::Pipe => "|",
        T::Hat => "^",
        T::Less => "<",
        T::LessEquals => "<=",
        T::Greater => ">",
        T::GreaterEquals => ">=",
        T::EqualsEquals => "==",
        T::BangEquals => "!=",
        T::Tilde => "~",
        T::PlusPlus => "++",
        T::MinusMinus => "--",
        _ => "?",
    }
}

/// The operator that `op` applies: `+` for `+=`.
pub(crate) fn base_operator(op: TokenKind) -> TokenKind {
    use TokenKind as T;
    match op {
        T::PlusEquals => T::Plus,
        T::MinusEquals => T::Minus,
        T::StarEquals => T::Star,
        T::SlashEquals => T::Slash,
        T::PercentEquals => T::Percent,
        T::LeftShiftEquals => T::LeftShift,
        T::RightShiftEquals => T::RightShift,
        T::AmpersandEquals => T::Ampersand,
        T::PipeEquals => T::Pipe,
        T::HatEquals => T::Hat,
        other => other,
    }
}

/// Reports `left op right` when the runtime cannot apply `op` to values of these types.
/// `report_unsupported` is false when the operation is folded, which reports its failure.
pub fn check_binary(
    op: TokenKind,
    left: &TypeValue,
    right: &TypeValue,
    report_unsupported: bool,
    pos: Position,
    analyzer: &mut Analyzer,
) {
    use TokenKind as T;
    let op = base_operator(op);
    let (l, r) = (left.kind, right.kind);
    let is_unknown = |kind| matches!(kind, TypeBytecode::Any | TypeBytecode::Null);
    if is_unknown(l) || is_unknown(r) {
        return;
    }
    if matches!(op, T::Pipe | T::Ampersand | T::Hat)
        && let (Some(a), Some(b)) = (&left.enum_name, &right.enum_name)
        && a != b
        && [a, b].iter().any(|name| analyzer.enums.get(&***name).is_some_and(|e| e.is_flag))
    {
        analyzer.report_error(
            pos,
            format!("Cannot combine values of two different flags or enumerations, {} and {}", repr_type(left), repr_type(right)),
        );
        return;
    }
    let supported = match op {
        T::Plus => is_scalar(l) && is_scalar(r) || l == TypeBytecode::String,
        T::Minus | T::Slash | T::Percent | T::Ampersand | T::Pipe | T::Hat => is_scalar(l) && is_scalar(r),
        T::Star => is_integral(r) && (is_scalar(l) || matches!(l, TypeBytecode::String | TypeBytecode::List)) || is_scalar(l) && is_scalar(r),
        T::LeftShift | T::RightShift => is_integral(l) && is_integral(r),
        T::Less | T::LessEquals | T::Greater | T::GreaterEquals => is_scalar(l) && is_scalar(r),
        T::EqualsEquals | T::BangEquals => {
            if let (Some(a), Some(b)) = (&left.enum_name, &right.enum_name)
                && a != b
            {
                analyzer.report_error(
                    pos,
                    format!("Cannot compare values of two different enumerations, {} and {}", repr_type(left), repr_type(right)),
                );
                return;
            }
            is_scalar(l) && is_scalar(r) || l == r
        }
        _ => return,
    };
    if !supported && report_unsupported {
        analyzer.report_error(
            pos,
            format!("Operator `{}` cannot be applied to {} and {}", symbol(op), repr_type(left), repr_type(right)),
        );
    }
}

/// Reports `op operand` (`-x`, `~x`, `++x`…) when the runtime cannot apply `op` to it.
pub fn check_unary(op: TokenKind, operand: &TypeValue, pos: Position, analyzer: &mut Analyzer) {
    use TokenKind as T;
    let kind = operand.kind;
    if matches!(kind, TypeBytecode::Any | TypeBytecode::Null) {
        return;
    }
    let supported = match op {
        T::Minus => is_scalar(kind),
        T::Tilde => is_integral(kind),
        T::PlusPlus | T::MinusMinus => matches!(
            kind,
            TypeBytecode::Int | TypeBytecode::UnsignedInt | TypeBytecode::Float | TypeBytecode::Char
        ),
        _ => return,
    };
    if !supported {
        analyzer.report_error(pos, format!("Operator `{}` cannot be applied to {}", symbol(op), repr_type(operand)));
    }
}
