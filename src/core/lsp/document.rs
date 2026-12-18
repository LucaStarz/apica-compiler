//! A document open in the editor.

use std::collections::HashMap;
use crate::core::analyzer::{EnumSymbol, ExportedItem, FunctionSymbol, Symbol, SymbolReference};
use crate::core::docs::comment::{Comments, DocComment};
use crate::utils::diagnostic::Diagnostic;
use crate::utils::position::Position;
use crate::utils::source::SourceText;
use crate::utils::token::{Token, TokenKind};

/// One entry of the document outline (`textDocument/documentSymbol`).
#[derive(Debug, Clone)]
pub struct OutlineItem {
    pub name: String,
    pub detail: String,
    pub kind: u8,
    /// Whole span of the item (declaration and body).
    pub range: Position,
    /// Span of the item name.
    pub selection: Position,
    pub children: Vec<OutlineItem>,
}

/// Cached lexical, syntactic, and semantic analysis artifacts for an open document.
pub struct DocumentState {
    pub source: SourceText,
    pub tokens: Vec<Token>,
    /// Position of each comment, in order.
    pub comments: Vec<Position>,
    /// Every declared symbol (all scopes), in declaration order.
    pub declarations: Vec<Symbol>,
    /// Every resolved occurrence of a user symbol, declarations included.
    pub references: Vec<SymbolReference>,
    pub functions: HashMap<String, FunctionSymbol>,
    /// Enumerations by name, builtin ones (`APICA::Key`) included.
    pub enums: HashMap<String, EnumSymbol>,
    /// Structures by internal name.
    pub structs: HashMap<String, crate::core::analyzer::structures::StructSymbol>,
    /// Items exported by each import of the document, by alias.
    pub imported_items: HashMap<String, Vec<ExportedItem>>,
    /// Documentation of the items of each import, by alias then by name.
    pub imported_docs: HashMap<String, HashMap<String, String>>,
    /// Path of the file of each import, by alias.
    pub import_paths: HashMap<String, String>,
    pub outline: Vec<OutlineItem>,
    pub diagnostics: Vec<Diagnostic>,
    /// Code that never runs.
    pub unused_code: Vec<Position>,
}

impl DocumentState {
    pub fn comments(&self) -> Comments<'_> {
        Comments::new(&self.source, &self.comments)
    }

    /// Documentation of the declaration whose name is at `name`.
    pub fn documentation(&self, name: Position) -> Option<DocComment> {
        self.comments().of_declaration(name)
    }

    /// Functions, constructors and methods of the document, without those of its imports.
    pub fn own_functions(&self) -> impl Iterator<Item = &FunctionSymbol> {
        self.functions.iter().filter(|(key, _)| !key.contains("::")).map(|(_, f)| f)
    }

    /// The function whose parameters hold `position`.
    pub(super) fn function_of_parameter(&self, position: Position) -> Option<&FunctionSymbol> {
        let function = self
            .own_functions()
            .filter(|f| f.position.end <= position.start)
            .max_by_key(|f| f.position.start)?;
        // A lambda in its body has its own parameters.
        let is_in_body = self.tokens.iter().any(|t| {
            t.kind == TokenKind::LeftBrace
                && function.position.end <= t.position.start
                && t.position.start < position.start
        });
        (!is_in_body).then_some(function)
    }

    /// The declared variable / constant / parameter whose name sits at `declaration`.
    pub fn symbol_declared_at(&self, declaration: Position) -> Option<&Symbol> {
        self.declarations.iter().find(|s| s.position == declaration)
    }

    /// The user function whose name sits at `declaration`.
    pub fn function_declared_at(&self, declaration: Position) -> Option<&FunctionSymbol> {
        self.own_functions().find(|f| f.position == declaration)
    }

    /// The symbol occurrence covering `offset` (cursor right after a name counts too).
    pub fn reference_at(&self, offset: u32) -> Option<SymbolReference> {
        self.references
            .iter()
            .find(|r| r.usage.start <= offset && offset < r.usage.end)
            .or_else(|| self.references.iter().find(|r| r.usage.end == offset))
            .copied()
    }

    /// All occurrences of the symbol declared at `declaration`, sorted by position.
    pub fn references_to(&self, declaration: Position) -> Vec<SymbolReference> {
        let mut refs: Vec<SymbolReference> = self
            .references
            .iter()
            .filter(|r| r.declaration == declaration)
            .copied()
            .collect();
        refs.sort_by_key(|r| r.usage.start);
        refs.dedup_by_key(|r| r.usage);
        refs
    }

    /// The token covering `offset`, or the identifier ending right at `offset`.
    pub fn token_at(&self, offset: u32) -> Option<&Token> {
        let real = |t: &&Token| t.kind != TokenKind::EndOfFile && t.kind != TokenKind::NewLine;
        self.tokens
            .iter()
            .filter(real)
            .find(|t| t.position.start <= offset && offset < t.position.end)
            .or_else(|| {
                self.tokens
                    .iter()
                    .filter(real)
                    .find(|t| t.kind == TokenKind::Identifier && t.position.end == offset)
            })
    }

    /// The top-level item (function, entrypoint, …) whose range contains `offset`.
    pub fn enclosing_item(&self, offset: u32) -> Option<&OutlineItem> {
        self.outline
            .iter()
            .find(|item| item.range.start <= offset && offset <= item.range.end)
    }
}
