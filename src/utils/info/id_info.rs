use crate::utils::position::Position;

pub struct IdInfo {
    pub id: u32,
    pub is_used: bool,
    pub position: Position,
    pub is_const: bool,
}

impl IdInfo {
    pub fn new(id: u32, position: Position, is_const: bool) -> IdInfo {
        IdInfo { id, is_used: false, position, is_const }
    }
}