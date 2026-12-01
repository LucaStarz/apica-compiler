use crate::utils::token::TokenKind;

#[inline]
pub fn lookup_keyword(word: &str) -> Option<TokenKind> {
    match word {
        "as" => Some(TokenKind::As),
        "break" => Some(TokenKind::Break),
        "case" => Some(TokenKind::Case),
        "catch" => Some(TokenKind::Catch),
        "const" => Some(TokenKind::Const),
        "continue" => Some(TokenKind::Continue),
        "default" => Some(TokenKind::Default),
        "do" => Some(TokenKind::Do),
        "else" => Some(TokenKind::Else),
        "enum" => Some(TokenKind::Enum),
        "entry" => Some(TokenKind::Entrypoint),
        "export" => Some(TokenKind::Export),
        "false" => Some(TokenKind::False),
        "finally" => Some(TokenKind::Finally),
        "for" => Some(TokenKind::For),
        "foreach" => Some(TokenKind::Foreach),
        "func" => Some(TokenKind::Func),
        "global" => Some(TokenKind::Global),
        "if" => Some(TokenKind::If),
        "import" => Some(TokenKind::Import),
        "lambda" => Some(TokenKind::Lambda),
        "null" => Some(TokenKind::Null),
        "return" => Some(TokenKind::Return),
        "specs" => Some(TokenKind::Specifications),
        "switch" => Some(TokenKind::Switch),
        "throw" => Some(TokenKind::Throw),
        "true" => Some(TokenKind::True),
        "try" => Some(TokenKind::Try),
        "typeof" => Some(TokenKind::Typeof),
        "var" => Some(TokenKind::Var),
        "while" => Some(TokenKind::While),
        _ => None,
    }
}