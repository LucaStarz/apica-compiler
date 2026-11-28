use crate::core::lexer::Lexer;
use crate::utils::constants::errors::parser as par_err;
use crate::utils::context::Context;
use crate::utils::decoder;
use crate::utils::diagnostic::{Diagnostic, Severity};
use crate::utils::position::Position;
use crate::utils::token::{Token, TokenKind};
use crate::utils::type_spec::TypeSpec;
use apica_common::bytecodes::{EntrypointBytecode, SpecificationBytecode, TypeBytecode};
use apica_common::values::{TypeValue, Value};
use crate::nodes::calls::_typeof::NodeTypeof;
use crate::nodes::calls::func_call::NodeFunctionCall;
use crate::nodes::calls::package_call::NodePackageCall;
use crate::nodes::calls::var_const_call::NodeVarConstCall;
use crate::nodes::compound::NodeCompound;
use crate::nodes::control_flow::_for::NodeFor;
use crate::nodes::control_flow::_return::NodeReturn;
use crate::nodes::control_flow::_while::NodeWhile;
use crate::nodes::control_flow::if_else::NodeIfElse;
use crate::nodes::control_flow::throw::NodeThrow;
use crate::nodes::control_flow::try_catch::{CatchClause, NodeTryCatch};
use crate::nodes::declarations::data::{NodeData, NodeDataContent};
use crate::nodes::declarations::entrypoint::NodeEntrypoint;
use crate::nodes::declarations::func_decl::{FunctionParam, NodeFunctionDeclaration};
use crate::nodes::declarations::global::NodeGlobalScope;
use crate::nodes::declarations::parameter::NodeParameter;
use crate::nodes::declarations::specs::NodeDataSpecifications;
use crate::nodes::declarations::var_const_decl::NodeVarConstDeclaration;
use crate::nodes::literals::dict_literal::NodeDictLiteral;
use crate::nodes::literals::list_literal::NodeListLiteral;
use crate::nodes::literals::literal::NodeLiteral;
use crate::nodes::node::{Node, NodeContent};
use crate::nodes::operations::binary_op::NodeBinaryOperation;
use crate::nodes::operations::ternary_op::NodeTernaryOperation;
use crate::nodes::operations::unary_op::NodeUnaryOperation;

#[derive(Debug, Clone, Copy, Default)]
struct ParserModifier {
    full_statement: bool,
    function_scope: bool,
    loop_scope: bool,
    global_scope: bool,
    inner_scope: bool,
}

pub struct Parser<'a> {
    pub context: &'a mut Context,
    pub tokens: Vec<Token>,
    pub index: usize,
    pub pending_greater: u8,
}

impl<'a> Parser<'a> {
    pub fn init(context: &'a mut Context) -> Self {
        let mut lexer = Lexer::init(context);
        let mut tokens = Vec::new();
        loop {
            let tok = lexer.lex();
            let is_eof = tok.kind == TokenKind::EndOfFile;
            tokens.push(tok);
            if is_eof {
                break;
            }
        }
        Self {
            context,
            tokens,
            index: 0,
            pending_greater: 0,
        }
    }

    pub fn parse(&mut self) -> NodeCompound {
        let mut nodes = Vec::new();
        let modifier = ParserModifier {
            global_scope: true,
            full_statement: true,
            ..Default::default()
        };

        loop {
            let node = self.parse_statement(modifier);
            let is_eof = matches!(node.content, NodeContent::EndOfFile);
            nodes.push(node);
            if is_eof {
                break;
            }
        }

        NodeCompound { nodes }
    }

