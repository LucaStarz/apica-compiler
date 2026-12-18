//! The variables: their scopes, their uses, and what is known of them.

use std::collections::{HashMap, HashSet};
use apica_common::values::{TypeValue, Value};
use crate::core::analyzer::narrowing::NonNullKey;
use crate::nodes::declarations::structure::display_name;
use crate::nodes::node::{Node, NodeContent};
use crate::nodes::operations::certain_errors::KnownContent;
use crate::utils::position::Position;
use super::Analyzer;

#[derive(Debug, Clone)]
pub struct Symbol {
    pub name: String,
    pub is_const: bool,
    pub is_global: bool,
    pub is_parameter: bool,
    pub var_type: TypeValue,
    pub const_value: Option<Value>,
    /// Content of a constant list or dict.
    pub known_content: Option<KnownContent>,
    pub position: Position,
    pub used: bool,
    pub mutated: bool,
}

/// One occurrence of a user symbol in the source, linked to its declaration.
/// Used by the language server (definition, references, rename, highlighting).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SymbolReference {
    /// Span of this occurrence (the identifier only).
    pub usage: Position,
    /// Span of the identifier in the declaration.
    pub declaration: Position,
    pub is_function: bool,
}

#[derive(Debug, Clone, Default)]
pub struct Scope {
    pub symbols: HashMap<String, Symbol>,
    pub parent: Option<usize>,
}

impl<'a> Analyzer<'a> {
    /// Symbol `name` declared at `pos` in the current module: positions of different
    /// files are unrelated, so only the module's own scopes are searched.
    pub(super) fn find_symbol_by_position(&self, name: &str, pos: Position) -> Option<&Symbol> {
        let state = &self.module_states[self.current_module];
        let scopes = &self.scopes[state.scope_start..state.scope_end.max(state.scope_start)];
        for scope in scopes {
            if let Some(sym) = scope.symbols.get(name)
                && sym.position == pos {
                    return Some(sym);
                }
        }
        scopes.iter().rev().find_map(|s| s.symbols.get(name))
    }

    /// Whether `name` is a local of the code enclosing the current lambda, which the
    /// lambda cannot capture.
    pub fn is_uncaptured_local(&self, name: &str) -> bool {
        self.lambda_outer_scopes.iter().any(|&start| {
            let mut idx = Some(start);
            while let Some(i) = idx {
                if i == self.global_scope {
                    return false;
                }
                if self.scopes[i].symbols.contains_key(name) {
                    return true;
                }
                idx = self.scopes[i].parent;
            }
            false
        })
    }

    pub fn mark_symbol_mutated(&mut self, name: &str) {
        if let Some((scope, plain)) = self.qualified_global(name) {
            if let Some(sym) = self.scopes[scope].symbols.get_mut(plain) {
                sym.mutated = true;
            }
            return;
        }
        let mut idx = Some(self.current_scope);
        while let Some(i) = idx {
            if let Some(sym) = self.scopes[i].symbols.get_mut(name) {
                sym.mutated = true;
                return;
            }
            idx = self.scopes[i].parent;
        }
    }

    /// Key under which `name` is known not to be null, if it is a nullable local,
    /// parameter or constant.
    fn non_null_key(&self, name: &str) -> Option<NonNullKey> {
        let sym = self.lookup_symbol(name)?;
        (sym.var_type.is_nullable && (!sym.is_global || sym.is_const)).then(|| (sym.position, sym.name.clone()))
    }

    /// Whether `sym` is known not to be null here.
    pub fn is_known_non_null(&self, sym: &Symbol) -> bool {
        sym.var_type.is_nullable
            && self.non_null.iter().flatten().any(|(pos, name)| *pos == sym.position && *name == sym.name)
    }

    /// Records that the variables `names` are not null until the end of the current scope.
    pub fn assume_non_null<S: AsRef<str>>(&mut self, names: &[S]) {
        let keys: Vec<_> = names.iter().filter_map(|name| self.non_null_key(name.as_ref())).collect();
        if let Some(frame) = self.non_null.last_mut() {
            frame.extend(keys);
        }
    }

    /// Runs `analyze` on code where the variables `names` are not null.
    pub fn with_non_null<T>(&mut self, names: &[String], analyze: impl FnOnce(&mut Self) -> T) -> T {
        self.non_null.push(Vec::new());
        self.assume_non_null(names);
        let result = analyze(self);
        self.non_null.pop();
        result
    }

    /// Forgets that the variable `name` is not null: it may have been set to null.
    pub fn forget_non_null(&mut self, name: &str) {
        if let Some(key) = self.non_null_key(name) {
            self.non_null.iter_mut().for_each(|frame| frame.retain(|known| *known != key));
        }
    }

    /// Forgets what is known of the variables a loop may set to null, before analyzing it:
    /// its body runs again after them.
    pub fn forget_reassigned_in(&mut self, node: &Node) {
        for name in crate::core::analyzer::narrowing::reassigned_names(node) {
            self.forget_non_null(&name);
        }
    }

