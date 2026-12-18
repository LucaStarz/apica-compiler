//! Calls of builtins computed at compile time: what they work on is known.

use apica_common::bytecodes::{BuiltinFunctionBytecode, BuiltinMethodBytecode};
use apica_common::operations::{functions, read_methods};
use apica_common::results::Element;
use apica_common::values::{TypeValue, Value};
use crate::core::analyzer::Analyzer;
use crate::core::effects;
use crate::nodes::literals::literal::NodeLiteral;
use crate::nodes::node::{Node, NodeContent, NodeInfo};
use crate::nodes::operations::certain_errors::{KnownContent, are_same_key};
use crate::utils::optimized::OptimizedResultModifier;
use crate::utils::position::Position;

/// Size of the longest text written in the program in place of the call that gives it: a
/// `"-".repeat(1000)` is shorter than its result.
const MAX_TEXT_BYTES: usize = 256;

/// Value of `node`, or of the argument it is, when it is a constant.
fn known_value(node: &Node) -> Option<&Value> {
    match &node.effective().content {
        NodeContent::Literal(literal) => Some(&literal.value),
        NodeContent::Parameter(parameter) if !parameter.spread => known_value(&parameter.expression),
        _ => None,
    }
}

fn known_arguments(parameters: &[Node]) -> Option<Vec<Element>> {
    parameters.iter().map(|parameter| known_value(parameter).cloned().map(Element::init)).collect()
}

/// Whether `value` can be written in the program: a number, a text…
pub(crate) fn is_writable(value: &Value) -> bool {
    match value {
        Value::Integer(Some(_)) | Value::UnsignedInteger(Some(_)) | Value::Boolean(Some(_)) | Value::Character(Some(_)) => true,
        Value::Float(Some(value)) => value.is_finite(),
        Value::String(Some(text)) => text.len() <= MAX_TEXT_BYTES,
        _ => false,
    }
}

/// Replaces the analyzed expression described by `info` with `value`.
pub(crate) fn replace(info: &mut NodeInfo, value: Value, position: Position) {
    let mut literal = Node::create(NodeContent::Literal(NodeLiteral { value }), position);
    literal.info.associated_type = info.associated_type.clone();
    literal.info.optimized_modifier = OptimizedResultModifier::LITERAL;
    info.optimized_result = Some(Box::new(literal));
}

/// Computes `APICA::Function(parameters)` now if its arguments are known and it only depends on
/// them. A call that fails is left to the program, which can catch the error.
pub fn fold_function(
    bytecode: BuiltinFunctionBytecode,
    parameters: &[Node],
    info: &mut NodeInfo,
    position: Position,
) {
    if info.optimized_result.is_some() || !functions::is_pure(bytecode) {
        return;
    }
    let Some(arguments) = known_arguments(parameters) else {
        return;
    };
    if let Some(Ok(result)) = functions::call_function(bytecode, &arguments)
        && is_writable(&result.value)
    {
        replace(info, result.value, position);
    }
}

/// Computes `receiver.method(parameters)` now if the receiver and the arguments are known, or if
/// only the size of the receiver matters and it never changes.
pub fn fold_method(
    receiver: &Node,
    method: BuiltinMethodBytecode,
    parameters: &[Node],
    info: &mut NodeInfo,
    position: Position,
    analyzer: &Analyzer,
) {
    if info.optimized_result.is_some() {
        return;
    }
    let value = match method {
        BuiltinMethodBytecode::Length | BuiltinMethodBytecode::IsEmpty
            if let Some(length) = known_length(receiver, analyzer) =>
        {
            Some(match method {
                BuiltinMethodBytecode::Length => Value::UnsignedInteger(Some(length as u64)),
                _ => Value::Boolean(Some(length == 0)),
            })
        }
        _ => known_result(receiver, method, parameters),
    };
    if let Some(value) = value.filter(is_writable) {
        replace(info, value, position);
    }
}

fn known_result(receiver: &Node, method: BuiltinMethodBytecode, parameters: &[Node]) -> Option<Value> {
    if method.takes_function() || method.modifies_receiver() || crate::utils::constants::is_random_method(method) {
        return None;
    }
    let receiver = known_value(receiver)?;
    // A text to repeat is not built just to be measured.
    if method == BuiltinMethodBytecode::Repeat
        && let Some(Value::UnsignedInteger(Some(count))) = parameters.first().and_then(known_value)
        && *count > MAX_TEXT_BYTES as u64
    {
        return None;
    }
    let arguments = known_arguments(parameters)?;
    let is_too_wide = |argument: &Element| {
        matches!(argument.value, Value::UnsignedInteger(Some(width)) if width > MAX_TEXT_BYTES as u64)
    };
    if matches!(method, BuiltinMethodBytecode::PadLeft | BuiltinMethodBytecode::PadRight)
        && arguments.first().is_some_and(is_too_wide)
    {
        return None;
    }
    read_methods::call_method(&Element::init(receiver.clone()), method, &arguments).ok().map(|element| element.value)
}

/// Number of elements of a list or a dict that never changes: a literal, or a constant.
fn known_length(node: &Node, analyzer: &Analyzer) -> Option<usize> {
    let target = node.effective();
    let content = match &target.content {
        NodeContent::VarConstCall(call) => {
            analyzer.lookup_symbol(&call.name).and_then(|symbol| symbol.known_content.clone())
        }
        // What computes its elements still has to run.
        _ if effects::is_inert(target) => KnownContent::of(target),
        _ => None,
    };
    Some(match content? {
        KnownContent::Length(length) => length,
        // The last of two values with the same key replaces the other.
        KnownContent::Keys(keys) => {
            keys.iter().enumerate().filter(|(i, key)| !keys[..*i].iter().any(|other| are_same_key(other, key))).count()
        }
    })
}

/// Whether a builtin function can be called earlier, or not at all: it depends on its arguments
/// alone, and does not fail with any number.
pub fn never_fails(bytecode: BuiltinFunctionBytecode, parameters: &[Node]) -> bool {
    use BuiltinFunctionBytecode as B;
    let is_number = |ty: &TypeValue| {
        use apica_common::bytecodes::TypeBytecode as T;
        !ty.is_nullable && matches!(ty.kind, T::Int | T::UnsignedInt | T::Float)
    };
    let takes_numbers = matches!(
        bytecode,
        B::Abs
            | B::Sign
            | B::Min
            | B::Max
            | B::Pow
            | B::Floor
            | B::Ceil
            | B::Round
            | B::Lerp
            | B::Sin
            | B::Cos
            | B::Tan
            | B::Atan2
            | B::ToRadians
            | B::ToDegrees
            | B::Distance
            | B::Angle
            | B::EaseIn
            | B::EaseOut
            | B::EaseInOut
            | B::Exp
            | B::Fract
            | B::Hypot
    );
    takes_numbers
        && parameters.iter().all(|parameter| match &parameter.content {
            NodeContent::Parameter(parameter) => {
                is_number(&parameter.expression.effective().info.associated_type)
                    && effects::is_inert(&parameter.expression)
            }
            _ => false,
        })
}
