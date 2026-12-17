//! Names that do not follow the conventions of the language: `PascalCase` for the types,
//! `camelCase` for the functions and methods, `snake_case` for the variables, parameters and
//! attributes, `UPPER_CASE` for the global and static constants.
//!
//! A leading `_` (an unused name) is ignored, and so are the members of the enumerations.

use crate::core::analyzer::Analyzer;
use crate::utils::position::Position;

/// What a name designates, which decides its convention.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NameKind {
    /// A structure or an enumeration.
    Type,
    /// A function, a method or a static method.
    Function,
    /// A variable, a parameter, a local constant or an attribute. `holds_function` accepts
    /// `camelCase` too, for a variable that holds a lambda.
    Variable { holds_function: bool },
    /// A global or static constant. `holds_function` accepts `camelCase` too.
    Constant { holds_function: bool },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Convention {
    Pascal,
    Camel,
    Snake,
    Upper,
}

impl Convention {
    fn name(self) -> &'static str {
        match self {
            Self::Pascal => "PascalCase",
            Self::Camel => "camelCase",
            Self::Snake => "snake_case",
            Self::Upper => "UPPER_CASE",
        }
    }

    fn matches(self, name: &str) -> bool {
        let has_lower = name.chars().any(char::is_lowercase);
        let has_upper = name.chars().any(char::is_uppercase);
        let first = name.chars().next();
        match self {
            Self::Pascal => first.is_some_and(char::is_uppercase) && !name.contains('_'),
            Self::Camel => first.is_some_and(|c| !c.is_uppercase()) && !name.contains('_'),
            Self::Snake => !has_upper,
            Self::Upper => !has_lower,
        }
    }

    /// `name` written in this convention.
    fn apply(self, name: &str) -> String {
        let words = split_words(name);
        let capitalized = |word: &String| {
            let mut chars = word.chars();
            chars.next().map(|c| c.to_uppercase().chain(chars).collect::<String>()).unwrap_or_default()
        };
        match self {
            Self::Pascal => words.iter().map(capitalized).collect(),
            Self::Camel => words
                .iter()
                .enumerate()
                .map(|(i, word)| if i == 0 { word.clone() } else { capitalized(word) })
                .collect(),
            Self::Snake => words.join("_"),
            Self::Upper => words.join("_").to_uppercase(),
        }
    }
}

/// The lowercase words of `name`, whatever its convention: `twoDigits`, `TWO_DIGITS` and
/// `two_digits` give `two` and `digits`.
fn split_words(name: &str) -> Vec<String> {
    let mut words: Vec<String> = Vec::new();
    let chars: Vec<char> = name.chars().collect();
    let mut current = String::new();
    for (i, &c) in chars.iter().enumerate() {
        if c == '_' {
            if !current.is_empty() {
                words.push(std::mem::take(&mut current));
            }
            continue;
        }
        // A new word starts at an uppercase letter after a lowercase one or a digit, or at the
        // last uppercase letter of an acronym followed by a lowercase one (`HTTPServer`).
        let previous = i.checked_sub(1).map(|p| chars[p]);
        let next = chars.get(i + 1).copied();
        let starts_word = c.is_uppercase()
            && (previous.is_some_and(|p| p.is_lowercase() || p.is_ascii_digit())
                || previous.is_some_and(char::is_uppercase) && next.is_some_and(char::is_lowercase));
        if starts_word && !current.is_empty() {
            words.push(std::mem::take(&mut current));
        }
        current.extend(c.to_lowercase());
    }
    if !current.is_empty() {
        words.push(current);
    }
    words
}

/// Warns when `name`, declared at `position`, does not follow the convention of its kind.
pub fn check(kind: NameKind, name: &str, position: Position, analyzer: &mut Analyzer) {
    let plain = name.trim_start_matches('_');
    // `#repeat1`: a name made by the compiler.
    if plain.is_empty() || name.starts_with('#') {
        return;
    }
    let (convention, what, also_camel) = match kind {
        NameKind::Type => (Convention::Pascal, "a type", false),
        NameKind::Function => (Convention::Camel, "a function", false),
        NameKind::Variable { holds_function } => (Convention::Snake, "a variable", holds_function),
        NameKind::Constant { holds_function } => (Convention::Upper, "a constant", holds_function),
    };
    if convention.matches(plain) || also_camel && Convention::Camel.matches(plain) {
        return;
    }
    let prefix = &name[..name.len() - plain.len()];
    analyzer.report_warning(
        position,
        format!(
            "`{name}` is the name of {what}, written in {}: `{prefix}{}`",
            convention.name(),
            convention.apply(plain)
        ),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn conventions_are_recognized_and_applied() {
        assert!(Convention::Pascal.matches("Vector2") && !Convention::Pascal.matches("vector") && !Convention::Pascal.matches("Game_State"));
        assert!(Convention::Camel.matches("twoDigits") && Convention::Camel.matches("x") && !Convention::Camel.matches("two_digits"));
        assert!(Convention::Snake.matches("two_digits") && Convention::Snake.matches("x2") && !Convention::Snake.matches("twoDigits"));
        assert!(Convention::Upper.matches("MAX_SPEED") && Convention::Upper.matches("X2") && !Convention::Upper.matches("Max"));
        assert_eq!(Convention::Camel.apply("centered_text"), "centeredText");
        assert_eq!(Convention::Snake.apply("statusUntil"), "status_until");
        assert_eq!(Convention::Upper.apply("maxSpeed"), "MAX_SPEED");
        assert_eq!(Convention::Pascal.apply("game_state"), "GameState");
        assert_eq!(Convention::Snake.apply("HTTPServer2D"), "http_server2_d");
    }
}
