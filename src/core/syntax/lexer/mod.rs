mod numbers;
mod texts;

use crate::utils::constants::errors::lexer as lex_err;
use crate::utils::constants::lookup_keyword;
use crate::utils::context::Context;
use crate::utils::diagnostic::{Diagnostic, Severity};
use crate::utils::position::Position;
use crate::utils::token::{Token, TokenKind};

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
                if next == b'.' && self.peek(2) == b'.' {
                    self.advance_with(TokenKind::Ellipsis, 3)
                } else if next == b'.' {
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

    #[inline(always)]
    fn is_id_start_or_part(c: u8) -> bool {
        c.is_ascii_alphanumeric() || c == b'_' || c >= 0x80
    }
}

#[cfg(test)]
mod tests;
