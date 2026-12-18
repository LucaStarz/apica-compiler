mod annotations;
mod blocks;
mod branches;
mod declarations;
mod expressions;
mod literals;
pub(crate) mod loops;
mod program;
mod types;

use crate::core::syntax::lexer::Lexer;
use crate::utils::constants::errors::parser as par_err;
use crate::utils::context::Context;
use crate::utils::diagnostic::{Diagnostic, Severity};
use crate::utils::position::Position;
use crate::utils::token::{Token, TokenKind};
use crate::nodes::compound::NodeCompound;
use crate::nodes::control_flow::_return::NodeReturn;
use crate::nodes::node::{Node, NodeContent};

/// `flag Name { A, B }`: a contextual keyword, so `flag` stays a valid name elsewhere.
pub const FLAG_KEYWORD: &str = "flag";
/// `typealias Name = type`: a contextual keyword.
pub const TYPEALIAS_KEYWORD: &str = "typealias";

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
    /// Constructors and methods of the structure just parsed: top-level function
    /// declarations placed right after it.
    pending_members: Vec<Node>,
    /// Static attributes of the structure being parsed: initialized before anything uses it.
    pending_statics: Vec<Node>,
    /// Number of `repeat` loops parsed: each one names its hidden counter.
    repeat_count: usize,
}

impl<'a> Parser<'a> {
    pub fn init(context: &'a mut Context) -> Self {
        context.comments.clear();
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
        let tokens = crate::core::syntax::macros::apply_conditions(tokens, context);
        context.diagnostic_bag.annotations = Default::default();
        Self {
            context,
            tokens,
            index: 0,
            pending_greater: 0,
            pending_members: Vec::new(),
            pending_statics: Vec::new(),
            repeat_count: 0,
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
            nodes.append(&mut self.pending_statics);
            nodes.push(node);
            nodes.append(&mut self.pending_members);
            if is_eof {
                break;
            }
        }

        NodeCompound::from(nodes)
    }

    fn parse_statement(&mut self, modifier: ParserModifier) -> Node {
        self.skip_new_lines();
        let current = self.get();

        let result = match current.kind {
            TokenKind::Macro => return self.parse_annotated_statement(modifier),
            TokenKind::LeftBrace => return self.parse_compound(modifier),
            TokenKind::Entrypoint => return self.parse_entrypoint(modifier),
            TokenKind::Specifications => return self.parse_specifications(modifier),
            TokenKind::Global => return self.parse_global_scope(modifier),
            TokenKind::If => return self.parse_if_statement(modifier),
            TokenKind::Switch => return self.parse_switch_statement(modifier),
            TokenKind::While => return self.parse_while_statement(modifier),
            TokenKind::For => return self.parse_for_statement(modifier),
            TokenKind::Foreach => return self.parse_foreach_statement(modifier),
            TokenKind::Do => self.parse_do_while_statement(modifier),
            TokenKind::Var => self.parse_var_const_declaration(false),
            TokenKind::Const if self.get_at(1).kind == TokenKind::Func => {
                self.advance();
                let mut node = self.parse_function_declaration(modifier);
                if let NodeContent::FunctionDecl(decl) = &mut node.content {
                    decl.is_const = true;
                }
                return node;
            }
            TokenKind::Const => self.parse_var_const_declaration(true),
            TokenKind::Func => return self.parse_function_declaration(modifier),
            TokenKind::Enum => return self.parse_enum_declaration(modifier, false),
            TokenKind::Identifier if self.starts_contextual_declaration(FLAG_KEYWORD) => {
                return self.parse_enum_declaration(modifier, true);
            }
            TokenKind::Identifier if self.starts_contextual_declaration(TYPEALIAS_KEYWORD) => self.parse_type_alias(modifier),
            TokenKind::Identifier if self.starts_repeat() => return self.parse_repeat_statement(modifier),
            TokenKind::Identifier if self.starts_defer() => {
                self.report_error(current.position, "`defer` must be placed directly in a block `{ … }`: it runs when the block ends");
                self.advance();
                return self.parse_statement(modifier);
            }
            TokenKind::Struct => return self.parse_struct_declaration(modifier),
            TokenKind::Export => return self.parse_export(modifier),
            TokenKind::Import => return self.parse_import(modifier),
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
                && next_kind != TokenKind::RightBrace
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

    fn parse_compound(&mut self, modifier: ParserModifier) -> Node {
        let start_pos = self.get().position;
        self.advance();
        self.skip_new_lines();

        let mut nodes = Vec::new();
        let mut inner_modifier = modifier;
        inner_modifier.full_statement = true;
        inner_modifier.inner_scope = true;
        inner_modifier.global_scope = false;

        nodes.extend(self.parse_block_statements(inner_modifier));
        let current = self.get();

        let position = Position::from(start_pos, current.position);
        self.match_token(TokenKind::RightBrace, par_err::PAR_BRACE_AWAITED);

        Node::create(NodeContent::Compound(NodeCompound::from(nodes)), position)
    }

    fn token_text(&self, tok: Token) -> String {
        self.context.source.text_from(tok.position).unwrap_or("").to_string()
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
            related: Vec::new(),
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
}

#[cfg(test)]
mod tests;
