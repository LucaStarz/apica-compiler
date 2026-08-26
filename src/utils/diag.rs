use apica_common::values::error::ValueError;
use lsp_server::{Connection, Message};
use lsp_types::{PublishDiagnosticsParams, Range, Uri};
use crate::utils::position::Position;
use crate::utils::source::SourceText;

#[derive(PartialEq)]
pub enum DiagnosticKind {
    Success,
    Information,
    Warning,
    Error,
}

pub struct Diagnostic {
    kind: DiagnosticKind,
    message: String,
    position: Option<Position>,
}

pub struct DiagnosticBag {
    diagnostics: Vec<Diagnostic>,
    errors: u64, warnings: u64,
}

impl Diagnostic {
    pub fn simple_message(kind: DiagnosticKind, message: String) -> Diagnostic {
        Diagnostic { kind, message, position: None }
    }

    pub fn with_position(kind: DiagnosticKind, message: String, position: Position) -> Diagnostic {
        Diagnostic { kind, message, position: Some(position) }
    }

    pub fn from_error(error: &ValueError, position: Position) -> Diagnostic {
        let message = match error.details() {
            Some(d) => format!("{}: {}", error.name().unwrap_or("error"), d),
            None => error.name().unwrap_or("error").to_string(),
        };

        Diagnostic { kind: DiagnosticKind::Error, message, position: Some(position) }
    }

    pub fn show(&self, source: &SourceText) {
        let color = Diagnostic::color_by_kind(&self.kind);
        match &self.position {
            Some(p) => self.show_with_position(color, p, source),
            None => self.show_without_position(color),
        }
    }

    fn to_lsp_diagnostic(&self, source: &SourceText) -> Option<lsp_types::Diagnostic> {
        let pos = match &self.position {
            Some(p) => p,
            None => return None,
        };

        let infos = source.infos_from(&pos)?;
        let severity = match self.kind {
            DiagnosticKind::Error => lsp_types::DiagnosticSeverity::ERROR,
            DiagnosticKind::Warning => lsp_types::DiagnosticSeverity::WARNING,
            _ => lsp_types::DiagnosticSeverity::INFORMATION,
        };

        Some(lsp_types::Diagnostic {
            range: Range {
                start: lsp_types::Position {
                    line: infos.line_start as u32,
                    character: infos.left_offset as u32,
                },
                end: lsp_types::Position {
                    line: infos.line_end as u32,
                    character: (infos.left_offset + pos.utf8_length()) as u32,
                },
            },
            severity: Some(severity),
            message: self.message.clone(),
            source: Some(String::from("Apica compiler")),
            ..Default::default()
        })
    }

    fn show_without_position(&self, color: &str) {
        println!("{}{}\x1b[0m", color, self.message);
    }

    fn show_with_position(&self, color: &str, position: &Position, source: &SourceText) {
        if let Some(infos) = source.infos_from(position) {
            if infos.line_start == infos.line_end {
                if let Some(line_text) = source.line_text(infos.line_start) {
                    println!("{}\n{}{}{}\n[At line {}, column {}-{}]: {}.\x1b[0m",
                             line_text,
                             color, " ".repeat(infos.left_offset), "^".repeat(position.utf8_length()),
                             infos.line_start + 1, infos.left_offset + 1, infos.left_offset + position.utf8_length(), self.message
                    )
                }
            } else {
                for i in infos.line_start..=infos.line_end {
                    if let Some(line_text) = source.line_text(i) && let Some(line_length) = source.line_length(i) {
                        println!("{}", line_text);
                        if i == infos.line_start {
                            println!("{}{}{}\x1b[0m",
                                     color, " ".repeat(infos.left_offset), "^".repeat(line_length - infos.left_offset),
                            );
                        } else if i == infos.line_end {
                            println!("{}{}\x1b[0m",
                                     color, "^".repeat(line_length - infos.right_offset),
                            );
                        } else {
                            println!("{}{}\x1b[0m",
                                     color, "^".repeat(line_length)
                            );
                        }
                    } else { return; }
                }

                println!("{}[From line {} to line {}]: {}.\x1b[0m",
                         color, infos.line_start + 1, infos.line_end + 1, self.message
                )
            }
        }
    }

    fn color_by_kind(kind: &DiagnosticKind) -> &'static str {
        match kind {
            DiagnosticKind::Success => "\x1b[32m",
            DiagnosticKind::Information => "\x1b[37m",
            DiagnosticKind::Warning => "\x1b[33m",
            DiagnosticKind::Error => "\x1b[31m",
        }
    }
}

impl DiagnosticBag {
    pub fn new() -> DiagnosticBag {
        DiagnosticBag { diagnostics: Vec::new(), errors: 0, warnings: 0 }
    }

    pub fn add(&mut self, diagnostic: Diagnostic) {
        if diagnostic.kind == DiagnosticKind::Error {
            self.errors += 1;
        } else if diagnostic.kind == DiagnosticKind::Warning {
            self.warnings += 1;
        }

        self.diagnostics.push(diagnostic);
    }

    pub fn show_all(&self, source: &SourceText) {
        for (i, diagnostic) in self.diagnostics.iter().enumerate() {
            diagnostic.show(source);

            if i + 1 < self.diagnostics.len() {
                println!("\n");
            }
        }

        if !self.diagnostics.is_empty() {
            println!("\n\x1b[4m{} errors, {} warnings\x1b[0m", self.errors, self.warnings);
        }
    }

    pub fn clear(&mut self) {
        self.diagnostics.clear();
    }

    pub fn has_any(&self) -> bool {
        !self.diagnostics.is_empty()
    }

    pub fn has_errors(&self) -> bool {
        self.errors > 0
    }

    pub fn has_warnings(&self) -> bool {
        self.warnings > 0
    }

    pub fn lsp_flush(&self, source: &SourceText, uri: Uri, connection: &Connection) {
        let diagnostics = self.diagnostics.iter()
            .filter_map(|diag| diag.to_lsp_diagnostic(source)).collect::<Vec<_>>();

        let params = PublishDiagnosticsParams {
            uri,
            diagnostics,
            version: None,
        };

        let notification = lsp_server::Notification {
            method: String::from("textDocument/publishDiagnostics"),
            params: serde_json::to_value(params).unwrap_or(serde_json::Value::Null),
        };

        connection.sender.send(Message::Notification(notification)).unwrap_or(());
    }
}