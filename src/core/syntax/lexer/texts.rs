//! Characters and texts.

use crate::utils::decoder;
use crate::utils::constants::errors::lexer as lex_err;
use crate::utils::position::Position;
use crate::utils::token::{Token, TokenKind};
use super::Lexer;

impl<'a> Lexer<'a> {
    pub(super) fn lex_character(&mut self) -> Token {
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

    pub(super) fn lex_string(&mut self) -> Token {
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

    pub(super) fn lex_raw_string(&mut self) -> Token {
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

    pub(super) fn lex_formatted_string(&mut self) -> Token {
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
}
