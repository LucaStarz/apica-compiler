use crate::core::compiler_context::CompilerContext;
use crate::utils::chars::{char_length, is_id_part};
use crate::utils::diag::{Diagnostic, DiagnosticKind};
use crate::utils::constants::errors;
use crate::utils::position::Position;
use crate::utils::token::{Token, TokenKind};

#[repr(u8)]
#[derive(PartialEq)]
enum NumberKind {
    Integer, Binary, Octal,
    Hexadecimal, Decimal,

    BigInteger, BigBinary, BigOctal,
    BigHexadecimal, BigDecimal,
}

pub struct Lexer<'a> {
    context: &'a mut CompilerContext,
    ascii_index: usize, utf8_index: usize,
    awaited_utf8: u8,
}

impl<'a> Lexer<'a> {
    pub fn new(context: &'a mut CompilerContext) -> Lexer<'a> {
        let awaited_utf8 = char_length(context.source.byte_at(0));
        Lexer { context, ascii_index: 0, utf8_index: 0, awaited_utf8 }
    }

    pub fn lex(&mut self) -> Token {
        self.skip_spaces();
        let current = self.get();
        if current == b'\0' {
            return Token::new(TokenKind::EndOfFile, Position::with_coords(
                self.ascii_index, 1,
                self.utf8_index, 1
            ));
        }

        let next = self.get_at(1);
        if current == b'/' {
            return if next == b'/' || next == b'*' {
                self.skip_comments(next == b'*');
                self.lex()
            } else if next == b'=' {
                self.advance_with(TokenKind::SlashEquals, 2)
            } else {
                self.advance_with(TokenKind::Slash, 1)
            }
        }

        if let Some(basic_token) = self.lex_basic_token(current, next) {
            return basic_token;
        }

        if current.is_ascii_digit() {
            return self.lex_number();
        } else if is_id_part(current) {
            return self.lex_word();
        }

        let error_position = Position::with_coords(
            self.ascii_index, 1, self.utf8_index, 1
        );
        self.advance();
        self.context.diagnostic_bag.add(Diagnostic::with_position(
            DiagnosticKind::Error,
            errors::LEX_ERROR_INCORRECT_CHARACTER_FOUND.into(),
            Position::copy(&error_position),
        ));

        Token::new(TokenKind::Bad, error_position)
    }

    fn advance(&mut self) {
        self.ascii_index += 1;
        self.awaited_utf8 -= 1;
        if self.awaited_utf8 == 0 {
            self.awaited_utf8 = char_length(self.context.source.byte_at(self.ascii_index));
            self.utf8_index += 1;
        }
    }

    fn advance_with(&mut self, kind: TokenKind, size: usize) -> Token {
        let old_ascii = self.ascii_index;
        let old_utf8 = self.utf8_index;
        for _ in 0..size {
            self.advance();
        }

        Token::new(kind, Position::with_coords(
            old_ascii, self.ascii_index - old_ascii,
            old_utf8, self.utf8_index - old_utf8
        ))
    }

    fn skip_spaces(&mut self) {
        let mut current = self.get();
        while current.is_ascii_whitespace() && current != b'\n' {
            self.advance();
            current = self.get();
        }
    }

    fn skip_comments(&mut self, is_multiline: bool) {
        self.advance();
        self.advance();

        if is_multiline {
            let old_ascii = self.ascii_index;
            let old_utf8 = self.utf8_index;

            let mut current = self.get();
            while current != b'\0' {
                if current == b'*' {
                    if self.get_at(1) == b'/' {
                        self.advance();
                        self.advance();
                        return;
                    }
                }

                self.advance();
                current = self.get();
            }

            if current == b'\0' {
                self.context.diagnostic_bag.add(Diagnostic::with_position(
                    DiagnosticKind::Error,
                    errors::LEX_ERROR_UNTERMINATED_MULTILINE_COMMENT.into(),
                    Position::with_coords(
                        old_ascii, self.ascii_index - old_ascii,
                        old_utf8, self.utf8_index - old_utf8
                    )
                ))
            }
        } else {
            let mut current = self.get();
            while current != b'\n' && current != b'\0' {
                self.advance();
                current = self.get();
            }
        }
    }

    fn skip_special_character(&mut self) {
        self.advance();
        let old_byte = self.get();
        self.advance();

        match old_byte {
            b'B' => {
                let mut current = self.get();
                if current != b'0' && current != b'1' {
                    self.context.diagnostic_bag.add(Diagnostic::with_position(
                        DiagnosticKind::Error,
                        errors::LEX_ERROR_INCORRECT_BINARY_REPR.into(),
                        Position::with_coords(
                            self.ascii_index - 2, 2,
                            self.utf8_index - 2, 2
                        )
                    ))
                }

                self.advance();
                current = self.get();
                for _ in 0..31 {
                    if current != b'0' && current != b'1' { break; }
                    self.advance();
                    current = self.get();
                }
            },

            b'o' => {
                let mut current = self.get();
                if current < b'0' || current > b'7' {
                    self.context.diagnostic_bag.add(Diagnostic::with_position(
                        DiagnosticKind::Error,
                        errors::LEX_ERROR_INCORRECT_OCTAL_REPR.into(),
                        Position::with_coords(
                            self.ascii_index - 2, 2,
                            self.utf8_index - 2, 2
                        )
                    ))
                }

                let limit = if current <= b'3' { 10 } else { 9 };
                self.advance();
                current = self.get();
                for _ in 0..limit {
                    if current < b'0' || current > b'7' { break; }
                    self.advance();
                    current = self.get();
                }
            },

            b'u' | b'x' => {
                let mut current = self.get();
                if !current.is_ascii_hexdigit() {
                    self.context.diagnostic_bag.add(Diagnostic::with_position(
                        DiagnosticKind::Error,
                        errors::LEX_ERROR_INCORRECT_HEXADECIMAL_REPR.into(),
                        Position::with_coords(
                            self.ascii_index - 2, 2,
                            self.utf8_index - 2, 2
                        )
                    ))
                }

                self.advance();
                current = self.get();
                for _ in 0..7 {
                    if !current.is_ascii_hexdigit() { break; }
                    self.advance();
                    current = self.get();
                }
            },

            _ => {},
        }
    }

    fn get(&self) -> u8 {
        self.context.source.byte_at(self.ascii_index)
    }

    fn get_at(&self, offset: usize) -> u8 {
        self.context.source.byte_at(self.ascii_index + offset)
    }

    fn incorrect_token(&mut self, ascii_start: usize, utf8_start: usize, message: String) -> Token {
        let error_position = Position::with_coords(
            ascii_start, self.ascii_index, utf8_start, self.utf8_index
        );

        self.context.diagnostic_bag.add(Diagnostic::with_position(
            DiagnosticKind::Error,
            message,
            Position::copy(&error_position),
        ));

        Token::new(TokenKind::Bad, error_position)
    }

    fn incorrect_number_token(&mut self, ascii_start: usize, utf8_start: usize, message: String) -> Token {
        let mut current = self.get();
        while current.is_ascii_hexdigit() || current == b'_' || current == b'.' {
            if current == b'e' || current == b'E' {
                let next = self.get_at(1);
                if next == b'+' || next == b'-' {
                    self.advance();
                }
            }

            self.advance();
            current = self.get();
        }

        if current == b'i' || current == b'l' {
            self.advance();
        }

        let error_position = Position::with_coords(
            ascii_start, self.ascii_index - ascii_start, utf8_start, self.utf8_index - utf8_start
        );

        self.context.diagnostic_bag.add(Diagnostic::with_position(
            DiagnosticKind::Error,
            message,
            Position::copy(&error_position),
        ));

        Token::new(TokenKind::Bad, error_position)
    }

    fn lex_basic_token(&mut self, current: u8, next: u8) -> Option<Token> {
        match current {
            b'\n' => Some(self.advance_with(TokenKind::NewLine, 1)),
            b'#' => Some(self.lex_macro()),
            b'\'' => Some(self.lex_character()),
            b'"' => Some(self.lex_string()),
            b'`' => Some(self.lex_raw_string()),
            b'$' => Some(self.lex_formatted_string()),

            b'+' => Some(if next == b'+' {
                self.advance_with(TokenKind::PlusPlus, 2)
            } else if next == b'=' {
                self.advance_with(TokenKind::PlusEquals, 2)
            } else {
                self.advance_with(TokenKind::Plus, 1)
            }),

            b'-' => Some(if next == b'-' {
                self.advance_with(TokenKind::MinusMinus, 2)
            } else if next == b'=' {
                self.advance_with(TokenKind::MinusEquals, 2)
            } else {
                self.advance_with(TokenKind::Minus, 1)
            }),

            b'*' => Some(if next == b'=' {
                self.advance_with(TokenKind::StarEquals, 2)
            } else {
                self.advance_with(TokenKind::Star, 1)
            }),

            b'%' => Some(if next == b'=' {
                self.advance_with(TokenKind::PercentEquals, 2)
            } else {
                self.advance_with(TokenKind::Percent, 1)
            }),

            b'=' => Some(if next == b'=' {
                self.advance_with(TokenKind::EqualsEquals, 2)
            } else {
                self.advance_with(TokenKind::Equals, 1)
            }),

            b'!' => Some(if next == b'=' {
                self.advance_with(TokenKind::BangEquals, 2)
            } else {
                self.advance_with(TokenKind::Bang, 1)
            }),

            b'^' => Some(if next == b'=' {
                self.advance_with(TokenKind::HatEquals, 2)
            } else {
                self.advance_with(TokenKind::Hat, 1)
            }),

            b'@' => Some(if next == b'=' {
                self.advance_with(TokenKind::AtEquals, 2)
            } else if next == b'<' {
                self.advance_with(TokenKind::TypeParameter, 2)
            } else {
                self.advance_with(TokenKind::At, 1)
            }),

            b'&' => Some(if next == b'&' {
                self.advance_with(TokenKind::AmpersandAmpersand, 2)
            } else if next == b'=' {
                self.advance_with(TokenKind::AmpersandEquals, 2)
            } else {
                self.advance_with(TokenKind::Ampersand, 1)
            }),

            b'|' => Some(if next == b'|' {
                self.advance_with(TokenKind::PipePipe, 2)
            } else if next == b'=' {
                self.advance_with(TokenKind::PipeEquals, 2)
            } else {
                self.advance_with(TokenKind::Pipe, 1)
            }),

            b'<' => Some(if next == b'<' {
                if self.get_at(2) == b'=' {
                    self.advance_with(TokenKind::LeftShiftEquals, 3)
                } else {
                    self.advance_with(TokenKind::LeftShift, 2)
                }
            } else if next == b'=' {
                self.advance_with(TokenKind::LessEquals, 2)
            } else {
                self.advance_with(TokenKind::Less, 1)
            }),

            b'>' => Some(if next == b'>' {
                if self.get_at(2) == b'=' {
                    self.advance_with(TokenKind::RightShiftEquals, 3)
                } else {
                    self.advance_with(TokenKind::RightShift, 2)
                }
            } else if next == b'=' {
                self.advance_with(TokenKind::GreaterEquals, 2)
            } else {
                self.advance_with(TokenKind::Greater, 1)
            }),

            b'?' => Some(if next == b'.' {
                self.advance_with(TokenKind::QuestionDot, 2)
            } else {
                self.advance_with(TokenKind::Question, 1)
            }),

            b':' => Some(if next == b':' {
                self.advance_with(TokenKind::DoubleColon, 2)
            } else {
                self.advance_with(TokenKind::Colon, 1)
            }),

            b'(' => Some(self.advance_with(TokenKind::LeftParenthesis, 1)),
            b')' => Some(self.advance_with(TokenKind::RightParenthesis, 1)),
            b'[' => Some(self.advance_with(TokenKind::LeftBracket, 1)),
            b']' => Some(self.advance_with(TokenKind::RightBracket, 1)),
            b'{' => Some(self.advance_with(TokenKind::LeftBrace, 1)),
            b'}' => Some(self.advance_with(TokenKind::RightBrace, 1)),
            b';' => Some(self.advance_with(TokenKind::SemiColon, 1)),
            b',' => Some(self.advance_with(TokenKind::Comma, 1)),
            b'.' => Some(self.advance_with(TokenKind::Dot, 1)),
            b'~' => Some(self.advance_with(TokenKind::Tilde, 1)),

            _ => None,
        }
    }

    fn lex_word(&mut self) -> Token {
        let old_ascii = self.ascii_index;
        let old_utf8 = self.utf8_index;

        let mut bytes = Vec::new();
        let mut current = self.get();
        while is_id_part(current) {
            bytes.push(current);
            self.advance();
            current = self.get();
        }

        let word = String::from_utf8_lossy(&bytes).into_owned();
        let kind = if let Some(k) = self.context.keywords.get(&word) {
            k.clone()
        } else {
            TokenKind::Identifier
        };

        Token::new(kind, Position::with_coords(
            old_ascii, self.ascii_index - old_ascii,
            old_utf8, self.utf8_index - old_utf8,
        ))
    }

    fn lex_number(&mut self) -> Token {
        let old_ascii = self.ascii_index;
        let old_utf8 = self.utf8_index;
        let mut has_dots = false;
        let mut has_exps = false;
        let mut is_awaiting = false;
        let mut number_kind = NumberKind::Integer;

        let mut current = self.get();
        self.advance();
        if current == b'0' {
            let next = self.get();
            if next == b'b' { number_kind = NumberKind::Binary; }
            else if next == b'o' { number_kind = NumberKind::Octal; }
            else if next == b'x' { number_kind = NumberKind::Hexadecimal; }

            if number_kind != NumberKind::Integer {
                self.advance();
            }
        }

        current = self.get();
        while current.is_ascii_hexdigit() || current == b'_' || current == b'.' {
            if current == b'_' {
                // Do nothing
            } else if number_kind != NumberKind::Hexadecimal && (current == b'e' || current == b'E') {
                if number_kind != NumberKind::Integer && number_kind != NumberKind::Decimal {
                    return self.incorrect_number_token(old_ascii, old_utf8, errors::LEX_ERROR_HEXADECIMAL_OCTAL_BINARY_CANT_BE_EXP.into());
                } else if has_exps {
                    return self.incorrect_number_token(old_ascii, old_utf8, errors::LEX_ERROR_EXP_NUMBER_TOO_MANY_EXP.into());
                } else if is_awaiting {
                    return self.incorrect_number_token(old_ascii, old_utf8, errors::LEX_ERROR_EXP_NUMBER_POINT_RIGHT_BEFORE.into());
                }

                number_kind = NumberKind::Decimal;
                has_exps = true;
                let sign = self.get_at(1);
                if sign != b'-' && sign != b'+' {
                    return self.incorrect_number_token(old_ascii, old_utf8, errors::LEX_ERROR_EXP_NUMBER_NEED_PLUS_OR_MINUS.into());
                }

                self.advance();
                self.advance();
                is_awaiting = true;

                current = self.get();
                continue;
            } else if current == b'.' {
                if number_kind != NumberKind::Integer {
                    return if number_kind != NumberKind::Decimal {
                        self.incorrect_number_token(old_ascii, old_utf8, errors::LEX_ERROR_HEXADECIMAL_OCTAL_BINARY_CANT_BE_DECIMAL.into())
                    } else {
                        self.incorrect_number_token(old_ascii, old_utf8, errors::LEX_ERROR_POINT_AFTER_EXP_NUMBER.into())
                    };
                }

                if has_dots {
                    return self.incorrect_number_token(old_ascii, old_utf8, errors::LEX_ERROR_DECIMAL_NUMBER_TOO_MANY_POINTS.into());
                }

                number_kind = NumberKind::Decimal;
                has_dots = true;
                is_awaiting = true;
            } else if number_kind == NumberKind::Binary && current != b'0' && current != b'1' {
                return self.incorrect_number_token(old_ascii, old_utf8, errors::LEX_ERROR_BINARY_NUMBER_INCORRECT.into());
            } else if number_kind == NumberKind::Octal && (current < b'0' || current > b'7') {
                return self.incorrect_number_token(old_ascii, old_utf8, errors::LEX_ERROR_OCTAL_NUMBER_INCORRECT.into());
            } else if number_kind != NumberKind::Hexadecimal && current >= b'A' {
                return self.incorrect_number_token(old_ascii, old_utf8, errors::LEX_ERROR_ONLY_HEXADECIMAL_CONTAIN_A_TO_F.into());
            }

            if is_awaiting {
                is_awaiting = current == b'_';
            }

            self.advance();
            current = self.get();
        }

        if is_awaiting {
            return self.incorrect_token(old_ascii, old_utf8, errors::LEX_ERROR_POINT_OR_EXP_AWAITING_IN_NUMBER.into());
        }

        if current == b'i' {
            self.advance();
            if number_kind == NumberKind::Decimal {
                return self.incorrect_token(old_ascii, old_utf8, errors::LEX_ERROR_DECIMAL_NUMBER_CANT_HAVE_MODIFIER_I.into());
            }

            match &number_kind {
                NumberKind::Binary => number_kind = NumberKind::BigBinary,
                NumberKind::Octal => number_kind = NumberKind::BigOctal,
                NumberKind::Hexadecimal => number_kind = NumberKind::BigHexadecimal,
                _ => number_kind = NumberKind::BigInteger,
            }
        } else if current == b'l' {
            self.advance();
            if number_kind != NumberKind::Integer && number_kind != NumberKind::Decimal {
                return self.incorrect_token(old_ascii, old_utf8, errors::LEX_ERROR_HEXADECIMAL_OCTAL_BINARY_CANT_HAVE_MODIFIER_L.into());
            }

            number_kind = NumberKind::BigDecimal;
        }

        match number_kind {
            NumberKind::Integer => Token::new(TokenKind::Integer, Position::with_coords(old_ascii, self.ascii_index - old_ascii, old_utf8, self.utf8_index - old_utf8)),
            NumberKind::Binary => Token::new(TokenKind::Binary, Position::with_coords(old_ascii + 2, self.ascii_index - (old_ascii + 2), old_utf8 + 2, self.utf8_index - (old_utf8 + 2))),
            NumberKind::Octal => Token::new(TokenKind::Octal, Position::with_coords(old_ascii + 2, self.ascii_index - (old_ascii + 2), old_utf8 + 2, self.utf8_index - (old_utf8 + 2))),
            NumberKind::Hexadecimal => Token::new(TokenKind::Hexadecimal, Position::with_coords(old_ascii + 2, self.ascii_index - (old_ascii + 2), old_utf8 + 2, self.utf8_index - (old_utf8 + 2))),
            NumberKind::Decimal => Token::new(TokenKind::Decimal, Position::with_coords(old_ascii, self.ascii_index - old_ascii, old_utf8, self.utf8_index - old_utf8)),

            NumberKind::BigInteger => Token::new(TokenKind::BigInteger, Position::with_coords(old_ascii, self.ascii_index - (old_ascii + 1), old_utf8, self.utf8_index - (old_utf8 + 1))),
            NumberKind::BigBinary => Token::new(TokenKind::BigBinary, Position::with_coords(old_ascii + 2, self.ascii_index - (old_ascii + 3), old_utf8 + 2, self.utf8_index - (old_utf8 + 3))),
            NumberKind::BigOctal => Token::new(TokenKind::BigOctal, Position::with_coords(old_ascii + 2, self.ascii_index - (old_ascii + 3), old_utf8 + 2, self.utf8_index - (old_utf8 + 3))),
            NumberKind::BigHexadecimal => Token::new(TokenKind::BigHexadecimal, Position::with_coords(old_ascii + 2, self.ascii_index - (old_ascii + 3), old_utf8 + 2, self.utf8_index - (old_utf8 + 3))),
            NumberKind::BigDecimal => Token::new(TokenKind::BigDecimal, Position::with_coords(old_ascii, self.ascii_index - (old_ascii + 1), old_utf8, self.utf8_index - (old_utf8 + 1))),
        }
    }

    fn lex_macro(&mut self) -> Token {
        let old_ascii = self.ascii_index;
        let old_utf8 = self.utf8_index;
        self.advance();

        let mut current = self.get();
        if !is_id_part(current) {
            return self.incorrect_token(old_ascii, old_utf8, errors::LEX_ERROR_MACRO_INCORRECT.into());
        }

        while is_id_part(current) {
            self.advance();
            current = self.get();
        }

        Token::new(TokenKind::Macro, Position::with_coords(
            old_ascii + 1, self.ascii_index - (old_ascii + 1),
            old_utf8, self.utf8_index - (old_utf8 + 1)
        ))
    }

    fn lex_character(&mut self) -> Token {
        let old_ascii = self.ascii_index;
        let old_utf8 = self.utf8_index;
        self.advance();

        let mut current = self.get();
        if current == b'\\' {
            self.skip_special_character();
        } else if current == b'\'' {
            self.advance();
            return self.incorrect_token(old_ascii, old_utf8, errors::LEX_ERROR_EMPTY_CHARACTER.into());
        } else {
            let length = self.awaited_utf8;
            for _ in 0..length {
                self.advance();
            }
        }

        current = self.get();
        if current != b'\'' {
            while current != b'\'' && current != b'\0' {
                self.advance();
                current = self.get();
            }

            self.advance();
            return self.incorrect_token(old_ascii, old_utf8, errors::LEX_ERROR_UNTERMINATED_CHARACTER.into());
        }

        self.advance();
        Token::new(TokenKind::Character, Position::with_coords(
            old_ascii + 1, self.ascii_index - (old_ascii + 2),
            old_utf8 + 1, self.utf8_index - (old_utf8 + 2)
        ))
    }

    fn lex_string(&mut self) -> Token {
        let old_ascii = self.ascii_index;
        let old_utf8 = self.utf8_index;
        self.advance();

        let mut current = self.get();
        while current != b'"' && current != b'\0' {
            if current == b'\\' {
                self.skip_special_character();
            } else {
                self.advance();
            }

            current = self.get();
        }

        if current != b'"' {
            return self.incorrect_token(old_ascii, old_utf8, errors::LEX_ERROR_UNTERMINATED_STRING.into());
        }

        self.advance();
        Token::new(TokenKind::String, Position::with_coords(
            old_ascii + 1, self.ascii_index - (old_ascii + 2),
            old_utf8 + 1, self.utf8_index - (old_utf8 + 2)
        ))
    }

    fn lex_raw_string(&mut self) -> Token {
        let old_ascii = self.ascii_index;
        let old_utf8 = self.utf8_index;
        self.advance();

        let mut current = self.get();
        while current != b'`' && current != b'\0' {
            self.advance();
            current = self.get();
        }

        if current != b'`' {
            return self.incorrect_token(old_ascii, old_utf8, errors::LEX_ERROR_UNTERMINATED_RAW_STRING.into());
        }

        self.advance();
        Token::new(TokenKind::RawString, Position::with_coords(
            old_ascii + 1, self.ascii_index - (old_ascii + 2),
            old_utf8, self.utf8_index - (old_utf8 + 2)
        ))
    }

    fn lex_formatted_string(&mut self) -> Token {
        let old_ascii = self.ascii_index;
        let old_utf8 = self.utf8_index;
        self.advance();

        let token = self.lex();
        if *token.kind() == TokenKind::Bad {
            token
        } else if *token.kind() == TokenKind::String {
            Token::new(TokenKind::FormattedString, Position::copy(token.position()))
        } else {
            self.incorrect_token(old_ascii, old_utf8, errors::LEX_ERROR_FORMATTED_STRING_INCORRECT.into())
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::core::compiler_context::CompilerContext;
    use crate::core::lexer::Lexer;
    use crate::utils::token::TokenKind;

    #[test]
    fn test_lexer() {
        fn check(source: String, expected: Vec<TokenKind>, is_error: bool) {
            let str = source.clone();
            let mut context = CompilerContext::new();
            context.push_source(source);
            
            let mut lexer = Lexer::new(&mut context);
            for k in expected.iter() {
                let kind = lexer.lex();
                assert_eq!(*kind.kind(), *k, "{} has an unexpected token for {:?} : {:?}", str, k, kind.kind());
            }

            assert_eq!(*lexer.lex().kind(), TokenKind::EndOfFile, "{} has more tokens than expected!", str);
            assert_eq!(is_error, context.diagnostic_bag.has_any());
        }

        // Empty source
        check("".into(), vec![TokenKind::EndOfFile], false);

        // Keywords
        check("var".into(), vec![TokenKind::Var], false);
        check("const".into(), vec![TokenKind::Const], false);
        check("func".into(), vec![TokenKind::Func], false);
        check("lambda".into(), vec![TokenKind::Lambda], false);
        check("if".into(), vec![TokenKind::If], false);
        check("else".into(), vec![TokenKind::Else], false);
        check("while".into(), vec![TokenKind::While], false);
        check("for".into(), vec![TokenKind::For], false);
        check("break".into(), vec![TokenKind::Break], false);
        check("continue".into(), vec![TokenKind::Continue], false);
        check("return".into(), vec![TokenKind::Return], false);
        check("true".into(), vec![TokenKind::True], false);
        check("false".into(), vec![TokenKind::False], false);
        check("null".into(), vec![TokenKind::Null], false);
        check("entry".into(), vec![TokenKind::Entrypoint], false);
        check("specs".into(), vec![TokenKind::Specifications], false);
        check("global".into(), vec![TokenKind::Global], false);
        check("as".into(), vec![TokenKind::As], false);
        check("typeof".into(), vec![TokenKind::Typeof], false);

        // Identifiers
        check("i".into(), vec![TokenKind::Identifier], false);
        check("_".into(), vec![TokenKind::Identifier], false);
        check("été".into(), vec![TokenKind::Identifier], false);
        check("夏秋冬春".into(), vec![TokenKind::Identifier], false);
        check("_12a".into(), vec![TokenKind::Identifier], false);

        // Numbers
        check("0192836".into(), vec![TokenKind::Integer], false);
        check("0b1011".into(), vec![TokenKind::Binary], false);
        check("0b1_0__".into(), vec![TokenKind::Binary], false);
        check("0o__7".into(), vec![TokenKind::Octal], false);
        check("0o____".into(), vec![TokenKind::Octal], false);
        check("0xAe23".into(), vec![TokenKind::Hexadecimal], false);
        check("12e+45".into(), vec![TokenKind::Decimal], false);
        check("1e-65".into(), vec![TokenKind::Decimal], false);
        check("1.087".into(), vec![TokenKind::Decimal], false);
        check("1.2345e+3".into(), vec![TokenKind::Decimal], false);
        check("91823i".into(), vec![TokenKind::BigInteger], false);
        check("0b_1i".into(), vec![TokenKind::BigBinary], false);
        check("0o7123i".into(), vec![TokenKind::BigOctal], false);
        check("0x123Fbi".into(), vec![TokenKind::BigHexadecimal], false);
        check("0.1234l".into(), vec![TokenKind::BigDecimal], false);

        // Macro
        check("#macro".into(), vec![TokenKind::Macro], false);
        check("#à".into(), vec![TokenKind::Macro], false);

        // Character
        check("'a'".into(), vec![TokenKind::Character], false);
        check("'€'".into(), vec![TokenKind::Character], false);
        check("'\\B10111'".into(), vec![TokenKind::Character], false);
        check("'\\o271'".into(), vec![TokenKind::Character], false);
        check("'\\u2345'".into(), vec![TokenKind::Character], false);
        check("'\\xF24c'".into(), vec![TokenKind::Character], false);

        // String
        check("\"\"".into(), vec![TokenKind::String], false);
        check("\"Il était\nune fois \\u2345\n\"".into(), vec![TokenKind::String], false);

        // Raw-string
        check("``".into(), vec![TokenKind::RawString], false);
        check("`Il était une fois \\u2345\n`".into(), vec![TokenKind::RawString], false);

        // Formatted string
        check("$\"\"".into(), vec![TokenKind::FormattedString], false);

        // Simple
        check("\n".into(), vec![TokenKind::NewLine], false);
        check("()[]{}".into(), vec![TokenKind::LeftParenthesis, TokenKind::RightParenthesis, TokenKind::LeftBracket, TokenKind::RightBracket, TokenKind::LeftBrace, TokenKind::RightBrace], false);
        check(",.;~".into(), vec![TokenKind::Comma, TokenKind::Dot, TokenKind::SemiColon, TokenKind::Tilde], false);
        check("+ ++ +=".into(), vec![TokenKind::Plus, TokenKind::PlusPlus, TokenKind::PlusEquals], false);
        check("- -- -=".into(), vec![TokenKind::Minus, TokenKind::MinusMinus, TokenKind::MinusEquals], false);
        check("* *=".into(), vec![TokenKind::Star, TokenKind::StarEquals], false);
        check("/ /=".into(), vec![TokenKind::Slash, TokenKind::SlashEquals], false);
        check("% %=".into(), vec![TokenKind::Percent, TokenKind::PercentEquals], false);
        check("= ==".into(), vec![TokenKind::Equals, TokenKind::EqualsEquals], false);
        check("! !=".into(), vec![TokenKind::Bang, TokenKind::BangEquals], false);
        check("^ ^=".into(), vec![TokenKind::Hat, TokenKind::HatEquals], false);
        check("& && &=".into(), vec![TokenKind::Ampersand, TokenKind::AmpersandAmpersand, TokenKind::AmpersandEquals], false);
        check("| || |=".into(), vec![TokenKind::Pipe, TokenKind::PipePipe, TokenKind::PipeEquals], false);
        check("< << <<= <=".into(), vec![TokenKind::Less, TokenKind::LeftShift, TokenKind::LeftShiftEquals, TokenKind::LessEquals], false);
        check("> >> >>= >=".into(), vec![TokenKind::Greater, TokenKind::RightShift, TokenKind::RightShiftEquals, TokenKind::GreaterEquals], false);
        check("? ?.".into(), vec![TokenKind::Question, TokenKind::QuestionDot], false);
        check(": ::".into(), vec![TokenKind::Colon, TokenKind::DoubleColon], false);
        check("@ @=".into(), vec![TokenKind::At, TokenKind::AtEquals], false);

        // Bad
        check("123A".into(), vec![TokenKind::Bad], true);
        check("''".into(), vec![TokenKind::Bad], true);
        check("'".into(), vec![TokenKind::Bad], true);
        check("'ap'".into(), vec![TokenKind::Bad], true);
        check("\"".into(), vec![TokenKind::Bad], true);
        check("\"apiezfvsv\nzed".into(), vec![TokenKind::Bad], true);
        check("1e+2.3".into(), vec![TokenKind::Bad], true);
        check("12e2".into(), vec![TokenKind::Bad], true);
        check("12.34i".into(), vec![TokenKind::Bad], true);
        check("0b10l".into(), vec![TokenKind::Bad], true);
        check("0o712l".into(), vec![TokenKind::Bad], true);
        check("0xef12l".into(), vec![TokenKind::Bad], true);
        check("$``".into(), vec![TokenKind::Bad], true);
    }
}