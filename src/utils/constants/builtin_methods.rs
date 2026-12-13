use apica_common::bytecodes::{BuiltinMethodBytecode, TypeBytecode};
use apica_common::values::TypeValue;
use crate::utils::suggest;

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

impl BuiltinMethodInfo {
    /// Type of `value.method`, nullable when the access is conditional (`?.`).
    pub fn value_type(&self, is_conditional: bool) -> TypeValue {
        let contained = if self.bytecode == BuiltinMethodBytecode::StackTrace {
            vec![TypeValue::new(TypeBytecode::String, false)]
        } else {
            Vec::new()
        };
        TypeValue::with_contained(self.return_type, self.is_nullable || is_conditional, contained)
    }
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
        "isEmpty" => method(M::IsEmpty, T::Bool, false, ""),
        "binRepr" => method(M::BinaryRepresentation, T::String, false, ""),
        "octRepr" => method(M::OctalRepresentation, T::String, false, ""),
        "hexRepr" => method(M::HexadecimalRepresentation, T::String, false, ""),
        "name" => method(M::Name, T::String, true, ""),
        "details" => method(M::Details, T::String, true, ""),
        "stackTrace" => method(M::StackTrace, T::List, false, ""),
        // Methods modifying their receiver: typed against it by the analyzer.
        "push" => method(M::Push, T::Null, true, "value"),
        "pop" => method(M::Pop, T::Any, true, ""),
        "insert" => method(M::Insert, T::Null, true, "index, value"),
        "removeAt" => method(M::RemoveAt, T::Any, true, "index"),
        "remove" => method(M::Remove, T::Any, true, "key"),
        "clear" => method(M::Clear, T::Null, true, ""),
        "reverse" => method(M::Reverse, T::Null, true, ""),
        "sort" => method(M::Sort, T::Null, true, ""),
        "shuffle" => method(M::Shuffle, T::Null, true, ""),
        // Typed against their receiver by the analyzer too.
        "contains" => method(M::Contains, T::Bool, false, "value"),
        "startsWith" => method(M::StartsWith, T::Bool, false, "text"),
        "endsWith" => method(M::EndsWith, T::Bool, false, "text"),
        "toUpper" => method(M::ToUpper, T::String, false, ""),
        "toLower" => method(M::ToLower, T::String, false, ""),
        "trim" => method(M::Trim, T::String, false, ""),
        "split" => method(M::Split, T::List, false, "separator"),
        "replace" => method(M::Replace, T::String, false, "from, to"),
        "substring" => method(M::Substring, T::String, false, "start, end"),
        "indexOf" => method(M::IndexOf, T::UnsignedInt, true, "value"),
        "randomChoice" => method(M::RandomChoice, T::Any, true, ""),
        "keys" => method(M::Keys, T::List, false, ""),
        "values" => method(M::Values, T::List, false, ""),
        "hasKey" => method(M::HasKey, T::Bool, false, "key"),
        "serialize" => method(M::Serialize, T::String, false, ""),
        "deserialize" => method(M::Deserialize, T::Any, true, ""),
        "join" => method(M::Join, T::String, false, "separator"),
        "repeat" => method(M::Repeat, T::String, false, "count"),
        "padLeft" => method(M::PadLeft, T::String, false, "width, fill"),
        "padRight" => method(M::PadRight, T::String, false, "width, fill"),
        "charAt" => method(M::CharAt, T::Char, false, "index"),
        "chars" => method(M::Chars, T::List, false, ""),
        "count" => method(M::Count, T::UnsignedInt, false, "value"),
        "lastIndexOf" => method(M::LastIndexOf, T::UnsignedInt, true, "value"),
        "isDigit" => method(M::IsDigit, T::Bool, false, ""),
        "isAlpha" => method(M::IsAlpha, T::Bool, false, ""),
        "isWhitespace" => method(M::IsWhitespace, T::Bool, false, ""),
        "trimStart" => method(M::TrimStart, T::String, false, ""),
        "trimEnd" => method(M::TrimEnd, T::String, false, ""),
        "slice" => method(M::Slice, T::List, false, "start, end"),
        "first" => method(M::First, T::Any, true, ""),
        "last" => method(M::Last, T::Any, true, ""),
        "sum" => method(M::Sum, T::Any, false, ""),
        "min" => method(M::Min, T::Any, true, ""),
        "max" => method(M::Max, T::Any, true, ""),
        "get" => method(M::Get, T::Any, true, "key, default"),
        "extend" => method(M::Extend, T::Null, true, "values"),
        "fill" => method(M::Fill, T::Null, true, "value"),
        "merge" => method(M::Merge, T::Null, true, "other"),
        "toInt" => method(M::ToInt, T::Int, true, ""),
        "toUint" => method(M::ToUint, T::UnsignedInt, true, ""),
        "toFloat" => method(M::ToFloat, T::Float, true, ""),
        "map" => method(M::Map, T::List, false, "function"),
        "filter" => method(M::Filter, T::List, false, "condition"),
        "find" => method(M::Find, T::Any, true, "condition"),
        "any" => method(M::Any, T::Bool, false, "condition"),
        "all" => method(M::All, T::Bool, false, "condition"),
        "sortBy" => method(M::SortBy, T::Null, true, "key"),
        "distinct" => method(M::Distinct, T::List, false, ""),
        "reduce" => method(M::Reduce, T::Any, true, "initial, function"),
        "zip" => method(M::Zip, T::List, false, "other, function"),
        "groupBy" => method(M::GroupBy, T::Dict, false, "key"),
        _ => return None,
    };
    Some(info)
}

/// `: it is now \`toUpper\`` for `to_upper`, the name of the method before `apic` 0.13.0, or the
/// method whose name looks like `name`. Empty for anything else.
pub fn renamed_method_hint(name: &str) -> String {
    let mut words = name.split('_');
    let mut current = words.next().unwrap_or_default().to_string();
    for word in words {
        let mut letters = word.chars();
        current.extend(letters.next().map(|first| first.to_ascii_uppercase()));
        current.push_str(letters.as_str());
    }
    if current == name || lookup_builtin_method(&current).is_none() {
        return suggest::hint(name, ALL_BUILTIN_METHOD_NAMES.iter().copied());
    }
    format!(": it is now `{current}`")
}

pub const ALL_BUILTIN_METHOD_NAMES: &[&str] = &[
    "length",
    "isEmpty",
    "binRepr",
    "octRepr",
    "hexRepr",
    "name",
    "details",
    "stackTrace",
    "push",
    "pop",
    "insert",
    "removeAt",
    "remove",
    "clear",
    "reverse",
    "sort",
    "shuffle",
    "contains",
    "startsWith",
    "endsWith",
    "toUpper",
    "toLower",
    "trim",
    "split",
    "replace",
    "substring",
    "indexOf",
    "randomChoice",
    "keys",
    "values",
    "hasKey",
    "serialize",
    "deserialize",
    "join",
    "repeat",
    "padLeft",
    "padRight",
    "charAt",
    "chars",
    "count",
    "lastIndexOf",
    "isDigit",
    "isAlpha",
    "isWhitespace",
    "trimStart",
    "trimEnd",
    "slice",
    "first",
    "last",
    "sum",
    "min",
    "max",
    "get",
    "extend",
    "fill",
    "merge",
    "toInt",
    "toUint",
    "toFloat",
    "map",
    "filter",
    "find",
    "any",
    "all",
    "sortBy",
    "distinct",
    "reduce",
    "zip",
    "groupBy",
];
