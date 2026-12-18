//! What the compiler computes or simplifies before writing the bytecode.

pub mod const_eval;
pub mod folding;
pub mod inline;
pub mod invariants;
pub mod simplify;
