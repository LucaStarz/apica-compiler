//! `#deprecated`: each use of a declaration marked with it is a warning.

use crate::core::analyzer::Analyzer;
use crate::utils::position::Position;

/// A declaration marked `#deprecated`.
#[derive(Debug, Clone)]
pub struct Deprecation {
    /// The name shown in the warning.
    pub name: String,
    pub message: Option<String>,
}

impl Analyzer<'_> {
    /// Records that the declaration named at `pos`, of internal name `key`, is deprecated, if
    /// the parser saw `#deprecated` before it.
    pub fn note_deprecation(&mut self, pos: Position, key: &str, name: &str) {
        if let Some(message) = self.context.diagnostic_bag.annotations.deprecated.get(&pos.start).cloned() {
            self.deprecations.insert(key.to_string(), Deprecation { name: name.to_string(), message });
        }
    }

    /// Reports the use at `pos` of the declaration `key` when it is deprecated, unless the
    /// use is inside that declaration.
    pub fn check_deprecation(&mut self, key: &str, pos: Position) {
        let Some(deprecation) = self.deprecations.get(key) else {
            return;
        };
        let inside_function = self.current_function_name.as_deref().is_some_and(|f| self.qualify(f) == key);
        let inside_structure = self.current_member.as_ref().is_some_and(|m| m.struct_key == key);
        if inside_function || inside_structure {
            return;
        }
        let message = match &deprecation.message {
            Some(text) => format!("`{}` is deprecated: {text}", deprecation.name),
            None => format!("`{}` is deprecated", deprecation.name),
        };
        self.report_warning(pos, message);
    }
}
