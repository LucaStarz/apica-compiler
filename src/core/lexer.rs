use crate::utils::constants::errors::lexer as lex_err;
use crate::utils::constants::lookup_keyword;
use crate::utils::context::Context;
use crate::utils::decoder;
use crate::utils::diagnostic::{Diagnostic, Severity};
use crate::utils::position::Position;
use crate::utils::token::{Token, TokenKind};

#[derive(Clone, Copy, PartialEq, Eq)]
enum NumberKind {
    Integer,
    Binary,
    Octal,
    Hexadecimal,
    Decimal,
}

pub struct Lexer<'a> {
    pub context: &'a mut Context,
    pub index: u32,
}

impl<'a> Lexer<'a> {
    #[inline]
    pub fn init(context: &'a mut Context) -> Self {
        Self { context, index: 0 }
    }

    pub fn lex(&mut self) -> Token {
        self.skip_spaces();
        let curr = self.current();

        if curr == 0 {
            return Token::init(
                TokenKind::EndOfFile,
                Position::init(self.index, self.index),
            );
        }

        let next = self.peek(1);
        if curr == b'/' {
            if next == b'/' || next == b'*' {
                let start = self.index;
                self.skip_comments(next == b'*');
                self.context.comments.push(Position::init(start, self.index));
                return self.lex();
            } else if next == b'=' {
                return self.advance_with(TokenKind::SlashEquals, 2);
            } else {
                return self.advance_with(TokenKind::Slash, 1);
            }
        }

        if let Some(basic_token) = self.lex_basic_token(curr, next) {
            return basic_token;
        }

        if curr.is_ascii_digit() {
            return self.lex_number();
        } else if Self::is_id_start_or_part(curr) {
            return self.lex_word();
        }

        let start = self.index;
        self.advance_utf8_char();
        self.emit_error_token(start, lex_err::LEX_INCORRECT_CHARACTER_FOUND)
    }

    #[inline(always)]
    fn current(&self) -> u8 {
        self.context.source.byte_at(self.index)
    }

    #[inline(always)]
    fn peek(&self, offset: u32) -> u8 {
        self.context.source.byte_at(self.index + offset)
    }

    #[inline(always)]
    fn advance_with(&mut self, kind: TokenKind, count: u32) -> Token {
        let start = self.index;
        self.index += count;
        Token::init(kind, Position::init(start, self.index))
    }

    fn advance_utf8_char(&mut self) {
        let b = self.current();
        if b == 0 {
            return;
        }
        let seq_len: u32 = if b < 0x80 {
            1
        } else if (b & 0b1110_0000) == 0b1100_0000 {
            2
        } else if (b & 0b1111_0000) == 0b1110_0000 {
            3
        } else if (b & 0b1111_1000) == 0b1111_0000 {
            4
        } else {
            1
        };
        let remaining = (self.context.source.source.len() as u32).saturating_sub(self.index);
        self.index += seq_len.min(remaining);
    }

    fn skip_spaces(&mut self) {
        loop {
            let c = self.current();
            if c != b'\n' && c.is_ascii_whitespace() {
                self.index += 1;
            } else {
                break;
            }
        }
    }

    fn skip_comments(&mut self, is_multiline: bool) {
        self.index += 2;

        if is_multiline {
            let start = self.index;
            while self.current() != 0 {
                if self.current() == b'*' && self.peek(1) == b'/' {
                    self.index += 2;
                    return;
                }
                self.index += 1;
            }
            self.report_error(
                Position::init(start, self.index),
                lex_err::LEX_UNTERMINATED_MULTILINE_COMMENT,
            );
        } else {
            while self.current() != b'\n' && self.current() != 0 {
                self.index += 1;
            }
        }
    }

    fn skip_special_character(&mut self) {
        let escape_start = self.index;
        self.index += 1;
        let code = self.current();
        if code == 0 {
            return;
        }
        self.index += 1;

        match code {
            b'B' => {
                let mut c = self.current();
                if c != b'0' && c != b'1' {
                    self.report_error(
                        Position::init(escape_start, self.index),
                        lex_err::LEX_INCORRECT_BINARY_REPR,
                    );
                    return;
                }
                let mut count = 0;
                while count < 32 && (c == b'0' || c == b'1') {
                    self.index += 1;
                    c = self.current();
                    count += 1;
                }
            }
            b'o' => {
                let mut c = self.current();
                if !(b'0'..=b'7').contains(&c) {
                    self.report_error(
                        Position::init(escape_start, self.index),
                        lex_err::LEX_INCORRECT_OCTAL_REPR,
                    );
                    return;
                }
                let limit = if c <= b'3' { 11 } else { 10 };
                let mut count = 0;
                while count < limit && (b'0'..=b'7').contains(&c) {
                    self.index += 1;
                    c = self.current();
                    count += 1;
                }
            }
            b'u' | b'x' => {
                let mut c = self.current();
                if !c.is_ascii_hexdigit() {
                    self.report_error(
                        Position::init(escape_start, self.index),
                        lex_err::LEX_INCORRECT_HEXADECIMAL_REPR,
                    );
                    return;
                }
                let mut count = 0;
                while count < 8 && c.is_ascii_hexdigit() {
                    self.index += 1;
                    c = self.current();
                    count += 1;
                }
            }
            _ => {}
        }
    }

