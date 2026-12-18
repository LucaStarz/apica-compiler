//! Numbers, texts, lists and dicts.

use apica_common::bytecodes::TypeBytecode;
use apica_common::values::{TypeValue, Value};
use crate::core::syntax::lexer::Lexer;
use crate::nodes::literals::dict_literal::NodeDictLiteral;
use crate::nodes::literals::list_literal::NodeListLiteral;
use crate::nodes::literals::literal::NodeLiteral;
use crate::nodes::node::{Node, NodeContent};
use crate::nodes::operations::binary_op::NodeBinaryOperation;
use crate::nodes::operations::unary_op::NodeUnaryOperation;
use crate::utils::decoder;
use crate::utils::constants::errors::parser as par_err;
use crate::utils::position::Position;
use crate::utils::token::{Token, TokenKind};
use super::{Parser, ParserModifier};

impl<'a> Parser<'a> {
    pub(super) fn create_literal_integer(&mut self, position: Position, decode_fn: fn(&str) -> Option<u64>) -> Node {
        let text = self.context.source.text_from(position).unwrap_or("");
        let Some(value) = decode_fn(text) else {
            self.report_error(position, par_err::PAR_INVALID_LITERAL);
            return Node::create(NodeContent::Bad, position);
        };
        Node::create(
            NodeContent::Literal(NodeLiteral {
                value: Value::UnsignedInteger(Some(value)),
            }),
            position,
        )
    }

    pub(super) fn create_literal_decimal(&mut self, position: Position) -> Node {
        let text = self.context.source.text_from(position).unwrap_or("");
        let Some(value) = decoder::decode_decimal(text) else {
            self.report_error(position, par_err::PAR_INVALID_LITERAL);
            return Node::create(NodeContent::Bad, position);
        };
        Node::create(
            NodeContent::Literal(NodeLiteral {
                value: Value::Float(Some(value)),
            }),
            position,
        )
    }

    pub(super) fn create_character(&mut self, position: Position) -> Node {
        let text = self.context.source.text_from(position).unwrap_or("");
        let Some(character) = decoder::decode_character(text) else {
            self.report_error(position, par_err::PAR_INVALID_LITERAL);
            return Node::create(NodeContent::Bad, position);
        };
        Node::create(
            NodeContent::Literal(NodeLiteral {
                value: Value::Character(Some(character)),
            }),
            position,
        )
    }

    /// The text of the string literal `token`, decoded; empty when it is invalid (reported).
    pub(super) fn string_value(&mut self, token: Token) -> String {
        let text = self.context.source.text_from(token.position).unwrap_or("");
        match decoder::decode_string(text) {
            Some(decoded) => decoded,
            None => {
                self.report_error(token.position, par_err::PAR_INVALID_LITERAL);
                String::new()
            }
        }
    }

    pub(super) fn create_string(&mut self, position: Position) -> Node {
        let text = self.context.source.text_from(position).unwrap_or("");
        let Some(decoded) = decoder::decode_string(text) else {
            self.report_error(position, par_err::PAR_INVALID_LITERAL);
            return Node::create(NodeContent::Bad, position);
        };
        Node::create(
            NodeContent::Literal(NodeLiteral {
                value: Value::string(decoded),
            }),
            position,
        )
    }

    pub(super) fn create_raw_string(&mut self, position: Position) -> Node {
        let raw_pos = Position::init(position.start + 1, position.end.saturating_sub(1));
        let text = self
            .context
            .source
            .text_from(raw_pos)
            .unwrap_or("")
            .to_string();
        Node::create(
            NodeContent::Literal(NodeLiteral {
                value: Value::string(text),
            }),
            position,
        )
    }

    pub(super) fn create_boolean(&mut self, position: Position, value: bool) -> Node {
        Node::create(
            NodeContent::Literal(NodeLiteral {
                value: Value::Boolean(Some(value)),
            }),
            position,
        )
    }

    /// An element of a list literal: a value, or `...list`, whose elements are spread.
    fn parse_list_element(&mut self) -> Node {
        let start = self.get();
        let spreads = start.kind == TokenKind::Ellipsis;
        if spreads {
            self.advance();
        }
        let element = self.parse_statement(ParserModifier {
            inner_scope: true,
            ..Default::default()
        });
        if !spreads {
            return element;
        }
        let position = Position::from(start.position, element.position);
        Node::create(
            NodeContent::UnaryOp(NodeUnaryOperation { operator: TokenKind::Ellipsis, operand: Box::new(element) }),
            position,
        )
    }

