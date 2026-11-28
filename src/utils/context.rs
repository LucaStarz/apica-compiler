use crate::utils::diagnostic::DiagnosticBag;
use crate::utils::source::SourceText;

#[derive(Debug, Clone)]
pub struct Context {
    pub source: SourceText,
    pub diagnostic_bag: DiagnosticBag,
}

impl Context {
    pub fn init(code: impl Into<String>) -> Self {
        Self {
            source: SourceText::init(code),
            diagnostic_bag: DiagnosticBag::init(),
        }
    }
}