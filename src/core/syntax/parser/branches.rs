//! `if`, `switch`, `try` and `throw`.

use crate::nodes::compound::NodeCompound;
use crate::nodes::control_flow::if_else::NodeIfElse;
use crate::nodes::control_flow::switch::{NodeSwitch, SwitchCase};
use crate::nodes::control_flow::throw::NodeThrow;
use crate::nodes::control_flow::try_catch::{CatchClause, NodeTryCatch};
use crate::nodes::node::{Node, NodeContent};
use crate::nodes::operations::binary_op::NodeBinaryOperation;
use crate::utils::constants::errors::parser as par_err;
use crate::utils::position::Position;
use crate::utils::token::TokenKind;
use super::{Parser, ParserModifier};

impl<'a> Parser<'a> {
    pub(super) fn parse_if_statement(&mut self, modifier: ParserModifier) -> Node {
        let if_pos = self.get().position;
        self.advance();
        self.skip_new_lines();
        self.match_token(
            TokenKind::LeftParenthesis,
            par_err::PAR_IF_WITHOUT_LEFT_PARENTHESIS,
        );

        self.skip_new_lines();
        let condition = self.parse_statement(ParserModifier {
            inner_scope: true,
            ..Default::default()
        });
        self.skip_new_lines();

        self.match_token(
            TokenKind::RightParenthesis,
            par_err::PAR_UNTERMINATED_IF_CONDITION,
        );

        let mut body_modifier = modifier;
        body_modifier.inner_scope = true;
        body_modifier.full_statement = true;

        let if_body = self.parse_statement(body_modifier);
        self.skip_new_lines();

        let else_body = if self.get().kind == TokenKind::Else {
            self.advance();
            Some(Box::new(self.parse_statement(body_modifier)))
        } else {
            None
        };

        Node::create(
            NodeContent::IfElse(NodeIfElse {
                condition: Box::new(condition),
                if_body: Box::new(if_body),
                else_body,
            }),
            if_pos,
        )
    }

    /// `switch (value) { case a, b: …  default: … }`
    pub(super) fn parse_switch_statement(&mut self, modifier: ParserModifier) -> Node {
        let start_pos = self.get().position;
        self.advance();
        self.skip_new_lines();
        self.match_token(
            TokenKind::LeftParenthesis,
            par_err::PAR_SWITCH_WITHOUT_LEFT_PARENTHESIS,
        );
        self.skip_new_lines();
        let value = self.parse_statement(ParserModifier {
            inner_scope: true,
            ..Default::default()
        });
        self.skip_new_lines();
        self.match_token(
            TokenKind::RightParenthesis,
            par_err::PAR_UNTERMINATED_SWITCH_VALUE,
        );
        self.skip_new_lines();
        if self.get().kind != TokenKind::LeftBrace {
            let pos = self.get().position;
            self.report_error(pos, par_err::PAR_SWITCH_WITHOUT_COMPOUND);
            return Node::create(NodeContent::Bad, start_pos);
        }
        self.advance();

        let mut cases = Vec::new();
        let mut default_body: Option<Box<Node>> = None;
        let mut reported_statement = false;
        loop {
            while matches!(self.get().kind, TokenKind::NewLine | TokenKind::SemiColon) {
                self.advance();
            }
            let current = self.get();
            match current.kind {
                TokenKind::RightBrace | TokenKind::EndOfFile => break,
                TokenKind::Case => {
                    self.advance();
                    let values = self.parse_case_values();
                    let body = Box::new(self.parse_switch_branch(modifier));
                    cases.push(SwitchCase { values, body });
                }
                TokenKind::Default => {
                    self.advance();
                    let body = Box::new(self.parse_switch_branch(modifier));
                    if default_body.is_some() {
                        self.report_error(current.position, par_err::PAR_DUPLICATE_DEFAULT);
                    } else {
                        default_body = Some(body);
                    }
                }
                _ => {
                    // Reported once: the statements up to the next branch are skipped.
                    if !reported_statement {
                        self.report_error(current.position, par_err::PAR_SWITCH_CASE_AWAITED);
                        reported_statement = true;
                    }
                    self.parse_statement(Self::branch_modifier(modifier));
                }
            }
        }

        let end_pos = self.get().position;
        self.match_token(TokenKind::RightBrace, par_err::PAR_SWITCH_UNTERMINATED);
        if cases.is_empty() && default_body.is_none() && !reported_statement {
            self.report_error(start_pos, par_err::PAR_SWITCH_WITHOUT_CASE);
        }

        Node::create(
            NodeContent::Switch(NodeSwitch {
                value: Box::new(value),
                cases,
                default_body,
                is_exhaustive: false,
            }),
            Position::from(start_pos, end_pos),
        )
    }

    /// Values of a `case`, separated by commas, up to its `:`.
    fn parse_case_values(&mut self) -> Vec<Node> {
        let mut values = Vec::new();
        loop {
            self.skip_new_lines();
            let current = self.get();
            if matches!(
                current.kind,
                TokenKind::Colon | TokenKind::Comma | TokenKind::RightBrace | TokenKind::EndOfFile
            ) {
                self.report_error(current.position, par_err::PAR_CASE_WITHOUT_VALUE);
            } else {
                let value = self.parse_binary_unary_expression(0);
                // `case 0..10:`: from the start, up to the end excluded.
                if self.get().kind == TokenKind::DotDot {
                    self.advance();
                    let end = self.parse_binary_unary_expression(0);
                    let position = Position::from(value.position, end.position);
                    values.push(Node::create(
                        NodeContent::BinaryOp(NodeBinaryOperation {
                            operator: TokenKind::DotDot,
                            left: Box::new(value),
                            right: Some(Box::new(end)),
                            field_index: None,
                        }),
                        position,
                    ));
                } else {
                    values.push(value);
                }
            }
            if self.get().kind != TokenKind::Comma {
                return values;
            }
            self.advance();
        }
    }

