//! The macros placed before a declaration or a statement, `#deprecated` and `#allow(…)`, and
//! `#todo`, which stands alone.

use crate::core::syntax::parser::{Parser, ParserModifier};
use crate::core::syntax::macros;
use crate::core::syntax::macros::Annotation;
use crate::nodes::declarations::structure;
use crate::nodes::node::{Node, NodeContent};
use crate::utils::position::Position;
use crate::utils::token::{Token, TokenKind};

/// Contextual keywords that start a declaration, like `func` or `enum`.
const DECLARATION_WORDS: &[&str] = &[crate::core::syntax::parser::FLAG_KEYWORD, crate::core::syntax::parser::TYPEALIAS_KEYWORD];

impl Parser<'_> {
    /// Parses the macros before a statement, then the statement.
    pub(super) fn parse_annotated_statement(&mut self, modifier: ParserModifier) -> Node {
        let start = self.get().position.start;
        let annotations = self.parse_annotations();
        self.skip_new_lines();
        if matches!(self.get().kind, TokenKind::RightBrace | TokenKind::EndOfFile) {
            // `#todo` alone at the end of a block.
            if annotations.is_empty() {
                return Node::create(NodeContent::NoOp, Position::init(start, start));
            }
            if let Some((_, position)) = annotations.first() {
                self.report_error(*position, "A macro such as `#deprecated` or `#allow` must be followed by a declaration or a statement");
            }
            return Node::create(NodeContent::Bad, Position::init(start, start));
        }
        let target = self.declaration_name();
        let node = self.parse_statement(modifier);
        let span = Position::init(start, self.previous_end());
        self.record_annotations(annotations, span, target.filter(|_| modifier.global_scope));
        node
    }

    /// Reads `#deprecated`, `#deprecated("message")` and `#allow(category, …)`.
    pub(super) fn parse_annotations(&mut self) -> Vec<(Annotation, Position)> {
        let mut annotations = Vec::new();
        while self.get().kind == TokenKind::Macro {
            let token = self.get();
            self.advance();
            let name = self.token_text(token);
            match name.as_str() {
                macros::DEPRECATED => {
                    let mut message = None;
                    if self.get().kind == TokenKind::LeftParenthesis {
                        self.advance();
                        let text = self.get();
                        if text.kind == TokenKind::String {
                            self.advance();
                            message = Some(self.string_value(text));
                        } else {
                            self.report_error(text.position, "`#deprecated(…)` takes a text: `#deprecated(\"use `other`\")`");
                            if text.kind != TokenKind::RightParenthesis {
                                self.advance();
                            }
                        }
                        self.match_token(TokenKind::RightParenthesis, "Missing `)` after the text of `#deprecated`");
                    }
                    annotations.push((Annotation::Deprecated(message), token.position));
                }
                macros::ALLOW => {
                    let mut categories = Vec::new();
                    self.match_token(TokenKind::LeftParenthesis, "`#allow` takes the warnings to silence: `#allow(unused, naming)`");
                    while self.get().kind == TokenKind::Identifier {
                        let category = self.get();
                        self.advance();
                        match macros::allowed_category(&self.token_text(category)) {
                            Ok(mut found) => categories.append(&mut found),
                            Err(message) => self.report_error(category.position, message),
                        }
                        if self.get().kind != TokenKind::Comma {
                            break;
                        }
                        self.advance();
                    }
                    self.match_token(TokenKind::RightParenthesis, "Missing `)` after the warnings of `#allow`");
                    annotations.push((Annotation::Allow(categories), token.position));
                }
                macros::TODO => self.parse_todo(token),
                // `#if`, `#else` and `#end` are applied before parsing.
                _ => self.report_error(token.position, macros::unknown_macro_message(&name)),
            }
            self.skip_new_lines();
        }
        annotations
    }

    /// Reads the optional text of `#todo` and reports it.
    fn parse_todo(&mut self, token: Token) {
        let mut what = None;
        let mut end = token.position.end;
        if self.get().kind == TokenKind::LeftParenthesis {
            self.advance();
            let text = self.get();
            if text.kind == TokenKind::String {
                self.advance();
                what = Some(self.string_value(text));
            } else {
                self.report_error(text.position, "`#todo(…)` takes a text: `#todo(\"handle the errors\")`");
                if text.kind != TokenKind::RightParenthesis {
                    self.advance();
                }
            }
            end = self.get().position.end;
            self.match_token(TokenKind::RightParenthesis, "Missing `)` after the text of `#todo`");
        }
        let position = Position::init(token.position.start, end);
        let diagnostic = macros::todo_diagnostic(what.as_deref(), self.context.release, position);
        self.context.diagnostic_bag.add_diagnostic(diagnostic);
    }

    /// Saves the annotations of the code `span`, whose declaration is named by `target` (none
    /// when it cannot be marked `#deprecated`).
    pub(super) fn record_annotations(&mut self, annotations: Vec<(Annotation, Position)>, span: Position, target: Option<Token>) {
        for (annotation, position) in annotations {
            match annotation {
                Annotation::Allow(categories) => self.context.diagnostic_bag.annotations.allowed.push((span, categories)),
                Annotation::Deprecated(message) => match target {
                    Some(name) => {
                        self.context.diagnostic_bag.annotations.deprecated.insert(name.position.start, message);
                    }
                    None => self.report_error(
                        position,
                        "`#deprecated` must be placed before a function, a structure, an enumeration, a flag, a member or a global",
                    ),
                },
            }
        }
    }

    /// The name of the declaration that starts here (`func name`, `public static var name`…),
    /// or the `constructor` keyword; `None` when no declaration starts here.
    pub(super) fn declaration_name(&self) -> Option<Token> {
        let mut offset = 0;
        let word = |offset: usize| {
            let token = self.get_at(offset);
            (token.kind == TokenKind::Identifier).then(|| self.token_text(token))
        };
        if self.get_at(offset).kind == TokenKind::Export {
            offset += 1;
        }
        while matches!(
            word(offset).as_deref(),
            Some(structure::PUBLIC_KEYWORD | structure::PRIVATE_KEYWORD | structure::STATIC_KEYWORD)
        ) {
            offset += 1;
        }
        let keyword = self.get_at(offset);
        let starts_declaration = matches!(
            keyword.kind,
            TokenKind::Func | TokenKind::Var | TokenKind::Const | TokenKind::Struct | TokenKind::Enum
        ) || word(offset).is_some_and(|w| DECLARATION_WORDS.contains(&w.as_str()));
        if word(offset).as_deref() == Some(structure::CONSTRUCTOR_KEYWORD) {
            return Some(keyword);
        }
        let name = self.get_at(offset + 1);
        (starts_declaration && name.kind == TokenKind::Identifier).then_some(name)
    }
}
