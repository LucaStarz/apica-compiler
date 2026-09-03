use apica_common::bytecodes::types::ApicaTypeBytecode;
use crate::utils::position::Position;

pub struct IdInfo {
    pub id: u32,
    pub is_used: bool,
    pub position: Position,
    pub is_const: bool,
    pub value_type: ApicaTypeBytecode,
}

impl IdInfo {
    pub fn new(position: Position, is_const: bool, value_type: ApicaTypeBytecode) -> IdInfo {
        IdInfo { id: 0, is_used: false, position, is_const, value_type }
    }
}