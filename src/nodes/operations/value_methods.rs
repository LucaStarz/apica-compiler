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
use crate::nodes::operations::place_methods::{Expected, check_method_arguments};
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
    Some(match (receiver.kind, method) {
        (T::String, M::Contains | M::StartsWith | M::EndsWith) => (vec![Expected::Text], simple(T::Bool)),
        (T::String, M::ToUpper | M::ToLower | M::Trim) => (vec![], simple(T::String)),
        (T::String, M::Split) => (vec![Expected::Text], list_of(simple(T::String))),
        (T::String, M::Replace) => (vec![Expected::Text, Expected::Text], simple(T::String)),
        (T::String, M::Substring) => (vec![Expected::Index, Expected::Index], simple(T::String)),
        (T::String, M::IndexOf) => (vec![Expected::Text], position),
        (T::List, M::Contains) => (vec![Expected::Type(contained(0))], simple(T::Bool)),
        (T::List, M::IndexOf) => (vec![Expected::Type(contained(0))], position),
        (T::List, M::RandomChoice) => (vec![], contained(0)),
        (T::Dict, M::Keys) => {
            let mut key = contained(0);
            key.is_nullable = false;
            (vec![], list_of(key))
        }
        (T::Dict, M::Values) => (vec![], list_of(contained(1))),
        (T::Dict, M::HasKey) => (vec![Expected::Type(contained(0))], simple(T::Bool)),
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
        check_method_arguments(name, &mut call.parameters, right.position, Some(&expected), analyzer)?;
        result.is_nullable |= conditional;
        info.associated_type = result;
        Ok(())
    }
}
