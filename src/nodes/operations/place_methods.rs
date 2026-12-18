//! Builtin methods that modify their receiver (`list.push(x)`, `text.pop()`,
//! `dict.remove(key)`…): typed against the receiver, called on a place.

use apica_common::bytecodes::{ApicaBytecode, BuiltinMethodBytecode, TypeBytecode};
use apica_common::operations::builtins::methods::receivers;
use apica_common::operations::repr_type;
use apica_common::utils::InternalError;
use apica_common::values::TypeValue;
use crate::core::analyzer::Analyzer;
use crate::core::emitter::Emitter;
use crate::core::analyzer::structures::PlaceRoot;
use crate::nodes::declarations::structure::display_name;
use crate::nodes::node::{Node, NodeContent, NodeInfo};
use crate::nodes::operations::binary_op::NodeBinaryOperation;
use crate::utils::position::Position;
use crate::utils::token::TokenKind;

/// What an argument of a method accepts.
pub(crate) enum Expected {
    Type(TypeValue),
    /// An `int` or a `uint` (a position).
    Index,
    /// A `string` or a `char` (added to a string).
    Text,
    /// A function called with each `element` of a list.
    Callback { element: TypeValue, result: CallbackResult },
    /// A function comparing two elements of a list, returning a number (`sort`).
    Comparator(TypeValue),
    /// One or the other (`count` takes a value or a function).
    Either(Box<Expected>, Box<Expected>),
}

/// What the function given to a list method must return.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum CallbackResult {
    /// A `bool` (`filter`, `find`, `any`, `all`).
    Bool,
    /// A value `sort` can order (`sortBy`).
    Key,
    /// Any value (`map`).
    Value,
    /// A value that can be the key of a dict (`groupBy`).
    DictKey,
}

impl Expected {
    fn accepts(&self, actual: &TypeValue) -> bool {
        match self {
            Self::Type(ty) => Analyzer::is_type_compatible(ty, actual),
            Self::Index => {
                matches!(actual.kind, TypeBytecode::Int | TypeBytecode::UnsignedInt | TypeBytecode::Any)
            }
            Self::Text => {
                matches!(actual.kind, TypeBytecode::String | TypeBytecode::Char | TypeBytecode::Any)
            }
            Self::Either(first, second) => first.accepts(actual) || second.accepts(actual),
            Self::Comparator(element) => {
                if actual.kind == TypeBytecode::Any {
                    return true;
                }
                let (TypeBytecode::Function, [returned, first, second]) = (actual.kind, actual.contained.as_slice())
                else {
                    return false;
                };
                first.can_collect(element)
                    && second.can_collect(element)
                    && matches!(returned.kind, TypeBytecode::Int | TypeBytecode::UnsignedInt | TypeBytecode::Float | TypeBytecode::Any)
            }
            Self::Callback { element, result } => {
                if actual.kind == TypeBytecode::Any {
                    return true;
                }
                let (TypeBytecode::Function, [returned, parameter]) = (actual.kind, actual.contained.as_slice())
                else {
                    return false;
                };
                parameter.can_collect(element)
                    && match result {
                        CallbackResult::Bool => matches!(returned.kind, TypeBytecode::Bool | TypeBytecode::Any),
                        CallbackResult::Key => is_sortable(returned),
                        CallbackResult::Value => returned.kind != TypeBytecode::Null,
                        CallbackResult::DictKey => is_dict_key(returned),
                    }
            }
        }
    }

    /// What is accepted, for messages.
    fn describe(&self) -> String {
        match self {
            Self::Type(ty) => repr_type(ty),
            Self::Index => "<int> or <uint>".to_string(),
            Self::Text => "<string> or <char>".to_string(),
            Self::Either(first, second) => format!("{} or {}", first.describe(), second.describe()),
            Self::Comparator(element) => {
                format!("a function taking two {} and returning a number", repr_type(element))
            }
            Self::Callback { element, result } => format!(
                "a function taking one {} and returning {}",
                repr_type(element),
                match result {
                    CallbackResult::Bool => "a <bool>",
                    CallbackResult::Key => "a number, a <string>, a <char> or a <bool>",
                    CallbackResult::Value => "a value",
                    CallbackResult::DictKey => "a non-null <int>, <uint>, <bool>, <char> or <string>",
                }
            ),
        }
    }
}

impl NodeBinaryOperation {
    /// The builtin method modifying its receiver that this access calls, if any.
    pub fn place_method(&self) -> Option<BuiltinMethodBytecode> {
        if !matches!(self.operator, TokenKind::Dot | TokenKind::QuestionDot) {
            return None;
        }
        let NodeContent::FunctionCall(call) = &self.right.as_deref()?.content else {
            return None;
        };
        if call.callee.is_some() || call.is_method {
            return None;
        }
        crate::utils::constants::lookup_method_call(&call.name, &call.parameters)
            .map(|info| info.bytecode)
            .filter(|method| method.modifies_receiver())
    }

