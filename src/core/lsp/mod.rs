mod document;
pub mod json;
pub mod navigation;
mod outline;
pub mod position;
pub mod providers;
mod server;
pub mod transport;


pub use document::{DocumentState, OutlineItem};
pub use server::LspServer;

/// LSP `SymbolKind` values used by the outline.
pub mod symbol_kind {
    pub const NAMESPACE: u8 = 3;
    pub const PROPERTY: u8 = 7;
    pub const FUNCTION: u8 = 12;
    pub const VARIABLE: u8 = 13;
    pub const CONSTANT: u8 = 14;
    pub const ENUM: u8 = 10;
    pub const ENUM_MEMBER: u8 = 22;
    pub const METHOD: u8 = 6;
    pub const CONSTRUCTOR: u8 = 9;
    pub const FIELD: u8 = 8;
    pub const STRUCT: u8 = 23;
    pub const EVENT: u8 = 24;
}

#[cfg(test)]
mod tests;
