//! Operations known at compile time to fail whenever they run.

use std::rc::Rc;
use apica_common::operations::{equals, repr_value};
use apica_common::results::Element;
use apica_common::values::Value;
use crate::core::analyzer::Analyzer;
use crate::nodes::node::{Node, NodeContent};
use crate::utils::position::Position;
use crate::utils::token::TokenKind;

/// What is known of the collection a constant holds.
#[derive(Debug, Clone)]
pub enum KnownContent {
    /// Number of elements of a list.
    Length(usize),
    /// Every key of a dict.
    Keys(Rc<[Value]>),
}

impl KnownContent {
    /// Content of a list or dict literal, `None` for anything else.
    pub fn of(node: &Node) -> Option<Self> {
        match &node.effective().content {
            // `[...a, 1]`: the length depends on `a`.
            NodeContent::ListLiteral(list)
                if list.items.iter().all(|item| crate::nodes::literals::list_literal::spread_operand_ref(item).is_none()) =>
            {
                Some(Self::Length(list.items.len()))
            }
            NodeContent::DictLiteral(dict) => {
                let keys: Option<Vec<Value>> = dict.entries.iter().map(|(key, _)| literal(key).cloned()).collect();
                Some(Self::Keys(keys?.into()))
            }
            _ => None,
        }
    }
}

fn literal(node: &Node) -> Option<&Value> {
    match &node.effective().content {
        NodeContent::Literal(literal) => Some(&literal.value),
        _ => None,
    }
}

/// Whether two keys are the same one in a dict, whose keys all have the same type.
pub fn are_same_key(left: &Value, right: &Value) -> bool {
    equals(&Element::init(left.clone()), &Element::init(right.clone()))
        .is_ok_and(|result| result.value == Value::Boolean(Some(true)))
}

/// Reports `left operator right` when its operands make it always throw. Two literals are
/// left to [`Analyzer::fold_binary`].
pub fn check_operation(operator: TokenKind, left: &Node, right: &Node, pos: Position, analyzer: &mut Analyzer) {
    use TokenKind as T;
    check_shift_amount(operator, left, right, pos, analyzer);
    let (left, right) = (literal(left), literal(right));
    if left.is_some() && right.is_some() {
        return;
    }
    let is_arithmetic = matches!(
        operator,
        T::Plus | T::PlusEquals | T::Minus | T::MinusEquals | T::Star | T::StarEquals | T::Slash | T::SlashEquals
            | T::Percent | T::PercentEquals | T::LeftShift | T::LeftShiftEquals | T::RightShift
            | T::RightShiftEquals | T::Ampersand | T::AmpersandEquals | T::Pipe | T::PipeEquals | T::Hat
            | T::HatEquals | T::Less | T::LessEquals | T::Greater | T::GreaterEquals
    );
    if is_arithmetic && [left, right].into_iter().flatten().any(Value::is_null) {
        analyzer.report_certain_failure(pos, "This operation always fails: one of its operands is null");
        return;
    }
    let Some(right) = right else {
        return;
    };
    let is_zero = match right {
        Value::Integer(Some(value)) => *value == 0,
        Value::UnsignedInteger(Some(value)) => *value == 0,
        Value::Float(Some(value)) => *value == 0.0,
        Value::Boolean(Some(value)) => !value,
        Value::Character(Some(value)) => *value == 0,
        _ => false,
    };
    match operator {
        T::Slash | T::SlashEquals | T::Percent | T::PercentEquals if is_zero => {
            analyzer.report_certain_failure(pos, "This operation always fails: division by zero");
        }
        T::LeftShift | T::LeftShiftEquals | T::RightShift | T::RightShiftEquals
            if matches!(right, Value::Integer(Some(value)) if *value < 0) =>
        {
            analyzer.report_certain_failure(pos, "This operation always fails: the right operand of a shift cannot be negative");
        }
        _ => {}
    }
}

/// Reports a shift by a constant amount that leaves no bit of the value: `1 << 70`. The
/// runtime gives 0 (or -1), which is never what such code means.
fn check_shift_amount(operator: TokenKind, left: &Node, right: &Node, pos: Position, analyzer: &mut Analyzer) {
    use TokenKind as T;
    if !matches!(operator, T::LeftShift | T::LeftShiftEquals | T::RightShift | T::RightShiftEquals) {
        return;
    }
    let amount = match literal(right) {
        Some(Value::Integer(Some(value))) if *value >= 0 => *value as u64,
        Some(Value::UnsignedInteger(Some(value))) => *value,
        Some(Value::Character(Some(value))) => u64::from(*value),
        _ => return,
    };
    let left_type = &left.effective().info.associated_type;
    let bits = if left_type.kind == apica_common::bytecodes::TypeBytecode::Char { 32 } else { 64 };
    if amount >= bits {
        analyzer.report_certain_failure(
            pos,
            format!(
                "A shift by {amount} leaves no bit of a {}-bit value: the amount must be less than {bits}",
                bits
            ),
        );
    }
}

/// Reports `collection[index]` when the collection is known not to hold the element.
pub fn check_index(collection: &Node, index: &Node, analyzer: &mut Analyzer) {
    let Some(key) = literal(index) else {
        return;
    };
    let target = collection.effective();
    let is_text = matches!(target.content, NodeContent::Literal(_));
    let content = match &target.content {
        NodeContent::Literal(text) => match &text.value {
            Value::String(Some(text)) => Some(KnownContent::Length(text.chars().count())),
            _ => None,
        },
        NodeContent::VarConstCall(call) => {
            analyzer.lookup_symbol(&call.name).and_then(|symbol| symbol.known_content.clone())
        }
        _ => KnownContent::of(target),
    };
    if let Some(message) = content.and_then(|content| missing_element(&content, is_text, key)) {
        analyzer.report_certain_failure(index.position, message);
    }
}

/// The error that looking for `key` in a collection throws, `None` when it holds it.
fn missing_element(content: &KnownContent, is_text: bool, key: &Value) -> Option<String> {
    match content {
        KnownContent::Length(length) => {
            let position = match key {
                Value::Integer(Some(value)) => i128::from(*value),
                Value::UnsignedInteger(Some(value)) => i128::from(*value),
                _ => return None,
            };
            // A negative index counts from the end.
            if (-(*length as i128)..*length as i128).contains(&position) {
                return None;
            }
            let element = if is_text { "character" } else { "element" };
            let plural = if *length == 1 { "" } else { "s" };
            Some(format!("Index {position} is always out of bounds: the collection has {length} {element}{plural}"))
        }
        KnownContent::Keys(keys) => {
            let is_missing = !key.is_null() && !keys.iter().any(|k| are_same_key(k, key));
            is_missing.then(|| format!("The key `{}` is never in this dict", repr_value(key)))
        }
    }
}
