//! Declarations introduced by contextual keywords: `flag` and `typealias`.

use super::{Parser, ParserModifier};
use crate::nodes::declarations::type_alias::NodeTypeAlias;
use crate::nodes::node::{Node, NodeContent};
use crate::utils::token::TokenKind;

impl Parser<'_> {
    /// Whether `keyword name` starts here (`flag Rights`, `typealias Grid`): the keyword is
    /// only one when a name follows it, so it stays usable as a name.
    pub(super) fn starts_contextual_declaration(&self, keyword: &str) -> bool {
        let token = self.get();
        token.kind == TokenKind::Identifier
            && self.token_text(token) == keyword
            && self.get_at(1).kind == TokenKind::Identifier
    }

    /// Parses `typealias Name = type`.
    pub(super) fn parse_type_alias(&mut self, modifier: ParserModifier) -> Node {
        let keyword = self.get();
        self.advance();
        if modifier.inner_scope {
            self.report_error(keyword.position, "A `typealias` can only be declared at the top level of a file");
        }
        let name_token = self.get();
        self.advance();
        let name = self.token_text(name_token);
        self.match_token(TokenKind::Equals, "Expected `=` and a type after the name of the `typealias`");
        let aliased = self.parse_type("Expected the type that the `typealias` stands for");
        Node::create(NodeContent::TypeAlias(NodeTypeAlias { name, aliased, is_exported: false }), name_token.position)
    }
}
