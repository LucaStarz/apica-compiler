//! What a file starts with: specifications, entrypoints, imports and exports.

use apica_common::bytecodes::{EntrypointBytecode, SpecificationBytecode};
use apica_common::values::Value;
use crate::nodes::declarations::data::{NodeData, NodeDataContent};
use crate::nodes::declarations::entrypoint::NodeEntrypoint;
use crate::nodes::declarations::import::{ImportEntry, NodeImport};
use crate::nodes::declarations::specs::NodeDataSpecifications;
use crate::nodes::literals::literal::NodeLiteral;
use crate::nodes::node::{Node, NodeContent};
use crate::utils::decoder;
use crate::utils::constants::errors::parser as par_err;
use crate::utils::token::TokenKind;
use super::{FLAG_KEYWORD, Parser, ParserModifier, TYPEALIAS_KEYWORD};

impl<'a> Parser<'a> {
    pub(super) fn parse_entrypoint(&mut self, modifier: ParserModifier) -> Node {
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

    pub(super) fn parse_specifications(&mut self, modifier: ParserModifier) -> Node {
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

    /// Parses `export` followed by a top-level `var`, `const`, `func` or `enum`.
    pub(super) fn parse_export(&mut self, modifier: ParserModifier) -> Node {
        let export_pos = self.get().position;
        self.advance();
        self.skip_new_lines();
        if modifier.inner_scope {
            self.report_error(export_pos, par_err::PAR_EXPORT_OUT_OF_MAIN_SCOPE);
        }
        if !matches!(
            self.get().kind,
            TokenKind::Var | TokenKind::Const | TokenKind::Func | TokenKind::Enum | TokenKind::Struct
        ) && !self.starts_contextual_declaration(FLAG_KEYWORD)
            && !self.starts_contextual_declaration(TYPEALIAS_KEYWORD)
        {
            self.report_error(export_pos, par_err::PAR_EXPORT_WITHOUT_DECLARATION);
            return Node::create(NodeContent::Bad, export_pos);
        }

        let mut node = self.parse_statement(modifier);
        match &mut node.content {
            NodeContent::VarConstDecl(decl) => decl.is_exported = true,
            NodeContent::FunctionDecl(decl) => decl.is_exported = true,
            NodeContent::EnumDecl(decl) => decl.is_exported = true,
            NodeContent::StructDecl(decl) => decl.is_exported = true,
            NodeContent::TypeAlias(decl) => decl.is_exported = true,
            _ => {}
        }
        node
    }

    /// Parses `import "path" as Name` or `import ( [export] "path" as Name, … )`.
    pub(super) fn parse_import(&mut self, modifier: ParserModifier) -> Node {
        let import_pos = self.get().position;
        self.advance();
        if modifier.inner_scope {
            self.report_error(import_pos, par_err::PAR_IMPORT_OUT_OF_MAIN_SCOPE);
        }

        let mut entries = Vec::new();
        if self.get().kind != TokenKind::LeftParenthesis {
            if let Some(entry) = self.parse_import_entry() {
                entries.push(entry);
            }
        } else {
            self.advance();
            loop {
                self.skip_new_lines();
                let kind = self.get().kind;
                if kind == TokenKind::RightParenthesis || kind == TokenKind::EndOfFile {
                    break;
                }
                if !entries.is_empty() {
                    self.match_token(TokenKind::Comma, par_err::PAR_COMMA_BETWEEN_PARAMS);
                    self.skip_new_lines();
                    if self.get().kind == TokenKind::RightParenthesis {
                        break;
                    }
                }
                match self.parse_import_entry() {
                    Some(entry) => entries.push(entry),
                    // Skips to the next entry after a malformed one.
                    None => {
                        while !matches!(
                            self.get().kind,
                            TokenKind::Comma
                                | TokenKind::RightParenthesis
                                | TokenKind::EndOfFile
                        ) {
                            self.advance();
                        }
                    }
                }
            }
            self.match_token(TokenKind::RightParenthesis, par_err::PAR_UNTERMINATED_IMPORT);
        }

        Node::create(NodeContent::Import(NodeImport { entries }), import_pos)
    }

    /// Parses `[export] "path" as Name`.
    fn parse_import_entry(&mut self) -> Option<ImportEntry> {
        let is_exported = self.get().kind == TokenKind::Export;
        if is_exported {
            self.advance();
        }
        let path_tok = self.get();
        if path_tok.kind != TokenKind::String {
            self.report_error(path_tok.position, par_err::PAR_IMPORT_WITHOUT_PATH);
            return None;
        }
        self.advance();
        let text = self.context.source.text_from(path_tok.position).unwrap_or("");
        let Some(path) = decoder::decode_string(text) else {
            self.report_error(path_tok.position, par_err::PAR_INVALID_LITERAL);
            return None;
        };

        if self.get().kind != TokenKind::As {
            self.report_error(self.get().position, par_err::PAR_IMPORT_WITHOUT_AS);
            return None;
        }
        self.advance();
        let alias_tok = self.get();
        if alias_tok.kind != TokenKind::Identifier {
            self.report_error(alias_tok.position, par_err::PAR_IMPORT_WITHOUT_ALIAS);
            return None;
        }
        self.advance();
        Some(ImportEntry {
            path,
            path_position: path_tok.position,
            alias: self
                .context
                .source
                .text_from(alias_tok.position)
                .unwrap_or("")
                .to_string(),
            alias_position: alias_tok.position,
            is_exported,
        })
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
            | SpecificationBytecode::Version
            | SpecificationBytecode::Icon => {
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
}
