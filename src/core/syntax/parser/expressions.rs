//! Operators, calls and parameters.

use apica_common::values::Value;
use crate::nodes::calls::_typeof::NodeTypeof;
use crate::nodes::calls::func_call::NodeFunctionCall;
use crate::nodes::calls::package_call::NodePackageCall;
use crate::nodes::calls::var_const_call::NodeVarConstCall;
use crate::nodes::declarations::parameter::NodeParameter;
use crate::nodes::literals::literal::NodeLiteral;
use crate::nodes::node::{Node, NodeContent};
use crate::nodes::operations::binary_op::NodeBinaryOperation;
use crate::nodes::operations::ternary_op::NodeTernaryOperation;
use crate::nodes::operations::unary_op::NodeUnaryOperation;
use crate::utils::decoder;
use crate::utils::constants::errors::parser as par_err;
use crate::utils::position::Position;
use crate::utils::token::TokenKind;
use super::{Parser, ParserModifier};

impl<'a> Parser<'a> {
    pub(super) fn parse_binary_unary_expression(&mut self, precedence: u8) -> Node {
        self.skip_new_lines();
        let current = self.get();
        let unary_precedence = current.kind.unary_precedence();
        let start_pos = current.position;

        let mut left = if unary_precedence != 0 && unary_precedence >= precedence {
            self.advance();
            let operand = self.parse_binary_unary_expression(unary_precedence);
            let pos = Position::from(start_pos, operand.position);
            Node::create(
                NodeContent::UnaryOp(NodeUnaryOperation {
                    operator: current.kind,
                    operand: Box::new(operand),
                }),
                pos,
            )
        } else {
            self.parse_primary_expression()
        };

        loop {
            // `expression(args)`: call of a function value (`fns[0](1)`, `make()(2)`).
            if self.get().kind == TokenKind::LeftParenthesis
                && precedence < TokenKind::LeftBracket.binary_precedence()
                && Self::can_be_called(&left)
            {
                left = self.parse_value_call(left, start_pos);
                continue;
            }

            let op_kind = self.get().kind;
            let binary_precedence = op_kind.binary_precedence();
            if binary_precedence == 0 || binary_precedence <= precedence {
                break;
            }

            self.advance();
            if op_kind == TokenKind::LeftBracket {
                self.skip_new_lines();
                let index_expression = self.parse_statement(ParserModifier { inner_scope: true, ..Default::default() });
                self.skip_new_lines();

                let end_pos = self.get().position;
                self.match_token(TokenKind::RightBracket, par_err::PAR_UNTERMINATED_LIST_ACCESSOR);
                let pos = Position::from(start_pos, end_pos);
                left = Node::create(
                    NodeContent::BinaryOp(NodeBinaryOperation {
                        operator: TokenKind::LeftBracket,
                        left: Box::new(left),
                        right: Some(Box::new(index_expression)),
                        field_index: None,
                    }),
                    pos,
                );
                continue;
            }

            if op_kind == TokenKind::PlusPlus || op_kind == TokenKind::MinusMinus {
                let pos = Position::from(start_pos, left.position);
                left = Node::create(
                    NodeContent::BinaryOp(NodeBinaryOperation {
                        operator: op_kind,
                        left: Box::new(left),
                        right: None,
                        field_index: None,
                    }),
                    pos,
                );
                continue;
            }

            if op_kind == TokenKind::As && self.is_builtin_type_name(self.get()) {
                let type_start = self.get().position.start;
                let target_type = self.parse_type(par_err::PAR_TYPEOF_INCORRECT_TYPE);
                let right = Node::create(
                    NodeContent::Typeof(NodeTypeof { target_type }),
                    Position::init(type_start, self.previous_end()),
                );
                let pos = Position::from(start_pos, right.position);
                left = Node::create(
                    NodeContent::BinaryOp(NodeBinaryOperation {
                        operator: TokenKind::As,
                        left: Box::new(left),
                        right: Some(Box::new(right)),
                        field_index: None,
                    }),
                    pos,
                );
                continue;
            }

            // `value.` followed by a closing token (being typed): the member is missing,
            // and the closing token still ends its block or call.
            let member_missing = matches!(op_kind, TokenKind::Dot | TokenKind::QuestionDot)
                && matches!(
                    self.get().kind,
                    TokenKind::RightBrace
                        | TokenKind::RightParenthesis
                        | TokenKind::RightBracket
                        | TokenKind::NewLine
                        | TokenKind::EndOfFile
                );
            let right = if member_missing {
                let missing = self.get().position;
                self.report_error(missing, par_err::PAR_MEMBER_NAME_AWAITED);
                Node::create(NodeContent::Bad, missing)
            } else {
                // `a ?? b ?? c` is `a ?? (b ?? c)`.
                let is_right_associative = op_kind == TokenKind::QuestionQuestion;
                self.parse_binary_unary_expression(binary_precedence - u8::from(is_right_associative))
            };
            let pos = Position::from(start_pos, right.position);
            left = Node::create(
                NodeContent::BinaryOp(NodeBinaryOperation {
                    operator: op_kind,
                    left: Box::new(left),
                    right: Some(Box::new(right)),
                    field_index: None,
                }),
                pos,
            );
        }

        left
    }

