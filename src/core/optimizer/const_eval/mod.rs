//! `const func`: the functions whose calls with constant arguments are computed at compile
//! time. Their bodies are checked when they are analyzed, then run here on known values.

mod check;
mod evaluator;

use std::collections::HashMap;
use apica_common::bytecodes::{BuiltinMethodBytecode, TypeBytecode};
use apica_common::operations as ops;
use apica_common::results::{Element, Signal};
use apica_common::values::{TypeValue, Value};
use crate::core::analyzer::Analyzer;
use crate::nodes::calls::func_call::CompiledArg;
use crate::nodes::declarations::func_decl::NodeFunctionDeclaration;
use crate::nodes::node::{Node, NodeContent};
use crate::nodes::operations::binary_op::NodeBinaryOperation;
use crate::utils::constants::{is_random_method, lookup_method_call};
use crate::utils::token::TokenKind;
use evaluator::{Evaluator, Outcome};

pub use check::check_body;

/// Most operations a call of a `const func` may run before it is given up: a loop that never
/// ends must not stop the compiler.
pub const MAX_STEPS: usize = 1_000_000;
/// Most operations tried on a call of another function: it is only computed if it is quick.
pub const MAX_IMPLICIT_STEPS: usize = 10_000;
/// Most nested calls of a computation.
pub const MAX_DEPTH: usize = 64;

/// What the evaluator needs of an analyzed function that it may compute: a `const func`, or a
/// plain function, which it gives up on as soon as it does something else than computing.
#[derive(Debug, Clone)]
pub struct ConstFunction {
    pub params: Vec<String>,
    pub return_type: Option<TypeValue>,
    pub body: Node,
}

impl ConstFunction {
    pub fn of(decl: &NodeFunctionDeclaration, return_type: Option<TypeValue>) -> Self {
        Self {
            params: decl.params.iter().map(|param| param.name.clone()).collect(),
            return_type,
            body: (*decl.body).clone(),
        }
    }
}

/// Why a computation did not give a value.
#[derive(Debug, Clone, PartialEq)]
pub enum Failure {
    /// Something only the runtime can do: the call is left to it.
    Unsupported,
    /// The function fails, as it would at runtime.
    Failed(String),
    TooLong,
    TooDeep,
}

fn failed(signal: Signal) -> Failure {
    match &signal.value {
        Value::Error(error) => {
            let name = error.name.as_deref().unwrap_or("Error");
            Failure::Failed(match &error.details {
                Some(details) => format!("{name}: {details}"),
                None => name.to_string(),
            })
        }
        _ => Failure::Failed("an error is thrown".to_string()),
    }
}

/// Converts `value` like the runtime does when it stores it in a place of type `target`.
fn convert(value: Value, target: &TypeValue) -> Outcome<Value> {
    ops::convert(&Element::init(value), target, true).map(|element| element.value).map_err(failed)
}

/// `value.method(arguments)` when `binary` calls a builtin method that only reads a number,
/// a text…: `text.toUpper()`, `text.length()`.
fn builtin_method(binary: &NodeBinaryOperation) -> Option<(BuiltinMethodBytecode, &[Node])> {
    if !matches!(binary.operator, TokenKind::Dot | TokenKind::QuestionDot) {
        return None;
    }
    let receiver = &binary.left.effective().info.associated_type;
    if Analyzer::struct_of_type(receiver).is_some() || matches!(receiver.kind, TypeBytecode::List | TypeBytecode::Dict) {
        return None;
    }
    let (name, parameters): (&str, &[Node]) = match &binary.right.as_deref()?.content {
        NodeContent::FunctionCall(call) if call.callee.is_none() => (&call.name, &call.parameters),
        NodeContent::VarConstCall(var) => (&var.name, &[]),
        _ => return None,
    };
    let method = lookup_method_call(name, parameters)?.bytecode;
    let reads_only = !method.takes_function() && !method.modifies_receiver() && !is_random_method(method);
    reads_only.then_some((method, parameters))
}

/// Value of `call(arguments)`, the arguments being those of a call of a `const func`.
pub fn call(
    functions: &HashMap<u16, ConstFunction>,
    func_index: u16,
    arguments: Vec<Value>,
    max_steps: usize,
) -> Outcome<Value> {
    let mut evaluator = Evaluator { functions, steps: 0, max_steps, depth: 0, scopes: Vec::new() };
    evaluator.call(func_index, arguments)
}

/// Values of the arguments of a call, when they are all known.
pub fn known_arguments(args: &[CompiledArg]) -> Option<Vec<Value>> {
    args.iter()
        .map(|arg| match arg {
            CompiledArg::Single(node) | CompiledArg::Default(node) => literal_of(node),
            CompiledArg::Variadic { .. } | CompiledArg::Spread { .. } => None,
        })
        .collect()
}

/// Value of a constant node, converted as it is stored.
fn literal_of(node: &Node) -> Option<Value> {
    let NodeContent::Literal(literal) = &node.effective().content else {
        return None;
    };
    match &node.info.coerce_to {
        Some(target) => convert(literal.value.clone(), target).ok(),
        None => Some(literal.value.clone()),
    }
}
