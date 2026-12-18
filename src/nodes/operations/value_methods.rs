//! Builtin methods that read their receiver and take arguments or depend on its type
//! (`text.split(",")`, `list.contains(x)`, `dict.keys()`…): typed against the receiver.

use apica_common::bytecodes::{BuiltinMethodBytecode, TypeBytecode};
use apica_common::operations::builtins::methods::receivers;
use apica_common::operations::repr_type;
use apica_common::utils::InternalError;
use apica_common::values::TypeValue;
use crate::core::analyzer::Analyzer;
use crate::core::optimizer::folding;
use crate::nodes::node::{Node, NodeContent, NodeInfo};
use crate::nodes::operations::binary_op::NodeBinaryOperation;
use crate::nodes::operations::place_methods::{CallbackResult, Expected, check_method_arguments, is_sortable};
use crate::utils::position::Position;
use crate::utils::token::TokenKind;

/// Whether `method` is typed by `NodeBinaryOperation::analyze_value_method`.
pub fn is_value_method(method: BuiltinMethodBytecode) -> bool {
    use BuiltinMethodBytecode as M;
    matches!(
        method,
        M::Contains
            | M::StartsWith
            | M::EndsWith
            | M::ToUpper
            | M::ToLower
            | M::Trim
            | M::Split
            | M::Replace
            | M::Substring
            | M::IndexOf
            | M::RandomChoice
            | M::Keys
            | M::Values
            | M::HasKey
            | M::Serialize
            | M::Deserialize
            | M::Join
            | M::Repeat
            | M::PadLeft
            | M::PadRight
            | M::CharAt
            | M::Chars
            | M::Count
            | M::LastIndexOf
            | M::IsDigit
            | M::IsAlpha
            | M::IsWhitespace
            | M::TrimStart
            | M::TrimEnd
            | M::Slice
            | M::First
            | M::Last
            | M::Sum
            | M::Min
            | M::Max
            | M::Get
            | M::ToInt
            | M::ToUint
            | M::ToFloat
            | M::Map
            | M::Filter
            | M::Find
            | M::Any
            | M::All
            | M::Distinct
            | M::Reduce
            | M::Zip
            | M::GroupBy
            | M::FindIndex
            | M::FindLast
            | M::CountWhere
            | M::GetOr
            | M::Reversed
            | M::Sorted
            | M::Shuffled
            | M::Union
            | M::Intersect
            | M::Except
            | M::Capitalize
            | M::ToTitleCase
            | M::Lines
            | M::Words
            | M::RemovePrefix
            | M::RemoveSuffix
            | M::ReplaceFirst
            | M::IsAlphanumeric
            | M::IsUpper
            | M::IsLower
            | M::EqualsIgnoreCase
            | M::Compare
            | M::CodePoint
            | M::Truncate
            | M::Center
            | M::Matches
            | M::FindAll
            | M::Next
            | M::Previous
            | M::IsSubsetOf
    )
}

