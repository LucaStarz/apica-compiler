//! Macros: the words starting with `#`.
//!
//! - `#if debug` … `#else` … `#end` (or `#if release`): conditional compilation. The code of
//!   the branch that does not apply is dropped before parsing; `apic build --release` selects
//!   the `release` branches, every other command the `debug` ones.
//! - `#deprecated` and `#deprecated("use `other`")`, before a declaration: each use of it is
//!   a warning.
//! - `#allow(unused, naming, …)`, before a declaration or a statement: silences these
//!   warnings inside it (see [`WarningCategory`]); `#allow(all)` silences every warning.
//! - `#todo` and `#todo("what")`, anywhere a statement or a declaration can be written: a
//!   warning, and an error in a `--release` build.

use crate::utils::context::Context;
use crate::utils::diagnostic::{Diagnostic, Severity, WarningCategory};
use crate::utils::position::Position;
use crate::utils::token::{Token, TokenKind};

pub const IF: &str = "#if";
pub const ELSE: &str = "#else";
pub const END: &str = "#end";
pub const DEPRECATED: &str = "#deprecated";
pub const ALLOW: &str = "#allow";
pub const TODO: &str = "#todo";
/// Every macro, for the messages and the completion.
pub const ALL: &[&str] = &[IF, ELSE, END, DEPRECATED, ALLOW, TODO];
/// The conditions of `#if`.
pub const DEBUG: &str = "debug";
pub const RELEASE: &str = "release";
/// Name of every warning category in `#allow(…)`.
pub const ALLOW_ALL: &str = "all";

/// An `#if` being read.
struct OpenCondition {
    position: Position,
    /// Whether the code of the current branch is kept.
    active: bool,
    /// Whether the enclosing code is kept.
    outer_active: bool,
    has_else: bool,
    /// Start of the code being dropped, if any.
    dropped_from: Option<u32>,
}

fn report(context: &mut Context, position: Position, message: impl Into<String>) {
    context.diagnostic_bag.add_diagnostic(Diagnostic::at(Severity::Error, message, Some(position)));
}

fn text(context: &Context, token: Token) -> &str {
    context.source.text_from(token.position).unwrap_or("")
}

/// Removes the `#if`, `#else` and `#end` macros and the code of the branches that do not
/// apply; the editors fade that code out.
pub fn apply_conditions(tokens: Vec<Token>, context: &mut Context) -> Vec<Token> {
    let mut kept = Vec::with_capacity(tokens.len());
    let mut open: Vec<OpenCondition> = Vec::new();
    let mut index = 0;
    while index < tokens.len() {
        let token = tokens[index];
        index += 1;
        let active = open.last().is_none_or(|c| c.active);
        if token.kind == TokenKind::EndOfFile {
            for condition in open.drain(..).rev() {
                if let Some(from) = condition.dropped_from {
                    context.diagnostic_bag.unused_code.push(Position::init(from, token.position.start));
                }
                report(context, condition.position, "This `#if` has no `#end`");
            }
            kept.push(token);
            break;
        }
        if token.kind != TokenKind::Macro {
            if active {
                kept.push(token);
            }
            continue;
        }
        match text(context, token) {
            IF => {
                let condition = tokens.get(index).copied().filter(|t| t.kind == TokenKind::Identifier);
                let holds = match condition.map(|t| text(context, t).to_string()).as_deref() {
                    Some(DEBUG) => !context.release,
                    Some(RELEASE) => context.release,
                    Some(other) => {
                        report(context, condition.map_or(token.position, |t| t.position), format!("Unknown condition `{other}`: `#if` takes `debug` or `release`"));
                        false
                    }
                    None => {
                        report(context, token.position, "`#if` needs a condition: `debug` or `release`");
                        false
                    }
                };
                if condition.is_some() {
                    index += 1;
                }
                let branch_active = active && holds;
                open.push(OpenCondition {
                    position: token.position,
                    active: branch_active,
                    outer_active: active,
                    has_else: false,
                    dropped_from: (active && !branch_active).then_some(token.position.end),
                });
            }
            ELSE => {
                let Some(condition) = open.last_mut() else {
                    report(context, token.position, "This `#else` has no `#if`");
                    continue;
                };
                if condition.has_else {
                    report(context, token.position, "This `#if` already has an `#else`");
                }
                condition.has_else = true;
                if let Some(from) = condition.dropped_from.take() {
                    context.diagnostic_bag.unused_code.push(Position::init(from, token.position.start));
                }
                condition.active = condition.outer_active && !condition.active;
                if condition.outer_active && !condition.active {
                    condition.dropped_from = Some(token.position.end);
                }
            }
            END => {
                let Some(condition) = open.pop() else {
                    report(context, token.position, "This `#end` has no `#if`");
                    continue;
                };
                if let Some(from) = condition.dropped_from {
                    context.diagnostic_bag.unused_code.push(Position::init(from, token.position.start));
                }
            }
            _ if active => kept.push(token),
            _ => {}
        }
    }
    kept
}

