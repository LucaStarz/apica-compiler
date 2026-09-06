use crate::core::context::compiler_context::CompilerContext;
use crate::core::lexer::Lexer;
use crate::nodes::compound::NodeCompound;
use crate::nodes::control_flow::break_::NodeBreak;
use crate::nodes::control_flow::continue_::NodeContinue;
use crate::nodes::control_flow::for_::NodeFor;
use crate::nodes::control_flow::if_else::NodeIfElse;
use crate::nodes::control_flow::return_::NodeReturn;
use crate::nodes::control_flow::while_::NodeWhile;
use crate::nodes::data::{NodeData, NodeDataContent};
use crate::nodes::entry::NodeEntrypoint;
use crate::nodes::func_call::NodeFunctionCall;
use crate::nodes::global::NodeGlobalScope;
use crate::nodes::literal::NodeLiteral;
use crate::nodes::node::{Node, NodeContent};
use crate::nodes::operations::binary::NodeBinaryOperation;
use crate::nodes::operations::ternary::NodeTernaryOperation;
use crate::nodes::operations::unary::NodeUnaryOperation;
use crate::nodes::package_call::NodePackageCall;
use crate::nodes::parameter::NodeParameter;
use crate::nodes::specials::bad::NodeBad;
use crate::nodes::specials::eof::NodeEndOfFile;
use crate::nodes::specs::NodeDataSpecifications;
use crate::nodes::typeof_::NodeTypeof;
use crate::nodes::var_const_call::NodeVarConstCall;
use crate::nodes::var_const_decl::NodeVarConstDeclaration;
use crate::utils::constants::errors;
use crate::utils::decoder::{decode_big_binary, decode_big_decimal, decode_big_hexadecimal, decode_big_integer, decode_big_octal, decode_binary, decode_character, decode_decimal, decode_hexadecimal, decode_integer, decode_octal, decode_string};
use crate::utils::diag::{Diagnostic, DiagnosticKind};
use crate::utils::position::Position;
use crate::utils::token::{Token, TokenKind};
use apica_common::bytecodes::entrypoint::ApicaEntrypointBytecode;
use apica_common::bytecodes::specification::ApicaSpecificationBytecode;
use apica_common::values::bool::ValueBool;
use apica_common::values::char::ValueChar;
use apica_common::values::f32::ValueF32;
use apica_common::values::f64::ValueF64;
use apica_common::values::null::ValueNull;
use apica_common::values::string::ValueString;
use apica_common::values::u32::ValueU32;
use apica_common::values::u64::ValueU64;
use apica_common::values::value::Value;
use bitflags::bitflags;

bitflags! {
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    struct ParserModifier : u8 {
        const NONE =            0b0000_0000;
        const FULL_STATEMENT =  0b0000_0001;
        const FUNCTION_SCOPE =  0b0000_0010;
        const LOOP_SCOPE =      0b0000_0100;
        const GLOBAL_SCOPE =    0b0000_1000;
        const INNER_SCOPE =     0b0001_0000;
    }
}

pub struct Parser<'a> {
    context: &'a mut CompilerContext,
    tokens: Vec<Token>,
    index: usize,
}

