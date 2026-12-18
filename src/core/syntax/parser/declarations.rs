//! Declarations introduced by contextual keywords: `flag` and `typealias`.

use crate::core::syntax::parser::{Parser, ParserModifier};
use crate::nodes::declarations::type_alias::NodeTypeAlias;
use crate::nodes::node::{Node, NodeContent};
use crate::utils::token::TokenKind;
use crate::nodes::declarations::structure as structure;
use crate::nodes::declarations::enumeration::{EnumMember, NodeEnumDeclaration};
use crate::nodes::declarations::func_decl::{FunctionParam, NodeFunctionDeclaration};
use crate::nodes::declarations::global::NodeGlobalScope;
use crate::nodes::declarations::lambda::NodeLambda;
use crate::nodes::declarations::structure::{
    MemberInfo, MemberKind, NodeStructDeclaration, StaticInfo, StructField,
};
use crate::nodes::declarations::var_const_decl::NodeVarConstDeclaration;
use crate::utils::constants::errors::parser as par_err;
use crate::utils::position::Position;
use crate::utils::type_spec::TypeSpec;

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

impl<'a> Parser<'a> {
    pub(super) fn parse_global_scope(&mut self, modifier: ParserModifier) -> Node {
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

    pub(super) fn parse_var_const_declaration(&mut self, is_const: bool) -> Node {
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
                local_key: None,
                is_exported: false,
                member: None,
            }),
            id_tok.position,
        )
    }

    pub(super) fn parse_function_declaration(&mut self, modifier: ParserModifier) -> Node {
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
        let params = self.parse_function_params();
        let return_type = self.parse_return_type();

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
                is_exported: false,
                member: None,
                is_const: false,
            }),
            func_pos,
        )
    }

    /// Parses the parameters of a `func` or a `lambda`, after `(` and up to `)` included.
    fn parse_function_params(&mut self) -> Vec<FunctionParam> {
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
        params
    }

    /// Parses the optional `: type` after the parameters of a `func` or a `lambda`.
    fn parse_return_type(&mut self) -> Option<TypeSpec> {
        if self.get().kind != TokenKind::Colon {
            return None;
        }
        self.advance();
        Some(self.parse_type(par_err::PAR_VAR_CONST_INCORRECT_TYPE))
    }

    /// Parses `lambda(params): type { body }`; `lambda` is already consumed.
    pub(super) fn parse_lambda(&mut self, position: Position) -> Node {
        self.match_token(
            TokenKind::LeftParenthesis,
            par_err::PAR_LAMBDA_WITHOUT_LEFT_PARENTHESIS,
        );
        let params = self.parse_function_params();
        let return_type = self.parse_return_type();
        self.skip_new_lines();

        if self.get().kind != TokenKind::LeftBrace {
            self.report_error(self.get().position, par_err::PAR_LAMBDA_WITHOUT_COMPOUND);
            return Node::create(NodeContent::Bad, position);
        }
        let body = self.parse_compound(ParserModifier {
            function_scope: true,
            inner_scope: true,
            ..Default::default()
        });
        let pos = Position::from(position, body.position);
        Node::create(
            NodeContent::Lambda(NodeLambda {
                params,
                return_type,
                body: Box::new(body),
                signature: None,
            }),
            pos,
        )
    }

    /// Parses `enum Name { A, B = value, C }`.
    pub(super) fn parse_enum_declaration(&mut self, modifier: ParserModifier, is_flag: bool) -> Node {
        let keyword_pos = self.get().position;
        self.advance();
        self.skip_new_lines();
        if modifier.inner_scope {
            self.report_error(keyword_pos, par_err::PAR_ENUM_OUT_OF_MAIN_SCOPE);
        }

        let name_tok = self.get();
        if name_tok.kind != TokenKind::Identifier {
            self.report_error(name_tok.position, par_err::PAR_ENUM_WITHOUT_ID);
            return Node::create(NodeContent::Bad, keyword_pos);
        }
        self.advance();
        let name = self
            .context
            .source
            .text_from(name_tok.position)
            .unwrap_or("")
            .to_string();
        self.skip_new_lines();
        self.match_token(TokenKind::LeftBrace, par_err::PAR_ENUM_WITHOUT_COMPOUND);

        let mut members = Vec::new();
        loop {
            self.skip_new_lines();
            let kind = self.get().kind;
            if kind == TokenKind::RightBrace || kind == TokenKind::EndOfFile {
                break;
            }
            if !members.is_empty() {
                self.match_token(TokenKind::Comma, par_err::PAR_COMMA_BETWEEN_PARAMS);
                self.skip_new_lines();
                if self.get().kind == TokenKind::RightBrace {
                    break;
                }
            }

            let member_tok = self.get();
            self.advance();
            if member_tok.kind != TokenKind::Identifier {
                self.report_error(member_tok.position, par_err::PAR_ENUM_MEMBER_WITHOUT_ID);
                continue;
            }
            let member_name = self
                .context
                .source
                .text_from(member_tok.position)
                .unwrap_or("")
                .to_string();
            let value = if self.get().kind == TokenKind::Equals {
                self.advance();
                Some(Box::new(self.parse_statement(ParserModifier {
                    inner_scope: true,
                    ..Default::default()
                })))
            } else {
                None
            };
            members.push(EnumMember {
                name: member_name,
                position: member_tok.position,
                value,
            });
        }
        self.match_token(TokenKind::RightBrace, par_err::PAR_ENUM_UNTERMINATED);

        Node::create(
            NodeContent::EnumDecl(NodeEnumDeclaration {
                name,
                members,
                is_exported: false,
                is_flag,
            }),
            name_tok.position,
        )
    }

    /// Parses `struct Name { members }`. Attributes become fields of the declaration;
    /// constructors and methods become function declarations queued in
    /// `pending_members`, and static attributes global variables queued in `pending_statics`.
    pub(super) fn parse_struct_declaration(&mut self, modifier: ParserModifier) -> Node {
        let keyword_pos = self.get().position;
        self.advance();
        self.skip_new_lines();
        if modifier.inner_scope {
            self.report_error(keyword_pos, par_err::PAR_STRUCT_OUT_OF_MAIN_SCOPE);
        }

        let name_tok = self.get();
        if name_tok.kind != TokenKind::Identifier {
            self.report_error(name_tok.position, par_err::PAR_STRUCT_WITHOUT_ID);
            return Node::create(NodeContent::Bad, keyword_pos);
        }
        self.advance();
        let name = self.token_text(name_tok);
        self.skip_new_lines();
        self.match_token(TokenKind::LeftBrace, par_err::PAR_STRUCT_WITHOUT_COMPOUND);

        let mut fields = Vec::new();
        let mut members = Vec::new();
        let member_modifier = ParserModifier {
            full_statement: true,
            ..Default::default()
        };
        // The macros of the member being parsed.
        let mut annotated = None;
        loop {
            let member_end = self.previous_end();
            if annotated.as_ref().is_some_and(|(_, _, _, member_start)| *member_start < self.index)
                && let Some((annotations, start, target, _)) = annotated.take()
            {
                self.record_annotations(annotations, Position::init(start, member_end), target);
            }
            while matches!(self.get().kind, TokenKind::NewLine | TokenKind::SemiColon) {
                self.advance();
            }
            let tok = self.get();
            if tok.kind == TokenKind::RightBrace || tok.kind == TokenKind::EndOfFile {
                break;
            }
            if tok.kind == TokenKind::Macro {
                let annotations = self.parse_annotations();
                // Saved once the member is parsed: they apply to all of it.
                annotated = Some((annotations, tok.position.start, self.declaration_name(), self.index));
                continue;
            }

            let visibility = match (tok.kind, self.token_text(tok).as_str()) {
                (TokenKind::Identifier, structure::PUBLIC_KEYWORD) => Some(true),
                (TokenKind::Identifier, structure::PRIVATE_KEYWORD) => Some(false),
                _ => None,
            };
            if visibility.is_some() {
                self.advance();
            }
            let is_static = self.get().kind == TokenKind::Identifier
                && self.token_text(self.get()) == structure::STATIC_KEYWORD;
            if is_static {
                self.advance();
            }
            let tok = self.get();
            let is_constructor = tok.kind == TokenKind::Identifier
                && self.token_text(tok) == structure::CONSTRUCTOR_KEYWORD;

            if is_constructor {
                if visibility == Some(false) {
                    self.report_error(tok.position, par_err::PAR_STRUCT_PRIVATE_CONSTRUCTOR);
                }
                if is_static {
                    self.report_error(tok.position, par_err::PAR_STRUCT_STATIC_CONSTRUCTOR);
                }
                members.push(self.parse_constructor(&name));
                continue;
            }
            if visibility.is_none() {
                self.report_error(tok.position, par_err::PAR_STRUCT_MEMBER_WITHOUT_VISIBILITY);
            }
            let is_public = visibility.unwrap_or(true);

            match tok.kind {
                TokenKind::Var | TokenKind::Const if is_static => {
                    let mut decl = self.parse_statement(member_modifier);
                    if let NodeContent::VarConstDecl(var) = &mut decl.content {
                        var.member = Some(Box::new(StaticInfo {
                            struct_name: name.clone(),
                            is_public,
                            member_name: var.name.clone(),
                        }));
                        var.name = structure::member_name(&name, &var.name);
                        self.pending_statics.push(decl);
                    }
                }
                TokenKind::Var | TokenKind::Const => {
                    let decl = self.parse_statement(member_modifier);
                    if let NodeContent::VarConstDecl(var) = decl.content {
                        if var.value_type.is_none() {
                            self.report_error(decl.position, par_err::PAR_STRUCT_FIELD_WITHOUT_TYPE);
                        }
                        fields.push(StructField {
                            name: var.name,
                            position: decl.position,
                            is_public,
                            is_const: var.is_const,
                            field_type: var.value_type.unwrap_or_else(|| TypeSpec {
                                name: "any".to_string(),
                                is_nullable: true,
                                contained: Vec::new(),
                            }),
                            default_value: var.expression,
                        });
                    }
                }
                TokenKind::Func => {
                    let mut method = self.parse_function_declaration(member_modifier);
                    if let NodeContent::FunctionDecl(decl) = &mut method.content {
                        decl.member = Some(Box::new(MemberInfo {
                            struct_name: name.clone(),
                            kind: if is_static { MemberKind::Static } else { MemberKind::Method },
                            is_public,
                            member_name: decl.name.clone(),
                            instance: None,
                        }));
                        decl.name = structure::member_name(&name, &decl.name);
                    }
                    members.push(method);
                }
                _ => {
                    self.report_error(tok.position, par_err::PAR_STRUCT_INVALID_MEMBER);
                    // Skips the rest of the line.
                    while !matches!(
                        self.get().kind,
                        TokenKind::NewLine | TokenKind::RightBrace | TokenKind::EndOfFile
                    ) {
                        self.advance();
                    }
                }
            }
        }
        self.match_token(TokenKind::RightBrace, par_err::PAR_STRUCT_UNTERMINATED);

        self.pending_members.extend(members);
        Node::create(
            NodeContent::StructDecl(NodeStructDeclaration {
                name,
                fields,
                is_exported: false,
            }),
            name_tok.position,
        )
    }

    /// Parses `constructor(params) { body }` of the structure `struct_name`.
    fn parse_constructor(&mut self, struct_name: &str) -> Node {
        let tok = self.get();
        self.advance();
        self.match_token(
            TokenKind::LeftParenthesis,
            par_err::PAR_FUNC_WITHOUT_LEFT_PARENTHESIS,
        );
        let params = self.parse_function_params();
        if self.get().kind == TokenKind::Colon {
            self.report_error(self.get().position, par_err::PAR_CONSTRUCTOR_WITH_RETURN_TYPE);
            self.parse_return_type();
        }
        self.skip_new_lines();
        let body = self.parse_compound(ParserModifier {
            function_scope: true,
            ..Default::default()
        });
        Node::create(
            NodeContent::FunctionDecl(NodeFunctionDeclaration {
                name: structure::constructor_function_name(struct_name, params.len()),
                params,
                return_type: Some(TypeSpec {
                    name: crate::utils::type_spec::STRUCT_TYPE_NAME.to_string(),
                    is_nullable: false,
                    contained: vec![TypeSpec {
                        name: struct_name.to_string(),
                        is_nullable: true,
                        contained: Vec::new(),
                    }],
                }),
                body: Box::new(body),
                func_index: 0,
                is_used: true,
                is_exported: false,
                is_const: false,
                member: Some(Box::new(MemberInfo {
                    struct_name: struct_name.to_string(),
                    kind: MemberKind::Constructor,
                    is_public: true,
                    member_name: structure::CONSTRUCTOR_KEYWORD.to_string(),
                    instance: None,
                })),
            }),
            tok.position,
        )
    }
}
