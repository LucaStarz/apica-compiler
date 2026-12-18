//! The operators: the type of their result, and their value when it is known.

use apica_common::operations as ops;
use apica_common::bytecodes::TypeBytecode;
use apica_common::results::{Element, Signal};
use apica_common::values::{TypeValue, Value};
use crate::utils::constants::errors::analyzer as anl_errors;
use crate::utils::position::Position;
use crate::utils::token::TokenKind;
use super::Analyzer;

impl<'a> Analyzer<'a> {
    pub fn fold_unary(&self, op: TokenKind, operand: &Value) -> Option<Value> {
        let elem = Element::init(operand.clone());
        let res = match op {
            TokenKind::Bang => ops::logical_not(&elem),
            TokenKind::Tilde => ops::bitwise_not(&elem),
            TokenKind::Minus => {
                let zero = Element::init(Value::Integer(Some(0)));
                ops::subtract(&zero, &elem)
            }
            _ => return None,
        };
        res.ok().map(|e| e.value)
    }

    /// Result of an operator on two known values, `None` when it cannot be computed at
    /// compile time.
    pub fn evaluate_binary(op: TokenKind, left: &Value, right: &Value) -> Option<Result<Value, Signal>> {
        let left_elem = Element::init(left.clone());
        let right_elem = Element::init(right.clone());

        let res = match op {
            TokenKind::Plus => ops::add(&left_elem, &right_elem),
            TokenKind::Minus => ops::subtract(&left_elem, &right_elem),
            TokenKind::Star => ops::multiply(&left_elem, &right_elem),
            TokenKind::Slash => ops::divide(&left_elem, &right_elem),
            TokenKind::Percent => ops::modulo(&left_elem, &right_elem),
            TokenKind::LeftShift => ops::left_shift(&left_elem, &right_elem),
            TokenKind::RightShift => ops::right_shift(&left_elem, &right_elem),
            TokenKind::Ampersand => ops::bitwise_and(&left_elem, &right_elem),
            TokenKind::Pipe => ops::bitwise_or(&left_elem, &right_elem),
            TokenKind::Hat => ops::bitwise_xor(&left_elem, &right_elem),
            TokenKind::EqualsEquals => ops::equals(&left_elem, &right_elem),
            TokenKind::BangEquals => ops::not_equals(&left_elem, &right_elem),
            TokenKind::Less => ops::less_than(&left_elem, &right_elem),
            TokenKind::LessEquals => ops::less_or_equals(&left_elem, &right_elem),
            TokenKind::Greater => ops::greater_than(&left_elem, &right_elem),
            TokenKind::GreaterEquals => ops::greater_or_equals(&left_elem, &right_elem),
            TokenKind::AmpersandAmpersand => Ok(ops::logical_and(&left_elem, &right_elem)),
            TokenKind::PipePipe => Ok(ops::logical_or(&left_elem, &right_elem)),
            _ => return None,
        };
        Some(res.map(|element| element.value))
    }

    pub fn fold_binary(
        &mut self,
        op: TokenKind,
        left: &Value,
        right: &Value,
        pos: Position,
    ) -> Option<Value> {
        match Self::evaluate_binary(op, left, right)? {
            Ok(value) => {
                self.check_overflow(op, left, right, &value, pos);
                Some(value)
            }
            Err(sig) => {
                let details = if let Value::Error(e) = &sig.value {
                    e.details.as_deref().unwrap_or(anl_errors::ANL_INVALID_CONSTANT_OPERATION)
                } else {
                    anl_errors::ANL_INVALID_CONSTANT_OPERATION
                };
                self.report_certain_failure(pos, details.to_string());
                None
            }
        }
    }

    /// Warns when the result of an operation on two integer constants does not fit its type.
    fn check_overflow(&mut self, op: TokenKind, left: &Value, right: &Value, result: &Value, pos: Position) {
        let number = |value: &Value| match value {
            Value::Integer(Some(value)) => Some(i128::from(*value)),
            Value::UnsignedInteger(Some(value)) => Some(i128::from(*value)),
            _ => None,
        };
        let (Some(left), Some(right), Some(result)) = (number(left), number(right), number(result)) else {
            return;
        };
        let exact = match op {
            TokenKind::Plus => left.checked_add(right),
            TokenKind::Minus => left.checked_sub(right),
            TokenKind::Star => left.checked_mul(right),
            _ => return,
        };
        if exact != Some(result) && !self.in_dead_code {
            let exact = exact.map_or_else(|| "a larger number".to_string(), |value| value.to_string());
            self.report_warning(
                pos,
                format!("This operation overflows its integer type: it gives {result} instead of {exact}"),
            );
        }
    }

    #[inline]
    pub const fn is_assignment_operator(op: TokenKind) -> bool {
        matches!(
            op,
            TokenKind::Equals
            | TokenKind::PlusEquals
            | TokenKind::MinusEquals
            | TokenKind::StarEquals
            | TokenKind::SlashEquals
            | TokenKind::PercentEquals
            | TokenKind::LeftShiftEquals
            | TokenKind::RightShiftEquals
            | TokenKind::AmpersandEquals
            | TokenKind::PipeEquals
            | TokenKind::HatEquals
        )
    }

    /// Type of `left op right`. Arithmetic on enumeration values or handles gives plain
    /// numbers.
    pub fn infer_binary_type(op: TokenKind, left: TypeValue, right: TypeValue) -> TypeValue {
        Self::infer_binary_kind(op, left, right).without_nominal()
    }

    fn infer_binary_kind(op: TokenKind, left: TypeValue, right: TypeValue) -> TypeValue {
        match op {
            TokenKind::EqualsEquals
            | TokenKind::BangEquals
            | TokenKind::Less
            | TokenKind::LessEquals
            | TokenKind::Greater
            | TokenKind::GreaterEquals
            | TokenKind::AmpersandAmpersand
            | TokenKind::PipePipe => Self::make_simple_type(TypeBytecode::Bool, false),
            TokenKind::Plus => {
                if left.kind == TypeBytecode::String {
                    Self::make_simple_type(TypeBytecode::String, false)
                } else if left.kind == TypeBytecode::Float || right.kind == TypeBytecode::Float {
                    Self::make_simple_type(TypeBytecode::Float, false)
                } else if left.kind == TypeBytecode::Int || right.kind == TypeBytecode::Int {
                    Self::make_simple_type(TypeBytecode::Int, false)
                } else {
                    left
                }
            }
            TokenKind::Minus | TokenKind::Star | TokenKind::Slash | TokenKind::Percent => {
                if left.kind == TypeBytecode::Float || right.kind == TypeBytecode::Float {
                    Self::make_simple_type(TypeBytecode::Float, false)
                } else if left.kind == TypeBytecode::Int || right.kind == TypeBytecode::Int {
                    Self::make_simple_type(TypeBytecode::Int, false)
                } else {
                    left
                }
            }
            _ => left,
        }
    }
}