/// Arguments and result of `method` on a `receiver`; `None` when the receiver does not
/// have the method.
fn signature(receiver: &TypeValue, method: BuiltinMethodBytecode) -> Option<(Vec<Expected>, TypeValue)> {
    use BuiltinMethodBytecode as M;
    use TypeBytecode as T;
    let simple = |kind| Analyzer::make_simple_type(kind, false);
    let contained = |i: usize| {
        receiver.contained.get(i).cloned().unwrap_or_else(|| Analyzer::make_simple_type(T::Any, true))
    };
    let list_of = |element: TypeValue| TypeValue::with_contained(T::List, false, vec![element]);
    let position = Analyzer::make_simple_type(T::UnsignedInt, true);
    let nullable = |mut ty: TypeValue| {
        ty.is_nullable = true;
        ty
    };
    Some(match (receiver.kind, method) {
        (T::String, M::Contains | M::StartsWith | M::EndsWith) => (vec![Expected::Text], simple(T::Bool)),
        (T::String, M::ToUpper | M::ToLower | M::Trim | M::TrimStart | M::TrimEnd) => (vec![], simple(T::String)),
        (T::String, M::ToInt) => (vec![], Analyzer::make_simple_type(T::Int, true)),
        (T::String, M::ToUint) => (vec![], Analyzer::make_simple_type(T::UnsignedInt, true)),
        (T::String, M::ToFloat) => (vec![], Analyzer::make_simple_type(T::Float, true)),
        (T::String, M::Repeat) => (vec![Expected::Index], simple(T::String)),
        (T::String, M::PadLeft | M::PadRight) => (vec![Expected::Index, Expected::Text], simple(T::String)),
        (T::String, M::CharAt) => (vec![Expected::Index], simple(T::Char)),
        (T::String, M::Chars) => (vec![], list_of(simple(T::Char))),
        (T::String, M::Count) => (vec![Expected::Text], simple(T::UnsignedInt)),
        (T::String, M::LastIndexOf) => (vec![Expected::Text], position),
        (T::String | T::Char, M::IsDigit | M::IsAlpha | M::IsWhitespace) => (vec![], simple(T::Bool)),
        (T::String, M::Split) => (vec![Expected::Text], list_of(simple(T::String))),
        (T::String, M::Replace) => (vec![Expected::Text, Expected::Text], simple(T::String)),
        (T::String, M::Substring) => (vec![Expected::Index, Expected::Index], simple(T::String)),
        (T::String, M::IndexOf) => (vec![Expected::Text], position),
        (T::List, M::Contains) => (vec![Expected::Type(contained(0))], simple(T::Bool)),
        (T::List, M::IndexOf) => (vec![Expected::Type(contained(0))], position),
        (T::List, M::RandomChoice) => (vec![], contained(0)),
        (T::List, M::Count) => {
            let condition = Expected::Callback { element: contained(0), result: CallbackResult::Bool };
            (vec![Expected::Either(Box::new(Expected::Type(contained(0))), Box::new(condition))], simple(T::UnsignedInt))
        }
        (T::List, M::LastIndexOf) => (vec![Expected::Type(contained(0))], position),
        (T::List, M::Join) => (vec![Expected::Text], simple(T::String)),
        (T::List, M::Slice) => {
            let mut list = receiver.clone();
            list.is_nullable = false;
            (vec![Expected::Index, Expected::Index], list)
        }
        (T::List, M::First | M::Last | M::Min | M::Max) => (vec![], nullable(contained(0))),
        (T::List, M::Sum) => {
            let element = contained(0);
            if !matches!(element.kind, T::Int | T::UnsignedInt | T::Float | T::Any) {
                return None;
            }
            let is_any = element.kind == T::Any;
            let mut total = element.without_nominal();
            total.is_nullable = is_any;
            (vec![], total)
        }
        // The elements of the result are typed after the function given, see
        // `analyze_value_method`.
        (T::List, M::Map) => {
            let callback = Expected::Callback { element: contained(0), result: CallbackResult::Value };
            (vec![callback], list_of(Analyzer::make_simple_type(T::Any, true)))
        }
        (T::List, M::Filter) => {
            let mut list = receiver.clone();
            list.is_nullable = false;
            (vec![Expected::Callback { element: contained(0), result: CallbackResult::Bool }], list)
        }
        (T::List, M::Find) => (
            vec![Expected::Callback { element: contained(0), result: CallbackResult::Bool }],
            nullable(contained(0)),
        ),
        (T::List, M::Any | M::All) => (
            vec![Expected::Callback { element: contained(0), result: CallbackResult::Bool }],
            simple(T::Bool),
        ),
        (T::List, M::Distinct) => {
            let mut list = receiver.clone();
            list.is_nullable = false;
            (vec![], list)
        }
        // Typed after their two arguments, see `analyze_paired_method`.
        (T::List, M::Reduce | M::Zip) => (vec![], Analyzer::make_simple_type(T::Any, true)),
        // The keys of the result are typed after the function given.
        (T::List, M::GroupBy) => {
            let callback = Expected::Callback { element: contained(0), result: CallbackResult::DictKey };
            (vec![callback], Analyzer::make_simple_type(T::Any, true))
        }
        (T::Dict, M::Keys) => {
            let mut key = contained(0);
            key.is_nullable = false;
            (vec![], list_of(key))
        }
        (T::Dict, M::Values) => (vec![], list_of(contained(1))),
        (T::Dict, M::HasKey) => (vec![Expected::Type(contained(0))], simple(T::Bool)),
        (T::Dict, M::Get) => (vec![Expected::Type(contained(0)), Expected::Type(contained(1))], contained(1)),
        (T::String, M::Capitalize | M::ToTitleCase) => (vec![], simple(T::String)),
        (T::String, M::Lines | M::Words) => (vec![], list_of(simple(T::String))),
        (T::String, M::RemovePrefix | M::RemoveSuffix | M::EqualsIgnoreCase | M::Compare) => {
            let result = match method {
                M::EqualsIgnoreCase => T::Bool,
                M::Compare => T::Int,
                _ => T::String,
            };
            (vec![Expected::Text], simple(result))
        }
        (T::String, M::ReplaceFirst) => (vec![Expected::Text, Expected::Text], simple(T::String)),
        (T::String | T::Char, M::IsAlphanumeric | M::IsUpper | M::IsLower) => (vec![], simple(T::Bool)),
        (T::Char, M::CodePoint) => (vec![], simple(T::UnsignedInt)),
        (T::String, M::Truncate) => (vec![Expected::Index], simple(T::String)),
        (T::String, M::Center) => (vec![Expected::Index, Expected::Text], simple(T::String)),
        (T::String, M::Matches) => (vec![Expected::Text], simple(T::Bool)),
        (T::String, M::FindAll) => (vec![Expected::Text], list_of(simple(T::String))),
        (T::String, M::Reversed) => (vec![], simple(T::String)),
        (T::List, M::Reversed | M::Sorted | M::Shuffled) => {
            if method == M::Sorted && !is_sortable(&contained(0)) {
                return None;
            }
            let mut list = receiver.clone();
            list.is_nullable = false;
            (vec![], list)
        }
        (T::Set, M::Contains) => (vec![Expected::Type(contained(0))], simple(T::Bool)),
        // With another set, or a list of its elements.
        (T::Set, M::Union | M::Intersect | M::Except | M::IsSubsetOf) => {
            let mut set = receiver.clone();
            set.is_nullable = false;
            let list = list_of(contained(0));
            let other = Expected::Either(Box::new(Expected::Type(set.clone())), Box::new(Expected::Type(list)));
            (vec![other], if method == M::IsSubsetOf { simple(T::Bool) } else { set })
        }
        (T::List, M::Union | M::Intersect | M::Except) => {
            let mut list = receiver.clone();
            list.is_nullable = false;
            (vec![Expected::Type(list.clone())], list)
        }
        (T::List, M::GetOr) => (vec![Expected::Index, Expected::Type(contained(0))], contained(0)),
        (T::List, M::FindIndex) => (
            vec![Expected::Callback { element: contained(0), result: CallbackResult::Bool }],
            position,
        ),
        (T::List, M::FindLast) => (
            vec![Expected::Callback { element: contained(0), result: CallbackResult::Bool }],
            nullable(contained(0)),
        ),
        (T::List, M::CountWhere) => (
            vec![Expected::Callback { element: contained(0), result: CallbackResult::Bool }],
            simple(T::UnsignedInt),
        ),
        (T::Function | T::Reference | T::Type | T::Error, M::Serialize) => return None,
        (_, M::Serialize) => (vec![], simple(T::String)),
        // Any value: `as …` gives it its type back (`text.deserialize() as struct<Save>`).
        (T::String, M::Deserialize) => (vec![], Analyzer::make_simple_type(T::Any, true)),
        _ => return None,
    })
}