impl<'a> Parser<'a> {
    pub fn new(context: &'a mut CompilerContext) -> Parser<'a> {
        let mut lexer = Lexer::new(context);
        let mut tokens = Vec::new();
        let mut tok = lexer.lex();
        while *tok.kind() != TokenKind::EndOfFile {
            tokens.push(tok);
            tok = lexer.lex();
        }

        tokens.push(tok);
        Parser { context, tokens, index: 0 }
    }

    pub fn parse(&mut self) -> NodeCompound {
        let mut nodes = Vec::new();
        let modifier = ParserModifier::GLOBAL_SCOPE | ParserModifier::FULL_STATEMENT;
        loop {
            let node = self.parse_statement(modifier);
            if matches!(node.content(), NodeContent::EndOfFile(_)) {
                nodes.push(node);
                break;
            } else {
                nodes.push(node);
            }
        }

        NodeCompound::new(nodes)
    }

    fn skip_new_lines(&mut self) {
        let mut actual = self.get();
        while *actual.kind() == TokenKind::NewLine {
            self.advance();
            actual = self.get();
        }
    }

    fn get(&self) -> &Token {
        if self.index < self.tokens.len() {
            &self.tokens[self.index]
        } else {
            self.tokens.last().unwrap()
        }
    }

    fn get_at(&self, offset: usize) -> &Token {
        let index = self.index + offset;
        if index >= self.tokens.len() {
            self.tokens.last().unwrap()
        } else {
            &self.tokens[index]
        }
    }

    fn advance(&mut self) {
        if self.index < self.tokens.len() {
            self.index += 1;
        }
    }

    fn match_token(&mut self, expected: TokenKind, error_text: &str) {
        let actual = self.get();
        if *actual.kind() != expected {
            self.context.diagnostic_bag.add(Diagnostic::with_position(
                DiagnosticKind::Error,
                String::from(error_text),
                Position::copy(actual.position()),
            ));
        } else {
            self.advance();
        }
    }

    fn parse_statement(&mut self, modifier: ParserModifier) -> Node {
        self.skip_new_lines();
        let current_kind = self.get().kind();

        let result = match *current_kind {
            TokenKind::LeftBrace => return self.parse_compound(modifier),
            TokenKind::Entrypoint => return self.parse_entrypoint(modifier),
            TokenKind::Specifications => return self.parse_specifications(modifier),
            TokenKind::Var => self.parse_var_const_declaration(false),
            TokenKind::Const => self.parse_var_const_declaration(true),
            TokenKind::Global => return self.parse_global_scope(modifier),
            TokenKind::If => return self.parse_if_statement(modifier),
            TokenKind::While => return self.parse_while_statement(modifier),
            TokenKind::For => return self.parse_for_statement(modifier),

            _ => match self.parse_controller(modifier) {
                Some(node) => node,
                None => self.parse_binary_unary_expression(0),
            },
        };

        if modifier.contains(ParserModifier::FULL_STATEMENT) {
            let mut kind = self.get().kind().clone();
            let position = Position::copy(self.get().position());

            if kind != TokenKind::SemiColon && kind != TokenKind::NewLine && kind != TokenKind::EndOfFile {
                self.context.diagnostic_bag.add(Diagnostic::with_position(
                    DiagnosticKind::Error,
                    errors::PAR_ERROR_NOT_SEPARATED_STATEMENTS.into(),
                    position,
                ));
            }

            while kind == TokenKind::SemiColon || kind == TokenKind::NewLine {
                self.advance();
                kind = self.get().kind().clone();
            }
        }

        result
    }

    fn parse_controller(&mut self, modifier: ParserModifier) -> Option<Node> {
        let current_kind = self.get().kind().clone();
        let current_position = Position::copy(self.get().position());

        if current_kind == TokenKind::Return && modifier.contains(ParserModifier::FUNCTION_SCOPE) {
            self.advance();
            let next_kind = self.get().kind().clone();
            let expression = if next_kind != TokenKind::NewLine && next_kind != TokenKind::SemiColon && next_kind != TokenKind::EndOfFile {
                let mut new_modifier = modifier | ParserModifier::INNER_SCOPE;
                new_modifier.remove(ParserModifier::GLOBAL_SCOPE);
                Some(Box::new(self.parse_statement(new_modifier)))
            } else {
                None
            };

            return Some(Node::new(
                NodeContent::Return(NodeReturn::new(expression)),
                current_position,
            ));
        }

        if modifier.contains(ParserModifier::LOOP_SCOPE) {
            return if current_kind == TokenKind::Break {
                self.advance();
                Some(Node::new(
                    NodeContent::Break(NodeBreak::new()),
                    current_position,
                ))
            } else if current_kind == TokenKind::Continue {
                self.advance();
                Some(Node::new(
                    NodeContent::Continue(NodeContinue::new()),
                    current_position,
                ))
            } else { None };
        }

        None
    }

    fn parse_compound(&mut self, modifier: ParserModifier) -> Node {
        let start_position = Position::copy(self.get().position());
        self.advance();
        self.skip_new_lines();
        let mut nodes = Vec::new();

        let mut new_modifier = modifier | ParserModifier::FULL_STATEMENT | ParserModifier::INNER_SCOPE;
        new_modifier.remove(ParserModifier::GLOBAL_SCOPE);

        let mut current = self.get();
        while *current.kind() != TokenKind::EndOfFile && *current.kind() != TokenKind::RightBrace {
            nodes.push(self.parse_statement(new_modifier));
            self.skip_new_lines();

            current = self.get();
        }

        let position = Position::from(&start_position, current.position());
        self.match_token(TokenKind::RightBrace, errors::PAR_ERROR_BRACE_AWAITED);
        Node::new(NodeContent::Compound(NodeCompound::new(nodes)), position)
    }

    fn parse_entrypoint(&mut self, modifier: ParserModifier) -> Node {
        self.advance();
        self.skip_new_lines();
        let entry_position = Position::copy(self.get().position());
        self.advance();

        if modifier.contains(ParserModifier::INNER_SCOPE) {
            self.context.diagnostic_bag.add(Diagnostic::with_position(
                DiagnosticKind::Error,
                errors::PAR_ERROR_ENTRYPOINT_OUT_OF_MAIN_SCOPE.into(),
                Position::copy(&entry_position),
            ))
        }

        let entry_bytecode = match self.context.source.text_from(&entry_position).unwrap_or("") {
            "init" => Some(ApicaEntrypointBytecode::Init),
            "update" => Some(ApicaEntrypointBytecode::Update),
            "quit" => Some(ApicaEntrypointBytecode::Quit),
            _ => None,
        };

        if entry_bytecode.is_none() {
            self.context.diagnostic_bag.add(Diagnostic::with_position(
                DiagnosticKind::Error,
                errors::PAR_ERROR_UNKNOWN_ENTRYPOINT.into(),
                Position::copy(&entry_position),
            ));
        }

        self.skip_new_lines();
        let brace_token = self.get();
        if *brace_token.kind() != TokenKind::LeftBrace {
            self.context.diagnostic_bag.add(Diagnostic::with_position(
                DiagnosticKind::Error,
                errors::PAR_ERROR_ENTRYPOINT_WITHOUT_COMPOUND.into(),
                Position::copy(brace_token.position()),
            ));
        }

        let body = self.parse_compound(modifier);
        Node::new(
            NodeContent::Entrypoint(NodeEntrypoint::new(Box::new(body), entry_bytecode.unwrap())),
            entry_position,
        )
    }

    fn parse_specifications(&mut self, modifier: ParserModifier) -> Node {
        let specs_position = Position::copy(self.get().position());
        self.advance();
        self.skip_new_lines();

        self.match_token(TokenKind::LeftBrace, errors::PAR_ERROR_SPECS_WITHOUT_COMPOUND);
        self.skip_new_lines();

        let mut specs = Vec::new();
        loop {
            let data_spec = self.parse_specification();
            if !data_spec.is_some() {
                break;
            }

            specs.push(data_spec.unwrap());
            if *self.get().kind() != TokenKind::Comma {
                break;
            }

            self.advance();
            self.skip_new_lines();
        }

        self.skip_new_lines();
        self.match_token(TokenKind::RightBrace, errors::PAR_ERROR_UNTERMINATED_SPECS);
        if modifier.contains(ParserModifier::INNER_SCOPE) {
            self.context.diagnostic_bag.add(Diagnostic::with_position(
                DiagnosticKind::Error,
                errors::PAR_ERROR_SPECS_OUT_OF_MAIN_SCOPE.into(),
                Position::copy(&specs_position),
            ));
        }

        Node::new(
            NodeContent::Specs(NodeDataSpecifications::new(specs)),
            specs_position,
        )
    }

    fn parse_specification(&mut self) -> Option<Node> {
        if *self.get().kind() == TokenKind::RightBrace {
            return None;
        }

        let spec_name_position = Position::copy(self.get().position());
        let spec_name_kind = self.get().kind().clone();
        self.advance();
        if spec_name_kind != TokenKind::Identifier {
            self.context.diagnostic_bag.add(Diagnostic::with_position(
                DiagnosticKind::Error,
                errors::PAR_ERROR_SPEC_WITHOUT_ID.into(),
                Position::copy(&spec_name_position),
            ));
        }

        self.match_token(TokenKind::Colon, errors::PAR_ERROR_SPEC_WITHOUT_COLON);
        let spec_name = self.context.source.text_from(&spec_name_position).unwrap_or("").to_string();
        let spec_bytecode = self.context.specifications.get(spec_name.as_str());
        Some(match spec_bytecode {
            Some(spec) => {
                match spec {
                    ApicaSpecificationBytecode::Title => self.specification_data_string(*spec, spec_name),
                    ApicaSpecificationBytecode::Id => self.specification_data_string(*spec, spec_name),
                    ApicaSpecificationBytecode::Version => self.specification_data_string(*spec, spec_name),

                    ApicaSpecificationBytecode::LoggerActivation => self.specification_data_bool(*spec, spec_name),

                    ApicaSpecificationBytecode::WindowWidth => self.specification_data_u32(*spec, spec_name),
                    ApicaSpecificationBytecode::WindowHeight => self.specification_data_u32(*spec, spec_name),

                    _ => {
                        self.context.diagnostic_bag.add(Diagnostic::with_position(
                            DiagnosticKind::Error,
                            errors::PAR_ERROR_SPEC_UNKNOWN_ID.into(),
                            Position::copy(&spec_name_position),
                        ));

                        Node::new(
                            NodeContent::Bad(NodeBad::new()),
                            spec_name_position,
                        )
                    }
                }
            },

            None => {
                self.context.diagnostic_bag.add(Diagnostic::with_position(
                    DiagnosticKind::Error,
                    errors::PAR_ERROR_SPEC_UNKNOWN_ID.into(),
                    Position::copy(&spec_name_position),
                ));

                Node::new(
                    NodeContent::Bad(NodeBad::new()),
                    spec_name_position,
                )
            }
        })
    }

    fn parse_var_const_declaration(&mut self, is_const: bool) -> Node {
        self.advance();
        self.skip_new_lines();
        let identifier_position = Position::copy(self.get().position());
        let identifier_kind = self.get().kind().clone();

        if identifier_kind != TokenKind::Identifier {
            self.context.diagnostic_bag.add(Diagnostic::with_position(
                DiagnosticKind::Error,
                errors::PAR_ERROR_VAR_CONST_WITHOUT_ID.into(),
                Position::copy(&identifier_position),
            ));
        }

        self.advance();
        self.skip_new_lines();

        let value_type = match self.get().kind() {
            TokenKind::Colon => Some({
                self.advance();
                let value_position = Position::copy(self.get().position());
                let value_kind = self.get().kind().clone();
                self.advance();

                if value_kind != TokenKind::Identifier {
                    self.context.diagnostic_bag.add(Diagnostic::with_position(
                        DiagnosticKind::Error,
                        errors::PAR_ERROR_VAR_CONST_INCORRECT_TYPE.into(),
                        Position::copy(&value_position),
                    ))
                }

                self.context.source.text_from(&value_position).unwrap_or("").to_string()
            }),

            _ => None,
        };

        self.skip_new_lines();
        let expression = match self.get().kind() {
            TokenKind::Equals => Some(Box::new({
                self.advance();
                self.parse_statement(ParserModifier::INNER_SCOPE)
            })),

            _ => None,
        };

        if value_type.is_none() && expression.is_none() {
            self.context.diagnostic_bag.add(Diagnostic::with_position(
                DiagnosticKind::Error,
                errors::PAR_ERROR_VAR_CONST_WITHOUT_ANYTHING.into(),
                Position::copy(&identifier_position),
            ));
        }

        let name = self.context.source.text_from(&identifier_position).unwrap_or("").to_string();
        Node::new(
            NodeContent::VarConstDecl(Box::new(NodeVarConstDeclaration::new(
                name, is_const, value_type, expression
            ))),
            identifier_position,
        )
    }

    fn parse_global_scope(&mut self, modifier: ParserModifier) -> Node {
        let global_position = Position::copy(self.get().position());
        self.advance();

        let contained = self.parse_statement(modifier | ParserModifier::INNER_SCOPE);
        Node::new(
            NodeContent::GlobalScope(NodeGlobalScope::new(Box::new(contained))),
            global_position,
        )
    }

    fn parse_if_statement(&mut self, modifier: ParserModifier) -> Node {
        let if_position = Position::copy(self.get().position());
        self.advance();
        self.skip_new_lines();
        self.match_token(TokenKind::LeftParenthesis, errors::PAR_ERROR_IF_WITHOUT_LEFT_PARENTHESIS);

        self.skip_new_lines();
        let condition = self.parse_statement(ParserModifier::INNER_SCOPE);
        self.skip_new_lines();

        self.match_token(TokenKind::RightParenthesis, errors::PAR_ERROR_UNTERMINATED_IF_CONDITION);

        let new_modifier = modifier | ParserModifier::INNER_SCOPE | ParserModifier::FULL_STATEMENT;
        let if_body = self.parse_statement(new_modifier);
        self.skip_new_lines();

        let else_body = match self.get().kind() {
            TokenKind::Else => Some(Box::new({
                self.advance();
                self.parse_statement(new_modifier)
            })),

            _ => None,
        };

        Node::new(
            NodeContent::IfElse(NodeIfElse::new(
                Box::new(condition), Box::new(if_body), else_body,
            )),
            if_position,
        )
    }

    fn parse_while_statement(&mut self, modifier: ParserModifier) -> Node {
        let while_position = Position::copy(self.get().position());
        self.advance();
        self.skip_new_lines();
        self.match_token(TokenKind::LeftParenthesis, errors::PAR_ERROR_WHILE_WITHOUT_LEFT_PARENTHESIS);

        self.skip_new_lines();
        let condition = self.parse_statement(ParserModifier::INNER_SCOPE);
        self.skip_new_lines();

        self.match_token(TokenKind::RightParenthesis, errors::PAR_ERROR_UNTERMINATED_WHILE_CONDITION);

        let body = self.parse_statement(modifier | ParserModifier::INNER_SCOPE | ParserModifier::FULL_STATEMENT | ParserModifier::LOOP_SCOPE);
        Node::new(
            NodeContent::While(NodeWhile::new(Box::new(condition), Box::new(body))),
            while_position,
        )
    }

    fn parse_for_statement(&mut self, modifier: ParserModifier) -> Node {
        let for_position = Position::copy(self.get().position());
        self.advance();
        self.skip_new_lines();
        self.match_token(TokenKind::LeftParenthesis, errors::PAR_ERROR_FOR_WITHOUT_LEFT_PARENTHESIS);

        self.skip_new_lines();
        let init = match self.get().kind() {
            TokenKind::SemiColon => {
                self.advance();
                None
            },

            _ => Some(Box::new(self.parse_statement(ParserModifier::FULL_STATEMENT))),
        };

        self.skip_new_lines();
        let condition = self.parse_statement(ParserModifier::FULL_STATEMENT);
        self.skip_new_lines();

        let end = match self.get().kind() {
            TokenKind::RightParenthesis => None,

            _ => Some(Box::new({
                let result = self.parse_statement(ParserModifier::INNER_SCOPE);
                self.skip_new_lines();
                result
            })),
        };

        self.skip_new_lines();
        self.match_token(TokenKind::RightParenthesis, errors::PAR_ERROR_UNTERMINATED_FOR);
        let body = self.parse_statement(modifier | ParserModifier::INNER_SCOPE | ParserModifier::FULL_STATEMENT | ParserModifier::LOOP_SCOPE);
        Node::new(
            NodeContent::For(Box::new(NodeFor::new(init, Box::new(condition), end, Box::new(body)))),
            for_position,
        )
    }

    fn parse_binary_unary_expression(&mut self, precedence: u8) -> Node {
        self.skip_new_lines();
        let unary_precedence = self.get().kind().unary_precedence();
        let start_position = Position::copy(self.get().position());

        let mut left = if unary_precedence != 0 && unary_precedence >= precedence {
            let current_kind = self.get().kind().clone();
            self.advance();

            let operand = self.parse_binary_unary_expression(unary_precedence);
            let position = Position::from(&start_position, operand.position());

            Node::new(
                NodeContent::UnaryOp(NodeUnaryOperation::new(current_kind, Box::new(operand))),
                position,
            )
        } else {
            self.parse_primary_expression()
        };

        loop {
            let current_kind = self.get().kind().clone();
            let binary_precedence = current_kind.binary_precedence();
            if binary_precedence == 0 || binary_precedence <= precedence {
                break;
            }

            self.advance();
            if current_kind == TokenKind::PlusPlus || current_kind == TokenKind::MinusMinus {
                let position = Position::from(&start_position, left.position());
                return Node::new(
                    NodeContent::BinaryOp(Box::new(NodeBinaryOperation::new(current_kind, Box::new(left), None))),
                    position,
                );
            }

            let right = self.parse_binary_unary_expression(binary_precedence);
            let position = Position::from(&start_position, right.position());

            left = Node::new(
                NodeContent::BinaryOp(Box::new(NodeBinaryOperation::new(current_kind, Box::new(left), Some(Box::new(right))))),
                position,
            );
        }

        left
    }

    fn parse_primary_expression(&mut self) -> Node {
        let current_position = Position::copy(self.get().position());
        let current_kind = self.get().kind().clone();
        self.advance();

        match current_kind {
            TokenKind::EndOfFile => Node::new(
                NodeContent::EndOfFile(NodeEndOfFile::new()),
                current_position,
            ),

            TokenKind::Bad => Node::new(
                NodeContent::Bad(NodeBad::new()),
                current_position,
            ),

            TokenKind::Null => Node::new(
                NodeContent::Literal(NodeLiteral::new(Value::Null(ValueNull::new()))),
                current_position,
            ),

            TokenKind::False => Node::new(
                NodeContent::Literal(NodeLiteral::new(Value::Bool(ValueBool::with_value(false)))),
                current_position,
            ),

            TokenKind::True => Node::new(
                NodeContent::Literal(NodeLiteral::new(Value::Bool(ValueBool::with_value(true)))),
                current_position,
            ),

            TokenKind::Integer => self.create_integer(current_position),
            TokenKind::Binary => self.create_binary(current_position),
            TokenKind::Octal => self.create_octal(current_position),
            TokenKind::Hexadecimal => self.create_hexadecimal(current_position),
            TokenKind::BigInteger => self.create_big_integer(current_position),
            TokenKind::BigBinary => self.create_big_binary(current_position),
            TokenKind::BigOctal => self.create_big_octal(current_position),
            TokenKind::BigHexadecimal => self.create_big_hexadecimal(current_position),
            TokenKind::Decimal => self.create_decimal(current_position),
            TokenKind::BigDecimal => self.create_big_decimal(current_position),
            TokenKind::Character => self.create_character(current_position),
            TokenKind::String => self.create_string(current_position),
            TokenKind::RawString => self.create_raw_string(current_position),

            TokenKind::LeftParenthesis => {
                let expression = self.parse_statement(ParserModifier::INNER_SCOPE);
                self.match_token(TokenKind::RightParenthesis, errors::PAR_ERROR_PARENTHESIS_AWAITED);
                expression
            },

            TokenKind::Question => self.parse_ternary_expression(current_position),

            TokenKind::Identifier => match self.get().kind() {
                TokenKind::DoubleColon => self.parse_package_call(current_position),
                TokenKind::LeftParenthesis => self.parse_function_call(current_position),
                _ => self.parse_var_const_call(current_position),
            },

            TokenKind::Typeof => self.parse_typeof(current_position),

            _ => {
                self.context.diagnostic_bag.add(Diagnostic::with_position(
                    DiagnosticKind::Error,
                    format!("{}: `{:?}`", errors::PAR_ERROR_INCORRECT_TOKEN, current_kind),
                    Position::copy(&current_position),
                ));
                Node::new(
                    NodeContent::Bad(NodeBad::new()),
                    current_position,
                )
            }
        }
    }

    fn parse_ternary_expression(&mut self, question_position: Position) -> Node {
        let condition = self.parse_statement(ParserModifier::INNER_SCOPE);
        self.skip_new_lines();
        self.match_token(TokenKind::Colon, errors::PAR_ERROR_TERNARY_SEPARATOR_CONDITION_TRUE_EXPRESSION);

        let true_expression = self.parse_statement(ParserModifier::INNER_SCOPE);
        self.skip_new_lines();
        self.match_token(TokenKind::Colon, errors::PAR_ERROR_TERNARY_SEPARATOR_TRUE_FALSE_EXPRESSION);

        let false_expression = self.parse_statement(ParserModifier::INNER_SCOPE);
        let position = Position::from(&question_position, false_expression.position());
        Node::new(
            NodeContent::TernaryOp(NodeTernaryOperation::new(
                Box::new(condition), Box::new(true_expression), Box::new(false_expression),
            )),
            position,
        )
    }

    fn parse_package_call(&mut self, position: Position) -> Node {
        self.advance();
        let next = self.parse_statement(ParserModifier::INNER_SCOPE);
        if !matches!(next.content(), NodeContent::VarConstCall(_)) && !matches!(next.content(), NodeContent::FunctionCall(_)) {
            self.context.diagnostic_bag.add(Diagnostic::with_position(
                DiagnosticKind::Error,
                errors::PAR_ERROR_PACKAGE_CALL.into(),
                Position::copy(&next.position()),
            ))
        }

        let package_position = Position::from(&position, next.position());
        Node::new(
            NodeContent::PackageCall(Box::new(NodePackageCall::new(
                self.context.source.text_from(&position).unwrap_or("").into(),
                Box::new(next)))
            ),
            package_position,
        )
    }

    fn parse_function_call(&mut self, position: Position) -> Node {
        self.advance();
        let mut parameters = Vec::new();
        loop {
            let actual_kind = self.get().kind();
            if *actual_kind == TokenKind::RightParenthesis || *actual_kind == TokenKind::EndOfFile {
                break;
            }

            if !parameters.is_empty() {
                self.match_token(TokenKind::Comma, errors::PAR_ERROR_COMMA_BETWEEN_PARAMS);
            }

            parameters.push(self.parse_parameter());
        }

        let function_call_position = Position::from(&position, self.get().position());
        self.match_token(TokenKind::RightParenthesis, errors::PAR_ERROR_UNTERMINATED_FUNCTION_CALL);

        Node::new(
            NodeContent::FunctionCall(Box::new(NodeFunctionCall::new(
                self.context.source.text_from(&position).unwrap_or("").into(),
                parameters,
            ))),
            function_call_position,
        )
    }

    fn parse_parameter(&mut self) -> Node {
        let first_position = Position::copy(self.get().position());
        let name: Option<String> = match self.get_at(1).kind() {
            TokenKind::Colon => {
                self.advance();
                self.advance();
                Some(self.context.source.text_from(&first_position).unwrap_or("").to_string())
            },
            _ => None,
        };

        let expression = self.parse_statement(ParserModifier::INNER_SCOPE);
        let position = Position::from(&first_position, expression.position());

        Node::new(
            NodeContent::Parameter(Box::new(NodeParameter::new(
                Box::new(expression), name
            ))),
            position,
        )
    }

    fn parse_var_const_call(&mut self, position: Position) -> Node {
        Node::new(
            NodeContent::VarConstCall(Box::new(NodeVarConstCall::new(
                self.context.source.text_from(&position).unwrap_or("").into()
            ))),
            position,
        )
    }

    fn parse_typeof(&mut self, position: Position) -> Node {
        self.match_token(TokenKind::Less, errors::PAR_ERROR_TYPEOF_WITHOUT_LESS_CHARACTER);

        let type_kind = self.get().kind().clone();
        let type_position = Position::copy(self.get().position());
        self.advance();

        if type_kind != TokenKind::Identifier {
            self.context.diagnostic_bag.add(Diagnostic::with_position(
                DiagnosticKind::Error,
                errors::PAR_ERROR_TYPEOF_INCORRECT_TYPE.into(),
                Position::copy(&type_position),
            ));
        }

        let typeof_position = Position::from(&position, self.get().position());
        self.match_token(TokenKind::Greater, errors::PAR_ERROR_UNTERMINATED_TYPEOF);

        Node::new(
            NodeContent::Typeof(Box::new(NodeTypeof::new(
                self.context.source.text_from(&type_position).unwrap_or("").into(),
            ))),
            typeof_position,
        )
    }

    fn create_integer(&mut self, position: Position) -> Node {
        let text = self.context.source.text_from(&position).unwrap_or("");
        let integer = decode_integer(text);
        Node::new(
            NodeContent::Literal(NodeLiteral::new(Value::U32(ValueU32::with_value(integer)))),
            position,
        )
    }

    fn create_binary(&mut self, position: Position) -> Node {
        let text = self.context.source.text_from(&position).unwrap_or("");
        let binary = decode_binary(text);
        Node::new(
            NodeContent::Literal(NodeLiteral::new(Value::U32(ValueU32::with_value(binary)))),
            position,
        )
    }

    fn create_octal(&mut self, position: Position) -> Node {
        let text = self.context.source.text_from(&position).unwrap_or("");
        let octal = decode_octal(text);
        Node::new(
            NodeContent::Literal(NodeLiteral::new(Value::U32(ValueU32::with_value(octal)))),
            position,
        )
    }

    fn create_hexadecimal(&mut self, position: Position) -> Node {
        let text = self.context.source.text_from(&position).unwrap_or("");
        let hexadecimal = decode_hexadecimal(text);
        Node::new(
            NodeContent::Literal(NodeLiteral::new(Value::U32(ValueU32::with_value(hexadecimal)))),
            position,
        )
    }

    fn create_big_integer(&mut self, position: Position) -> Node {
        let text = self.context.source.text_from(&position).unwrap_or("");
        let big_integer = decode_big_integer(text);
        Node::new(
            NodeContent::Literal(NodeLiteral::new(Value::U64(ValueU64::with_value(big_integer)))),
            position,
        )
    }

    fn create_big_binary(&mut self, position: Position) -> Node {
        let text = self.context.source.text_from(&position).unwrap_or("");
        let big_binary = decode_big_binary(text);
        Node::new(
            NodeContent::Literal(NodeLiteral::new(Value::U64(ValueU64::with_value(big_binary)))),
            position,
        )
    }

    fn create_big_octal(&mut self, position: Position) -> Node {
        let text = self.context.source.text_from(&position).unwrap_or("");
        let big_octal = decode_big_octal(text);
        Node::new(
            NodeContent::Literal(NodeLiteral::new(Value::U64(ValueU64::with_value(big_octal)))),
            position,
        )
    }

    fn create_big_hexadecimal(&mut self, position: Position) -> Node {
        let text = self.context.source.text_from(&position).unwrap_or("");
        let big_hexadecimal = decode_big_hexadecimal(text);
        Node::new(
            NodeContent::Literal(NodeLiteral::new(Value::U64(ValueU64::with_value(big_hexadecimal)))),
            position,
        )
    }
    
    fn create_decimal(&mut self, position: Position) -> Node {
        let text = self.context.source.text_from(&position).unwrap_or("");
        let decimal = decode_decimal(text);
        Node::new(
            NodeContent::Literal(NodeLiteral::new(Value::F32(ValueF32::with_value(decimal)))),
            position,
        )
    }
    
    fn create_big_decimal(&mut self, position: Position) -> Node {
        let text = self.context.source.text_from(&position).unwrap_or("");
        let big_decimal = decode_big_decimal(text);
        Node::new(
            NodeContent::Literal(NodeLiteral::new(Value::F64(ValueF64::with_value(big_decimal)))),
            position,
        )
    }

    fn create_character(&mut self, position: Position) -> Node {
        let text = self.context.source.text_from(&position).unwrap_or("");
        let character = decode_character(text);
        Node::new(
            NodeContent::Literal(NodeLiteral::new(Value::Char(ValueChar::with_value(character)))),
            position,
        )
    }

    fn create_string(&mut self, position: Position) -> Node {
        let text = self.context.source.text_from(&position).unwrap_or("");
        let string = decode_string(text);
        Node::new(
            NodeContent::Literal(NodeLiteral::new(Value::String(ValueString::with_value(string)))),
            position,
        )
    }

    fn create_raw_string(&mut self, position: Position) -> Node {
        let raw_position = Position::with_coords(
            position.ascii_start() + 1,
            position.ascii_length() - 1,
            position.utf8_start() + 1,
            position.utf8_length() - 1,
        );

        let text = self.context.source.text_from(&raw_position).unwrap_or("");
        Node::new(
            NodeContent::Literal(NodeLiteral::new(Value::String(ValueString::with_value(text.into())))),
            position,
        )
    }

    fn specification_data_string(&mut self, bytecode: ApicaSpecificationBytecode, name: String) -> Node {
        let value = self.parse_statement(ParserModifier::INNER_SCOPE);
        if let NodeContent::Literal(literal) = value.content() && let Value::String(string) = literal.value() {
            Node::new(
                NodeContent::Data(NodeData::new(
                    NodeDataContent::String(string.value().unwrap_or("").into()),
                    bytecode,
                )),
                Position::copy(value.position()),
            )
        } else {
            self.context.diagnostic_bag.add(Diagnostic::with_position(
                DiagnosticKind::Error,
                format!("{}: `{}`", errors::PAR_ERROR_SPEC_STRING_INCORRECT, name),
                Position::copy(value.position()),
            ));

            value
        }
    }

    fn specification_data_bool(&mut self, bytecode: ApicaSpecificationBytecode, name: String) -> Node {
        let value = self.parse_statement(ParserModifier::INNER_SCOPE);
        if let NodeContent::Literal(literal) = value.content() && let Value::Bool(boolean) = literal.value() {
            Node::new(
                NodeContent::Data(NodeData::new(
                    NodeDataContent::Bool(boolean.value().unwrap_or(false)),
                    bytecode,
                )),
                Position::copy(value.position()),
            )
        } else {
            self.context.diagnostic_bag.add(Diagnostic::with_position(
                DiagnosticKind::Error,
                format!("{}: `{}`", errors::PAR_ERROR_SPEC_BOOL_INCORRECT, name),
                Position::copy(value.position()),
            ));

            value
        }
    }

    fn specification_data_u32(&mut self, bytecode: ApicaSpecificationBytecode, name: String) -> Node {
        let value = self.parse_statement(ParserModifier::INNER_SCOPE);
        if let NodeContent::Literal(literal) = value.content() && let Value::U32(integer) = literal.value() {
            Node::new(
                NodeContent::Data(NodeData::new(
                    NodeDataContent::U32(integer.value().unwrap_or(0)),
                    bytecode,
                )),
                Position::copy(value.position()),
            )
        } else {
            self.context.diagnostic_bag.add(Diagnostic::with_position(
                DiagnosticKind::Error,
                format!("{}: `{}`", errors::PAR_ERROR_SPEC_U32_INCORRECT, name),
                Position::copy(value.position()),
            ));

            value
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::core::context::compiler_context::CompilerContext;
    use crate::core::parser::Parser;
    use crate::nodes::node::NodeContent;

    #[test]
    fn test_parse_empty() {
        let mut context = CompilerContext::new();
        context.push_source("".into());
        
        let mut parser = Parser::new(&mut context);
        let root = parser.parse();

        assert_eq!(root.nodes().len(), 1);
        assert!(matches!(root.nodes()[0].content(), NodeContent::EndOfFile(_)));
    }
}