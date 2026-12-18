//! The types written in a program.

use apica_common::bytecodes::TypeBytecode;
use crate::utils::constants::errors::parser as par_err;
use crate::utils::token::{Token, TokenKind};
use crate::utils::type_spec::TypeSpec;
use super::Parser;

impl<'a> Parser<'a> {
    pub(super) fn parse_type(&mut self, invalid_type_err: &str) -> TypeSpec {
        let name_tok = self.get();
        self.advance();
        // `null` is a keyword; as a type it is the return type of `function<null, …>`.
        if name_tok.kind == TokenKind::Null {
            return TypeSpec {
                name: crate::utils::type_spec::NULL_TYPE_NAME.to_string(),
                is_nullable: true,
                contained: Vec::new(),
            };
        }
        if !matches!(name_tok.kind, TokenKind::Identifier | TokenKind::Enum | TokenKind::Struct) {
            self.report_error(name_tok.position, invalid_type_err);
            return TypeSpec {
                name: String::new(),
                is_nullable: true,
                contained: Vec::new(),
            };
        }
        let mut name = self
            .context
            .source
            .text_from(name_tok.position)
            .unwrap_or("")
            .to_string();
        // Qualified names, such as the builtin enumeration in `enum<APICA::Key>`.
        while name_tok.kind == TokenKind::Identifier
            && self.get().kind == TokenKind::DoubleColon
            && self.get_at(1).kind == TokenKind::Identifier
        {
            self.advance();
            let part = self.get();
            self.advance();
            name.push_str("::");
            name.push_str(self.context.source.text_from(part.position).unwrap_or(""));
        }

        let mut contained = Vec::new();
        if self.get().kind == TokenKind::Less {
            self.advance();
            while !self.has_closing_angle_bracket() && self.get().kind != TokenKind::EndOfFile {
                if !contained.is_empty() {
                    self.match_token(TokenKind::Comma, par_err::PAR_COMMA_BETWEEN_PARAMS);
                }
                let sub = self.parse_type(invalid_type_err);
                contained.push(sub);
            }
            self.consume_closing_angle_bracket(par_err::PAR_UNTERMINATED_TYPEOF);
        }

        let mut is_nullable = true;
        // In `list<list<int>>!`, the `!` follows the second `>`: it belongs to the outer type.
        if self.pending_greater == 0 && self.get().kind == TokenKind::Bang {
            self.advance();
            is_nullable = false;
        }

        TypeSpec {
            name,
            is_nullable,
            contained,
        }
    }

    /// Whether `token` names a builtin type (`int`, `list`, `enum`, `struct`, `builtin`…),
    /// so it can follow `as` directly.
    pub(super) fn is_builtin_type_name(&self, token: Token) -> bool {
        matches!(token.kind, TokenKind::Enum | TokenKind::Struct)
            || token.kind == TokenKind::Identifier
            && self
                .context
                .source
                .text_from(token.position)
                .is_some_and(|name| {
                    TypeBytecode::from_name(name).is_some()
                        || matches!(
                            name,
                            apica_common::values::BUILTIN_TYPE_NAME
                                | crate::utils::type_spec::FLAG_TYPE_NAME
                                | crate::utils::type_spec::TYPEALIAS_TYPE_NAME
                        )
                })
    }

    fn has_closing_angle_bracket(&self) -> bool {
        self.pending_greater > 0
            || self.get().kind == TokenKind::Greater
            || self.get().kind == TokenKind::RightShift
    }

    pub(super) fn consume_closing_angle_bracket(&mut self, error_text: &str) {
        if self.pending_greater > 0 {
            self.pending_greater -= 1;
            return;
        }
        if self.get().kind == TokenKind::RightShift {
            self.advance();
            self.pending_greater += 1;
            return;
        }
        self.match_token(TokenKind::Greater, error_text);
    }
}