    /// Whether `node` is `...list` in a list literal.
    fn is_spread(node: &Node) -> bool {
        matches!(&node.content, NodeContent::UnaryOp(op) if op.operator == TokenKind::Ellipsis)
    }

    pub(super) fn parse_list_literal(&mut self, position: Position) -> Node {
        self.skip_new_lines();

        // Empty dictionary literal `[:]`
        if self.get().kind == TokenKind::Colon {
            self.advance();
            self.skip_new_lines();
            let end_pos = self.get().position;
            self.match_token(TokenKind::RightBracket, par_err::PAR_UNTERMINATED_LIST_LITERAL);
            return Node::create(
                NodeContent::DictLiteral(NodeDictLiteral {
                    entries: Vec::new(),
                    key_type: TypeValue::new(TypeBytecode::Any, true),
                    value_type: TypeValue::new(TypeBytecode::Any, true),
                }),
                Position::from(position, end_pos),
            );
        }

        if self.get().kind == TokenKind::RightBracket {
            let end_pos = self.get().position;
            self.advance();
            return Node::create(
                NodeContent::ListLiteral(NodeListLiteral {
                    items: Vec::new(),
                    element_type: TypeValue::new(TypeBytecode::Any, true),
                }),
                Position::from(position, end_pos),
            );
        }

        let first = self.parse_list_element();
        self.skip_new_lines();

        // Switch to dictionary literal if `:` follows the first expression
        if self.get().kind == TokenKind::Colon && !Self::is_spread(&first) {
            self.advance();
            self.skip_new_lines();
            let first_val = self.parse_statement(ParserModifier {
                inner_scope: true,
                ..Default::default()
            });
            let mut entries = vec![(first, first_val)];
            self.skip_new_lines();

            while self.get().kind != TokenKind::RightBracket && self.get().kind != TokenKind::EndOfFile {
                self.match_token(TokenKind::Comma, par_err::PAR_COMMA_BETWEEN_PARAMS);
                self.skip_new_lines();
                if self.get().kind == TokenKind::RightBracket {
                    break;
                }
                let k = self.parse_statement(ParserModifier {
                    inner_scope: true,
                    ..Default::default()
                });
                self.skip_new_lines();
                self.match_token(TokenKind::Colon, par_err::PAR_SPEC_WITHOUT_COLON);
                self.skip_new_lines();
                let v = self.parse_statement(ParserModifier {
                    inner_scope: true,
                    ..Default::default()
                });
                entries.push((k, v));
                self.skip_new_lines();
            }

            let end_pos = self.get().position;
            self.match_token(TokenKind::RightBracket, par_err::PAR_UNTERMINATED_LIST_LITERAL);
            return Node::create(
                NodeContent::DictLiteral(NodeDictLiteral {
                    entries,
                    key_type: TypeValue::new(TypeBytecode::Any, true),
                    value_type: TypeValue::new(TypeBytecode::Any, true),
                }),
                Position::from(position, end_pos),
            );
        }

        // Standard list literal
        let mut items = vec![first];
        while self.get().kind != TokenKind::RightBracket && self.get().kind != TokenKind::EndOfFile {
            self.match_token(TokenKind::Comma, par_err::PAR_COMMA_BETWEEN_PARAMS);
            self.skip_new_lines();
            if self.get().kind == TokenKind::RightBracket {
                break;
            }
            let element = self.parse_list_element();
            items.push(element);
            self.skip_new_lines();
        }

        let end_pos = self.get().position;
        self.match_token(TokenKind::RightBracket, par_err::PAR_UNTERMINATED_LIST_LITERAL);
        Node::create(
            NodeContent::ListLiteral(NodeListLiteral {
                items,
                element_type: TypeValue::new(TypeBytecode::Any, true),
            }),
            Position::from(position, end_pos),
        )
    }

