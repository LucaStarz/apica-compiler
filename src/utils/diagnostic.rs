use crate::utils::position::Position;
use crate::utils::source::SourceText;
use apica_common::utils::InternalError;
use std::collections::HashMap;
use std::io::Write;

#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Severity {
    Warning,
    Error,
}

impl Severity {
    #[inline]
    pub const fn ansi_color(self) -> &'static str {
        match self {
            Self::Warning => "\x1b[33m",
            Self::Error => "\x1b[31m",
        }
    }

    #[inline]
    pub const fn lsp_severity(self) -> u8 {
        match self {
            Self::Error => 1,
            Self::Warning => 2,
        }
    }
}

/// The families of warnings, which `#allow(…)` silences.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WarningCategory {
    /// Something declared and never used, or never changed.
    Unused,
    /// A name that does not follow the conventions.
    Naming,
    /// The use of something marked `#deprecated`.
    Deprecated,
    /// Code that never runs, or whose result is never used.
    DeadCode,
    /// Code that can be written more simply.
    Style,
    /// Work repeated on every frame.
    Performance,
    /// Code that is probably a mistake.
    Suspicious,
}

impl WarningCategory {
    /// Every category, with its name in `#allow(…)`.
    pub const ALL: &'static [(&'static str, Self)] = &[
        ("unused", Self::Unused),
        ("naming", Self::Naming),
        ("deprecated", Self::Deprecated),
        ("dead_code", Self::DeadCode),
        ("style", Self::Style),
        ("performance", Self::Performance),
        ("suspicious", Self::Suspicious),
    ];

    /// The category named `name` in `#allow(…)`; `all` is handled by the caller.
    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.iter().find(|(n, _)| *n == name).map(|(_, c)| *c)
    }

    /// The category of a warning, told by its message.
    pub fn of(message: &str) -> Self {
        let has = |part: &str| message.contains(part);
        if message.starts_with("Unused") || has("is never mutated") {
            Self::Unused
        } else if has("is the name of") {
            Self::Naming
        } else if has("is deprecated") {
            Self::Deprecated
        } else if has("never runs")
            || has("not compiled")
            || has("never used")
            || has("is never tested")
            || has("runs only once")
            || has("always empty")
        {
            Self::DeadCode
        } else if has("every frame") {
            Self::Performance
        } else if has("is simpler as")
            || has("is not needed")
            || has("changes nothing")
            || has("returns its condition")
            || has("returns the opposite")
            || has("This ternary gives")
            || has("empty body")
            || has("body is empty")
            || has("Constant arithmetic")
        {
            Self::Style
        } else {
            Self::Suspicious
        }
    }
}

/// The annotations of a file that the analysis needs: read by the parser.
#[derive(Debug, Clone, Default)]
pub struct Annotations {
    /// Code where some warnings are silenced: `#allow(naming) const Enemy = …`.
    pub allowed: Vec<(Position, Vec<WarningCategory>)>,
    /// Declarations marked `#deprecated`, by the start of their name, with their message.
    pub deprecated: HashMap<u32, Option<String>>,
}

