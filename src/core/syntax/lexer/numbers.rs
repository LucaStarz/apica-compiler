//! Numbers.

use crate::utils::constants::errors::lexer as lex_err;
use crate::utils::position::Position;
use crate::utils::token::{Token, TokenKind};
use super::Lexer;

#[derive(Clone, Copy, PartialEq, Eq)]
enum NumberKind {
    Integer,
    Binary,
    Octal,
    Hexadecimal,
    Decimal,
}

impl<'a> Lexer<'a> {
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

    pub(super) fn lex_number(&mut self) -> Token {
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
}
