use crate::utils::diagnostic::DiagnosticBag;
use crate::utils::position::Position;
use crate::utils::source::SourceText;

#[derive(Debug, Clone)]
pub struct Context {
    pub source: SourceText,
    pub diagnostic_bag: DiagnosticBag,
    /// Comments of the code, filled by the lexer: they document the declarations.
    pub comments: Vec<Position>,
    /// Whether the program is built with `--release`: chooses the `#if release` code over the
    /// `#if debug` code.
    pub release: bool,
}

impl Context {
    pub fn init(code: impl Into<String>) -> Self {
        Self {
            source: SourceText::init(code),
            diagnostic_bag: DiagnosticBag::init(),
            comments: Vec::new(),
            release: false,
        }
    }
}