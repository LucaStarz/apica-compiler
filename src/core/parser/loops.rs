//! Loops introduced by contextual keywords: `repeat (count) body`.

use super::{Parser, ParserModifier};
use crate::nodes::control_flow::foreach::{ForeachVariable, NodeForeach};
use crate::nodes::literals::literal::NodeLiteral;
use crate::nodes::node::{Node, NodeContent};
use crate::utils::token::TokenKind;
use apica_common::values::Value;

/// `repeat (10) { … }`: a contextual keyword, so `repeat` stays a valid name elsewhere.
pub const REPEAT_KEYWORD: &str = "repeat";
/// Prefix of the hidden counter of a `repeat`: no name of the program starts with `#`.
pub const REPEAT_COUNTER: &str = "#repeat";

impl Parser<'_> {
    /// Whether `repeat (count)` starts here, followed by its body: `repeat(3)` alone, on
    /// its line or followed by an operator, is a call.
    pub(super) fn starts_repeat(&self) -> bool {
        let token = self.get();
        if token.kind != TokenKind::Identifier
            || self.token_text(token) != REPEAT_KEYWORD
            || self.get_at(1).kind != TokenKind::LeftParenthesis
        {
            return false;
        }
        let mut depth = 0usize;
        let mut offset = 1;
        loop {
            match self.get_at(offset).kind {
                TokenKind::LeftParenthesis => depth += 1,
                TokenKind::RightParenthesis => {
                    depth -= 1;
                    if depth == 0 {
                        break;
                    }
                }
                TokenKind::EndOfFile => return false,
                _ => {}
            }
            offset += 1;
        }
        let next = self.get_at(offset + 1).kind;
        !matches!(
            next,
            TokenKind::NewLine
                | TokenKind::SemiColon
                | TokenKind::EndOfFile
                | TokenKind::RightBrace
                | TokenKind::RightParenthesis
                | TokenKind::RightBracket
                | TokenKind::Comma
                | TokenKind::Dot
                | TokenKind::QuestionDot
                | TokenKind::LeftBracket
                | TokenKind::LeftParenthesis
                | TokenKind::Colon
                | TokenKind::As
                | TokenKind::Question
        ) && next.binary_precedence() == 0
    }

    /// Parses `repeat (count) body`: `foreach (const #repeat in 0..count) body`, so the count
    /// is evaluated once.
    pub(super) fn parse_repeat_statement(&mut self, modifier: ParserModifier) -> Node {
        let keyword = self.get();
        self.advance();
        self.advance();
        self.skip_new_lines();
        let count = self.parse_statement(ParserModifier { inner_scope: true, ..Default::default() });
        self.skip_new_lines();
        self.match_token(TokenKind::RightParenthesis, "Missing `)` after the count of `repeat`");

        let mut body_modifier = modifier;
        body_modifier.inner_scope = true;
        body_modifier.full_statement = true;
        body_modifier.loop_scope = true;
        let body = self.parse_statement(body_modifier);

        self.repeat_count += 1;
        let start = Node::create(NodeContent::Literal(NodeLiteral { value: Value::Integer(Some(0)) }), count.position);
        Node::create(
            NodeContent::Foreach(NodeForeach {
                variables: vec![ForeachVariable {
                    name: format!("{REPEAT_COUNTER}{}", self.repeat_count),
                    position: keyword.position,
                }],
                collection: Box::new(start),
                range_end: Some(Box::new(count)),
                body: Box::new(body),
            }),
            keyword.position,
        )
    }
}
