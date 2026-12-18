//! The files of a program: what each one declares, exports and imports.

use std::collections::{HashMap, HashSet};
use crate::nodes::compound::NodeCompound;
use crate::nodes::declarations::structure::MEMBER_SEPARATOR;
use crate::utils::suggest;
use crate::utils::diagnostic::DiagnosticBag;
use super::Analyzer;

/// What the analyzer knows about one file of the program.
#[derive(Debug, Clone, Default)]
pub struct ModuleInfo {
    /// Prefix of the top-level names of the file: empty for the main file,
    /// `src/maths/utils::` for `src/maths/utils.apc`.
    pub prefix: String,
    /// Path of the file relative to the project root, as shown in messages.
    pub display_path: String,
    /// Imports of the file by alias: the imported module (`None` when the file could
    /// not be loaded) and whether the import is re-exported (`export "…" as Name`).
    pub imports: HashMap<String, (Option<usize>, bool)>,
    pub is_main: bool,
}

/// One file to analyze: its AST and, when it is not the analyzer's own context, the
/// diagnostics bag its messages go to.
pub struct ModuleUnit<'m> {
    pub root: &'m mut NodeCompound,
    pub diagnostics: Option<&'m mut DiagnosticBag>,
    pub info: ModuleInfo,
}

/// Kind of an item exported by a file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExportKind {
    Variable,
    Constant,
    Function,
    Enumeration,
    Structure,
    TypeAlias,
    Import,
}

/// An exported item of a file, for the language server.
#[derive(Debug, Clone)]
pub struct ExportedItem {
    pub name: String,
    pub kind: ExportKind,
    /// Type, signature or path of the item.
    pub detail: String,
}

#[derive(Debug, Clone, Default)]
pub(super) struct ModuleState {
    pub(super) global_scope: usize,
    /// Scopes created while analyzing the module: `scope_start..scope_end`.
    pub(super) scope_start: usize,
    pub(super) scope_end: usize,
    /// Names of the exported variables, constants, functions and enumerations.
    pub(super) exports: HashSet<String>,
}

impl<'a> Analyzer<'a> {
    /// Makes module `k` the current one: its global scope and its diagnostics.
    pub(super) fn enter_module(&mut self, k: usize, unit: &mut ModuleUnit) {
        self.current_module = k;
        self.global_scope = self.module_states[k].global_scope;
        self.current_scope = self.global_scope;
        if let Some(bag) = unit.diagnostics.as_deref_mut() {
            std::mem::swap(&mut self.context.diagnostic_bag, bag);
        }
    }

    pub(super) fn exit_module(&mut self, unit: &mut ModuleUnit) {
        if let Some(bag) = unit.diagnostics.as_deref_mut() {
            std::mem::swap(&mut self.context.diagnostic_bag, bag);
        }
    }

    /// Internal name of a top-level name of the current module (`cos` becomes
    /// `src/maths/utils::cos`). Names already qualified are returned as they are.
    pub fn qualify(&self, name: &str) -> String {
        if name.contains("::") {
            return name.to_string();
        }
        let prefix = self
            .modules
            .get(self.current_module)
            .map_or("", |m| m.prefix.as_str());
        format!("{prefix}{name}")
    }

    /// Plain name of a qualified internal name, for messages.
    pub fn plain_name(name: &str) -> &str {
        name.rsplit("::").next().unwrap_or(name)
    }

    /// Module whose prefix is `prefix` (`src/maths/utils::`).
    fn module_by_prefix(&self, prefix: &str) -> Option<usize> {
        self.modules.iter().position(|m| !m.is_main && m.prefix == prefix)
    }