    fn parse_statement(&mut self, modifier: ParserModifier) -> Node {
        self.skip_new_lines();
        let current = self.get();

        let result = match current.kind {
            TokenKind::LeftBrace => return self.parse_compound(modifier),
            TokenKind::Entrypoint => return self.parse_entrypoint(modifier),
            TokenKind::Specifications => return self.parse_specifications(modifier),
            TokenKind::Global => return self.parse_global_scope(modifier),
            TokenKind::If => return self.parse_if_statement(modifier),
            TokenKind::While => return self.parse_while_statement(modifier),
            TokenKind::For => return self.parse_for_statement(modifier),
            TokenKind::Var => self.parse_var_const_declaration(false),
            TokenKind::Const => self.parse_var_const_declaration(true),
            TokenKind::Func => return self.parse_function_declaration(modifier),
            TokenKind::Try => return self.parse_try_catch(modifier),
            TokenKind::Throw => return self.parse_throw(modifier),
            _ => self
                .parse_controller(modifier)
                .unwrap_or_else(|| self.parse_binary_unary_expression(0)),
        };

        if modifier.full_statement {
            let mut kind = self.get().kind;
            let pos = self.get().position;
            // A closing `}` also ends a statement, so `{ return a }` fits on one line.
            let ends_block = kind == TokenKind::RightBrace && !modifier.global_scope;
            if kind != TokenKind::SemiColon
                && kind != TokenKind::NewLine
                && kind != TokenKind::EndOfFile
                && !ends_block
            {
                self.report_error(pos, par_err::PAR_NOT_SEPARATED_STATEMENTS);
            }

            while kind == TokenKind::SemiColon || kind == TokenKind::NewLine {
                self.advance();
                kind = self.get().kind;
            }
        }

        result
    }

    fn parse_controller(&mut self, modifier: ParserModifier) -> Option<Node> {
        let current = self.get();
        if current.kind == TokenKind::Return && modifier.function_scope {
            self.advance();
            let next_kind = self.get().kind;
            let expr = if next_kind != TokenKind::NewLine
                && next_kind != TokenKind::SemiColon
                && next_kind != TokenKind::EndOfFile
            {
                Some(Box::new(self.parse_statement(ParserModifier {
                    inner_scope: true,
                    function_scope: modifier.function_scope,
                    loop_scope: modifier.loop_scope,
                    ..Default::default()
                })))
            } else {
                None
            };

            return Some(Node::create(
                NodeContent::Return(NodeReturn { expression: expr }),
                current.position,
            ));
        }

        if modifier.loop_scope {
            if current.kind == TokenKind::Break {
                self.advance();
                return Some(Node::create(NodeContent::Break, current.position));
            } else if current.kind == TokenKind::Continue {
                self.advance();
                return Some(Node::create(NodeContent::Continue, current.position));
            }
        }

        None
    }