    /// Parses `$"text {expr} text"` into a chain of string concatenations.
    /// `{{` and `}}` produce literal braces.
    pub(super) fn parse_formatted_string(&mut self, position: Position) -> Node {
        let content_start = position.start + 2;
        let content_end = position.end.saturating_sub(1);
        let text = self
            .context
            .source
            .text_from(Position::init(content_start, content_end))
            .unwrap_or("")
            .to_string();
        let bytes = text.as_bytes();

        let mut parts: Vec<Node> = Vec::new();
        let mut literal: Vec<u8> = Vec::new();
        let mut literal_start = content_start;
        let mut i = 0;

        while i < bytes.len() {
            let offset = content_start + i as u32;
            match bytes[i] {
                b'\\' => {
                    literal.push(b'\\');
                    if i + 1 < bytes.len() {
                        literal.push(bytes[i + 1]);
                    }
                    i += 2;
                }
                b'{' if bytes.get(i + 1) == Some(&b'{') => {
                    literal.push(b'{');
                    i += 2;
                }
                b'}' if bytes.get(i + 1) == Some(&b'}') => {
                    literal.push(b'}');
                    i += 2;
                }
                b'{' => {
                    if !literal.is_empty() {
                        let node = self.create_formatted_literal(&literal, Position::init(literal_start, offset));
                        parts.push(node);
                        literal.clear();
                    }
                    let Some(close) = decoder::find_interpolation_end(bytes, i + 1).map(|end| end - i - 1) else {
                        self.report_error(
                            Position::init(offset, content_end),
                            par_err::PAR_UNTERMINATED_INTERPOLATION,
                        );
                        return Node::create(NodeContent::Bad, position);
                    };
                    let expr_start = offset + 1;
                    let expr_end = expr_start + close as u32;
                    parts.push(self.parse_interpolated_expression(Position::init(expr_start, expr_end)));
                    i += close + 2;
                    literal_start = content_start + i as u32;
                }
                b'}' => {
                    self.report_error(Position::init(offset, offset + 1), par_err::PAR_UNMATCHED_INTERPOLATION_BRACE);
                    i += 1;
                }
                byte => {
                    literal.push(byte);
                    i += 1;
                }
            }
        }

        if !literal.is_empty() || parts.is_empty() {
            let node = self.create_formatted_literal(&literal, Position::init(literal_start, content_end));
            parts.push(node);
        }

        let mut parts = parts.into_iter();
        let mut result = parts.next().unwrap();
        if !matches!(&result.content, NodeContent::Literal(NodeLiteral { value: Value::String(_) })) {
            let empty = Node::create(
                NodeContent::Literal(NodeLiteral { value: Value::string(String::new()) }),
                Position::init(position.start, position.start),
            );
            result = Self::concat(empty, result, position);
        }
        for part in parts {
            result = Self::concat(result, part, position);
        }
        result.position = position;
        result
    }

    pub(super) fn concat(left: Node, right: Node, position: Position) -> Node {
        Node::create(
            NodeContent::BinaryOp(NodeBinaryOperation {
                operator: TokenKind::Plus,
                left: Box::new(left),
                right: Some(Box::new(right)),
                field_index: None,
            }),
            position,
        )
    }

    fn create_formatted_literal(&mut self, bytes: &[u8], position: Position) -> Node {
        let quoted = format!("\"{}\"", String::from_utf8_lossy(bytes));
        let Some(decoded) = decoder::decode_string(&quoted) else {
            self.report_error(position, par_err::PAR_INVALID_LITERAL);
            return Node::create(NodeContent::Bad, position);
        };
        Node::create(
            NodeContent::Literal(NodeLiteral { value: Value::string(decoded) }),
            position,
        )
    }

    /// Lexes and parses the expression inside `{…}` of a formatted string,
    /// keeping absolute source positions for diagnostics.
    fn parse_interpolated_expression(&mut self, range: Position) -> Node {
        let mut tokens = Vec::new();
        {
            // Comments inside a string document nothing.
            let comments = std::mem::take(&mut self.context.comments);
            let mut lexer = Lexer::init(self.context);
            lexer.index = range.start;
            loop {
                let tok = lexer.lex();
                if tok.kind == TokenKind::EndOfFile || tok.position.start >= range.end {
                    break;
                }
                tokens.push(tok);
            }
            self.context.comments = comments;
        }
        tokens.push(Token::init(TokenKind::EndOfFile, Position::init(range.end, range.end)));

        if tokens.len() == 1 {
            self.report_error(range, par_err::PAR_EMPTY_INTERPOLATION);
            return Node::create(NodeContent::Bad, range);
        }

        let saved_tokens = std::mem::replace(&mut self.tokens, tokens);
        let saved_index = std::mem::replace(&mut self.index, 0);
        let saved_greater = std::mem::replace(&mut self.pending_greater, 0);

        let expr = self.parse_statement(ParserModifier {
            inner_scope: true,
            ..Default::default()
        });
        self.skip_new_lines();
        if self.get().kind != TokenKind::EndOfFile {
            let pos = self.get().position;
            self.report_error(pos, par_err::PAR_INCORRECT_TOKEN);
        }

        self.tokens = saved_tokens;
        self.index = saved_index;
        self.pending_greater = saved_greater;
        expr
    }
}
