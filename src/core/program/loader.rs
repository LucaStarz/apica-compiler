//! Reads the files a program imports.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use apica_common::constants::system::files::{BUILTIN_PACKAGE_NAME, SOURCE_EXTENSION};
use crate::core::syntax::parser::Parser;
use crate::nodes::node::NodeContent;
use crate::utils::context::Context;
use crate::utils::diagnostic::{Diagnostic, Severity};
use crate::utils::position::Position;
use super::Module;

/// Path of a file in the debug information. A file out of the project has an absolute
/// path, which must not be distributed: only its name is kept.
pub(super) fn debug_path(display_path: &str) -> &str {
    if Path::new(display_path).is_absolute() || display_path.contains(':') {
        display_path.rsplit('/').next().unwrap_or(display_path)
    } else {
        display_path
    }
}

pub(super) struct Loader<'r> {
    pub(super) root: PathBuf,
    pub(super) read: &'r dyn Fn(&Path) -> Option<String>,
    pub(super) modules: Vec<Module>,
    pub(super) by_path: HashMap<PathBuf, usize>,
    /// Files being loaded, outermost first: importing one of them again is a cycle.
    pub(super) in_progress: Vec<(PathBuf, String)>,
    /// Whether the `#if release` code is kept, instead of the `#if debug` code.
    pub(super) release: bool,
}

impl Loader<'_> {
    /// Path of `canonical` relative to the project root, with `/` separators.
    pub(super) fn display_path(&self, canonical: &Path) -> String {
        canonical
            .strip_prefix(&self.root)
            .unwrap_or(canonical)
            .to_string_lossy()
            .replace('\\', "/")
    }

    pub(super) fn load(&mut self, canonical: PathBuf, display_path: String, code: String, is_main: bool) -> usize {
        let mut context = Context::init(code);
        context.release = self.release;
        let root = Parser::init(&mut context).parse();
        self.in_progress.push((canonical.clone(), display_path.clone()));

        let mut imports = HashMap::new();
        let mut import_positions = HashMap::new();
        let entries: Vec<_> = root
            .nodes
            .iter()
            .filter_map(|n| match &n.content {
                NodeContent::Import(import) => Some(import.entries.clone()),
                _ => None,
            })
            .flatten()
            .collect();

        for entry in entries {
            let mut report = |position: Position, message: String| {
                context.diagnostic_bag.add_diagnostic(Diagnostic {
                    severity: Severity::Error,
                    message,
                    position: Some(position),
                    related: Vec::new(),
                });
            };
            if entry.alias == BUILTIN_PACKAGE_NAME {
                report(entry.alias_position, format!("`{BUILTIN_PACKAGE_NAME}` is reserved for the builtins"));
                continue;
            }
            if imports.contains_key(&entry.alias) {
                report(entry.alias_position, format!("Import `{}` is already declared", entry.alias));
                continue;
            }
            import_positions.insert(entry.alias.clone(), entry.alias_position);

            let module = match std::fs::canonicalize(self.root.join(&entry.path)) {
                Err(_) => {
                    report(
                        entry.path_position,
                        format!(
                            "Cannot find `{}` (import paths are relative to the project root `{}`)",
                            entry.path,
                            self.root.display()
                        ),
                    );
                    None
                }
                Ok(path) => {
                    if let Some(start) = self.in_progress.iter().position(|(p, _)| *p == path) {
                        let cycle: Vec<&str> = self.in_progress[start..]
                            .iter()
                            .map(|(_, d)| d.as_str())
                            .chain(std::iter::once(self.in_progress[start].1.as_str()))
                            .collect();
                        report(entry.path_position, format!("Import cycle: {}", cycle.join(" -> ")));
                        None
                    } else if let Some(&index) = self.by_path.get(&path) {
                        Some(index)
                    } else if let Some(code) = (self.read)(&path) {
                        let display = self.display_path(&path);
                        Some(self.load(path, display, code, false))
                    } else {
                        report(entry.path_position, format!("Cannot read `{}`", entry.path));
                        None
                    }
                }
            };
            imports.insert(entry.alias.clone(), (module, entry.is_exported));
        }

        self.in_progress.pop();
        report_unused_imports(&mut context, &import_positions, &imports);
        let prefix = if is_main {
            String::new()
        } else {
            format!("{}::", display_path.strip_suffix(&format!(".{SOURCE_EXTENSION}")).unwrap_or(&display_path))
        };
        self.modules.push(Module {
            display_path,
            prefix,
            context,
            root,
            imports,
            import_positions,
            is_main,
        });
        let index = self.modules.len() - 1;
        self.by_path.insert(canonical, index);
        index
    }
}

/// Warns about the imports whose name is never used: an imported file is only reached
/// through `Name::item`, so a name that is never followed by `::` is unused. An exported import
/// is used by the files that import this one.
fn report_unused_imports(
    context: &mut Context,
    positions: &HashMap<String, Position>,
    imports: &HashMap<String, (Option<usize>, bool)>,
) {
    use crate::core::syntax::lexer::Lexer;
    use crate::utils::token::TokenKind;
    let mut scratch = Context::init(context.source.source.clone());
    let mut tokens = Vec::new();
    {
        let mut lexer = Lexer::init(&mut scratch);
        loop {
            let token = lexer.lex();
            if token.kind == TokenKind::EndOfFile {
                break;
            }
            if token.kind != TokenKind::NewLine {
                tokens.push(token);
            }
        }
    }
    let text = |position: Position| scratch.source.source.get(position.start as usize..position.end as usize).unwrap_or("");
    let mut used = std::collections::HashSet::new();
    for (i, token) in tokens.iter().enumerate() {
        match token.kind {
            TokenKind::Identifier if tokens.get(i + 1).is_some_and(|next| next.kind == TokenKind::DoubleColon) => {
                used.insert(text(token.position));
            }
            // `$"{Name::item}"`
            TokenKind::FormattedString => {
                let content = text(token.position);
                for name in positions.keys().filter(|name| content.contains(&format!("{name}::"))) {
                    used.insert(name.as_str());
                }
            }
            _ => {}
        }
    }
    let mut unused: Vec<(&String, &Position)> = positions
        .iter()
        .filter(|(name, _)| !used.contains(name.as_str()) && imports.get(*name).is_some_and(|(_, exported)| !exported))
        .collect();
    unused.sort_by_key(|(_, position)| position.start);
    for (name, position) in unused {
        context.diagnostic_bag.add_diagnostic(Diagnostic::at(
            Severity::Warning,
            format!("Unused import `{name}`"),
            Some(*position),
        ));
    }
}
