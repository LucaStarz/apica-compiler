//! The statements of a block, and `defer statement`, which runs when the block ends.

use crate::core::syntax::parser::{Parser, ParserModifier};
use crate::nodes::compound::NodeCompound;
use crate::nodes::control_flow::try_catch::NodeTryCatch;
use crate::nodes::node::{Node, NodeContent};
use crate::utils::position::Position;
use crate::utils::token::TokenKind;

/// `defer statement`: a contextual keyword, so `defer` stays a valid name elsewhere.
pub const DEFER_KEYWORD: &str = "defer";

impl Parser<'_> {
    /// Whether `defer` starts here, followed by a call, an assignment or a block: `defer`
    /// followed by anything else is a name.
    pub(super) fn starts_defer(&self) -> bool {
        let token = self.get();
        token.kind == TokenKind::Identifier
            && self.token_text(token) == DEFER_KEYWORD
            && matches!(self.get_at(1).kind, TokenKind::Identifier | TokenKind::LeftBrace)
    }

    /// Parses the statements of a block up to its `}`. `defer statement` makes the rest of the
    /// block the body of a `try`, and the deferred statement its `finally` body: it runs
    /// however the block ends, the last deferred first.
    pub(super) fn parse_block_statements(&mut self, modifier: ParserModifier) -> Vec<Node> {
        let mut nodes = Vec::new();
        loop {
            self.skip_new_lines();
            let current = self.get();
            if matches!(current.kind, TokenKind::EndOfFile | TokenKind::RightBrace) {
                break;
            }
            if !self.starts_defer() {
                nodes.push(self.parse_statement(modifier));
                continue;
            }
            self.advance();
            let deferred = self.parse_statement(modifier);
            let rest = self.parse_block_statements(modifier);
            let end = self.get().position;
            let body = Node::create(NodeContent::Compound(NodeCompound::from(rest)), Position::from(current.position, end));
            nodes.push(Node::create(
                NodeContent::TryCatch(NodeTryCatch {
                    try_body: Box::new(body),
                    catches: Vec::new(),
                    finally_body: Some(Box::new(deferred)),
                    deferred: true,
                }),
                current.position,
            ));
            break;
        }
        nodes
    }
}