    fn parse_binary_unary_expression(&mut self, precedence: u8) -> Node {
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
                    }),
                    pos,
                );
                continue;
            }

            let right = self.parse_binary_unary_expression(binary_precedence);
            let pos = Position::from(start_pos, right.position);
            left = Node::create(
                NodeContent::BinaryOp(NodeBinaryOperation {
                    operator: op_kind,
                    left: Box::new(left),
                    right: Some(Box::new(right)),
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

            _ => {
                self.report_error(
                    current.position,
                    format!("{}: `{:?}`", par_err::PAR_INCORRECT_TOKEN, current.kind),
                );
                Node::create(NodeContent::Bad, current.position)
            }
        }
    }

    fn parse_compound(&mut self, modifier: ParserModifier) -> Node {
        let start_pos = self.get().position;
        self.advance();
        self.skip_new_lines();

        let mut nodes = Vec::new();
        let mut inner_modifier = modifier;
        inner_modifier.full_statement = true;
        inner_modifier.inner_scope = true;
        inner_modifier.global_scope = false;

        let mut current = self.get();
        while current.kind != TokenKind::EndOfFile && current.kind != TokenKind::RightBrace {
            let statement = self.parse_statement(inner_modifier);
            nodes.push(statement);
            self.skip_new_lines();
            current = self.get();
        }

        let position = Position::from(start_pos, current.position);
        self.match_token(TokenKind::RightBrace, par_err::PAR_BRACE_AWAITED);

        Node::create(NodeContent::Compound(NodeCompound { nodes }), position)
    }

    fn parse_entrypoint(&mut self, modifier: ParserModifier) -> Node {
        self.advance();
        self.skip_new_lines();
        let entry_token = self.get();
        self.advance();

        if modifier.inner_scope {
            self.report_error(entry_token.position, par_err::PAR_ENTRYPOINT_OUT_OF_MAIN_SCOPE);
        }

        let entry_name = self
            .context
            .source
            .text_from(entry_token.position)
            .unwrap_or("")
            .to_string();
        let entry_bytecode = match EntrypointBytecode::from_name(&entry_name) {
            Some(eb) => eb,
            None => {
                self.report_error(entry_token.position, par_err::PAR_UNKNOWN_ENTRYPOINT);
                EntrypointBytecode::Init
            }
        };

        self.skip_new_lines();
        let brace_token = self.get();
        if brace_token.kind != TokenKind::LeftBrace {
            self.report_error(brace_token.position, par_err::PAR_ENTRYPOINT_WITHOUT_COMPOUND);
        }

        let mut body_modifier = modifier;
        body_modifier.function_scope = true;
        let body = self.parse_statement(body_modifier);

        Node::create(
            NodeContent::Entrypoint(NodeEntrypoint {
                body: Box::new(body),
                entrypoint: entry_bytecode,
            }),
            entry_token.position,
        )
    }

    fn parse_specifications(&mut self, modifier: ParserModifier) -> Node {
        let specs_pos = self.get().position;
        self.advance();
        self.skip_new_lines();

        self.match_token(TokenKind::LeftBrace, par_err::PAR_SPECS_WITHOUT_COMPOUND);
        self.skip_new_lines();

        let mut specs = Vec::new();
        while let Some(data_spec) = self.parse_specification() {
            specs.push(data_spec);
            if self.get().kind != TokenKind::Comma {
                break;
            }
            self.advance();
            self.skip_new_lines();
        }

        self.skip_new_lines();
        self.match_token(TokenKind::RightBrace, par_err::PAR_UNTERMINATED_SPECS);

        if modifier.inner_scope {
            self.report_error(specs_pos, par_err::PAR_SPECS_OUT_OF_MAIN_SCOPE);
        }

        Node::create(
            NodeContent::Specifications(NodeDataSpecifications { specs }),
            specs_pos,
        )
    }

    fn parse_global_scope(&mut self, modifier: ParserModifier) -> Node {
        let global_pos = self.get().position;
        self.advance();

        let mut inner_modifier = modifier;
        inner_modifier.inner_scope = true;
        let contained = self.parse_statement(inner_modifier);
        Node::create(
            NodeContent::GlobalScope(NodeGlobalScope {
                contained: Box::new(contained),
            }),
            global_pos,
        )
    }

    fn parse_if_statement(&mut self, modifier: ParserModifier) -> Node {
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

    fn parse_while_statement(&mut self, modifier: ParserModifier) -> Node {
        let while_pos = self.get().position;
        self.advance();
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

        let mut body_modifier = modifier;
        body_modifier.inner_scope = true;
        body_modifier.full_statement = true;
        body_modifier.loop_scope = true;

        let body = self.parse_statement(body_modifier);
        Node::create(
            NodeContent::While(NodeWhile {
                condition: Box::new(condition),
                body: Box::new(body),
            }),
            while_pos,
        )
    }

    fn parse_for_statement(&mut self, modifier: ParserModifier) -> Node {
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
            }),
            for_pos,
        )
    }

    fn parse_type(&mut self, invalid_type_err: &str) -> TypeSpec {
        let name_tok = self.get();
        self.advance();
        if name_tok.kind != TokenKind::Identifier {
            self.report_error(name_tok.position, invalid_type_err);
            return TypeSpec {
                name: String::new(),
                is_nullable: true,
                contained: Vec::new(),
            };
        }
        let name = self
            .context
            .source
            .text_from(name_tok.position)
            .unwrap_or("")
            .to_string();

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
        if self.get().kind == TokenKind::Bang {
            self.advance();
            is_nullable = false;
        }

        TypeSpec {
            name,
            is_nullable,
            contained,
        }
    }

    fn parse_var_const_declaration(&mut self, is_const: bool) -> Node {
        self.advance();
        self.skip_new_lines();
        let id_tok = self.get();

        if id_tok.kind != TokenKind::Identifier {
            self.report_error(id_tok.position, par_err::PAR_VAR_CONST_WITHOUT_ID);
        }

        self.advance();
        self.skip_new_lines();

        let value_type = if self.get().kind == TokenKind::Colon {
            self.advance();
            Some(self.parse_type(par_err::PAR_VAR_CONST_INCORRECT_TYPE))
        } else {
            None
        };

        let expression = if self.get().kind == TokenKind::Equals {
            self.advance();
            Some(Box::new(self.parse_statement(ParserModifier {
                inner_scope: true,
                ..Default::default()
            })))
        } else {
            None
        };

        if value_type.is_none() && expression.is_none() {
            self.report_error(id_tok.position, par_err::PAR_VAR_CONST_WITHOUT_ANYTHING);
        }

        let name = self
            .context
            .source
            .text_from(id_tok.position)
            .unwrap_or("")
            .to_string();
        Node::create(
            NodeContent::VarConstDecl(NodeVarConstDeclaration {
                is_const,
                name,
                value_type,
                expression,
                is_used: true,
            }),
            id_tok.position,
        )
    }

    fn parse_function_declaration(&mut self, modifier: ParserModifier) -> Node {
        let keyword_pos = self.get().position;
        self.advance();
        self.skip_new_lines();

        if modifier.inner_scope {
            self.report_error(keyword_pos, par_err::PAR_FUNC_OUT_OF_MAIN_SCOPE);
        }

        let name_tok = self.get();
        let func_pos = name_tok.position;
        self.advance();
        if name_tok.kind != TokenKind::Identifier {
            self.report_error(func_pos, par_err::PAR_FUNC_WITHOUT_ID);
        }
        let name = self
            .context
            .source
            .text_from(func_pos)
            .unwrap_or("")
            .to_string();

        self.match_token(
            TokenKind::LeftParenthesis,
            par_err::PAR_FUNC_WITHOUT_LEFT_PARENTHESIS,
        );

        let mut params = Vec::new();
        while self.get().kind != TokenKind::RightParenthesis
            && self.get().kind != TokenKind::EndOfFile
        {
            self.skip_new_lines();
            if !params.is_empty() {
                self.match_token(TokenKind::Comma, par_err::PAR_COMMA_BETWEEN_PARAMS);
                self.skip_new_lines();
            }

            let p_tok = self.get();
            self.advance();
            if p_tok.kind != TokenKind::Identifier {
                self.report_error(p_tok.position, par_err::PAR_VAR_CONST_WITHOUT_ID);
            }
            let p_name = self
                .context
                .source
                .text_from(p_tok.position)
                .unwrap_or("")
                .to_string();

            if self.get().kind == TokenKind::Less {
                self.advance();
                let inner_type = self.parse_type(par_err::PAR_VAR_CONST_INCORRECT_TYPE);
                self.consume_closing_angle_bracket(par_err::PAR_UNTERMINATED_TYPEOF);

                params.push(FunctionParam {
                    name: p_name,
                    position: p_tok.position,
                    param_type: inner_type,
                    is_variadic: true,
                    default_value: None,
                });
            } else {
                self.match_token(TokenKind::Colon, par_err::PAR_SPEC_WITHOUT_COLON);
                let p_type = self.parse_type(par_err::PAR_VAR_CONST_INCORRECT_TYPE);

                let default_value = if self.get().kind == TokenKind::Equals {
                    self.advance();
                    Some(Box::new(self.parse_statement(ParserModifier {
                        inner_scope: true,
                        ..Default::default()
                    })))
                } else {
                    None
                };

                params.push(FunctionParam {
                    name: p_name,
                    position: p_tok.position,
                    param_type: p_type,
                    is_variadic: false,
                    default_value,
                });
            }
        }

        self.match_token(TokenKind::RightParenthesis, par_err::PAR_PARENTHESIS_AWAITED);
        self.skip_new_lines();

        let return_type = if self.get().kind == TokenKind::Colon {
            self.advance();
            Some(self.parse_type(par_err::PAR_VAR_CONST_INCORRECT_TYPE))
        } else {
            None
        };

        self.skip_new_lines();
        let mut body_modifier = modifier;
        body_modifier.function_scope = true;
        let body = self.parse_compound(body_modifier);

        Node::create(
            NodeContent::FunctionDecl(NodeFunctionDeclaration {
                name,
                params,
                return_type,
                body: Box::new(body),
                func_index: 0,
                is_used: true,
            }),
            func_pos,
        )
    }

    fn parse_try_catch(&mut self, modifier: ParserModifier) -> Node {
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
            }),
            Position::from(start_pos, last_pos),
        )
    }

    fn parse_throw(&mut self, modifier: ParserModifier) -> Node {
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

    fn create_literal_integer(&mut self, position: Position, decode_fn: fn(&str) -> Option<u64>) -> Node {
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

    fn create_literal_decimal(&mut self, position: Position) -> Node {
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

    fn create_character(&mut self, position: Position) -> Node {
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

    fn create_string(&mut self, position: Position) -> Node {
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

    fn create_raw_string(&mut self, position: Position) -> Node {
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

    fn create_boolean(&mut self, position: Position, value: bool) -> Node {
        Node::create(
            NodeContent::Literal(NodeLiteral {
                value: Value::Boolean(Some(value)),
            }),
            position,
        )
    }

    fn parse_list_literal(&mut self, position: Position) -> Node {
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

        let first = self.parse_statement(ParserModifier {
            inner_scope: true,
            ..Default::default()
        });
        self.skip_new_lines();

        // Switch to dictionary literal if `:` follows the first expression
        if self.get().kind == TokenKind::Colon {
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
            let element = self.parse_statement(ParserModifier {
                inner_scope: true,
                ..Default::default()
            });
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
            }),
            pkg_pos,
        )
    }

    fn parse_function_call(&mut self, position: Position) -> Node {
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
                parameters,
                func_index: None,
                compiled_args: None,
                is_error_constructor: false,
            }),
            call_pos,
        )
    }

    fn parse_parameter(&mut self) -> Node {
        let first_pos = self.get().position;
        let name = if self.get_at(1).kind == TokenKind::Colon {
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
            NodeContent::VarConstCall(NodeVarConstCall { name }),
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

    fn parse_specification(&mut self) -> Option<Node> {
        if self.get().kind == TokenKind::RightBrace {
            return None;
        }

        let name_token = self.get();
        self.advance();
        if name_token.kind != TokenKind::Identifier {
            self.report_error(name_token.position, par_err::PAR_SPEC_WITHOUT_ID);
        }

        self.match_token(TokenKind::Colon, par_err::PAR_SPEC_WITHOUT_COLON);
        let spec_name = self
            .context
            .source
            .text_from(name_token.position)
            .unwrap_or("")
            .to_string();
        let Some(spec_bytecode) = SpecificationBytecode::from_source_name(&spec_name) else {
            self.report_error(name_token.position, par_err::PAR_SPEC_UNKNOWN_ID);
            return Some(Node::create(NodeContent::Bad, name_token.position));
        };

        let node = match spec_bytecode {
            SpecificationBytecode::Title
            | SpecificationBytecode::Id
            | SpecificationBytecode::Version => {
                self.specification_data_string(spec_bytecode, &spec_name)
            }
            SpecificationBytecode::LoggerActivation => {
                self.specification_data_bool(spec_bytecode, &spec_name)
            }
            SpecificationBytecode::WindowWidth
            | SpecificationBytecode::WindowHeight
            | SpecificationBytecode::RendererWidth
            | SpecificationBytecode::RendererHeight => {
                self.specification_data_uint(spec_bytecode, &spec_name)
            }
            _ => {
                self.report_error(name_token.position, par_err::PAR_SPEC_UNKNOWN_ID);
                Node::create(NodeContent::Bad, name_token.position)
            }
        };
        Some(node)
    }

    fn specification_data_string(&mut self, bytecode: SpecificationBytecode, name: &str) -> Node {
        let value = self.parse_statement(ParserModifier {
            inner_scope: true,
            ..Default::default()
        });
        if let NodeContent::Literal(NodeLiteral {
                                        value: Value::String(s),
                                    }) = &value.content
        {
            return Node::create(
                NodeContent::Data(NodeData {
                    content: NodeDataContent::String(s.as_deref().unwrap_or("").to_string()),
                    specification: bytecode,
                }),
                value.position,
            );
        }

        self.report_error(
            value.position,
            format!("{}: `{name}`", par_err::PAR_SPEC_STRING_INCORRECT),
        );
        value
    }

    fn specification_data_bool(&mut self, bytecode: SpecificationBytecode, name: &str) -> Node {
        let value = self.parse_statement(ParserModifier {
            inner_scope: true,
            ..Default::default()
        });
        if let NodeContent::Literal(NodeLiteral {
                                        value: Value::Boolean(b),
                                    }) = &value.content
        {
            return Node::create(
                NodeContent::Data(NodeData {
                    content: NodeDataContent::Bool(b.unwrap_or(false)),
                    specification: bytecode,
                }),
                value.position,
            );
        }

        self.report_error(
            value.position,
            format!("{}: `{name}`", par_err::PAR_SPEC_BOOL_INCORRECT),
        );
        value
    }

    fn specification_data_uint(&mut self, bytecode: SpecificationBytecode, name: &str) -> Node {
        let value = self.parse_statement(ParserModifier {
            inner_scope: true,
            ..Default::default()
        });
        if let NodeContent::Literal(NodeLiteral {
                                        value: Value::UnsignedInteger(u),
                                    }) = &value.content
        {
            return Node::create(
                NodeContent::Data(NodeData {
                    content: NodeDataContent::UnsignedInteger(u.unwrap_or(0)),
                    specification: bytecode,
                }),
                value.position,
            );
        }

        self.report_error(
            value.position,
            format!("{}: `{name}`", par_err::PAR_SPEC_UINT_INCORRECT),
        );
        value
    }

    #[inline(always)]
    fn get(&self) -> Token {
        if self.index < self.tokens.len() {
            self.tokens[self.index]
        } else {
            *self.tokens.last().unwrap()
        }
    }

    #[inline(always)]
    fn get_at(&self, offset: usize) -> Token {
        let idx = self.index + offset;
        if idx < self.tokens.len() {
            self.tokens[idx]
        } else {
            *self.tokens.last().unwrap()
        }
    }

    #[inline(always)]
    fn advance(&mut self) {
        if self.index < self.tokens.len() {
            self.index += 1;
        }
    }

    /// End offset of the last consumed token.
    fn previous_end(&self) -> u32 {
        if self.index == 0 {
            return 0;
        }
        self.tokens[(self.index - 1).min(self.tokens.len() - 1)].position.end
    }

    /// Whether `token` names a builtin type (`int`, `list`, …), so it can follow `as` directly.
    fn is_builtin_type_name(&self, token: Token) -> bool {
        token.kind == TokenKind::Identifier
            && self
                .context
                .source
                .text_from(token.position)
                .is_some_and(|name| TypeBytecode::from_name(name).is_some())
    }

    /// Parses `$"text {expr} text"` into a chain of string concatenations.
    /// `{{` and `}}` produce literal braces.
    fn parse_formatted_string(&mut self, position: Position) -> Node {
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

    fn concat(left: Node, right: Node, position: Position) -> Node {
        Node::create(
            NodeContent::BinaryOp(NodeBinaryOperation {
                operator: TokenKind::Plus,
                left: Box::new(left),
                right: Some(Box::new(right)),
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
            let mut lexer = Lexer::init(self.context);
            lexer.index = range.start;
            loop {
                let tok = lexer.lex();
                if tok.kind == TokenKind::EndOfFile || tok.position.start >= range.end {
                    break;
                }
                tokens.push(tok);
            }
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

    fn skip_new_lines(&mut self) {
        while self.get().kind == TokenKind::NewLine {
            self.advance();
        }
    }

    fn report_error(&mut self, position: Position, message: impl Into<String>) {
        self.context.diagnostic_bag.add_diagnostic(Diagnostic {
            severity: Severity::Error,
            message: message.into(),
            position: Some(position),
        });
    }

    fn match_token(&mut self, expected: TokenKind, error_text: &str) {
        let actual = self.get();
        if actual.kind != expected {
            self.report_error(actual.position, error_text);
        } else {
            self.advance();
        }
    }

    fn has_closing_angle_bracket(&self) -> bool {
        self.pending_greater > 0
            || self.get().kind == TokenKind::Greater
            || self.get().kind == TokenKind::RightShift
    }

    fn consume_closing_angle_bracket(&mut self, error_text: &str) {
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

#[cfg(test)]
mod tests {
    use crate::nodes::compound::NodeCompound;
    use super::*;

    fn parse_helper(code: &str) -> (Context, NodeCompound) {
        let mut context = Context::init(code);
        let root = {
            let mut parser = Parser::init(&mut context);
            parser.parse()
        };
        (context, root)
    }

    #[test]
    fn parser_variable_declaration_and_nodes_display() {
        let (ctx, root) = parse_helper("const x: uint = 1 + 2 * 3;\n");
        assert_eq!(ctx.diagnostic_bag.error_count, 0);

        let mut buf = Vec::new();
        root.show("", &mut buf).unwrap();
        let expected = concat!(
        "ROOT\n",
        "  NodeVarConstDeclaration<const: true, name: \"x\", type: uint>\n",
        "    NodeBinaryOperation<op: Plus>\n",
        "      NodeLiteral<value: 1>\n",
        "      NodeBinaryOperation<op: Star>\n",
        "        NodeLiteral<value: 2>\n",
        "        NodeLiteral<value: 3>\n",
        "  NodeEndOfFile\n"
        );
        assert_eq!(String::from_utf8(buf).unwrap(), expected);
    }

    #[test]
    fn parser_nested_generics_and_try_catch() {
        let code = "\
var ptr: reference<uint>
const grid: list<list<int!>> = null
try {
    throw \"boom\"
} catch (e: DivError) {
    APICA::LogError(e)
} finally {
    APICA::LogInfo(\"cleanup\")
}";
        let (ctx, _root) = parse_helper(code);
        assert_eq!(ctx.diagnostic_bag.error_count, 0);
    }

    #[test]
    fn parser_syntax_errors_report_diagnostics() {
        let invalid_snippets = [
            "var x",
            "var 123 = 1",
            "const x: 42 = 1",
            "a = 1 b = 2",
            "{ var x = 1",
            "entry unknown { }",
            "{ entry init { } }",
            "specs { title: 123 }",
            "if true { }",
            "break",
            "return 1",
            "? true : 1",
            "(1 + 2",
            "$\"{\"",
            "$\"a}b\"",
            "$\"{}\"",
            "$\"{1 2}\"",
            "f(1,",
        ];
        for snippet in invalid_snippets {
            let (ctx, _) = parse_helper(snippet);
            assert!(
                ctx.diagnostic_bag.error_count > 0,
                "Expected error on: {snippet}"
            );
        }
    }

    fn show(root: &NodeCompound) -> String {
        let mut buf = Vec::new();
        root.show("", &mut buf).unwrap();
        String::from_utf8(buf).unwrap()
    }

    #[test]
    fn parser_postfix_operators_chain_with_binary_operators() {
        let (ctx, root) = parse_helper("c++ == 0 && d-- > 1\n");
        assert_eq!(ctx.diagnostic_bag.error_count, 0);
        let expected = concat!(
        "ROOT\n",
        "  NodeBinaryOperation<op: AmpersandAmpersand>\n",
        "    NodeBinaryOperation<op: EqualsEquals>\n",
        "      NodeBinaryOperation<op: PlusPlus>\n",
        "        NodeVarConstCall<name: c>\n",
        "      NodeLiteral<value: 0>\n",
        "    NodeBinaryOperation<op: Greater>\n",
        "      NodeBinaryOperation<op: MinusMinus>\n",
        "        NodeVarConstCall<name: d>\n",
        "      NodeLiteral<value: 1>\n",
        "  NodeEndOfFile\n"
        );
        assert_eq!(show(&root), expected);
    }

    #[test]
    fn parser_single_line_blocks() {
        let code = "func f(a: int!): int! { if (a > 0) { return 1 } else { return 2 } }\nentry init { var x = f(1); x += 1 }\n";
        let (ctx, _) = parse_helper(code);
        assert_eq!(ctx.diagnostic_bag.error_count, 0);

        let (ctx, _) = parse_helper("entry init { const a = 1 const b = 2 }\n");
        assert!(ctx.diagnostic_bag.error_count > 0, "missing separator must still be an error");
    }

    #[test]
    fn parser_multiline_call_arguments() {
        let code = "f(\n    1,\n    2,\n)\nAPICA::LogInfo(\n    \"a\",\n    (\n        1 + 2\n    )\n)\n";
        let (ctx, root) = parse_helper(code);
        assert_eq!(ctx.diagnostic_bag.error_count, 0);
        assert!(show(&root).starts_with("ROOT\n  NodeFunctionCall<name: f>\n"));
    }

    #[test]
    fn parser_cast_to_builtin_type_name() {
        let (ctx, root) = parse_helper("x as list<float>! + y\n");
        assert_eq!(ctx.diagnostic_bag.error_count, 0);
        let expected = concat!(
        "ROOT\n",
        "  NodeBinaryOperation<op: Plus>\n",
        "    NodeBinaryOperation<op: As>\n",
        "      NodeVarConstCall<name: x>\n",
        "      NodeTypeof<type: list<float>!>\n",
        "    NodeVarConstCall<name: y>\n",
        "  NodeEndOfFile\n"
        );
        assert_eq!(show(&root), expected);
    }

    #[test]
    fn parser_formatted_string_interpolation() {
        let (ctx, root) = parse_helper("$\"a {x + 1} {{b}}\"\n");
        assert_eq!(ctx.diagnostic_bag.error_count, 0);
        let expected = concat!(
        "ROOT\n",
        "  NodeBinaryOperation<op: Plus>\n",
        "    NodeBinaryOperation<op: Plus>\n",
        "      NodeLiteral<value: a >\n",
        "      NodeBinaryOperation<op: Plus>\n",
        "        NodeVarConstCall<name: x>\n",
        "        NodeLiteral<value: 1>\n",
        "    NodeLiteral<value:  {b}>\n",
        "  NodeEndOfFile\n"
        );
        assert_eq!(show(&root), expected);

        let (ctx, root) = parse_helper("$\"{x}\"\n");
        assert_eq!(ctx.diagnostic_bag.error_count, 0);
        assert!(show(&root).contains("NodeLiteral<value: >\n"));
    }
}