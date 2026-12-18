//! Loops introduced by contextual keywords: `repeat (count) body`.

use crate::core::syntax::parser::{Parser, ParserModifier};
use crate::nodes::control_flow::foreach::{ForeachVariable, NodeForeach};
use crate::nodes::literals::literal::NodeLiteral;
use crate::nodes::node::{Node, NodeContent};
use crate::utils::token::TokenKind;
use apica_common::values::Value;
use crate::nodes::control_flow::_for::NodeFor;
use crate::nodes::control_flow::_while::NodeWhile;
use crate::utils::constants::errors::parser as par_err;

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

impl<'a> Parser<'a> {
    /// `do { … } while (condition)`: ends like any statement, not like a block.
    pub(super) fn parse_do_while_statement(&mut self, modifier: ParserModifier) -> Node {
        let do_pos = self.get().position;
        self.advance();
        let body = self.parse_statement(ParserModifier { loop_scope: true, ..Self::branch_modifier(modifier) });
        self.skip_new_lines();
        if self.get().kind != TokenKind::While {
            let pos = self.get().position;
            self.report_error(pos, par_err::PAR_DO_WITHOUT_WHILE);
            return Node::create(NodeContent::Bad, do_pos);
        }
        self.advance();
        let condition = self.parse_while_condition();
        Node::create(
            NodeContent::While(NodeWhile {
                condition: Box::new(condition),
                body: Box::new(body),
                tests_after: true,
            }),
            do_pos,
        )
    }

    /// The condition of a `while` and the parentheses around it.
    fn parse_while_condition(&mut self) -> Node {
        self.skip_new_lines();
        self.match_token(
            TokenKind::LeftParenthesis,
            par_err::PAR_WHILE_WITHOUT_LEFT_PARENTHESIS,
        );

        self.skip_new_lines();
        let condition = self.parse_statement(ParserModifier {
            inner_scope: true,
            ..Default::default()
        });
        self.skip_new_lines();

        self.match_token(
            TokenKind::RightParenthesis,
            par_err::PAR_UNTERMINATED_WHILE_CONDITION,
        );
        condition
    }

    pub(super) fn parse_while_statement(&mut self, modifier: ParserModifier) -> Node {
        let while_pos = self.get().position;
        self.advance();
        let condition = self.parse_while_condition();

        let mut body_modifier = modifier;
        body_modifier.inner_scope = true;
        body_modifier.full_statement = true;
        body_modifier.loop_scope = true;

        let body = self.parse_statement(body_modifier);
        Node::create(
            NodeContent::While(NodeWhile {
                condition: Box::new(condition),
                body: Box::new(body),
                tests_after: false,
            }),
            while_pos,
        )
    }

    pub(super) fn parse_for_statement(&mut self, modifier: ParserModifier) -> Node {
        let for_pos = self.get().position;
        self.advance();
        self.skip_new_lines();
        self.match_token(
            TokenKind::LeftParenthesis,
            par_err::PAR_FOR_WITHOUT_LEFT_PARENTHESIS,
        );

        self.skip_new_lines();
        let init_statement = if self.get().kind == TokenKind::SemiColon {
            self.advance();
            None
        } else {
            Some(Box::new(self.parse_statement(ParserModifier {
                full_statement: true,
                ..Default::default()
            })))
        };

        self.skip_new_lines();
        let condition = self.parse_statement(ParserModifier {
            full_statement: true,
            ..Default::default()
        });
        self.skip_new_lines();

        let end_statement = if self.get().kind == TokenKind::RightParenthesis {
            None
        } else {
            let res = self.parse_statement(ParserModifier {
                inner_scope: true,
                ..Default::default()
            });
            self.skip_new_lines();
            Some(Box::new(res))
        };

        self.skip_new_lines();
        self.match_token(TokenKind::RightParenthesis, par_err::PAR_UNTERMINATED_FOR);

        let mut body_modifier = modifier;
        body_modifier.inner_scope = true;
        body_modifier.full_statement = true;
        body_modifier.loop_scope = true;

        let body = self.parse_statement(body_modifier);
        Node::create(
            NodeContent::For(NodeFor {
                init: init_statement,
                condition: Box::new(condition),
                end: end_statement,
                body: Box::new(body),
                never_runs: false,
            }),
            for_pos,
        )
    }

    /// `foreach (const item in collection)` or `foreach (const key, item in collection)`,
    /// `const` applying to both variables; the collection can be a range, `start..end`.
    /// `in` is only a word here: it stays usable as a
    /// name everywhere else.
    pub(super) fn parse_foreach_statement(&mut self, modifier: ParserModifier) -> Node {
        let start_pos = self.get().position;
        self.advance();
        self.skip_new_lines();
        self.match_token(
            TokenKind::LeftParenthesis,
            par_err::PAR_FOREACH_WITHOUT_LEFT_PARENTHESIS,
        );

        self.skip_new_lines();
        let keyword = self.get();
        if keyword.kind != TokenKind::Const {
            self.report_error(keyword.position, par_err::PAR_FOREACH_WITHOUT_CONST);
            return Node::create(NodeContent::Bad, start_pos);
        }
        self.advance();

        let mut variables = Vec::new();
        loop {
            self.skip_new_lines();
            let name = self.get();
            if name.kind != TokenKind::Identifier {
                self.report_error(name.position, par_err::PAR_FOREACH_WITHOUT_VARIABLE);
                return Node::create(NodeContent::Bad, start_pos);
            }
            self.advance();
            variables.push(ForeachVariable {
                name: self.token_text(name),
                position: name.position,
            });
            self.skip_new_lines();
            let separator = self.get();
            if separator.kind != TokenKind::Comma {
                break;
            }
            if variables.len() == 2 {
                self.report_error(separator.position, par_err::PAR_FOREACH_TOO_MANY_VARIABLES);
                return Node::create(NodeContent::Bad, start_pos);
            }
            self.advance();
        }

        let word = self.get();
        if word.kind != TokenKind::Identifier || self.token_text(word) != "in" {
            self.report_error(word.position, par_err::PAR_FOREACH_WITHOUT_IN);
            return Node::create(NodeContent::Bad, start_pos);
        }
        self.advance();
        self.skip_new_lines();
        let collection = self.parse_statement(ParserModifier {
            inner_scope: true,
            ..Default::default()
        });
        self.skip_new_lines();
        let mut range_end = None;
        if self.get().kind == TokenKind::DotDot {
            self.advance();
            range_end = Some(Box::new(self.parse_statement(ParserModifier {
                inner_scope: true,
                ..Default::default()
            })));
            self.skip_new_lines();
        }
        self.match_token(TokenKind::RightParenthesis, par_err::PAR_UNTERMINATED_FOREACH);

        let mut body_modifier = modifier;
        body_modifier.inner_scope = true;
        body_modifier.full_statement = true;
        body_modifier.loop_scope = true;

        let body = self.parse_statement(body_modifier);
        Node::create(
            NodeContent::Foreach(NodeForeach {
                variables,
                collection: Box::new(collection),
                range_end,
                body: Box::new(body),
            }),
            start_pos,
        )
    }
}