    fn report_error(&mut self, position: Position, message: &str) {
        self.context.diagnostic_bag.add_diagnostic(Diagnostic {
            severity: Severity::Error,
            message: message.to_string(),
            position: Some(position),
            related: Vec::new(),
        });
    }

    fn emit_error_token(&mut self, start: u32, message: &str) -> Token {
        let pos = Position::init(start, self.index);
        self.report_error(pos, message);
        Token::init(TokenKind::Bad, pos)
    }

    fn emit_incorrect_number_token(&mut self, start: u32, message: &str) -> Token {
        let mut c = self.current();
        while c.is_ascii_hexdigit() || c == b'_' || c == b'.' {
            if c == b'e' || c == b'E' {
                let next = self.peek(1);
                if next == b'+' || next == b'-' {
                    self.index += 1;
                }
            }
            self.index += 1;
            c = self.current();
        }
        self.emit_error_token(start, message)
    }

    fn lex_basic_token(&mut self, curr: u8, next: u8) -> Option<Token> {
        let tok = match curr {
            b'\n' => self.advance_with(TokenKind::NewLine, 1),
            b'#' => self.lex_macro(),
            b'\'' => self.lex_character(),
            b'"' => self.lex_string(),
            b'`' => self.lex_raw_string(),
            b'$' => self.lex_formatted_string(),

            b'+' => {
                if next == b'+' {
                    self.advance_with(TokenKind::PlusPlus, 2)
                } else if next == b'=' {
                    self.advance_with(TokenKind::PlusEquals, 2)
                } else {
                    self.advance_with(TokenKind::Plus, 1)
                }
            }
            b'-' => {
                if next == b'-' {
                    self.advance_with(TokenKind::MinusMinus, 2)
                } else if next == b'=' {
                    self.advance_with(TokenKind::MinusEquals, 2)
                } else {
                    self.advance_with(TokenKind::Minus, 1)
                }
            }
            b'*' => {
                if next == b'=' {
                    self.advance_with(TokenKind::StarEquals, 2)
                } else {
                    self.advance_with(TokenKind::Star, 1)
                }
            }
            b'%' => {
                if next == b'=' {
                    self.advance_with(TokenKind::PercentEquals, 2)
                } else {
                    self.advance_with(TokenKind::Percent, 1)
                }
            }
            b'=' => {
                if next == b'=' {
                    self.advance_with(TokenKind::EqualsEquals, 2)
                } else {
                    self.advance_with(TokenKind::Equals, 1)
                }
            }
            b'!' => {
                if next == b'=' {
                    self.advance_with(TokenKind::BangEquals, 2)
                } else {
                    self.advance_with(TokenKind::Bang, 1)
                }
            }
            b'^' => {
                if next == b'=' {
                    self.advance_with(TokenKind::HatEquals, 2)
                } else {
                    self.advance_with(TokenKind::Hat, 1)
                }
            }
            b'@' => {
                if next == b'=' {
                    self.advance_with(TokenKind::AtEquals, 2)
                } else if next == b'<' {
                    self.advance_with(TokenKind::TypeParameter, 2)
                } else {
                    self.advance_with(TokenKind::At, 1)
                }
            }
            b'&' => {
                if next == b'&' {
                    self.advance_with(TokenKind::AmpersandAmpersand, 2)
                } else if next == b'=' {
                    self.advance_with(TokenKind::AmpersandEquals, 2)
                } else {
                    self.advance_with(TokenKind::Ampersand, 1)
                }
            }
            b'|' => {
                if next == b'|' {
                    self.advance_with(TokenKind::PipePipe, 2)
                } else if next == b'=' {
                    self.advance_with(TokenKind::PipeEquals, 2)
                } else {
                    self.advance_with(TokenKind::Pipe, 1)
                }
            }
            b'<' => {
                if next == b'<' {
                    if self.peek(2) == b'=' {
                        self.advance_with(TokenKind::LeftShiftEquals, 3)
                    } else {
                        self.advance_with(TokenKind::LeftShift, 2)
                    }
                } else if next == b'=' {
                    self.advance_with(TokenKind::LessEquals, 2)
                } else {
                    self.advance_with(TokenKind::Less, 1)
                }
            }
            b'>' => {
                if next == b'>' {
                    if self.peek(2) == b'=' {
                        self.advance_with(TokenKind::RightShiftEquals, 3)
                    } else {
                        self.advance_with(TokenKind::RightShift, 2)
                    }
                } else if next == b'=' {
                    self.advance_with(TokenKind::GreaterEquals, 2)
                } else {
                    self.advance_with(TokenKind::Greater, 1)
                }
            }
            b'?' => {
                if next == b'.' {
                    self.advance_with(TokenKind::QuestionDot, 2)
                } else if next == b'?' {
                    self.advance_with(TokenKind::QuestionQuestion, 2)
                } else {
                    self.advance_with(TokenKind::Question, 1)
                }
            }
            b':' => {
                if next == b':' {
                    self.advance_with(TokenKind::DoubleColon, 2)
                } else {
                    self.advance_with(TokenKind::Colon, 1)
                }
            }
            b'(' => self.advance_with(TokenKind::LeftParenthesis, 1),
            b')' => self.advance_with(TokenKind::RightParenthesis, 1),
            b'[' => self.advance_with(TokenKind::LeftBracket, 1),
            b']' => self.advance_with(TokenKind::RightBracket, 1),
            b'{' => self.advance_with(TokenKind::LeftBrace, 1),
            b'}' => self.advance_with(TokenKind::RightBrace, 1),
            b';' => self.advance_with(TokenKind::SemiColon, 1),
            b',' => self.advance_with(TokenKind::Comma, 1),
            b'.' => {
                if next == b'.' {
                    self.advance_with(TokenKind::DotDot, 2)
                } else {
                    self.advance_with(TokenKind::Dot, 1)
                }
            }
            b'~' => self.advance_with(TokenKind::Tilde, 1),
            _ => return None,
        };
        Some(tok)
    }

