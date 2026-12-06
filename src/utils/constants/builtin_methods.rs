use apica_common::bytecodes::{BuiltinMethodBytecode, TypeBytecode};

#[derive(Debug, Clone, Copy)]
pub struct BuiltinMethodInfo {
    pub bytecode: BuiltinMethodBytecode,
    /// Returned type shown by the language server; the analyzer types the methods
    /// taking arguments and modifying their receiver after the receiver.
    pub return_type: TypeBytecode,
    pub is_nullable: bool,
    /// Parameters shown by the language server, `""` when there are none.
    pub params: &'static str,
}

const fn method(
    bytecode: BuiltinMethodBytecode,
    return_type: TypeBytecode,
    is_nullable: bool,
    params: &'static str,
) -> BuiltinMethodInfo {
    BuiltinMethodInfo { bytecode, return_type, is_nullable, params }
}

#[inline]
pub fn lookup_builtin_method(name: &str) -> Option<BuiltinMethodInfo> {
    use BuiltinMethodBytecode as M;
    use TypeBytecode as T;
    let info = match name {
        "length" => method(M::Length, T::UnsignedInt, false, ""),
        "is_empty" => method(M::IsEmpty, T::Bool, false, ""),
        "bin_repr" => method(M::BinaryRepresentation, T::String, false, ""),
        "oct_repr" => method(M::OctalRepresentation, T::String, false, ""),
        "hex_repr" => method(M::HexadecimalRepresentation, T::String, false, ""),
        "name" => method(M::Name, T::String, true, ""),
        "details" => method(M::Details, T::String, true, ""),
        "stack_trace" => method(M::StackTrace, T::List, false, ""),
        // Methods modifying their receiver: typed against it by the analyzer.
        "push" => method(M::Push, T::Null, true, "value"),
        "pop" => method(M::Pop, T::Any, true, ""),
        "insert" => method(M::Insert, T::Null, true, "index, value"),
        "remove_at" => method(M::RemoveAt, T::Any, true, "index"),
        "remove" => method(M::Remove, T::Any, true, "key"),
        "clear" => method(M::Clear, T::Null, true, ""),
        "reverse" => method(M::Reverse, T::Null, true, ""),
        "sort" => method(M::Sort, T::Null, true, ""),
        "shuffle" => method(M::Shuffle, T::Null, true, ""),
        // Typed against their receiver by the analyzer too.
        "contains" => method(M::Contains, T::Bool, false, "value"),
        "starts_with" => method(M::StartsWith, T::Bool, false, "text"),
        "ends_with" => method(M::EndsWith, T::Bool, false, "text"),
        "to_upper" => method(M::ToUpper, T::String, false, ""),
        "to_lower" => method(M::ToLower, T::String, false, ""),
        "trim" => method(M::Trim, T::String, false, ""),
        "split" => method(M::Split, T::List, false, "separator"),
        "replace" => method(M::Replace, T::String, false, "from, to"),
        "substring" => method(M::Substring, T::String, false, "start, end"),
        "index_of" => method(M::IndexOf, T::UnsignedInt, true, "value"),
        "random_choice" => method(M::RandomChoice, T::Any, true, ""),
        "keys" => method(M::Keys, T::List, false, ""),
        "values" => method(M::Values, T::List, false, ""),
        "has_key" => method(M::HasKey, T::Bool, false, "key"),
        _ => return None,
    };
    Some(info)
}

pub const ALL_BUILTIN_METHOD_NAMES: &[&str] = &[
    "length",
    "is_empty",
    "bin_repr",
    "oct_repr",
    "hex_repr",
    "name",
    "details",
    "stack_trace",
    "push",
    "pop",
    "insert",
    "remove_at",
    "remove",
    "clear",
    "reverse",
    "sort",
    "shuffle",
    "contains",
    "starts_with",
    "ends_with",
    "to_upper",
    "to_lower",
    "trim",
    "split",
    "replace",
    "substring",
    "index_of",
    "random_choice",
    "keys",
    "values",
    "has_key",
];