    /// Analyzes `receiver.method(args)` for a method modifying its receiver.
    pub(crate) fn analyze_place_method(
        &mut self,
        method: BuiltinMethodBytecode,
        pos: Position,
        info: &mut NodeInfo,
        analyzer: &mut Analyzer,
    ) -> Result<(), InternalError> {
        let name = method.source_name();
        info.associated_type = Analyzer::make_simple_type(TypeBytecode::Null, true);
        if self.operator == TokenKind::QuestionDot {
            analyzer.report_error(pos, format!("`?.{name}` cannot be used: `{name}` modifies its receiver"));
        }
        self.check_receiver_place(name, pos, analyzer);

        let mut receiver = self.left.effective().info.associated_type.clone();
        if receiver.kind == TypeBytecode::Reference
            && let Some(inner) = receiver.contained.first()
        {
            receiver = inner.clone();
        }
        let Some(right) = &mut self.right else {
            return Ok(());
        };
        let NodeContent::FunctionCall(call) = &mut right.content else {
            return Ok(());
        };

        // Argument types and result, by receiver.
        let element = |i: usize| receiver.contained.get(i).cloned().unwrap_or_else(|| Analyzer::make_simple_type(TypeBytecode::Any, true));
        let nothing = Analyzer::make_simple_type(TypeBytecode::Null, true);
        use BuiltinMethodBytecode as M;
        let signature: Option<(Vec<Expected>, TypeValue)> = match (receiver.kind, method) {
            (TypeBytecode::Any, _) => None,
            (TypeBytecode::List, M::Push) => Some((vec![Expected::Type(element(0))], nothing)),
            (TypeBytecode::List, M::Insert) => Some((vec![Expected::Index, Expected::Type(element(0))], nothing)),
            (TypeBytecode::List, M::Pop) => Some((vec![], element(0))),
            (TypeBytecode::List, M::RemoveAt) => Some((vec![Expected::Index], element(0))),
            (TypeBytecode::List | TypeBytecode::String | TypeBytecode::Dict | TypeBytecode::Set, M::Clear) => {
                Some((vec![], nothing))
            }
            // Whether the set changed.
            (TypeBytecode::Set, M::Add | M::Remove) => {
                Some((vec![Expected::Type(element(0))], Analyzer::make_simple_type(TypeBytecode::Bool, false)))
            }
            // Its elements, from another set or from a list.
            (TypeBytecode::Set, M::Extend) => {
                let mut set = receiver.clone();
                set.is_nullable = false;
                let list = TypeValue::with_contained(TypeBytecode::List, false, vec![element(0)]);
                Some((vec![Expected::Either(Box::new(Expected::Type(set)), Box::new(Expected::Type(list)))], nothing))
            }
            (TypeBytecode::List, M::Reverse | M::Shuffle) => Some((vec![], nothing)),
            (TypeBytecode::List | TypeBytecode::Dict, M::Extend | M::Merge)
                if (receiver.kind == TypeBytecode::List) == (method == M::Extend) =>
            {
                let mut other = receiver.clone();
                other.is_nullable = false;
                Some((vec![Expected::Type(other)], nothing))
            }
            (TypeBytecode::List, M::Fill) => Some((vec![Expected::Type(element(0))], nothing)),
            (TypeBytecode::List, M::Sort) => {
                let element = element(0);
                if !is_sortable(&element) {
                    analyzer.report_error(
                        pos,
                        format!("Method `sort` cannot order elements of type {}", repr_type(&element)),
                    );
                }
                Some((vec![], nothing))
            }
            (TypeBytecode::List, M::SortBy) => {
                Some((vec![Expected::Callback { element: element(0), result: CallbackResult::Key }], nothing))
            }
            (TypeBytecode::List, M::SortWith) => Some((vec![Expected::Comparator(element(0))], nothing)),
            (TypeBytecode::List, M::RemoveWhere) => Some((
                vec![Expected::Callback { element: element(0), result: CallbackResult::Bool }],
                Analyzer::make_simple_type(TypeBytecode::UnsignedInt, false),
            )),
            (TypeBytecode::List, M::RemoveValue) => {
                Some((vec![Expected::Type(element(0))], Analyzer::make_simple_type(TypeBytecode::Bool, false)))
            }
            (TypeBytecode::List, M::Swap | M::RemoveRange) => Some((vec![Expected::Index, Expected::Index], nothing)),
            (TypeBytecode::List, M::InsertAll) => {
                let mut other = receiver.clone();
                other.is_nullable = false;
                Some((vec![Expected::Index, Expected::Type(other)], nothing))
            }
            (TypeBytecode::List, M::Resize) => Some((vec![Expected::Index, Expected::Type(element(0))], nothing)),
            (TypeBytecode::String, M::Insert) => Some((vec![Expected::Index, Expected::Text], nothing)),
            (TypeBytecode::String, M::Push) => Some((vec![Expected::Text], nothing)),
            (TypeBytecode::String, M::Pop) => Some((vec![], Analyzer::make_simple_type(TypeBytecode::Char, false))),
            (TypeBytecode::Dict, M::Remove) => {
                let mut value = element(1);
                value.is_nullable = true;
                Some((vec![Expected::Type(element(0))], value))
            }
            _ => {
                analyzer.report_error(
                    pos,
                    format!(
                        "Method `{name}` is only available on {}, not on {}",
                        receivers(method),
                        repr_type(&receiver)
                    ),
                );
                Some((Vec::new(), nothing))
            }
        };

        let Some((expected, result)) = signature else {
            // An `any` receiver: checked when the program runs.
            check_method_arguments(name, &mut call.parameters, right.position, None, analyzer)?;
            info.associated_type = Analyzer::make_simple_type(TypeBytecode::Any, true);
            return Ok(());
        };
        check_method_arguments(name, &mut call.parameters, right.position, Some(&expected), analyzer)?;
        info.associated_type = result;
        Ok(())
    }