impl NodeBinaryOperation {
    /// Analyzes `receiver.method(args)` for a method of `is_value_method`.
    pub(crate) fn analyze_value_method(
        &mut self,
        method: BuiltinMethodBytecode,
        pos: Position,
        info: &mut NodeInfo,
        analyzer: &mut Analyzer,
    ) -> Result<(), InternalError> {
        let name = method.source_name();
        let receiver = self.left.effective().info.associated_type.clone();
        let conditional = self.operator == TokenKind::QuestionDot;
        let Some(right) = &mut self.right else {
            return Ok(());
        };
        let NodeContent::FunctionCall(call) = &mut right.content else {
            return Ok(());
        };

        if receiver.kind == TypeBytecode::Any {
            // Checked when the program runs.
            check_method_arguments(name, &mut call.parameters, right.position, None, analyzer)?;
            info.associated_type = Analyzer::make_simple_type(TypeBytecode::Any, true);
            return Ok(());
        }
        if matches!(method, BuiltinMethodBytecode::Next | BuiltinMethodBytecode::Previous) {
            analyze_member_step(&receiver, method, call, right.position, pos, info, analyzer);
            info.associated_type.is_nullable |= conditional;
            return Ok(());
        }
        let Some((expected, mut result)) = signature(&receiver, method) else {
            analyzer.report_error(
                pos,
                format!(
                    "Method `{name}` is only available on {}, not on {}",
                    receivers(method),
                    repr_type(&receiver)
                ),
            );
            check_method_arguments(name, &mut call.parameters, right.position, None, analyzer)?;
            info.associated_type = Analyzer::make_simple_type(TypeBytecode::Any, true);
            return Ok(());
        };
        if matches!(method, BuiltinMethodBytecode::Min | BuiltinMethodBytecode::Max)
            && !is_sortable(&result)
        {
            analyzer.report_error(
                pos,
                format!("Method `{name}` cannot order elements of type {}", repr_type(&result)),
            );
        }
        if matches!(method, BuiltinMethodBytecode::Reduce | BuiltinMethodBytecode::Zip) {
            check_method_arguments(name, &mut call.parameters, right.position, None, analyzer)?;
            let element = receiver.contained.first().cloned();
            let element = element.unwrap_or_else(|| Analyzer::make_simple_type(TypeBytecode::Any, true));
            let mut result = paired_result(method, &element, &call.parameters, right.position, analyzer);
            result.is_nullable |= conditional;
            info.associated_type = result;
            return Ok(());
        }
        check_method_arguments(name, &mut call.parameters, right.position, Some(&expected), analyzer)?;
        if method == BuiltinMethodBytecode::GroupBy
            && let Some(NodeContent::Parameter(p)) = call.parameters.first().map(|p| &p.content)
            && let Some(key) = p.expression.effective().info.associated_type.contained.first()
        {
            let mut group = receiver.clone();
            group.is_nullable = false;
            result = TypeValue::with_contained(TypeBytecode::Dict, false, vec![key.clone(), group]);
        }
        if method == BuiltinMethodBytecode::Map
            && let Some(NodeContent::Parameter(p)) = call.parameters.first().map(|p| &p.content)
            && let Some(element) = p.expression.effective().info.associated_type.contained.first()
            && element.kind != TypeBytecode::Null
        {
            result = TypeValue::with_contained(TypeBytecode::List, false, vec![element.clone()]);
        }
        result.is_nullable |= conditional;
        info.associated_type = result;
        folding::fold_method(&self.left, method, &call.parameters, info, pos, analyzer);
        Ok(())
    }
}

