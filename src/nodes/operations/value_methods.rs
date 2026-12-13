//! Builtin methods that read their receiver and take arguments or depend on its type
//! (`text.split(",")`, `list.contains(x)`, `dict.keys()`…): typed against the receiver.

use apica_common::bytecodes::{BuiltinMethodBytecode, TypeBytecode};
use apica_common::operations::methods::receivers;
use apica_common::operations::repr_type;
use apica_common::utils::InternalError;
use apica_common::values::TypeValue;
use crate::core::analyzer::Analyzer;
use crate::nodes::node::{NodeContent, NodeInfo};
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
        (T::List, M::Count) => (vec![Expected::Type(contained(0))], simple(T::UnsignedInt)),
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
        (T::Dict, M::Keys) => {
            let mut key = contained(0);
            key.is_nullable = false;
            (vec![], list_of(key))
        }
        (T::Dict, M::Values) => (vec![], list_of(contained(1))),
        (T::Dict, M::HasKey) => (vec![Expected::Type(contained(0))], simple(T::Bool)),
        (T::Dict, M::Get) => (vec![Expected::Type(contained(0)), Expected::Type(contained(1))], contained(1)),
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
        check_method_arguments(name, &mut call.parameters, right.position, Some(&expected), analyzer)?;
        if method == BuiltinMethodBytecode::Map
            && let Some(NodeContent::Parameter(p)) = call.parameters.first().map(|p| &p.content)
            && let Some(element) = p.expression.effective().info.associated_type.contained.first()
            && element.kind != TypeBytecode::Null
        {
            result = TypeValue::with_contained(TypeBytecode::List, false, vec![element.clone()]);
        }
        result.is_nullable |= conditional;
        info.associated_type = result;
        Ok(())
    }
}
