use crate::utils::position::Position;
use crate::utils::source::SourceText;
use apica_common::utils::InternalError;
use std::io::Write;

#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(dead_code)]
pub enum Severity {
    Success,
    Information,
    Warning,
    Error,
}

impl Severity {
    #[inline]
    pub const fn ansi_color(self) -> &'static str {
        match self {
            Self::Success => "\x1b[32m",
            Self::Information => "\x1b[37m",
            Self::Warning => "\x1b[33m",
            Self::Error => "\x1b[31m",
        }
    }

    #[inline]
    pub const fn lsp_severity(self) -> u8 {
        match self {
            Self::Error => 1,
            Self::Warning => 2,
            Self::Information | Self::Success => 3,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Diagnostic {
    pub severity: Severity,
    pub message: String,
    pub position: Option<Position>,
}

impl Diagnostic {
    pub fn show(&self, source: &SourceText, io: &mut dyn Write) -> Result<(), InternalError> {
        let color = self.severity.ansi_color();
        if let Some(pos) = self.position {
            self.show_with_position(source, color, pos, io)
        } else {
            writeln!(io, "{color}{}\x1b[0m", self.message).map_err(|_| InternalError::WriteFailed)
        }
    }

    fn show_with_position(
        &self,
        source: &SourceText,
        color: &str,
        position: Position,
        io: &mut dyn Write,
    ) -> Result<(), InternalError> {
        let Some(infos) = source.infos_from(position) else {
            return Ok(());
        };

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
                "\n[At line {}, column {}-{}]: {}.\x1b[0m",
                infos.line_start + 1,
                infos.left_offset + 1,
                infos.left_offset + utf8_len,
                self.message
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
                "{color}[From line {} to line {}]: {}.\x1b[0m",
                infos.line_start + 1,
                infos.line_end + 1,
                self.message
            )
                .map_err(|_| InternalError::WriteFailed)
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct DiagnosticBag {
    pub diagnostics: Vec<Diagnostic>,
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
        if diagnostic.severity == Severity::Error {
            self.error_count += 1;
        } else if diagnostic.severity == Severity::Warning {
            self.warning_count += 1;
        }
        self.diagnostics.push(diagnostic);
    }

    pub fn clear(&mut self) {
        self.diagnostics.clear();
        self.error_count = 0;
        self.warning_count = 0;
    }

}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn severity_colors_and_lsp_mapping() {
        assert_eq!(Severity::Success.ansi_color(), "\x1b[32m");
        assert_eq!(Severity::Information.ansi_color(), "\x1b[37m");
        assert_eq!(Severity::Warning.ansi_color(), "\x1b[33m");
        assert_eq!(Severity::Error.ansi_color(), "\x1b[31m");

        assert_eq!(Severity::Error.lsp_severity(), 1);
        assert_eq!(Severity::Warning.lsp_severity(), 2);
        assert_eq!(Severity::Information.lsp_severity(), 3);
        assert_eq!(Severity::Success.lsp_severity(), 3);
    }

    #[test]
    fn diagnostic_single_line_utf8_alignment() {
        let src = SourceText::init("const héllo = 42;");
        let diag = Diagnostic {
            severity: Severity::Error,
            message: "Unexpected integer literal".into(),
            position: Some(Position::init(15, 17)),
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
}