    fn parse_primary_expression(&mut self) -> Node {
        let current = self.get();
        self.advance();

        match current.kind {
            TokenKind::EndOfFile => Node::create(NodeContent::EndOfFile, current.position),
            TokenKind::Bad => Node::create(NodeContent::Bad, current.position),

            TokenKind::Integer => {
                self.create_literal_integer(current.position, decoder::decode_integer)
            }
            TokenKind::Binary => {
                self.create_literal_integer(current.position, decoder::decode_binary)
            }
            TokenKind::Octal => {
                self.create_literal_integer(current.position, decoder::decode_octal)
            }
            TokenKind::Hexadecimal => {
                self.create_literal_integer(current.position, decoder::decode_hexadecimal)
            }
            TokenKind::Decimal => self.create_literal_decimal(current.position),
            TokenKind::Character => self.create_character(current.position),
            TokenKind::String => self.create_string(current.position),
            TokenKind::RawString => self.create_raw_string(current.position),
            TokenKind::FormattedString => self.parse_formatted_string(current.position),
            TokenKind::False => self.create_boolean(current.position, false),
            TokenKind::True => self.create_boolean(current.position, true),
            TokenKind::Null => Node::create(
                NodeContent::Literal(NodeLiteral { value: Value::Null }),
                current.position,
            ),

            TokenKind::LeftBracket => self.parse_list_literal(current.position),

            TokenKind::LeftParenthesis => {
                let expr = self.parse_statement(ParserModifier {
                    inner_scope: true,
                    ..Default::default()
                });
                self.skip_new_lines();
                self.match_token(TokenKind::RightParenthesis, par_err::PAR_PARENTHESIS_AWAITED);
                expr
            }

            TokenKind::Identifier => match self.get().kind {
                TokenKind::DoubleColon => self.parse_package_call(current.position),
                TokenKind::LeftParenthesis => self.parse_function_call(current.position),
                _ => self.parse_var_const_call(current.position),
            },

            TokenKind::Question => self.parse_ternary_expression(current.position),
            TokenKind::Typeof => self.parse_typeof(current.position),
            TokenKind::Lambda => self.parse_lambda(current.position),

            TokenKind::Break | TokenKind::Continue => {
                self.report_error(current.position, par_err::PAR_JUMP_OUT_OF_LOOP);
                Node::create(NodeContent::Bad, current.position)
            }
            TokenKind::Case | TokenKind::Default => {
                self.report_error(current.position, par_err::PAR_CASE_OUT_OF_SWITCH);
                Node::create(NodeContent::Bad, current.position)
            }

            _ => {
                self.report_error(
                    current.position,
                    format!("{}: `{:?}`", par_err::PAR_INCORRECT_TOKEN, current.kind),
                );
                Node::create(NodeContent::Bad, current.position)
            }
        }
    }

    fn parse_package_call(&mut self, position: Position) -> Node {
        self.advance();
        let next = self.parse_primary_expression();
        if !matches!(
            next.content,
            NodeContent::VarConstCall(_)
                | NodeContent::FunctionCall(_)
                | NodeContent::PackageCall(_)
        ) {
            self.report_error(next.position, par_err::PAR_PACKAGE_CALL);
        }

        let pkg_pos = Position::from(position, next.position);
        let pkg_name = self
            .context
            .source
            .text_from(position)
            .unwrap_or("")
            .to_string();
        Node::create(
            NodeContent::PackageCall(NodePackageCall {
                package_name: pkg_name,
                next: Box::new(next),
                builtin_id: None,
                spread: false,
                spread_types: Vec::new(),
            }),
            pkg_pos,
        )
    }

    /// Whether `(` right after `node` calls it: only expressions that can hold a
    /// function value, so that a literal followed by `(` stays an error.
    fn can_be_called(node: &Node) -> bool {
        match &node.content {
            NodeContent::VarConstCall(_)
            | NodeContent::FunctionCall(_)
            | NodeContent::Lambda(_) => true,
            NodeContent::BinaryOp(op) => op.operator == TokenKind::LeftBracket,
            _ => false,
        }
    }