    /// Global scope and plain name of a qualified global (`src/maths/utils::PI`).
    pub(super) fn qualified_global<'n>(&self, name: &'n str) -> Option<(usize, &'n str)> {
        let (prefix, plain) = name.rsplit_once("::")?;
        let module = self.module_by_prefix(&format!("{prefix}::"))?;
        Some((self.module_states[module].global_scope, plain))
    }

    /// Records that the current module exports `name`.
    pub fn export_name(&mut self, name: &str) {
        if let Some(state) = self.module_states.get_mut(self.current_module) {
            state.exports.insert(name.to_string());
        }
    }

    /// Items exported by `module`, sorted by name.
    pub fn exported_items(&self, module: usize) -> Vec<ExportedItem> {
        let info = &self.modules[module];
        let mut items: Vec<ExportedItem> = self.module_states[module]
            .exports
            .iter()
            .filter_map(|name| {
                let key = format!("{}{name}", info.prefix);
                let (kind, detail) = if let Some(func) = self.functions.get(&key) {
                    (ExportKind::Function, Self::function_symbol_type(func).to_string())
                } else if let Some(enumeration) = self.enums.get(&key) {
                    (ExportKind::Enumeration, if enumeration.is_flag { "flag" } else { "enum" }.to_string())
                } else if let Some(aliased) = self.type_aliases.get(&key) {
                    (ExportKind::TypeAlias, aliased.to_string())
                } else if self.structs.contains_key(&key) {
                    (ExportKind::Structure, "struct".to_string())
                } else {
                    let sym = self.scopes[self.module_states[module].global_scope].symbols.get(name)?;
                    let kind = if sym.is_const { ExportKind::Constant } else { ExportKind::Variable };
                    (kind, sym.var_type.to_string())
                };
                Some(ExportedItem { name: name.clone(), kind, detail })
            })
            .chain(info.imports.iter().filter(|(_, (m, exported))| *exported && m.is_some()).map(
                |(alias, (target, _))| ExportedItem {
                    name: alias.clone(),
                    kind: ExportKind::Import,
                    detail: target.map(|t| self.modules[t].display_path.clone()).unwrap_or_default(),
                },
            ))
            .collect();
        items.sort_by(|a, b| a.name.cmp(&b.name));
        items
    }

    pub(super) fn is_exported(&self, module: usize, name: &str) -> bool {
        self.module_states[module].exports.contains(name)
            || self.modules[module].imports.get(name).is_some_and(|(_, exported)| *exported)
    }

    /// Whether `module` declares `name` at top level (exported or not).
    fn module_declares(&self, module: usize, name: &str) -> bool {
        let key = format!("{}{name}", self.modules[module].prefix);
        self.scopes[self.module_states[module].global_scope].symbols.contains_key(name)
            || self.functions.contains_key(&key)
            || self.enums.contains_key(&key)
            || self.structs.contains_key(&key)
            || self.type_aliases.contains_key(&key)
            || self.modules[module].imports.contains_key(name)
    }

    /// Module reached through the import aliases `path` (`["MathUtils", "Inner"]`)
    /// from the current module. `Err(None)` when the error was already reported (a
    /// file that could not be loaded).
    pub fn resolve_import_path(&self, path: &[String]) -> Result<usize, Option<String>> {
        let mut module = self.current_module;
        for (i, alias) in path.iter().enumerate() {
            let Some(&(target, exported)) = self.modules[module].imports.get(alias) else {
                return Err(Some(if i == 0 {
                    let aliases = self.modules[module].imports.keys().map(String::as_str);
                    format!("Unknown import `{alias}`{}", suggest::hint(alias, aliases))
                } else {
                    format!("`{}` has no import `{alias}`", self.modules[module].display_path)
                }));
            };
            if i > 0 && !exported {
                return Err(Some(format!(
                    "Import `{alias}` is not exported by `{}`",
                    self.modules[module].display_path
                )));
            }
            module = target.ok_or(None)?;
        }
        Ok(module)
    }

    /// Internal name of `name` reached through `path` from the current module, after
    /// checking that it exists and is exported.
    pub fn resolve_imported_name(&self, path: &[String], name: &str) -> Result<String, Option<String>> {
        let module = self.resolve_import_path(path)?;
        let display = &self.modules[module].display_path;
        if !self.module_declares(module, name) {
            let exports = self.module_states[module].exports.iter().map(String::as_str);
            return Err(Some(format!("`{display}` has no `{name}`{}", suggest::hint(name, exports))));
        }
        if !self.is_exported(module, name) {
            return Err(Some(format!("`{name}` is not exported by `{display}`")));
        }
        Ok(format!("{}{name}", self.modules[module].prefix))
    }

    /// Name that the current file gives to the internal name `key`, `None` for one of another
    /// file or one that cannot be written.
    pub(super) fn local_name<'k>(&self, key: &'k str) -> Option<&'k str> {
        let prefix = self.modules.get(self.current_module).map_or("", |module| module.prefix.as_str());
        key.strip_prefix(prefix).filter(|name| !name.contains("::") && !name.contains(MEMBER_SEPARATOR))
    }

    /// Internal name of the enumeration written `written` (`Color`, `Utils::Color`,
    /// `APICA::Key`), if it is visible from the current module.
    /// Internal name of the type alias that `written` designates (`Grid`, `Maps::Grid`).
    pub fn resolve_alias_name(&self, written: &str) -> Option<String> {
        let segments: Vec<String> = written.split("::").map(str::to_string).collect();
        let (name, path) = segments.split_last()?;
        let key = if path.is_empty() {
            self.qualify(name)
        } else {
            self.resolve_imported_name(path, name).ok()?
        };
        self.type_aliases.contains_key(&key).then_some(key)
    }
}
