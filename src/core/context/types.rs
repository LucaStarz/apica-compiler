use std::collections::HashMap;
use apica_common::bytecodes::types::ApicaTypeBytecode;

pub fn types() -> HashMap<&'static str, ApicaTypeBytecode> {
    HashMap::from([
        ("any", ApicaTypeBytecode::Any),

        ("i8", ApicaTypeBytecode::I8),
        ("i16", ApicaTypeBytecode::I16),
        ("i32", ApicaTypeBytecode::I32),
        ("i64", ApicaTypeBytecode::I64),
        ("u8", ApicaTypeBytecode::U8),
        ("u16", ApicaTypeBytecode::U16),
        ("u32", ApicaTypeBytecode::U32),
        ("u64", ApicaTypeBytecode::U64),

        ("f32", ApicaTypeBytecode::F32),
        ("f64", ApicaTypeBytecode::F64),

        ("bool", ApicaTypeBytecode::Bool),

        ("char", ApicaTypeBytecode::Char),
        ("string", ApicaTypeBytecode::String),

        ("error", ApicaTypeBytecode::Error),
        ("type", ApicaTypeBytecode::Type),
    ])
}