    fn lex_word(&mut self) -> Token {
        let start = self.index;
        while Self::is_id_start_or_part(self.current()) {
            self.index += 1;
        }
        let word = &self.context.source.source[start as usize..self.index as usize];
        let kind = lookup_keyword(word).unwrap_or(TokenKind::Identifier);
        Token::init(kind, Position::init(start, self.index))
    }

    fn lex_number(&mut self) -> Token {
        let start = self.index;
        let mut has_dots = false;
        let mut has_exps = false;
        let mut is_awaiting = false;
        let mut number_kind = NumberKind::Integer;

        let first = self.current();
        self.index += 1;

        if first == b'0' {
            let next = self.current();
            if next == b'b' {
                number_kind = NumberKind::Binary;
            } else if next == b'o' {
                number_kind = NumberKind::Octal;
            } else if next == b'x' {
                number_kind = NumberKind::Hexadecimal;
            }

            if number_kind != NumberKind::Integer {
                self.index += 1;
            }
        }

        let mut c = self.current();
        while c.is_ascii_hexdigit() || c == b'_' || c == b'.' {
            if c == b'_' {
                // Visual separator
            } else if number_kind != NumberKind::Hexadecimal && (c == b'e' || c == b'E') {
                if number_kind != NumberKind::Integer && number_kind != NumberKind::Decimal {
                    return self
                        .emit_incorrect_number_token(start, lex_err::LEX_HEX_OCT_BIN_CANT_BE_EXP);
                } else if has_exps {
                    return self
                        .emit_incorrect_number_token(start, lex_err::LEX_EXP_NUMBER_TOO_MANY_EXP);
                } else if is_awaiting {
                    return self.emit_incorrect_number_token(
                        start,
                        lex_err::LEX_EXP_NUMBER_POINT_RIGHT_BEFORE,
                    );
                }

                number_kind = NumberKind::Decimal;
                has_exps = true;
                let sign = self.peek(1);
                if sign != b'-' && sign != b'+' {
                    return self.emit_incorrect_number_token(
                        start,
                        lex_err::LEX_EXP_NUMBER_NEED_PLUS_OR_MINUS,
                    );
                }

                self.index += 2;
                is_awaiting = true;
                c = self.current();
                continue;
            } else if c == b'.' {
                if !self.peek(1).is_ascii_digit() {
                    break;
                }

                if number_kind != NumberKind::Integer {
                    return if number_kind != NumberKind::Decimal {
                        self.emit_incorrect_number_token(
                            start,
                            lex_err::LEX_HEX_OCT_BIN_CANT_BE_DECIMAL,
                        )
                    } else {
                        self.emit_incorrect_number_token(
                            start,
                            lex_err::LEX_POINT_AFTER_EXP_NUMBER,
                        )
                    };
                }

                if has_dots {
                    return self.emit_incorrect_number_token(
                        start,
                        lex_err::LEX_DECIMAL_NUMBER_TOO_MANY_POINTS,
                    );
                }

                number_kind = NumberKind::Decimal;
                has_dots = true;
                is_awaiting = true;
            } else if number_kind == NumberKind::Binary && c != b'0' && c != b'1' {
                return self
                    .emit_incorrect_number_token(start, lex_err::LEX_BINARY_NUMBER_INCORRECT);
            } else if number_kind == NumberKind::Octal && !(b'0'..=b'7').contains(&c) {
                return self
                    .emit_incorrect_number_token(start, lex_err::LEX_OCTAL_NUMBER_INCORRECT);
            } else if number_kind != NumberKind::Hexadecimal && c >= b'A' {
                return self
                    .emit_incorrect_number_token(start, lex_err::LEX_ONLY_HEX_CONTAIN_A_TO_F);
            }

            if is_awaiting {
                is_awaiting = c == b'_';
            }

            self.index += 1;
            c = self.current();
        }

        if is_awaiting {
            return self.emit_error_token(start, lex_err::LEX_POINT_OR_EXP_AWAITING_IN_NUMBER);
        }

        let kind = match number_kind {
            NumberKind::Integer => TokenKind::Integer,
            NumberKind::Binary => TokenKind::Binary,
            NumberKind::Octal => TokenKind::Octal,
            NumberKind::Hexadecimal => TokenKind::Hexadecimal,
            NumberKind::Decimal => TokenKind::Decimal,
        };

        Token::init(kind, Position::init(start, self.index))
    }

