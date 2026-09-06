use std::collections::HashMap;
use crate::utils::token::TokenKind;

pub fn keywords() -> HashMap<&'static str, TokenKind> {
    HashMap::from([
        ("var", TokenKind::Var),
        ("const", TokenKind::Const),
        ("func", TokenKind::Func),
        ("lambda", TokenKind::Lambda),

        ("if", TokenKind::If),
        ("else", TokenKind::Else),

        ("while", TokenKind::While),
        ("for", TokenKind::For),

        ("break", TokenKind::Break),
        ("continue", TokenKind::Continue),
        ("return", TokenKind::Return),

        ("true", TokenKind::True),
        ("false", TokenKind::False),
        ("null", TokenKind::Null),

        ("entry", TokenKind::Entrypoint),
        ("specs", TokenKind::Specifications),

        ("global", TokenKind::Global),

        ("as", TokenKind::As),
        ("typeof", TokenKind::Typeof),
    ])
}