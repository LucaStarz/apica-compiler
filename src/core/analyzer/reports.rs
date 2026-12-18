//! Errors and warnings.

use crate::utils::diagnostic::{Diagnostic, Severity};
use crate::utils::position::Position;
use super::Analyzer;

impl<'a> Analyzer<'a> {
    /// Reports an operation that always fails, unless it never runs.
    pub fn report_certain_failure(&mut self, pos: Position, msg: impl Into<String>) {
        if !self.in_dead_code {
            self.report_error(pos, msg);
        }
    }

    pub fn report_error(&mut self, pos: Position, msg: impl Into<String>) {
        self.context.diagnostic_bag.add_diagnostic(Diagnostic {
            severity: Severity::Error,
            message: msg.into(),
            position: Some(pos),
            related: Vec::new(),
        });
    }

    /// The place of a first declaration, for the message about a second one; nothing for a
    /// builtin, which has no place.
    pub fn first_place(position: Position) -> Vec<(Position, String)> {
        if position == Position::empty() {
            Vec::new()
        } else {
            vec![(position, "first declared here".to_string())]
        }
    }

    /// Reports an error that refers to other places: `related` gives each one with its note.
    pub fn report_error_with(&mut self, pos: Position, msg: impl Into<String>, related: Vec<(Position, String)>) {
        let mut diagnostic = Diagnostic::at(Severity::Error, msg, Some(pos));
        diagnostic.related = related;
        self.context.diagnostic_bag.add_diagnostic(diagnostic);
    }

    /// Reports a warning that refers to other places, like [`Self::report_error_with`].
    pub fn report_warning_with(&mut self, pos: Position, msg: impl Into<String>, related: Vec<(Position, String)>) {
        let mut diagnostic = Diagnostic::at(Severity::Warning, msg, Some(pos));
        diagnostic.related = related;
        self.context.diagnostic_bag.add_diagnostic(diagnostic);
    }

    pub fn report_warning(&mut self, pos: Position, msg: impl Into<String>) {
        self.context.diagnostic_bag.add_diagnostic(Diagnostic {
            severity: Severity::Warning,
            message: msg.into(),
            position: Some(pos),
            related: Vec::new(),
        });
    }

    /// Records code that never runs, for the editors.
    pub fn mark_unused_code(&mut self, code: Position) {
        self.context.diagnostic_bag.unused_code.push(code);
    }
}
