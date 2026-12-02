use apica_common::bytecodes::{BuiltinMethodBytecode, TypeBytecode};

#[derive(Debug, Clone, Copy)]
pub struct BuiltinMethodInfo {
    pub bytecode: BuiltinMethodBytecode,
    pub return_type: TypeBytecode,
    pub is_nullable: bool,
}

#[inline]
pub fn lookup_builtin_method(name: &str) -> Option<BuiltinMethodInfo> {
    use BuiltinMethodBytecode as M;
    use TypeBytecode as T;
    let info = match name {
        "length" => BuiltinMethodInfo {
            bytecode: M::Length,
            return_type: T::UnsignedInt,
            is_nullable: false,
        },
        "is_empty" => BuiltinMethodInfo {
            bytecode: M::IsEmpty,
            return_type: T::Bool,
            is_nullable: false,
        },
        "bin_repr" => BuiltinMethodInfo {
            bytecode: M::BinaryRepresentation,
            return_type: T::String,
            is_nullable: false,
        },
        "oct_repr" => BuiltinMethodInfo {
            bytecode: M::OctalRepresentation,
            return_type: T::String,
            is_nullable: false,
        },
        "hex_repr" => BuiltinMethodInfo {
            bytecode: M::HexadecimalRepresentation,
            return_type: T::String,
            is_nullable: false,
        },
        "name" => BuiltinMethodInfo {
            bytecode: M::Name,
            return_type: T::String,
            is_nullable: true,
        },
        "details" => BuiltinMethodInfo {
            bytecode: M::Details,
            return_type: T::String,
            is_nullable: true,
        },
        "stack_trace" => BuiltinMethodInfo {
            bytecode: M::StackTrace,
            return_type: T::List,
            is_nullable: false,
        },
        // Methods modifying their receiver: typed against it by the analyzer.
        "push" => BuiltinMethodInfo { bytecode: M::Push, return_type: T::Null, is_nullable: true },
        "pop" => BuiltinMethodInfo { bytecode: M::Pop, return_type: T::Any, is_nullable: true },
        "insert" => BuiltinMethodInfo { bytecode: M::Insert, return_type: T::Null, is_nullable: true },
        "remove_at" => BuiltinMethodInfo { bytecode: M::RemoveAt, return_type: T::Any, is_nullable: true },
        "remove" => BuiltinMethodInfo { bytecode: M::Remove, return_type: T::Any, is_nullable: true },
        "clear" => BuiltinMethodInfo { bytecode: M::Clear, return_type: T::Null, is_nullable: true },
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
];