/// Checks the arguments of `list.reduce(initial, function(result, element))` or of
/// `list.zip(other, function(element, other_element))`, already analyzed, and gives the type of
/// the result.
fn paired_result(
    method: BuiltinMethodBytecode,
    element: &TypeValue,
    parameters: &[Node],
    call_position: Position,
    analyzer: &mut Analyzer,
) -> TypeValue {
    let name = method.source_name();
    let any = || Analyzer::make_simple_type(TypeBytecode::Any, true);
    let arguments: Vec<(Position, TypeValue)> = parameters
        .iter()
        .filter_map(|parameter| match &parameter.content {
            NodeContent::Parameter(p) => {
                Some((parameter.position, p.expression.effective().info.associated_type.clone()))
            }
            _ => None,
        })
        .collect();
    let [(first_position, first), (function_position, function)] = arguments.as_slice() else {
        analyzer.report_error(
            call_position,
            format!("Method `{name}` takes 2 argument(s), got {}", arguments.len()),
        );
        return any();
    };
    let is_reduce = method == BuiltinMethodBytecode::Reduce;
    let other_element = match (is_reduce, first.kind, first.contained.as_slice()) {
        (false, TypeBytecode::List, [other]) if !first.is_nullable => other.clone(),
        (false, TypeBytecode::Any, _) | (true, ..) => any(),
        _ => {
            analyzer.report_error(*first_position, format!("Argument 1 of `zip` expects a list, got {}", repr_type(first)));
            return any();
        }
    };
    if function.kind == TypeBytecode::Any {
        return any();
    }
    let returned = match function.contained.as_slice() {
        [returned, left, right] if function.kind == TypeBytecode::Function && returned.kind != TypeBytecode::Null => {
            let is_accepted = if is_reduce {
                // The value that the function returns is the first argument of its next call.
                left.can_collect(returned) && right.can_collect(element)
            } else {
                left.can_collect(element) && right.can_collect(&other_element)
            };
            is_accepted.then(|| returned.clone())
        }
        _ => None,
    };
    let Some(returned) = returned else {
        let expected = if is_reduce {
            format!("taking a result and one {}, and returning the next result", repr_type(element))
        } else {
            format!("taking one {} and one {}, and returning a value", repr_type(element), repr_type(&other_element))
        };
        analyzer.report_error(
            *function_position,
            format!("Argument 2 of `{name}` expects a function {expected}, got {}", repr_type(function)),
        );
        return any();
    };
    if !is_reduce {
        return TypeValue::with_contained(TypeBytecode::List, false, vec![returned]);
    }
    if !Analyzer::is_type_compatible(&returned, first) {
        analyzer.report_error(
            *first_position,
            format!("Argument 1 of `reduce` expects {}, like the function returns, got {}", repr_type(&returned), repr_type(first)),
        );
    }
    returned
}