    /// Parses `(args)` after `callee`, the current token being `(`.
    fn parse_value_call(&mut self, callee: Node, start_pos: Position) -> Node {
        let parameters = self.parse_call_arguments();
        let call_pos = Position::from(start_pos, self.get().position);
        self.match_token(
            TokenKind::RightParenthesis,
            par_err::PAR_UNTERMINATED_FUNCTION_CALL,
        );
        Node::create(
            NodeContent::FunctionCall(NodeFunctionCall {
                name: String::new(),
                callee: Some(Box::new(callee)),
                parameters,
                func_index: None,
                compiled_args: None,
                is_error_constructor: false,
                wants_value: true,
                is_method: false,
            }),
            call_pos,
        )
    }

    /// Parses call arguments after `(`, up to but excluding `)`.
    fn parse_call_arguments(&mut self) -> Vec<Node> {
        self.advance();
        let mut parameters = Vec::new();

        loop {
            self.skip_new_lines();
            let actual_kind = self.get().kind;
            if actual_kind == TokenKind::RightParenthesis || actual_kind == TokenKind::EndOfFile {
                break;
            }
            if !parameters.is_empty() {
                self.match_token(TokenKind::Comma, par_err::PAR_COMMA_BETWEEN_PARAMS);
                self.skip_new_lines();
                if self.get().kind == TokenKind::RightParenthesis {
                    break;
                }
            }
            let param = self.parse_parameter();
            parameters.push(param);
        }
        parameters
    }

    fn parse_function_call(&mut self, position: Position) -> Node {
        let parameters = self.parse_call_arguments();
        let call_pos = Position::from(position, self.get().position);
        self.match_token(
            TokenKind::RightParenthesis,
            par_err::PAR_UNTERMINATED_FUNCTION_CALL,
        );

        let func_name = self
            .context
            .source
            .text_from(position)
            .unwrap_or("")
            .to_string();
        Node::create(
            NodeContent::FunctionCall(NodeFunctionCall {
                name: func_name,
                callee: None,
                parameters,
                func_index: None,
                compiled_args: None,
                is_error_constructor: false,
                wants_value: true,
                is_method: false,
            }),
            call_pos,
        )
    }

    fn parse_parameter(&mut self) -> Node {
        let first_pos = self.get().position;
        // `...values`: a list spread into arguments.
        let spread = self.get().kind == TokenKind::Ellipsis;
        if spread {
            self.advance();
        }
        let name = if !spread && self.get_at(1).kind == TokenKind::Colon {
            self.advance();
            self.advance();
            Some(
                self.context
                    .source
                    .text_from(first_pos)
                    .unwrap_or("")
                    .to_string(),
            )
        } else {
            None
        };

        let expression = self.parse_statement(ParserModifier {
            inner_scope: true,
            ..Default::default()
        });
        let pos = Position::from(first_pos, expression.position);
        Node::create(
            NodeContent::Parameter(NodeParameter {
                expression: Box::new(expression),
                name,
                spread,
            }),
            pos,
        )
    }

    fn parse_var_const_call(&mut self, position: Position) -> Node {
        let name = self
            .context
            .source
            .text_from(position)
            .unwrap_or("")
            .to_string();
        Node::create(
            NodeContent::VarConstCall(NodeVarConstCall::new(name)),
            position,
        )
    }

    fn parse_ternary_expression(&mut self, question_pos: Position) -> Node {
        let condition = self.parse_statement(ParserModifier {
            inner_scope: true,
            ..Default::default()
        });
        self.skip_new_lines();
        self.match_token(
            TokenKind::Colon,
            par_err::PAR_TERNARY_SEPARATOR_CONDITION_TRUE_EXPRESSION,
        );

        let true_expression = self.parse_statement(ParserModifier {
            inner_scope: true,
            ..Default::default()
        });
        self.skip_new_lines();
        self.match_token(
            TokenKind::Colon,
            par_err::PAR_TERNARY_SEPARATOR_TRUE_FALSE_EXPRESSION,
        );

        let false_expression = self.parse_statement(ParserModifier {
            inner_scope: true,
            ..Default::default()
        });
        let pos = Position::from(question_pos, false_expression.position);
        Node::create(
            NodeContent::TernaryOp(NodeTernaryOperation {
                condition: Box::new(condition),
                true_expression: Box::new(true_expression),
                false_expression: Box::new(false_expression),
            }),
            pos,
        )
    }

    fn parse_typeof(&mut self, position: Position) -> Node {
        self.match_token(
            TokenKind::Less,
            par_err::PAR_TYPEOF_WITHOUT_LESS_CHARACTER,
        );
        let target_type = self.parse_type(par_err::PAR_TYPEOF_INCORRECT_TYPE);
        let typeof_pos = Position::from(position, self.get().position);
        self.consume_closing_angle_bracket(par_err::PAR_UNTERMINATED_TYPEOF);

        Node::create(
            NodeContent::Typeof(NodeTypeof { target_type }),
            typeof_pos,
        )
    }
}