    fn lex_macro(&mut self) -> Token {
        let start = self.index;
        self.index += 1;

        if !Self::is_id_start_or_part(self.current()) {
            return self.emit_error_token(start, lex_err::LEX_MACRO_INCORRECT);
        }

        while Self::is_id_start_or_part(self.current()) {
            self.index += 1;
        }

        Token::init(TokenKind::Macro, Position::init(start, self.index))
    }

    fn lex_character(&mut self) -> Token {
        let start = self.index;
        self.index += 1;

        let c = self.current();
        if c == b'\\' {
            self.skip_special_character();
        } else if c == b'\'' {
            self.index += 1;
            return self.emit_error_token(start, lex_err::LEX_EMPTY_CHARACTER);
        } else if c != 0 {
            self.advance_utf8_char();
        }

        if self.current() != b'\'' {
            while self.current() != b'\'' && self.current() != 0 {
                self.index += 1;
            }
            if self.current() == b'\'' {
                self.index += 1;
            }
            return self.emit_error_token(start, lex_err::LEX_UNTERMINATED_CHARACTER);
        }

        self.index += 1;
        Token::init(TokenKind::Character, Position::init(start, self.index))
    }

    fn lex_string(&mut self) -> Token {
        let start = self.index;
        self.index += 1;

        while self.current() != b'"' && self.current() != 0 {
            if self.current() == b'\\' {
                self.skip_special_character();
            } else {
                self.index += 1;
            }
        }

        if self.current() != b'"' {
            return self.emit_error_token(start, lex_err::LEX_UNTERMINATED_STRING);
        }

        self.index += 1;
        Token::init(TokenKind::String, Position::init(start, self.index))
    }

    fn lex_raw_string(&mut self) -> Token {
        let start = self.index;
        self.index += 1;

        while self.current() != b'`' && self.current() != 0 {
            self.index += 1;
        }

        if self.current() != b'`' {
            return self.emit_error_token(start, lex_err::LEX_UNTERMINATED_RAW_STRING);
        }

        self.index += 1;
        Token::init(TokenKind::RawString, Position::init(start, self.index))
    }

    fn lex_formatted_string(&mut self) -> Token {
        let start = self.index;
        self.index += 1;

        if self.current() != b'"' {
            if self.current() != 0 && self.current() != b'\n' {
                let _ = self.lex();
            }
            return self.emit_error_token(start, lex_err::LEX_FORMATTED_STRING_INCORRECT);
        }

        self.index += 1;
        loop {
            match self.current() {
                0 => return self.emit_error_token(start, lex_err::LEX_UNTERMINATED_STRING),
                b'"' => break,
                b'\\' => self.skip_special_character(),
                b'{' if self.peek(1) == b'{' => self.index += 2,
                b'{' => {
                    let bytes = self.context.source.source.as_bytes();
                    let open = self.index as usize;
                    match decoder::find_interpolation_end(bytes, open + 1) {
                        Some(close) => self.index = close as u32 + 1,
                        None => {
                            self.index = bytes.len() as u32;
                            return self.emit_error_token(start, lex_err::LEX_UNTERMINATED_STRING);
                        }
                    }
                }
                _ => self.index += 1,
            }
        }

        self.index += 1;
        Token::init(
            TokenKind::FormattedString,
            Position::init(start, self.index),
        )
    }

    #[inline(always)]
    fn is_id_start_or_part(c: u8) -> bool {
        c.is_ascii_alphanumeric() || c == b'_' || c >= 0x80
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
}