    /// `:` then the statements of a branch, up to the next `case` or `default` or the end
    /// of the `switch`. They form a block: a branch has its own variables.
    fn parse_switch_branch(&mut self, modifier: ParserModifier) -> Node {
        let start_pos = self.get().position;
        self.match_token(TokenKind::Colon, par_err::PAR_CASE_WITHOUT_COLON);

        let inner_modifier = Self::branch_modifier(modifier);
        let mut nodes = Vec::new();
        let mut end_pos = start_pos;
        loop {
            while matches!(self.get().kind, TokenKind::NewLine | TokenKind::SemiColon) {
                self.advance();
            }
            if matches!(
                self.get().kind,
                TokenKind::Case | TokenKind::Default | TokenKind::RightBrace | TokenKind::EndOfFile
            ) {
                break;
            }
            let statement = self.parse_statement(inner_modifier);
            end_pos = statement.position;
            nodes.push(statement);
        }
        Node::create(
            NodeContent::Compound(NodeCompound::from(nodes)),
            Position::from(start_pos, end_pos),
        )
    }

    pub(super) fn branch_modifier(modifier: ParserModifier) -> ParserModifier {
        ParserModifier {
            full_statement: true,
            inner_scope: true,
            global_scope: false,
            ..modifier
        }
    }

    pub(super) fn parse_try_catch(&mut self, modifier: ParserModifier) -> Node {
        let start_pos = self.get().position;
        self.advance();

        let mut inner_mod = modifier;
        inner_mod.inner_scope = true;
        inner_mod.global_scope = false;
        inner_mod.full_statement = false;

        if self.get().kind != TokenKind::LeftBrace {
            let pos = self.get().position;
            self.report_error(pos, par_err::PAR_TRY_WITHOUT_COMPOUND);
            return Node::create(NodeContent::Bad, start_pos);
        }
        let try_body = self.parse_compound(inner_mod);

        let mut catches = Vec::new();
        let mut last_pos = try_body.position;

        loop {
            self.skip_new_lines();
            if self.get().kind != TokenKind::Catch {
                break;
            }
            self.advance();

            let mut catch_var = None;
            let mut var_position = None;
            let mut error_name = None;

            if self.get().kind == TokenKind::LeftParenthesis {
                self.advance();
                if self.get().kind == TokenKind::Identifier {
                    let var_pos = self.get().position;
                    var_position = Some(var_pos);
                    catch_var = Some(
                        self.context
                            .source
                            .text_from(var_pos)
                            .unwrap_or("")
                            .to_string(),
                    );
                    self.advance();

                    if self.get().kind == TokenKind::Colon {
                        self.advance();
                        if self.get().kind == TokenKind::Identifier {
                            let err_pos = self.get().position;
                            error_name = Some(
                                self.context
                                    .source
                                    .text_from(err_pos)
                                    .unwrap_or("")
                                    .to_string(),
                            );
                            self.advance();
                        } else {
                            let pos = self.get().position;
                            self.report_error(pos, par_err::PAR_CATCH_EXPECTED_ERROR_NAME);
                        }
                    }
                } else {
                    let pos = self.get().position;
                    self.report_error(pos, par_err::PAR_CATCH_WITHOUT_ID);
                }

                self.match_token(
                    TokenKind::RightParenthesis,
                    par_err::PAR_UNTERMINATED_CATCH_PARAM,
                );
            }

            if self.get().kind != TokenKind::LeftBrace {
                let pos = self.get().position;
                self.report_error(pos, par_err::PAR_CATCH_WITHOUT_COMPOUND);
                return Node::create(NodeContent::Bad, start_pos);
            }
            let catch_body = self.parse_compound(inner_mod);
            last_pos = catch_body.position;

            catches.push(CatchClause {
                catch_var,
                var_position,
                error_name,
                body: Box::new(catch_body),
            });
        }

        if catches.is_empty() {
            let pos = self.get().position;
            self.report_error(pos, par_err::PAR_TRY_WITHOUT_CATCH);
            return Node::create(NodeContent::Bad, start_pos);
        }

        let mut finally_body = None;
        self.skip_new_lines();
        if self.get().kind == TokenKind::Finally {
            self.advance();
            if self.get().kind != TokenKind::LeftBrace {
                let pos = self.get().position;
                self.report_error(pos, par_err::PAR_FINALLY_WITHOUT_COMPOUND);
                return Node::create(NodeContent::Bad, start_pos);
            }
            let fb = self.parse_compound(inner_mod);
            last_pos = fb.position;
            finally_body = Some(Box::new(fb));
        }

        Node::create(
            NodeContent::TryCatch(NodeTryCatch {
                try_body: Box::new(try_body),
                catches,
                finally_body,
                deferred: false,
            }),
            Position::from(start_pos, last_pos),
        )
    }

    pub(super) fn parse_throw(&mut self, modifier: ParserModifier) -> Node {
        let start_pos = self.get().position;
        self.advance();

        let expr = self.parse_statement(ParserModifier {
            inner_scope: true,
            function_scope: modifier.function_scope,
            loop_scope: modifier.loop_scope,
            ..Default::default()
        });
        let pos = Position::from(start_pos, expr.position);
        Node::create(
            NodeContent::Throw(NodeThrow {
                expression: Box::new(expr),
            }),
            pos,
        )
    }
}
