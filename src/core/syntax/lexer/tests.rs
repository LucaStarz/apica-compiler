use crate::utils::context::Context;
use crate::utils::token::TokenKind;
use super::Lexer;

fn expect_lex(code: &str, expected: &[TokenKind], expect_errors: bool) {
    let mut context = Context::init(code);
    let mut lexer = Lexer::init(&mut context);

    for &exp_kind in expected {
        let tok = lexer.lex();
        assert_eq!(tok.kind, exp_kind);
    }

    let eof = lexer.lex();
    assert_eq!(eof.kind, TokenKind::EndOfFile);
    assert_eq!(context.diagnostic_bag.error_count > 0, expect_errors);
}

#[test]
fn lexer_empty_comments_and_keywords() {
    expect_lex("", &[], false);
    expect_lex(
        "   \t\r // single line comment\n /* multi\nline */ ",
        &[TokenKind::NewLine],
        false,
    );
    expect_lex(
        "var const func lambda enum import export true false null entry specs global break continue return if else switch case default for foreach while do try catch finally throw as typeof",
        &[
            TokenKind::Var,
            TokenKind::Const,
            TokenKind::Func,
            TokenKind::Lambda,
            TokenKind::Enum,
            TokenKind::Import,
            TokenKind::Export,
            TokenKind::True,
            TokenKind::False,
            TokenKind::Null,
            TokenKind::Entrypoint,
            TokenKind::Specifications,
            TokenKind::Global,
            TokenKind::Break,
            TokenKind::Continue,
            TokenKind::Return,
            TokenKind::If,
            TokenKind::Else,
            TokenKind::Switch,
            TokenKind::Case,
            TokenKind::Default,
            TokenKind::For,
            TokenKind::Foreach,
            TokenKind::While,
            TokenKind::Do,
            TokenKind::Try,
            TokenKind::Catch,
            TokenKind::Finally,
            TokenKind::Throw,
            TokenKind::As,
            TokenKind::Typeof,
        ],
        false,
    );
}

#[test]
fn lexer_utf8_identifiers_and_macros() {
    expect_lex(
        "i _ été 夏秋冬春 _12a",
        &[
            TokenKind::Identifier,
            TokenKind::Identifier,
            TokenKind::Identifier,
            TokenKind::Identifier,
            TokenKind::Identifier,
        ],
        false,
    );
    expect_lex("#macro #à", &[TokenKind::Macro, TokenKind::Macro], false);
}

#[test]
fn lexer_numbers_and_strings() {
    expect_lex("0192836", &[TokenKind::Integer], false);
    expect_lex(
        "0b1011 0b1_0__",
        &[TokenKind::Binary, TokenKind::Binary],
        false,
    );
    expect_lex("0o__7 0o____", &[TokenKind::Octal, TokenKind::Octal], false);
    expect_lex("0xAe23", &[TokenKind::Hexadecimal], false);
    expect_lex(
        "12e+45 1e-65 1.087 1.2345e+3",
        &[
            TokenKind::Decimal,
            TokenKind::Decimal,
            TokenKind::Decimal,
            TokenKind::Decimal,
        ],
        false,
    );
    expect_lex(
        "'a' '€' '\\B10111' '\\o271' '\\u2345' '\\xF24c'",
        &[
            TokenKind::Character,
            TokenKind::Character,
            TokenKind::Character,
            TokenKind::Character,
            TokenKind::Character,
            TokenKind::Character,
        ],
        false,
    );
}

#[test]
fn lexer_invalid_tokens_report_errors() {
    for bad in [
        "123A",
        "''",
        "'",
        "'ap'",
        "\"",
        "\"apiezfvsv\nzed",
        "1e+2.3",
        "12e2",
        "$``",
    ] {
        expect_lex(bad, &[TokenKind::Bad], true);
    }
}