impl Annotations {
    fn allows(&self, diagnostic: &Diagnostic) -> bool {
        let Some(position) = diagnostic.position else {
            return false;
        };
        let category = WarningCategory::of(&diagnostic.message);
        self.allowed.iter().any(|(span, categories)| {
            span.start <= position.start && position.end <= span.end && categories.contains(&category)
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Diagnostic {
    pub severity: Severity,
    pub message: String,
    pub position: Option<Position>,
    /// Other places the message refers to, each with a short note: "already declared
    /// here".
    pub related: Vec<(Position, String)>,
}

impl Diagnostic {
    /// A diagnostic at `position`, without other places.
    pub fn at(severity: Severity, message: impl Into<String>, position: Option<Position>) -> Self {
        Self { severity, message: message.into(), position, related: Vec::new() }
    }

    pub fn show(&self, source: &SourceText, io: &mut dyn Write) -> Result<(), InternalError> {
        let color = self.severity.ansi_color();
        if let Some(pos) = self.position {
            Self::show_with_position(&self.message, source, color, pos, io)?;
        } else {
            writeln!(io, "{color}{}\x1b[0m", self.message).map_err(|_| InternalError::WriteFailed)?;
        }
        // The other places, in the color of notes.
        for (position, note) in &self.related {
            Self::show_with_position(note, source, "\x1b[36m", *position, io)?;
        }
        Ok(())
    }

    fn show_with_position(
        message: &str,
        source: &SourceText,
        color: &str,
        position: Position,
        io: &mut dyn Write,
    ) -> Result<(), InternalError> {
        let Some(infos) = source.infos_from(position) else {
            return Ok(());
        };

        // "Did you mean `x`?" needs nothing after it.
        let end = if message.ends_with('?') { "" } else { "." };
        if infos.line_start == infos.line_end {
            let Some(line_text) = source.line_text(infos.line_start) else {
                return Ok(());
            };
            let Some(line_len) = source.line_length(infos.line_start) else {
                return Ok(());
            };
            let utf8_len = line_len
                .saturating_sub(infos.left_offset)
                .saturating_sub(infos.right_offset)
                .max(1);

            write!(io, "{line_text}\n{color}").map_err(|_| InternalError::WriteFailed)?;
            for _ in 0..infos.left_offset {
                io.write_all(b" ").map_err(|_| InternalError::WriteFailed)?;
            }
            for _ in 0..utf8_len {
                io.write_all(b"^").map_err(|_| InternalError::WriteFailed)?;
            }
            writeln!(
                io,
                "\n[At line {}, column {}-{}]: {}{end}\x1b[0m",
                infos.line_start + 1,
                infos.left_offset + 1,
                infos.left_offset + utf8_len,
                message
            )
                .map_err(|_| InternalError::WriteFailed)
        } else {
            for i in infos.line_start..=infos.line_end {
                let Some(line_text) = source.line_text(i) else {
                    return Ok(());
                };
                let Some(line_len) = source.line_length(i) else {
                    return Ok(());
                };

                write!(io, "{line_text}\n{color}").map_err(|_| InternalError::WriteFailed)?;
                if i == infos.line_start {
                    for _ in 0..infos.left_offset {
                        io.write_all(b" ").map_err(|_| InternalError::WriteFailed)?;
                    }
                    for _ in 0..line_len.saturating_sub(infos.left_offset) {
                        io.write_all(b"^").map_err(|_| InternalError::WriteFailed)?;
                    }
                } else if i == infos.line_end {
                    for _ in 0..line_len.saturating_sub(infos.right_offset) {
                        io.write_all(b"^").map_err(|_| InternalError::WriteFailed)?;
                    }
                } else {
                    for _ in 0..line_len {
                        io.write_all(b"^").map_err(|_| InternalError::WriteFailed)?;
                    }
                }
                writeln!(io, "\x1b[0m").map_err(|_| InternalError::WriteFailed)?;
            }

            writeln!(
                io,
                "{color}[From line {} to line {}]: {}{end}\x1b[0m",
                infos.line_start + 1,
                infos.line_end + 1,
                message
            )
                .map_err(|_| InternalError::WriteFailed)
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct DiagnosticBag {
    pub diagnostics: Vec<Diagnostic>,
    /// Code that never runs, which the editors fade out.
    pub unused_code: Vec<Position>,
    pub annotations: Annotations,
    pub error_count: u32,
    pub warning_count: u32,
}

impl DiagnosticBag {
    /// Shows every diagnostic, without the final count.
    pub fn show_diagnostics(&self, source: &SourceText, io: &mut dyn Write) -> Result<(), InternalError> {
        for (i, diag) in self.diagnostics.iter().enumerate() {
            diag.show(source, io)?;
            if i + 1 < self.diagnostics.len() {
                writeln!(io).map_err(|_| InternalError::WriteFailed)?;
            }
        }
        Ok(())
    }

    /// Turns the warnings into errors (`--werror`).
    pub fn promote_warnings(&mut self) {
        for diag in &mut self.diagnostics {
            if diag.severity == Severity::Warning {
                diag.severity = Severity::Error;
            }
        }
        self.error_count += self.warning_count;
        self.warning_count = 0;
    }

    pub fn init() -> Self {
        Self::default()
    }

    pub fn add_diagnostic(&mut self, diagnostic: Diagnostic) {
        if diagnostic.severity == Severity::Warning && self.annotations.allows(&diagnostic) {
            return;
        }
        if diagnostic.severity == Severity::Error {
            self.error_count += 1;
        } else if diagnostic.severity == Severity::Warning {
            self.warning_count += 1;
        }
        self.diagnostics.push(diagnostic);
    }

    pub fn clear(&mut self) {
        self.diagnostics.clear();
        self.unused_code.clear();
        self.annotations = Annotations::default();
        self.error_count = 0;
        self.warning_count = 0;
    }

}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn severity_colors_and_lsp_mapping() {
        assert_eq!(Severity::Warning.ansi_color(), "\x1b[33m");
        assert_eq!(Severity::Error.ansi_color(), "\x1b[31m");

        assert_eq!(Severity::Error.lsp_severity(), 1);
        assert_eq!(Severity::Warning.lsp_severity(), 2);
    }

    #[test]
    fn diagnostic_single_line_utf8_alignment() {
        let src = SourceText::init("const héllo = 42;");
        let diag = Diagnostic {
            severity: Severity::Error,
            message: "Unexpected integer literal".into(),
            position: Some(Position::init(15, 17)),
            related: Vec::new(),
        };

        let mut buf = Vec::new();
        diag.show(&src, &mut buf).unwrap();
        let expected = concat!(
        "const héllo = 42;\n",
        "\x1b[31m              ^^\n",
        "[At line 1, column 15-16]: Unexpected integer literal.\x1b[0m\n"
        );
        assert_eq!(String::from_utf8(buf).unwrap(), expected);
    }

    #[test]
    fn diagnostic_multi_line_span() {
        let src = SourceText::init("var x = 10 +\n    20 +\n    30;");
        let diag = Diagnostic {
            severity: Severity::Warning,
            message: "Constant arithmetic expression".into(),
            position: Some(Position::init(8, 28)),
            related: Vec::new(),
        };

        let mut buf = Vec::new();
        diag.show(&src, &mut buf).unwrap();
        let expected = concat!(
        "var x = 10 +\n",
        "\x1b[33m        ^^^^\x1b[0m\n",
        "    20 +\n",
        "\x1b[33m^^^^^^^^\x1b[0m\n",
        "    30;\n",
        "\x1b[33m^^^^^^\x1b[0m\n",
        "\x1b[33m[From line 1 to line 3]: Constant arithmetic expression.\x1b[0m\n"
        );
        assert_eq!(String::from_utf8(buf).unwrap(), expected);
    }

    #[test]
    fn diagnostic_with_another_place() {
        let src = SourceText::init("var a = 1\nvar a = 2");
        let mut diag = Diagnostic::at(Severity::Error, "Symbol `a` is already declared", Some(Position::init(14, 15)));
        diag.related.push((Position::init(4, 5), "first declared here".into()));
        let mut buf = Vec::new();
        diag.show(&src, &mut buf).unwrap();
        let text = String::from_utf8(buf).unwrap();
        assert!(text.contains("[At line 2, column 5-5]: Symbol `a` is already declared."), "{text}");
        assert!(text.contains("\x1b[36m    ^\n[At line 1, column 5-5]: first declared here."), "{text}");
    }
}