    /// Reports a receiver that cannot be modified: a constant, a temporary value, a
    /// variable of another file.
    fn check_receiver_place(&self, name: &str, pos: Position, analyzer: &mut Analyzer) {
        if Self::is_imported_name(&self.left) {
            analyzer.report_error(
                pos,
                "Cannot modify a variable of another file: export a function that changes it",
            );
            return;
        }
        let place = analyzer.place_info(&self.left);
        match &place.root {
            PlaceRoot::Temporary => analyzer.report_error(
                pos,
                format!("`{name}` modifies its receiver: call it on a variable, not on a temporary value"),
            ),
            PlaceRoot::Variable { name: variable, is_const } => {
                if *is_const {
                    analyzer.report_error(pos, format!("Cannot modify the constant `{}` with `{name}`", display_name(variable)));
                } else {
                    let variable = variable.clone();
                    analyzer.mark_symbol_mutated(&variable);
                }
            }
            PlaceRoot::This => analyzer.mark_current_method_mutating(),
            PlaceRoot::Reference => {}
        }
        if let Some(field) = &place.const_field {
            analyzer.report_error(pos, format!("Cannot modify the constant attribute `{field}` with `{name}`"));
        }
    }

    /// Emits the call: a reference to the receiver, the arguments, then the method.
    pub(crate) fn emit_place_method(
        &self,
        method: BuiltinMethodBytecode,
        emitter: &mut Emitter,
    ) -> Result<(), InternalError> {
        emitter.emit_place_ref(&self.left)?;
        let mut argc: u8 = 0;
        if let Some(Node { content: NodeContent::FunctionCall(call), .. }) = self.right.as_deref() {
            for param in &call.parameters {
                param.emit(emitter)?;
                argc = argc.saturating_add(1);
            }
        }
        emitter.write_op(ApicaBytecode::BuiltinMethodCallOnPlace)?;
        emitter.write_u32(method as u32)?;
        emitter.write_u8(argc)
    }
}

/// Whether a value of type `ty` can be the key of a dict.
fn is_dict_key(ty: &TypeValue) -> bool {
    ty.kind == TypeBytecode::Any
        || !ty.is_nullable
            && matches!(
                ty.kind,
                TypeBytecode::Int
                    | TypeBytecode::UnsignedInt
                    | TypeBytecode::Bool
                    | TypeBytecode::Char
                    | TypeBytecode::String
            )
}

/// Whether `sort` orders a list of `element`: numbers, strings, characters, booleans.
pub(crate) fn is_sortable(element: &TypeValue) -> bool {
    matches!(
        element.kind,
        TypeBytecode::Int
            | TypeBytecode::UnsignedInt
            | TypeBytecode::Float
            | TypeBytecode::String
            | TypeBytecode::Char
            | TypeBytecode::Bool
            | TypeBytecode::Any
    )
}

/// Analyzes the arguments of the builtin method `name` and checks them against
/// `expected` (`None`: unknown signature, checked when the program runs).
pub(crate) fn check_method_arguments(
    name: &str,
    parameters: &mut [Node],
    call_position: Position,
    expected: Option<&[Expected]>,
    analyzer: &mut Analyzer,
) -> Result<(), InternalError> {
    let mut actuals = Vec::with_capacity(parameters.len());
    for param in parameters.iter_mut() {
        param.analyze(analyzer)?;
        let NodeContent::Parameter(p) = &param.content else {
            continue;
        };
        if p.name.is_some() {
            analyzer.report_error(param.position, format!("Arguments of `{name}` are positional"));
        }
        if p.spread {
            analyzer.report_error(param.position, format!("`...` cannot give the arguments of `{name}`"));
        }
        actuals.push((param.position, p.expression.effective().info.associated_type.clone()));
    }
    let Some(expected) = expected else {
        return Ok(());
    };
    if actuals.len() != expected.len() {
        analyzer.report_error(
            call_position,
            format!("Method `{name}` takes {} argument(s), got {}", expected.len(), actuals.len()),
        );
    }
    for (i, ((position, actual), expected)) in actuals.iter().zip(expected).enumerate() {
        if !expected.accepts(actual) {
            let wanted = expected.describe();
            analyzer.report_error(
                *position,
                format!("Argument {} of `{name}` expects {wanted}, got {}", i + 1, repr_type(actual)),
            );
        }
    }
    Ok(())
}