/// What a macro placed before a declaration or a statement says about it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Annotation {
    Deprecated(Option<String>),
    Allow(Vec<WarningCategory>),
}

/// What `#todo` reports, with what is left to do: a warning, or an error in a release build.
pub fn todo_diagnostic(what: Option<&str>, release: bool, position: Position) -> Diagnostic {
    let what = what.map_or_else(String::new, |what| format!(": {what}"));
    if release {
        Diagnostic::at(Severity::Error, format!("Something is still to do, and a `--release` build refuses it{what}"), Some(position))
    } else {
        Diagnostic::at(Severity::Warning, format!("Something is still to do{what}"), Some(position))
    }
}

/// The message of an unknown macro.
pub fn unknown_macro_message(name: &str) -> String {
    let known: Vec<String> = ALL.iter().map(|m| format!("`{m}`")).collect();
    format!("Unknown macro `{name}`: the macros are {}", known.join(", "))
}

/// The categories named in `#allow(…)`, or the message about an unknown one.
pub fn allowed_category(name: &str) -> Result<Vec<WarningCategory>, String> {
    if name == ALLOW_ALL {
        return Ok(WarningCategory::ALL.iter().map(|(_, c)| *c).collect());
    }
    WarningCategory::from_name(name).map(|c| vec![c]).ok_or_else(|| {
        let names: Vec<String> = WarningCategory::ALL.iter().map(|(n, _)| format!("`{n}`")).collect();
        format!("Unknown warning category `{name}`: the categories are {} and `{ALLOW_ALL}`", names.join(", "))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::syntax::lexer::Lexer;

    fn kept(code: &str, release: bool) -> (String, Vec<String>, Vec<Position>) {
        let mut context = Context::init(code);
        context.release = release;
        let mut tokens = Vec::new();
        {
            let mut lexer = Lexer::init(&mut context);
            loop {
                let token = lexer.lex();
                tokens.push(token);
                if token.kind == TokenKind::EndOfFile {
                    break;
                }
            }
        }
        let tokens = apply_conditions(tokens, &mut context);
        let words: Vec<&str> = tokens
            .iter()
            .filter(|t| t.kind == TokenKind::Identifier)
            .map(|t| context.source.text_from(t.position).unwrap())
            .collect();
        let errors = context.diagnostic_bag.diagnostics.iter().map(|d| d.message.clone()).collect();
        (words.join(" "), errors, context.diagnostic_bag.unused_code.clone())
    }

    #[test]
    fn conditions_choose_the_code() {
        let code = "a\n#if debug\nb\n#else\nc\n#end\nd\n#if release\ne\n#end\n";
        assert_eq!(kept(code, false).0, "a b d");
        assert_eq!(kept(code, true).0, "a c d e");
        assert_eq!(kept(code, false).2.len(), 2);
        let nested = "#if debug\na\n#if release\nb\n#else\nc\n#end\n#else\nd\n#if debug\ne\n#end\n#end";
        assert_eq!(kept(nested, false).0, "a c");
        assert_eq!(kept(nested, true).0, "d");
    }

    #[test]
    fn misplaced_conditions_are_errors() {
        assert_eq!(kept("#if fast\na\n#end", false).1, ["Unknown condition `fast`: `#if` takes `debug` or `release`"]);
        assert_eq!(kept("#if\na\n#end", false).1, ["`#if` needs a condition: `debug` or `release`"]);
        assert_eq!(kept("#if debug\na", false).1, ["This `#if` has no `#end`"]);
        assert_eq!(kept("a\n#end\n#else", false).1, ["This `#end` has no `#if`", "This `#else` has no `#if`"]);
        assert_eq!(kept("#if debug\n#else\n#else\n#end", false).1, ["This `#if` already has an `#else`"]);
    }
}
