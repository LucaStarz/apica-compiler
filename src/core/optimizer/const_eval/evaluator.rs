//! Runs a `const func`.

use std::collections::HashMap;
use apica_common::operations as ops;
use apica_common::bytecodes::TypeBytecode;
use apica_common::operations::builtins::{functions, read_methods};
use apica_common::results::Element;
use apica_common::utils::boolean_state;
use apica_common::values::{TypeValue, Value};
use crate::core::analyzer::Analyzer;
use crate::nodes::calls::func_call::CompiledArg;
use crate::nodes::control_flow::switch::case_range;
use crate::nodes::node::{Node, NodeContent};
use crate::utils::token::TokenKind;
use super::{ConstFunction, Failure, MAX_DEPTH, builtin_method, convert, failed};

enum Flow {
    Normal,
    Return(Value),
    Break,
    Continue,
}

pub(super) type Outcome<T> = Result<T, Failure>;

pub(super) struct Evaluator<'a> {
    pub(super) functions: &'a HashMap<u16, ConstFunction>,
    pub(super) steps: usize,
    pub(super) max_steps: usize,
    pub(super) depth: usize,
    pub(super) scopes: Vec<HashMap<String, Value>>,
}

impl Evaluator<'_> {
    fn step(&mut self) -> Outcome<()> {
        self.steps += 1;
        if self.steps > self.max_steps { Err(Failure::TooLong) } else { Ok(()) }
    }

    pub(super) fn call(&mut self, func_index: u16, arguments: Vec<Value>) -> Outcome<Value> {
        let function = self.functions.get(&func_index).ok_or(Failure::Unsupported)?;
        if self.depth >= MAX_DEPTH {
            return Err(Failure::TooDeep);
        }
        self.depth += 1;
        let outer = std::mem::replace(
            &mut self.scopes,
            vec![function.params.iter().cloned().zip(arguments).collect()],
        );
        let flow = self.run(&function.body);
        self.scopes = outer;
        self.depth -= 1;
        let value = match flow? {
            Flow::Return(value) => value,
            _ => Value::Null,
        };
        match &function.return_type {
            Some(target) if matches!(target.kind, TypeBytecode::Int | TypeBytecode::UnsignedInt | TypeBytecode::Float) => {
                convert(value, target)
            }
            _ => Ok(value),
        }
    }

    fn lookup(&mut self, name: &str) -> Option<&mut Value> {
        self.scopes.iter_mut().rev().find_map(|scope| scope.get_mut(name))
    }

    fn in_scope<T>(&mut self, run: impl FnOnce(&mut Self) -> Outcome<T>) -> Outcome<T> {
        self.scopes.push(HashMap::new());
        let result = run(self);
        self.scopes.pop();
        result
    }

    fn declare(&mut self, name: &str, value: Value) {
        if let Some(scope) = self.scopes.last_mut() {
            scope.insert(name.to_string(), value);
        }
    }

    fn run(&mut self, node: &Node) -> Outcome<Flow> {
        self.step()?;
        let node = node.effective();
        match &node.content {
            NodeContent::Compound(compound) => self.in_scope(|this| {
                for statement in &compound.nodes {
                    match this.run(statement)? {
                        Flow::Normal => {}
                        flow => return Ok(flow),
                    }
                }
                Ok(Flow::Normal)
            }),
            NodeContent::NoOp => Ok(Flow::Normal),
            NodeContent::VarConstDecl(decl) => {
                let expression = decl.expression.as_deref().ok_or(Failure::Unsupported)?;
                let value = self.evaluate(expression)?;
                self.declare(&decl.name, value);
                Ok(Flow::Normal)
            }
            NodeContent::Return(ret) => {
                let value = match &ret.expression {
                    Some(expression) => self.evaluate(expression)?,
                    None => Value::Null,
                };
                Ok(Flow::Return(value))
            }
            NodeContent::Break => Ok(Flow::Break),
            NodeContent::Continue => Ok(Flow::Continue),
            NodeContent::IfElse(if_else) => {
                if self.truth(&if_else.condition)? {
                    self.run(&if_else.if_body)
                } else if let Some(else_body) = &if_else.else_body {
                    self.run(else_body)
                } else {
                    Ok(Flow::Normal)
                }
            }
            NodeContent::While(lp) => {
                if !lp.tests_after && !self.truth(&lp.condition)? {
                    return Ok(Flow::Normal);
                }
                loop {
                    match self.run(&lp.body)? {
                        Flow::Break => break,
                        flow @ Flow::Return(_) => return Ok(flow),
                        Flow::Normal | Flow::Continue => {}
                    }
                    if !self.truth(&lp.condition)? {
                        break;
                    }
                }
                Ok(Flow::Normal)
            }
            NodeContent::For(lp) => self.in_scope(|this| {
                if let Some(init) = &lp.init {
                    this.run(init)?;
                }
                while this.truth(&lp.condition)? {
                    match this.run(&lp.body)? {
                        Flow::Break => break,
                        flow @ Flow::Return(_) => return Ok(flow),
                        Flow::Normal | Flow::Continue => {}
                    }
                    if let Some(end) = &lp.end {
                        this.evaluate(end)?;
                    }
                }
                Ok(Flow::Normal)
            }),
            NodeContent::Foreach(lp) => {
                let end = lp.range_end.as_deref().ok_or(Failure::Unsupported)?;
                let [variable] = lp.variables.as_slice() else {
                    return Err(Failure::Unsupported);
                };
                let mut counter = self.evaluate(&lp.collection)?;
                let last = self.evaluate(end)?;
                let one = match counter {
                    Value::Integer(_) => Value::Integer(Some(1)),
                    _ => Value::UnsignedInteger(Some(1)),
                };
                while let Some(Ok(Value::Boolean(Some(true)))) = Analyzer::evaluate_binary(TokenKind::Less, &counter, &last) {
                    let flow = self.in_scope(|this| {
                        this.declare(&variable.name, counter.clone());
                        this.run(&lp.body)
                    })?;
                    match flow {
                        Flow::Break => break,
                        flow @ Flow::Return(_) => return Ok(flow),
                        Flow::Normal | Flow::Continue => {}
                    }
                    counter = self.binary(TokenKind::Plus, &counter, &one)?;
                }
                Ok(Flow::Normal)
            }
            NodeContent::Switch(switch) => {
                let value = self.evaluate(&switch.value)?;
                for case in &switch.cases {
                    for candidate in &case.values {
                        if self.matches(&value, candidate)? {
                            return self.run(&case.body);
                        }
                    }
                }
                match &switch.default_body {
                    Some(body) => self.run(body),
                    None => Ok(Flow::Normal),
                }
            }
            _ => {
                self.evaluate(node)?;
                Ok(Flow::Normal)
            }
        }
    }

    pub(super) fn matches(&mut self, value: &Value, candidate: &Node) -> Outcome<bool> {
        if let Some((start, end)) = case_range(candidate.effective()) {
            if value.is_null() {
                return Ok(false);
            }
            let start = self.evaluate(start)?;
            let end = self.evaluate(end)?;
            let after_start = self.binary(TokenKind::GreaterEquals, value, &start)?;
            let before_end = self.binary(TokenKind::Less, value, &end)?;
            return Ok(boolean_state(&after_start) && boolean_state(&before_end));
        }
        let candidate = self.evaluate(candidate)?;
        Ok(boolean_state(&self.binary(TokenKind::EqualsEquals, value, &candidate)?))
    }

    fn truth(&mut self, node: &Node) -> Outcome<bool> {
        Ok(boolean_state(&self.evaluate(node)?))
    }

    pub(super) fn binary(&mut self, op: TokenKind, left: &Value, right: &Value) -> Outcome<Value> {
        match Analyzer::evaluate_binary(op, left, right) {
            Some(Ok(value)) => Ok(value),
            Some(Err(signal)) => Err(failed(signal)),
            None => Err(Failure::Unsupported),
        }
    }

    /// Value of `node`, converted as it is stored.
    fn evaluate(&mut self, node: &Node) -> Outcome<Value> {
        let value = self.evaluate_content(node.effective())?;
        match &node.info.coerce_to {
            Some(target) => convert(value, target),
            None => Ok(value),
        }
    }

    fn evaluate_content(&mut self, node: &Node) -> Outcome<Value> {
        self.step()?;
        match &node.content {
            NodeContent::Literal(literal) => Ok(literal.value.clone()),
            NodeContent::Parameter(parameter) if !parameter.spread => self.evaluate(&parameter.expression),
            NodeContent::VarConstCall(var) if var.function.is_none() => {
                self.lookup(&var.name).cloned().ok_or(Failure::Unsupported)
            }
            NodeContent::TernaryOp(ternary) => {
                if self.truth(&ternary.condition)? {
                    self.evaluate(&ternary.true_expression)
                } else {
                    self.evaluate(&ternary.false_expression)
                }
            }
            NodeContent::UnaryOp(unary) => {
                if matches!(unary.operator, TokenKind::PlusPlus | TokenKind::MinusMinus) {
                    return self.step_variable(&unary.operand, unary.operator, true);
                }
                let operand = Element::init(self.evaluate(&unary.operand)?);
                let result = match unary.operator {
                    TokenKind::Bang => ops::logical_not(&operand),
                    TokenKind::Tilde => ops::bitwise_not(&operand),
                    TokenKind::Minus => ops::subtract(&Element::init(Value::Integer(Some(0))), &operand),
                    TokenKind::Plus => Ok(operand),
                    _ => return Err(Failure::Unsupported),
                };
                result.map(|element| element.value).map_err(failed)
            }
            NodeContent::BinaryOp(binary) if let Some((method, parameters)) = builtin_method(binary) => {
                let receiver = self.evaluate(&binary.left)?;
                if receiver.is_null() && binary.operator == TokenKind::QuestionDot {
                    return Ok(Value::Null);
                }
                let mut arguments = Vec::with_capacity(parameters.len());
                for parameter in parameters {
                    arguments.push(Element::init(self.evaluate(parameter)?));
                }
                read_methods::call_method(&Element::init(receiver), method, &arguments)
                    .map(|element| element.value)
                    .map_err(failed)
            }
            NodeContent::BinaryOp(binary) => {
                let Some(right) = &binary.right else {
                    return self.step_variable(&binary.left, binary.operator, false);
                };
                match binary.operator {
                    TokenKind::AmpersandAmpersand => {
                        Ok(Value::Boolean(Some(self.truth(&binary.left)? && self.truth(right)?)))
                    }
                    TokenKind::PipePipe => Ok(Value::Boolean(Some(self.truth(&binary.left)? || self.truth(right)?))),
                    TokenKind::QuestionQuestion => {
                        let left = self.evaluate(&binary.left)?;
                        if left.is_null() { self.evaluate(right) } else { Ok(left) }
                    }
                    TokenKind::As => {
                        let left = self.evaluate(&binary.left)?;
                        let Value::Type(target) = self.evaluate(right)? else {
                            return Err(Failure::Unsupported);
                        };
                        if target.enum_name.is_some() {
                            return Err(Failure::Unsupported);
                        }
                        ops::convert(&Element::init(left), &target, false).map(|element| element.value).map_err(failed)
                    }
                    op if Analyzer::is_assignment_operator(op) => {
                        let NodeContent::VarConstCall(var) = &binary.left.effective().content else {
                            return Err(Failure::Unsupported);
                        };
                        let value = self.evaluate(right)?;
                        let value = match crate::nodes::operations::operand_types::base_operator(op) {
                            TokenKind::Equals => value,
                            base => {
                                let current = self.lookup(&var.name).cloned().ok_or(Failure::Unsupported)?;
                                self.binary(base, &current, &value)?
                            }
                        };
                        let slot = self.lookup(&var.name).ok_or(Failure::Unsupported)?;
                        // The variable keeps its type: `x += 1` on a `float` stays a `float`.
                        let value = match Analyzer::type_of_value(slot) {
                            ty if ty.kind != TypeBytecode::Null && ty.kind != Analyzer::type_of_value(&value).kind => {
                                convert(value, &TypeValue { is_nullable: true, ..ty })?
                            }
                            _ => value,
                        };
                        *slot = value.clone();
                        Ok(value)
                    }
                    op => {
                        let left = self.evaluate(&binary.left)?;
                        let right = self.evaluate(right)?;
                        self.binary(op, &left, &right)
                    }
                }
            }
            NodeContent::FunctionCall(call) => {
                if call.callee.is_some() || call.is_method || call.is_error_constructor {
                    return Err(Failure::Unsupported);
                }
                let func_index = call.func_index.ok_or(Failure::Unsupported)?;
                let args = call.compiled_args.as_deref().ok_or(Failure::Unsupported)?;
                let mut values = Vec::with_capacity(args.len());
                for arg in args {
                    match arg {
                        CompiledArg::Single(node) | CompiledArg::Default(node) => values.push(self.evaluate(node)?),
                        CompiledArg::Variadic { .. } | CompiledArg::Spread { .. } => return Err(Failure::Unsupported),
                    }
                }
                self.call(func_index, values)
            }
            NodeContent::PackageCall(package) => {
                let bytecode = package.builtin_id.ok_or(Failure::Unsupported)?;
                let NodeContent::FunctionCall(call) = &package.next.content else {
                    return Err(Failure::Unsupported);
                };
                let mut arguments = Vec::with_capacity(call.parameters.len());
                for parameter in &call.parameters {
                    arguments.push(Element::init(self.evaluate(parameter)?));
                }
                match functions::call_function(bytecode, &arguments) {
                    Some(Ok(result)) => Ok(result.value),
                    Some(Err(signal)) => Err(failed(signal)),
                    None => Err(Failure::Unsupported),
                }
            }
            _ => Err(Failure::Unsupported),
        }
    }

    /// `++x`, `x--`…: changes the variable and gives its new value, or its old one.
    fn step_variable(&mut self, operand: &Node, op: TokenKind, gives_new: bool) -> Outcome<Value> {
        let NodeContent::VarConstCall(var) = &operand.effective().content else {
            return Err(Failure::Unsupported);
        };
        let slot = self.lookup(&var.name).ok_or(Failure::Unsupported)?;
        let mut element = Element::init(slot.clone());
        let result = match (op, gives_new) {
            (TokenKind::PlusPlus, true) => ops::left_increment(&mut element),
            (TokenKind::PlusPlus, false) => ops::right_increment(&mut element),
            (TokenKind::MinusMinus, true) => ops::left_decrement(&mut element),
            (TokenKind::MinusMinus, false) => ops::right_decrement(&mut element),
            _ => return Err(Failure::Unsupported),
        }
        .map_err(failed)?;
        *slot = element.value;
        Ok(result.value)
    }
}