/// `member.next()` and `member.previous()` on a member of an enumeration (not of a flag): the
/// members of the enumeration are added as the argument the virtual machine needs.
fn analyze_member_step(
    receiver: &TypeValue,
    method: BuiltinMethodBytecode,
    call: &mut crate::nodes::calls::func_call::NodeFunctionCall,
    call_position: Position,
    pos: Position,
    info: &mut NodeInfo,
    analyzer: &mut Analyzer,
) {
    let name = method.source_name();
    let enumeration = receiver.enum_name.as_deref().and_then(|enum_name| analyzer.enums.get(enum_name)).cloned();
    let Some(enumeration) = enumeration.filter(|enumeration| !enumeration.is_flag) else {
        analyzer.report_error(
            pos,
            format!("Method `{name}` is only available on a member of an enumeration, not on {}", repr_type(receiver)),
        );
        info.associated_type = Analyzer::make_simple_type(TypeBytecode::Any, true);
        return;
    };
    let added = matches!(
        call.parameters.as_slice(),
        [Node { content: NodeContent::Parameter(p), .. }] if matches!(p.expression.content, NodeContent::Literal(_))
    );
    if !added {
        if !call.parameters.is_empty() {
            analyzer.report_error(call_position, format!("Method `{name}` takes 0 arguments"));
        }
        let mut members = Node::create(
            NodeContent::Literal(crate::nodes::literals::literal::NodeLiteral {
                value: crate::nodes::operations::binary_op::enum_members_list(&enumeration),
            }),
            call_position,
        );
        members.info.associated_type =
            TypeValue::with_contained(TypeBytecode::List, false, vec![Analyzer::make_simple_type(TypeBytecode::UnsignedInt, false)]);
        let mut parameter = Node::create(
            NodeContent::Parameter(crate::nodes::declarations::parameter::NodeParameter {
                expression: Box::new(members.clone()),
                name: None,
                spread: false,
            }),
            call_position,
        );
        parameter.info.associated_type = members.info.associated_type;
        call.parameters = vec![parameter];
    }
    let mut result = receiver.clone();
    result.is_nullable = false;
    info.associated_type = result;
}