    pub fn push_scope(&mut self) {
        self.non_null.push(Vec::new());
        let new_idx = self.scopes.len();
        self.scopes.push(Scope {
            symbols: HashMap::new(),
            parent: Some(self.current_scope),
        });
        self.current_scope = new_idx;
    }

    pub fn pop_scope(&mut self) {
        if self.non_null.len() > 1 {
            self.non_null.pop();
        }
        let closing_idx = self.current_scope;
        if let Some(function) = self.current_function_name.as_deref().map(|name| self.qualify(name)) {
            let parameters = self.scopes[closing_idx].symbols.values().filter(|s| s.is_parameter && !s.used);
            let unused = parameters
                .filter(|s| !s.name.starts_with('_'))
                .map(|s| (self.current_module, function.clone(), s.position, s.name.clone()));
            let unused: Vec<_> = unused.collect();
            self.unused_parameters.extend(unused);
        }
        if let Some(parent) = self.scopes[closing_idx].parent {
            let mut unused: Vec<(Position, String, bool)> = self.scopes[closing_idx]
                .symbols
                .values()
                .filter(|s| !s.used && !s.is_parameter && !s.name.starts_with('_'))
                .map(|s| (s.position, s.name.clone(), s.is_const))
                .collect();
            unused.sort_by_key(|(pos, _, _)| pos.start);

            for (pos, name, is_const) in unused {
                let kind = if is_const { "constant" } else { "variable" };
                self.report_warning(pos, format!("Unused {kind} `{name}`"));
            }

            let module = self.current_module;
            let unchanged: Vec<_> = self.scopes[closing_idx]
                .symbols
                .values()
                .filter(|s| !s.is_const && !s.is_global && !s.is_parameter && !s.mutated)
                .filter_map(|s| Some(((module, s.position.start), s.const_value.clone()?)))
                .collect();
            self.unchanged_locals.extend(unchanged);

            let mut unmutated: Vec<(Position, String)> = self.scopes[closing_idx]
                .symbols
                .values()
                .filter(|s| !s.is_const && s.used && !s.mutated && !s.name.starts_with('_'))
                .map(|s| (s.position, s.name.clone()))
                .collect();
            unmutated.sort_by_key(|(pos, _)| pos.start);

            for (pos, name) in unmutated {
                self.report_warning(
                    pos,
                    format!("Variable `{name}` is never mutated. consider declaring it as `const`"),
                );
            }

            self.current_scope = parent;
        }
    }

    pub fn declare_symbol(&mut self, pos: Position, mut sym: Symbol) {
        sym.position = pos;
        self.declarations.push(sym.clone());
        self.add_reference(pos, pos, false);
        let target_idx = if sym.is_global {
            self.global_scope
        } else {
            self.current_scope
        };
        if let Some(first) = self.scopes[target_idx].symbols.get(&sym.name) {
            let related = Self::first_place(first.position);
            self.report_error_with(
                pos,
                format!("Symbol `{}` is already declared in this scope", display_name(&sym.name)),
                related,
            );
            return;
        }
        if sym.is_global {
            let key = self.qualify(&sym.name);
            self.note_deprecation(pos, &key, &display_name(&sym.name));
        }
        self.scopes[target_idx]
            .symbols
            .insert(sym.name.clone(), sym);
    }

    /// Records an occurrence of a user symbol for the language server.
    pub fn add_reference(&mut self, usage: Position, declaration: Position, is_function: bool) {
        self.references.push(SymbolReference {
            usage,
            declaration,
            is_function,
        });
    }

    pub fn lookup_symbol(&self, name: &str) -> Option<&Symbol> {
        if let Some((scope, plain)) = self.qualified_global(name) {
            return self.scopes[scope].symbols.get(plain);
        }
        let mut idx = Some(self.current_scope);
        while let Some(i) = idx {
            if let Some(sym) = self.scopes[i].symbols.get(name) {
                return Some(sym);
            }
            idx = self.scopes[i].parent;
        }
        None
    }

    pub fn mark_symbol_used(&mut self, name: &str) {
        if let Some((scope, plain)) = self.qualified_global(name) {
            if let Some(sym) = self.scopes[scope].symbols.get_mut(plain) {
                sym.used = true;
            }
            return;
        }
        let mut idx = Some(self.current_scope);
        while let Some(i) = idx {
            if let Some(sym) = self.scopes[i].symbols.get_mut(name) {
                sym.used = true;
                return;
            }
            idx = self.scopes[i].parent;
        }
    }
}

/// Names of the globals declared in `nodes`, the top-level nodes of a file.
pub(super) fn global_names(nodes: &[Node]) -> HashSet<String> {
    fn collect(node: &Node, names: &mut HashSet<String>) {
        match &node.content {
            NodeContent::GlobalScope(global) => collect(&global.contained, names),
            NodeContent::Compound(compound) => compound.nodes.iter().for_each(|node| collect(node, names)),
            NodeContent::VarConstDecl(decl) => {
                names.insert(decl.name.clone());
            }
            _ => {}
        }
    }
    let mut names = HashSet::new();
    nodes.iter().for_each(|node| collect(node, &mut names));
    names
}
