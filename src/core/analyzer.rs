use crate::utils::context::Context;
use crate::utils::diagnostic::{Diagnostic, DiagnosticBag, Severity};
use crate::utils::position::Position;
use crate::utils::token::TokenKind;
use apica_common::bytecodes::TypeBytecode;
use apica_common::operations as ops;
use apica_common::results::Element;
use apica_common::utils::InternalError;
use apica_common::values::{TypeValue, Value};
use std::collections::{HashMap, HashSet};
use crate::nodes::compound::NodeCompound;
use crate::nodes::declarations::enumeration::{NodeEnumChecker, NodeEnumDeclaration};
use crate::nodes::declarations::func_decl::NodeFunctionDeclaration;
use crate::utils::type_spec::TypeSpec;
use crate::nodes::node::{Node, NodeContent};
use crate::utils::constants::errors::analyzer as anl_errors;

#[derive(Debug, Clone)]
pub struct Symbol {
    pub name: String,
    pub is_const: bool,
    pub is_global: bool,
    pub is_parameter: bool,
    pub var_type: TypeValue,
    pub const_value: Option<Value>,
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

/// Name of the builtin enumeration of keyboard keys, `enum<APICA::Key>`.
pub const KEY_ENUM_NAME: &str = "APICA::Key";
/// Name of the builtin enumeration of hour formats, `enum<APICA::HourFormat>`.
pub const HOUR_FORMAT_ENUM_NAME: &str = "APICA::HourFormat";
/// Name of the builtin enumeration of mouse buttons, `enum<APICA::MouseButton>`.
pub const MOUSE_BUTTON_ENUM_NAME: &str = "APICA::MouseButton";
/// Name of the builtin enumeration of file modes, `enum<APICA::FileMode>`.
pub const FILE_MODE_ENUM_NAME: &str = "APICA::FileMode";
/// Name of the builtin enumeration of gamepad buttons, `enum<APICA::GamepadButton>`.
pub const GAMEPAD_BUTTON_ENUM_NAME: &str = "APICA::GamepadButton";
/// Name of the builtin enumeration of gamepad axes, `enum<APICA::GamepadAxis>`.
pub const GAMEPAD_AXIS_ENUM_NAME: &str = "APICA::GamepadAxis";
/// Name of the builtin enumeration of text alignments, `enum<APICA::TextAlign>`.
pub const TEXT_ALIGN_ENUM_NAME: &str = "APICA::TextAlign";
/// Name of the builtin enumeration of blend modes, `enum<APICA::BlendMode>`.
pub const BLEND_MODE_ENUM_NAME: &str = "APICA::BlendMode";
/// Every builtin enumeration.
pub const BUILTIN_ENUM_NAMES: &[&str] = &[
    KEY_ENUM_NAME,
    HOUR_FORMAT_ENUM_NAME,
    MOUSE_BUTTON_ENUM_NAME,
    FILE_MODE_ENUM_NAME,
    GAMEPAD_BUTTON_ENUM_NAME,
    GAMEPAD_AXIS_ENUM_NAME,
    TEXT_ALIGN_ENUM_NAME,
    BLEND_MODE_ENUM_NAME,
];

#[derive(Debug, Clone)]
pub struct EnumMemberSymbol {
    pub name: String,
    pub value: u64,
    /// Position of the member name; `None` for builtin enumerations.
    pub position: Option<Position>,
}

/// An enumeration: named `uint` constants, only known at compile time.
#[derive(Debug, Clone)]
pub struct EnumSymbol {
    pub name: String,
    /// Position of the enumeration name; `None` for builtin enumerations.
    pub position: Option<Position>,
    pub members: Vec<EnumMemberSymbol>,
}

impl EnumSymbol {
    pub fn member(&self, name: &str) -> Option<&EnumMemberSymbol> {
        self.members.iter().find(|m| m.name == name)
    }

    pub fn has_value(&self, value: u64) -> bool {
        self.members.iter().any(|m| m.value == value)
    }

    /// `APICA::Key`: one member per key, named after `ApicaKey` (`Space`, `Digit0`…).
    pub fn builtin_keys() -> Self {
        Self {
            name: KEY_ENUM_NAME.to_string(),
            position: None,
            members: apica_common::constants::keys::ALL_KEYS
                .iter()
                .map(|&key| EnumMemberSymbol {
                    name: format!("{key:?}"),
                    value: key as u64,
                    position: None,
                })
                .collect(),
        }
    }

    /// `APICA::HourFormat`: `H12` and `H24`, valued 12 and 24.
    pub fn builtin_hour_formats() -> Self {
        Self {
            name: HOUR_FORMAT_ENUM_NAME.to_string(),
            position: None,
            members: apica_common::constants::hour_format::ALL_HOUR_FORMATS
                .iter()
                .map(|&format| EnumMemberSymbol {
                    name: format!("{format:?}"),
                    value: format as u64,
                    position: None,
                })
                .collect(),
        }
    }

    /// `APICA::MouseButton`: `Left`, `Right`, `Middle`, `Back` and `Forward`.
    pub fn builtin_mouse_buttons() -> Self {
        Self {
            name: MOUSE_BUTTON_ENUM_NAME.to_string(),
            position: None,
            members: apica_common::constants::mouse_buttons::ALL_MOUSE_BUTTONS
                .iter()
                .map(|&button| EnumMemberSymbol {
                    name: format!("{button:?}"),
                    value: button as u64,
                    position: None,
                })
                .collect(),
        }
    }

    /// `APICA::FileMode`: `Read`, `Overwrite`, `Append`, `CreateNew` and `ReadWrite`.
    pub fn builtin_file_modes() -> Self {
        Self {
            name: FILE_MODE_ENUM_NAME.to_string(),
            position: None,
            members: apica_common::constants::file_mode::ALL_FILE_MODES
                .iter()
                .map(|&mode| EnumMemberSymbol {
                    name: format!("{mode:?}"),
                    value: mode as u64,
                    position: None,
                })
                .collect(),
        }
    }

    /// `APICA::GamepadButton`: `South`, `East`, `West`, `North`, the bumpers, triggers,
    /// sticks and the directional pad.
    pub fn builtin_gamepad_buttons() -> Self {
        Self {
            name: GAMEPAD_BUTTON_ENUM_NAME.to_string(),
            position: None,
            members: apica_common::constants::gamepad::ALL_GAMEPAD_BUTTONS
                .iter()
                .map(|&button| EnumMemberSymbol { name: format!("{button:?}"), value: button as u64, position: None })
                .collect(),
        }
    }

    /// `APICA::GamepadAxis`: `LeftX`, `LeftY`, `RightX`, `RightY`, `LeftTrigger` and
    /// `RightTrigger`.
    pub fn builtin_gamepad_axes() -> Self {
        Self {
            name: GAMEPAD_AXIS_ENUM_NAME.to_string(),
            position: None,
            members: apica_common::constants::gamepad::ALL_GAMEPAD_AXES
                .iter()
                .map(|&axis| EnumMemberSymbol { name: format!("{axis:?}"), value: axis as u64, position: None })
                .collect(),
        }
    }

    /// `APICA::TextAlign`: `Left`, `Center` and `Right`.
    pub fn builtin_text_aligns() -> Self {
        Self {
            name: TEXT_ALIGN_ENUM_NAME.to_string(),
            position: None,
            members: apica_common::constants::text_align::ALL_TEXT_ALIGNS
                .iter()
                .map(|&align| EnumMemberSymbol { name: format!("{align:?}"), value: align as u64, position: None })
                .collect(),
        }
    }

    /// `APICA::BlendMode`: `Alpha`, `Additive` and `Subtract`.
    pub fn builtin_blend_modes() -> Self {
        Self {
            name: BLEND_MODE_ENUM_NAME.to_string(),
            position: None,
            members: apica_common::constants::blend_mode::ALL_BLEND_MODES
                .iter()
                .map(|&mode| EnumMemberSymbol { name: format!("{mode:?}"), value: mode as u64, position: None })
                .collect(),
        }
    }

    /// Every builtin enumeration, by name.
    pub fn builtins() -> HashMap<String, Self> {
        [
            Self::builtin_keys(),
            Self::builtin_hour_formats(),
            Self::builtin_mouse_buttons(),
            Self::builtin_file_modes(),
            Self::builtin_gamepad_buttons(),
            Self::builtin_gamepad_axes(),
            Self::builtin_text_aligns(),
            Self::builtin_blend_modes(),
        ]
            .into_iter()
            .map(|e| (e.name.clone(), e))
            .collect()
    }
}

/// State of the code enclosing a lambda, restored when its body is analyzed.
#[derive(Debug, Clone)]
pub struct LambdaContext {
    scope: usize,
    return_type: Option<TypeValue>,
    in_function: bool,
    member: Option<crate::core::structures::CurrentMember>,
}

#[derive(Debug, Clone)]
pub struct ResolvedFunctionParam {
    pub name: String,
    pub param_type: TypeValue,
    pub is_variadic: bool,
    pub default_value: Option<Node>,
}

#[derive(Debug, Clone)]
pub struct FunctionSymbol {
    pub name: String,
    pub func_index: u16,
    pub params: Vec<ResolvedFunctionParam>,
    pub return_type: Option<TypeValue>,
    pub position: Position,
    pub used: bool,
    pub callees: HashSet<String>,
}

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
struct ModuleState {
    global_scope: usize,
    /// Scopes created while analyzing the module: `scope_start..scope_end`.
    scope_start: usize,
    scope_end: usize,
    /// Names of the exported variables, constants, functions and enumerations.
    exports: HashSet<String>,
}

pub struct Analyzer<'a> {
    pub context: &'a mut Context,
    /// Files of the program, dependencies first and the main file last.
    pub modules: Vec<ModuleInfo>,
    module_states: Vec<ModuleState>,
    pub current_module: usize,
    pub scopes: Vec<Scope>,
    pub current_scope: usize,
    pub global_scope: usize,
    pub functions: HashMap<String, FunctionSymbol>,
    /// Enumerations by name, builtin ones (`APICA::Key`) included.
    pub enums: HashMap<String, EnumSymbol>,
    /// Enumerations whose values are checked at runtime by a `… as enum<Name>`, in
    /// order of first use: each one gets a generated checker function.
    pub enum_checkers: Vec<String>,
    /// Structures by internal name.
    pub structs: HashMap<String, crate::core::structures::StructSymbol>,
    /// Constructor or method being analyzed.
    pub current_member: Option<crate::core::structures::CurrentMember>,
    /// What each method does to its instance, by internal function name.
    pub method_effects: HashMap<String, crate::core::structures::MethodEffects>,
    /// Method calls on receivers that must not change, checked once every method is known.
    pub receiver_checks: Vec<crate::core::structures::ReceiverCheck>,
    /// Set while `this` is analyzed as the left side of `this.member`.
    pub this_as_receiver: bool,
    /// Every symbol declared in the program, in declaration order (all scopes).
    pub declarations: Vec<Symbol>,
    /// Every resolved occurrence of a user symbol, declarations included.
    pub references: Vec<SymbolReference>,
    pub next_func_index: u16,
    pub current_return_type: Option<TypeValue>,
    pub current_function_name: Option<String>,
    pub in_function: bool,
    /// Scope active where each enclosing lambda was written, innermost last. Lambdas do
    /// not capture: their scope hangs off the globals, and these scopes only serve to
    /// explain why a local of the enclosing code is not visible.
    pub lambda_outer_scopes: Vec<usize>,

    /// Whether a missing `specs` block or entrypoint is an error. Only the compilation
    /// requires them: the language server also opens library files and files that are
    /// not the main one of the project.
    pub require_program_structure: bool,

    pub has_init_entry: bool,
    pub has_update_entry: bool,
    pub has_quit_entry: bool,

    pub has_specs_block: bool,
    pub has_spec_id: bool,
    pub has_spec_title: bool,
    pub has_spec_version: bool,
}

impl<'a> Analyzer<'a> {
    pub fn init(context: &'a mut Context) -> Self {
        Self {
            context,
            modules: Vec::new(),
            module_states: Vec::new(),
            current_module: 0,
            scopes: vec![Scope::default()],
            current_scope: 0,
            global_scope: 0,
            functions: HashMap::new(),
            enums: EnumSymbol::builtins(),
            enum_checkers: Vec::new(),
            structs: crate::core::structures::StructSymbol::builtins(),
            current_member: None,
            method_effects: HashMap::new(),
            receiver_checks: Vec::new(),
            this_as_receiver: false,
            declarations: Vec::new(),
            references: Vec::new(),
            next_func_index: 0,
            current_return_type: None,
            current_function_name: None,
            in_function: false,
            lambda_outer_scopes: Vec::new(),
            require_program_structure: true,
            has_init_entry: false,
            has_update_entry: false,
            has_quit_entry: false,
            has_specs_block: false,
            has_spec_id: false,
            has_spec_title: false,
            has_spec_version: false,
        }
    }

    /// Analyzes a program made of a single file.
    #[cfg(test)]
    pub fn analyze_root(&mut self, root: &mut NodeCompound) -> Result<(), InternalError> {
        self.analyze_modules(vec![ModuleUnit {
            root,
            diagnostics: None,
            info: ModuleInfo {
                is_main: true,
                ..Default::default()
            },
        }])
    }

    /// Analyzes the files of a program, dependencies first and the main file last.
    /// Only the declarations and references of the main file are kept (for the
    /// language server).
    pub fn analyze_modules(&mut self, mut units: Vec<ModuleUnit>) -> Result<(), InternalError> {
        self.modules = units.iter().map(|u| u.info.clone()).collect();
        self.module_states = vec![ModuleState::default(); units.len()];
        let mut main_marks = (0, 0);

        for (k, unit) in units.iter_mut().enumerate() {
            let global_scope = if k == 0 {
                0
            } else {
                self.scopes.push(Scope::default());
                self.scopes.len() - 1
            };
            self.module_states[k].global_scope = global_scope;
            self.module_states[k].scope_start = global_scope;
            if self.modules[k].is_main {
                main_marks = (self.declarations.len(), self.references.len());
            }
            self.enter_module(k, unit);
            self.analyze_module_nodes(unit.root)?;
            self.module_states[k].scope_end = self.scopes.len();
            self.exit_module(unit);
        }

        // 1. Propagate transitive function usage starting from root/entrypoint calls.
        self.propagate_function_usage();
        let mutating_methods = self.mutating_methods();

        for (k, unit) in units.iter_mut().enumerate() {
            self.enter_module(k, unit);
            // 2. Emit warnings for unused global variables/constants and unused functions.
            self.report_unused_globals_and_functions();
            self.report_receiver_checks(&mutating_methods);
            // 3. Synchronize AST declaration nodes so dead code is skipped during emission.
            self.mark_unused_declarations(unit.root);
            if self.modules[k].is_main {
                let root_pos = unit
                    .root
                    .nodes
                    .first()
                    .map(|n| n.position)
                    .unwrap_or_else(Position::empty);
                self.validate_program_structure(root_pos);
            }
            self.exit_module(unit);
        }

        // 4. Checker functions of `as enum<…>` casts, emitted before every function.
        let checkers: Vec<Node> = self
            .enum_checkers
            .iter()
            .filter_map(|name| self.enums.get(name))
            .map(|e| {
                let mut values: Vec<u64> = e.members.iter().map(|m| m.value).collect();
                values.sort_unstable();
                values.dedup();
                Node::create(
                    NodeContent::EnumChecker(NodeEnumChecker {
                        enum_name: e.name.clone(),
                        values,
                    }),
                    Position::empty(),
                )
            })
            .collect();
        if let Some(first) = units.first_mut() {
            first.root.nodes.splice(0..0, checkers);
        }

        // Positions of the other files mean nothing in the main one.
        self.declarations.drain(..main_marks.0);
        self.references.drain(..main_marks.1);
        Ok(())
    }

    fn analyze_module_nodes(&mut self, root: &mut NodeCompound) -> Result<(), InternalError> {
        // Enumerations first: function signatures can use their types.
        for node in &mut root.nodes {
            let pos = node.position;
            if let NodeContent::EnumDecl(decl) = &mut node.content {
                self.register_enum(pos, decl)?;
            }
        }
        // Then structures: their names, then the types of their attributes.
        self.register_struct_names(&mut root.nodes);
        self.register_struct_fields(&mut root.nodes);
        for node in &mut root.nodes {
            let pos = node.position;
            if let NodeContent::FunctionDecl(decl) = &mut node.content
                && self.register_function_signature(pos, decl)?
            {
                self.register_struct_member(pos, decl);
            }
        }
        self.check_struct_constructors(&root.nodes);

        let is_main = self.modules[self.current_module].is_main;
        for node in &mut root.nodes {
            if !is_main
                && matches!(
                    node.content,
                    NodeContent::Specifications(_) | NodeContent::Entrypoint(_)
                )
            {
                self.report_error(
                    node.position,
                    "Only the main file can declare `specs` and entrypoints",
                );
                continue;
            }
            node.analyze(self)?;
        }
        Ok(())
    }

    /// Makes module `k` the current one: its global scope and its diagnostics.
    fn enter_module(&mut self, k: usize, unit: &mut ModuleUnit) {
        self.current_module = k;
        self.global_scope = self.module_states[k].global_scope;
        self.current_scope = self.global_scope;
        if let Some(bag) = unit.diagnostics.as_deref_mut() {
            std::mem::swap(&mut self.context.diagnostic_bag, bag);
        }
    }

    fn exit_module(&mut self, unit: &mut ModuleUnit) {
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
    fn qualified_global<'n>(&self, name: &'n str) -> Option<(usize, &'n str)> {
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
                } else if self.enums.contains_key(&key) {
                    (ExportKind::Enumeration, "enum".to_string())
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

    fn is_exported(&self, module: usize, name: &str) -> bool {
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
                    format!("Unknown import `{alias}`")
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
            return Err(Some(format!("`{display}` has no `{name}`")));
        }
        if !self.is_exported(module, name) {
            return Err(Some(format!("`{name}` is not exported by `{display}`")));
        }
        Ok(format!("{}{name}", self.modules[module].prefix))
    }

    /// Internal name of the enumeration written `written` (`Color`, `Utils::Color`,
    /// `APICA::Key`), if it is visible from the current module.
    pub fn resolve_enum_name(&self, written: &str) -> Option<String> {
        if self.enums.get(written).is_some_and(|e| e.position.is_none()) {
            return Some(written.to_string());
        }
        let segments: Vec<String> = written.split("::").map(str::to_string).collect();
        let (name, path) = segments.split_last()?;
        let key = if path.is_empty() {
            self.qualify(name)
        } else {
            self.resolve_imported_name(path, name).ok()?
        };
        self.enums.contains_key(&key).then_some(key)
    }

    fn propagate_function_usage(&mut self) {
        let mut queue: Vec<String> = self
            .functions
            .values()
            .filter(|f| f.used)
            .map(|f| f.name.clone())
            .collect();

        while let Some(caller_name) = queue.pop() {
            let callees: Vec<String> = self
                .functions
                .get(&caller_name)
                .map(|f| f.callees.iter().cloned().collect())
                .unwrap_or_default();

            for callee in callees {
                if let Some(target) = self.functions.get_mut(&callee)
                    && !target.used {
                        target.used = true;
                        queue.push(callee);
                    }
            }
        }
    }

    /// Reports the unused top-level declarations of the current module. Exported ones
    /// are the module's interface and are never reported.
    fn report_unused_globals_and_functions(&mut self) {
        let exports = self.module_states[self.current_module].exports.clone();
        let mut unused_globals: Vec<(Position, String, bool)> = self.scopes[self.global_scope]
            .symbols
            .values()
            .filter(|s| !s.used && !s.name.starts_with('_') && !exports.contains(&s.name))
            .map(|s| (s.position, s.name.clone(), s.is_const))
            .collect();
        unused_globals.sort_by_key(|(pos, _, _)| pos.start);

        for (pos, name, is_const) in unused_globals {
            let kind = if is_const { "constant" } else { "variable" };
            self.report_warning(pos, format!("Unused global {kind} `{name}`"));
        }

        let mut unmutated_globals: Vec<(Position, String)> = self.scopes[self.global_scope]
            .symbols
            .values()
            .filter(|s| !s.is_const && s.used && !s.mutated && !s.name.starts_with('_'))
            .map(|s| (s.position, s.name.clone()))
            .collect();
        unmutated_globals.sort_by_key(|(pos, _)| pos.start);

        for (pos, name) in unmutated_globals {
            self.report_warning(
                pos,
                format!("Global variable `{name}` is never mutated; consider declaring it as `const`"),
            );
        }

        let prefix = self.modules[self.current_module].prefix.clone();
        let mut unused_funcs: Vec<(Position, String)> = self
            .functions
            .values()
            .filter(|f| {
                let Some(plain) = f.name.strip_prefix(prefix.as_str()) else {
                    return false;
                };
                !f.used
                    && !plain.contains("::")
                    && !plain.starts_with('_')
                    && !plain.contains(crate::nodes::declarations::structure::MEMBER_SEPARATOR)
                    && !exports.contains(plain)
            })
            .map(|f| (f.position, Self::plain_name(&f.name).to_string()))
            .collect();
        unused_funcs.sort_by_key(|(pos, _)| pos.start);

        for (pos, name) in unused_funcs {
            self.report_warning(pos, format!("Unused function `{name}`"));
        }
    }

    fn mark_unused_declarations(&self, compound: &mut NodeCompound) {
        for node in &mut compound.nodes {
            self.mark_unused_node(node);
        }
    }

    fn mark_unused_node(&self, node: &mut Node) {
        match &mut node.content {
            NodeContent::VarConstDecl(decl) => {
                if let Some(sym) = self.find_symbol_by_position(&decl.name, node.position) {
                    decl.is_used = sym.used;
                }
            }
            NodeContent::FunctionDecl(decl) => {
                if let Some(fn_sym) = self.functions.get(&self.qualify(&decl.name)) {
                    decl.is_used = fn_sym.used;
                }
                if decl.is_used {
                    self.mark_unused_node(&mut decl.body);
                }
            }
            NodeContent::Compound(c) => self.mark_unused_declarations(c),
            NodeContent::Entrypoint(e) => self.mark_unused_node(&mut e.body),
            NodeContent::GlobalScope(g) => self.mark_unused_node(&mut g.contained),
            NodeContent::IfElse(ie) => {
                self.mark_unused_node(&mut ie.if_body);
                if let Some(eb) = &mut ie.else_body {
                    self.mark_unused_node(eb);
                }
            }
            NodeContent::Switch(switch) => {
                for body in switch.bodies_mut() {
                    self.mark_unused_node(body);
                }
            }
            NodeContent::While(w) => self.mark_unused_node(&mut w.body),
            NodeContent::Foreach(f) => self.mark_unused_node(&mut f.body),
            NodeContent::For(f) => {
                if let Some(init) = &mut f.init {
                    self.mark_unused_node(init);
                }
                self.mark_unused_node(&mut f.body);
            }
            NodeContent::TryCatch(tc) => {
                self.mark_unused_node(&mut tc.try_body);
                for c in &mut tc.catches {
                    self.mark_unused_node(&mut c.body);
                }
                if let Some(fb) = &mut tc.finally_body {
                    self.mark_unused_node(fb);
                }
            }
            _ => {}
        }
    }

    /// Symbol `name` declared at `pos` in the current module: positions of different
    /// files are unrelated, so only the module's own scopes are searched.
    fn find_symbol_by_position(&self, name: &str, pos: Position) -> Option<&Symbol> {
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

    fn validate_program_structure(&mut self, fallback_pos: Position) {
        if !self.require_program_structure {
            // Fields of a `specs` block that is present are still checked.
            if self.has_specs_block {
                self.validate_spec_fields(fallback_pos);
            }
            return;
        }
        if !self.has_init_entry {
            self.report_error(fallback_pos, anl_errors::ANL_MISSING_INIT_ENTRY);
        }
        if !self.has_update_entry {
            self.report_error(fallback_pos, anl_errors::ANL_MISSING_UPDATE_ENTRY);
        }
        if !self.has_quit_entry {
            self.report_error(fallback_pos, anl_errors::ANL_MISSING_QUIT_ENTRY);
        }

        if !self.has_specs_block {
            self.report_error(fallback_pos, anl_errors::ANL_MISSING_SPECS_BLOCK);
            return;
        }
        self.validate_spec_fields(fallback_pos);
    }

    fn validate_spec_fields(&mut self, fallback_pos: Position) {
        if !self.has_spec_id {
            self.report_error(fallback_pos, anl_errors::ANL_MISSING_SPEC_ID);
        }
        if !self.has_spec_title {
            self.report_error(fallback_pos, anl_errors::ANL_MISSING_SPEC_TITLE);
        }
        if !self.has_spec_version {
            self.report_error(fallback_pos, anl_errors::ANL_MISSING_SPEC_VERSION);
        }
    }

    fn register_enum(
        &mut self,
        pos: Position,
        decl: &mut NodeEnumDeclaration,
    ) -> Result<(), InternalError> {
        if crate::utils::type_spec::is_builtin_type_name(&decl.name) {
            self.report_error(
                pos,
                format!("`{}` is a builtin type name and cannot be used as an enumeration name", decl.name),
            );
            return Ok(());
        }
        let key = self.qualify(&decl.name);
        if self.enums.contains_key(&key) {
            self.report_error(pos, format!("Enumeration `{}` is already declared", decl.name));
            return Ok(());
        }
        if decl.is_exported {
            self.export_name(&decl.name);
        }
        if decl.members.is_empty() {
            self.report_error(pos, format!("Enumeration `{}` has no member", decl.name));
        }
        self.add_reference(pos, pos, false);

        let mut members: Vec<EnumMemberSymbol> = Vec::with_capacity(decl.members.len());
        let mut next = Some(0u64);
        for member in &mut decl.members {
            if members.iter().any(|m| m.name == member.name) {
                self.report_error(
                    member.position,
                    format!("Member `{}` is already declared in `{}`", member.name, decl.name),
                );
                continue;
            }
            let value = if let Some(expr) = &mut member.value {
                expr.analyze(self)?;
                let constant = match &expr.effective().content {
                    NodeContent::Literal(lit) => match lit.value {
                        Value::UnsignedInteger(Some(v)) => Some(v),
                        Value::Integer(Some(v)) => u64::try_from(v).ok(),
                        _ => None,
                    },
                    _ => None,
                };
                if constant.is_none() {
                    self.report_error(
                        expr.position,
                        format!(
                            "Value of `{}.{}` must be a constant unsigned integer",
                            decl.name, member.name
                        ),
                    );
                }
                constant
            } else {
                if next.is_none() {
                    self.report_error(
                        member.position,
                        format!("Value of `{}.{}` overflows a <uint>", decl.name, member.name),
                    );
                }
                next
            };
            let value = value.unwrap_or(0);
            next = value.checked_add(1);
            self.add_reference(member.position, member.position, false);
            members.push(EnumMemberSymbol {
                name: member.name.clone(),
                value,
                position: Some(member.position),
            });
        }

        self.enums.insert(
            key.clone(),
            EnumSymbol {
                name: key,
                position: Some(pos),
                members,
            },
        );
        Ok(())
    }

    /// Resolves a written type, `enum<Name>` included.
    pub fn resolve_type(&self, spec: &TypeSpec) -> Option<TypeValue> {
        spec.resolve(&|name| self.resolve_enum_name(name), &|name| self.resolve_struct_name(name))
    }

    /// Enumeration named by `node` when it is the left side of `Name.Member`: a user
    /// enumeration not shadowed by a variable, or a builtin one (`APICA::Key`).
    pub fn enum_access_target(&self, node: &Node) -> Option<String> {
        match &node.content {
            NodeContent::VarConstCall(vc) => {
                if self.lookup_symbol(&vc.name).is_some() {
                    return None;
                }
                let key = self.qualify(&vc.name);
                self.enums.contains_key(&key).then_some(key)
            }
            NodeContent::PackageCall(pkg) => {
                let (path, inner) = pkg.flatten();
                let NodeContent::VarConstCall(vc) = &inner.content else {
                    return None;
                };
                self.resolve_enum_name(&format!("{}::{}", path.join("::"), vc.name))
            }
            _ => None,
        }
    }

    /// Asks for the checker function of `enum_name` (see [`NodeEnumChecker`]).
    pub fn require_enum_checker(&mut self, enum_name: &str) {
        if !self.enum_checkers.iter().any(|n| n == enum_name) {
            self.enum_checkers.push(enum_name.to_string());
        }
    }

    /// Registers the signature of `decl`; `false` when it cannot be (reported error).
    pub fn register_function_signature(
        &mut self,
        pos: Position,
        decl: &mut NodeFunctionDeclaration,
    ) -> Result<bool, InternalError> {
        if crate::utils::type_spec::is_builtin_type_name(&decl.name) {
            self.report_error(
                pos,
                format!("`{}` is a builtin type name and cannot be used as a function name", decl.name),
            );
            return Ok(false);
        }
        let key = self.qualify(&decl.name);
        if self.functions.contains_key(&key) {
            let message = match &decl.member {
                Some(m) if m.kind == crate::nodes::declarations::structure::MemberKind::Constructor => format!(
                    "`{}` already has a constructor taking {} parameter(s)",
                    m.struct_name,
                    decl.params.len()
                ),
                Some(m) => format!("`{}` already has a method named `{}`", m.struct_name, m.member_name),
                None if self.structs.contains_key(&key) => {
                    format!("`{}` is already declared as a structure", decl.name)
                }
                None => format!("Function `{}` is already declared", decl.name),
            };
            self.report_error(pos, message);
            return Ok(false);
        }
        if decl.member.is_none() && self.structs.contains_key(&key) {
            self.report_error(pos, format!("`{}` is already declared as a structure", decl.name));
            return Ok(false);
        }
        if decl.is_exported {
            self.export_name(&decl.name);
        }

        let mut resolved_params = Vec::with_capacity(decl.params.len());
        let mut has_variadic = false;

        for p in &mut decl.params {
            if p.is_variadic {
                if has_variadic {
                    self.report_error(
                        pos,
                        format!(
                            "Function `{}` cannot have more than one variadic parameter",
                            decl.name
                        ),
                    );
                }
                has_variadic = true;
            }

            let p_type = self.resolve_type(&p.param_type).unwrap_or_else(|| {
                self.report_error(
                    pos,
                    format!(
                        "Invalid type {} for parameter `{}` in function `{}`",
                        p.param_type.repr(), p.name, decl.name
                    ),
                );
                Self::make_simple_type(TypeBytecode::Any, true)
            });

            if let Some(def_expr) = &mut p.default_value {
                def_expr.analyze(self)?;
                let def_eff = def_expr.effective();
                if def_eff.info.is_void {
                    self.report_error(
                        def_expr.position,
                        format!("Cannot use void expression as default value for `{}`", p.name),
                    );
                } else if !Self::is_type_compatible(&p_type, &def_eff.info.associated_type) {
                    self.report_error(
                        def_expr.position,
                        format!(
                            "Default value for parameter `{}` in `{}` expects {}, got {}",
                            p.name,
                            decl.name,
                            apica_common::operations::repr_type(&p_type),
                            apica_common::operations::repr_type(&def_eff.info.associated_type)
                        ),
                    );
                }
            }

            resolved_params.push(ResolvedFunctionParam {
                name: p.name.clone(),
                param_type: p_type,
                is_variadic: p.is_variadic,
                default_value: p.default_value.as_deref().cloned(),
            });
        }

        let resolved_ret = decl.return_type.as_ref().map(|rt| {
            self.resolve_type(rt).unwrap_or_else(|| {
                self.report_error(
                    pos,
                    format!(
                        "Invalid return type {} for function `{}`",
                        rt.repr(), decl.name
                    ),
                );
                Self::make_simple_type(TypeBytecode::Any, true)
            })
        });

        let idx = self.next_func_index;
        self.next_func_index += 1;
        decl.func_index = idx;
        self.add_reference(pos, pos, true);

        self.functions.insert(
            key.clone(),
            FunctionSymbol {
                name: key,
                func_index: idx,
                params: resolved_params,
                return_type: resolved_ret,
                position: pos,
                used: false,
                callees: HashSet::new(),
            },
        );
        Ok(true)
    }

    /// `function<return, param…>!` type. A missing return type is `null`.
    pub fn function_type(
        return_type: Option<&TypeValue>,
        params: impl IntoIterator<Item = TypeValue>,
    ) -> TypeValue {
        let mut contained = vec![
            return_type
                .cloned()
                .unwrap_or_else(|| Self::make_simple_type(TypeBytecode::Null, true)),
        ];
        contained.extend(params);
        TypeValue::with_contained(TypeBytecode::Function, false, contained)
    }

    /// Type of the user function `func` used as a value. A variadic parameter is a
    /// `list<…>!`, which is what the body receives.
    pub fn function_symbol_type(func: &FunctionSymbol) -> TypeValue {
        Self::function_type(
            func.return_type.as_ref(),
            func.params.iter().map(|p| {
                if p.is_variadic {
                    TypeValue::with_contained(TypeBytecode::List, false, vec![p.param_type.clone()])
                } else {
                    p.param_type.clone()
                }
            }),
        )
    }

    /// Enters the body of a lambda returning `return_type`: a scope that only sees the
    /// globals. Returns what [`Self::exit_lambda`] needs to restore the enclosing code.
    pub fn enter_lambda(&mut self, return_type: Option<TypeValue>) -> LambdaContext {
        let outer = LambdaContext {
            scope: self.current_scope,
            return_type: self.current_return_type.take(),
            in_function: self.in_function,
            // A lambda is not a member: `this` is not visible in it.
            member: self.current_member.take(),
        };
        self.lambda_outer_scopes.push(self.current_scope);
        let new_idx = self.scopes.len();
        self.scopes.push(Scope {
            symbols: HashMap::new(),
            parent: Some(self.global_scope),
        });
        self.current_scope = new_idx;
        self.current_return_type = return_type;
        self.in_function = true;
        outer
    }

    pub fn exit_lambda(&mut self, outer: LambdaContext) {
        self.pop_scope();
        self.lambda_outer_scopes.pop();
        self.current_scope = outer.scope;
        self.current_return_type = outer.return_type;
        self.in_function = outer.in_function;
        self.current_member = outer.member;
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

    /// Signature of the builtin `error(name: string!, details: string = null): error!`.
    pub fn error_constructor() -> FunctionSymbol {
        let param = |name: &str, nullable: bool, default_value: Option<Node>| ResolvedFunctionParam {
            name: name.to_string(),
            param_type: Self::make_simple_type(TypeBytecode::String, nullable),
            is_variadic: false,
            default_value,
        };
        let null = Node::create(
            NodeContent::Literal(crate::nodes::literals::literal::NodeLiteral { value: Value::Null }),
            Position::empty(),
        );
        FunctionSymbol {
            name: crate::utils::constants::ERROR_CONSTRUCTOR_NAME.to_string(),
            func_index: 0,
            params: vec![param("name", false, None), param("details", true, Some(null))],
            return_type: Some(Self::make_simple_type(TypeBytecode::Error, false)),
            position: Position::empty(),
            used: true,
            callees: HashSet::new(),
        }
    }

    /// Makes a value stored into a `target`-typed slot (declaration, argument, return)
    /// actually hold that numeric type: integer literals are `uint`, so without this
    /// `const x: int! = 0` would store a `uint` and `~x` would not be `-1`.
    /// Literals are converted at compile time; other values get a `Cast` when emitted.
    pub fn coerce(node: &mut Node, target: &TypeValue) {
        const NUMERIC: [TypeBytecode; 3] =
            [TypeBytecode::Int, TypeBytecode::UnsignedInt, TypeBytecode::Float];
        let source_kind = node.effective().info.associated_type.kind;
        if !NUMERIC.contains(&target.kind)
            || !NUMERIC.contains(&source_kind)
            || source_kind == target.kind
        {
            return;
        }

        if let NodeContent::Literal(lit) = &node.effective().content {
            let converted = ops::convert(&Element::init(lit.value.clone()), target, true);
            if let Ok(element) = converted {
                let mut lit_node = Node::create(
                    NodeContent::Literal(crate::nodes::literals::literal::NodeLiteral {
                        value: element.value,
                    }),
                    node.position,
                );
                lit_node.info.associated_type = target.clone();
                lit_node.info.optimized_modifier =
                    crate::utils::optimized::OptimizedResultModifier::LITERAL;
                node.info.optimized_result = Some(Box::new(lit_node));
                node.info.associated_type = target.clone();
                return;
            }
        }
        node.info.coerce_to = Some(target.clone());
    }

    #[inline]
    pub fn lookup_function(&self, name: &str) -> Option<&FunctionSymbol> {
        self.functions.get(&self.qualify(name))
    }

    pub fn mark_function_used(&mut self, name: &str) {
        let callee = self.qualify(name);
        if let Some(caller) = self.current_function_name.as_deref().map(|c| self.qualify(c)) {
            if caller != callee
                && let Some(caller_sym) = self.functions.get_mut(&caller) {
                    caller_sym.callees.insert(callee);
                }
        } else if let Some(fn_sym) = self.functions.get_mut(&callee) {
            fn_sym.used = true;
        }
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

    pub fn push_scope(&mut self) {
        let new_idx = self.scopes.len();
        self.scopes.push(Scope {
            symbols: HashMap::new(),
            parent: Some(self.current_scope),
        });
        self.current_scope = new_idx;
    }

    pub fn pop_scope(&mut self) {
        let closing_idx = self.current_scope;
        if let Some(parent) = self.scopes[closing_idx].parent {
            let mut unused: Vec<(Position, String, bool)> = self.scopes[closing_idx]
                .symbols
                .values()
                .filter(|s| !s.used && !s.name.starts_with('_'))
                .map(|s| (s.position, s.name.clone(), s.is_const))
                .collect();
            unused.sort_by_key(|(pos, _, _)| pos.start);

            for (pos, name, is_const) in unused {
                let kind = if is_const { "constant" } else { "variable" };
                self.report_warning(pos, format!("Unused {kind} `{name}`"));
            }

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
        if self.scopes[target_idx].symbols.contains_key(&sym.name) {
            self.report_error(
                pos,
                format!("Symbol `{}` is already declared in this scope", sym.name),
            );
            return;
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

    pub fn report_error(&mut self, pos: Position, msg: impl Into<String>) {
        self.context.diagnostic_bag.add_diagnostic(Diagnostic {
            severity: Severity::Error,
            message: msg.into(),
            position: Some(pos),
        });
    }

    pub fn report_warning(&mut self, pos: Position, msg: impl Into<String>) {
        self.context.diagnostic_bag.add_diagnostic(Diagnostic {
            severity: Severity::Warning,
            message: msg.into(),
            position: Some(pos),
        });
    }

    pub fn fold_unary(&self, op: TokenKind, operand: &Value) -> Option<Value> {
        let elem = Element::init(operand.clone());
        let res = match op {
            TokenKind::Bang => ops::logical_not(&elem),
            TokenKind::Tilde => ops::bitwise_not(&elem),
            TokenKind::Minus => {
                let zero = Element::init(Value::Integer(Some(0)));
                ops::subtract(&zero, &elem)
            }
            _ => return None,
        };
        res.ok().map(|e| e.value)
    }

    pub fn fold_binary(
        &mut self,
        op: TokenKind,
        left: &Value,
        right: &Value,
        pos: Position,
    ) -> Option<Value> {
        let left_elem = Element::init(left.clone());
        let right_elem = Element::init(right.clone());

        let res = match op {
            TokenKind::Plus => ops::add(&left_elem, &right_elem),
            TokenKind::Minus => ops::subtract(&left_elem, &right_elem),
            TokenKind::Star => ops::multiply(&left_elem, &right_elem),
            TokenKind::Slash => ops::divide(&left_elem, &right_elem),
            TokenKind::Percent => ops::modulo(&left_elem, &right_elem),
            TokenKind::LeftShift => ops::left_shift(&left_elem, &right_elem),
            TokenKind::RightShift => ops::right_shift(&left_elem, &right_elem),
            TokenKind::Ampersand => ops::bitwise_and(&left_elem, &right_elem),
            TokenKind::Pipe => ops::bitwise_or(&left_elem, &right_elem),
            TokenKind::Hat => ops::bitwise_xor(&left_elem, &right_elem),
            TokenKind::EqualsEquals => ops::equals(&left_elem, &right_elem),
            TokenKind::BangEquals => ops::not_equals(&left_elem, &right_elem),
            TokenKind::Less => ops::less_than(&left_elem, &right_elem),
            TokenKind::LessEquals => ops::less_or_equals(&left_elem, &right_elem),
            TokenKind::Greater => ops::greater_than(&left_elem, &right_elem),
            TokenKind::GreaterEquals => ops::greater_or_equals(&left_elem, &right_elem),
            TokenKind::AmpersandAmpersand => Ok(ops::logical_and(&left_elem, &right_elem)),
            TokenKind::PipePipe => Ok(ops::logical_or(&left_elem, &right_elem)),
            _ => return None,
        };

        match res {
            Ok(ok) => Some(ok.value),
            Err(sig) => {
                let details = if let Value::Error(e) = &sig.value {
                    e.details.as_deref().unwrap_or(anl_errors::ANL_INVALID_CONSTANT_OPERATION)
                } else {
                    anl_errors::ANL_INVALID_CONSTANT_OPERATION
                };
                self.report_error(pos, details);
                None
            }
        }
    }

    #[inline]
    pub fn make_simple_type(kind: TypeBytecode, is_nullable: bool) -> TypeValue {
        TypeValue::new(kind, is_nullable)
    }

    pub fn type_of_value(value: &Value) -> TypeValue {
        match value {
            Value::Null => Self::make_simple_type(TypeBytecode::Null, true),
            Value::Integer(v) => Self::make_simple_type(TypeBytecode::Int, v.is_none()),
            Value::UnsignedInteger(v) => {
                Self::make_simple_type(TypeBytecode::UnsignedInt, v.is_none())
            }
            Value::Float(v) => Self::make_simple_type(TypeBytecode::Float, v.is_none()),
            Value::Boolean(v) => Self::make_simple_type(TypeBytecode::Bool, v.is_none()),
            Value::Character(v) => Self::make_simple_type(TypeBytecode::Char, v.is_none()),
            Value::String(v) => Self::make_simple_type(TypeBytecode::String, v.is_none()),
            Value::Error(v) => Self::make_simple_type(TypeBytecode::Error, v.name.is_none()),
            Value::Type(v) => (**v).clone(),
            Value::Reference(v) => v.r#type.clone(),
            Value::List(v) => v.r#type.clone(),
            Value::Dict(v) => TypeValue::with_contained(
                TypeBytecode::Dict,
                v.entries.is_none(),
                vec![v.key_type.clone(), v.value_type.clone()],
            ),
            Value::Function(v) => {
                let mut signature = v.r#type.clone();
                signature.is_nullable = v.address.is_none();
                signature
            }
            Value::Struct(v) => TypeValue::structure(v.name.clone(), v.fields.is_none()),
        }
    }

    pub fn is_type_compatible(target: &TypeValue, source: &TypeValue) -> bool {
        if target.can_collect(source) {
            return true;
        }
        // Only a value of the same enumeration (or `as enum<…>`) fits an enumeration,
        // and only a handle of the same kind (or `as font`…) fits a handle.
        if !target.is_nullable && source.is_nullable || target.enum_name.is_some() || target.handle.is_some() {
            return false;
        }
        match target.kind {
            TypeBytecode::Float => matches!(
                source.kind,
                TypeBytecode::Int
                | TypeBytecode::UnsignedInt
                | TypeBytecode::Char
                | TypeBytecode::Bool
            ),
            TypeBytecode::Int => matches!(
                source.kind,
                TypeBytecode::UnsignedInt | TypeBytecode::Char | TypeBytecode::Bool
            ),
            TypeBytecode::UnsignedInt => matches!(
                source.kind,
                TypeBytecode::Int | TypeBytecode::Char | TypeBytecode::Bool
            ),
            TypeBytecode::Char => {
                matches!(source.kind, TypeBytecode::Int | TypeBytecode::UnsignedInt)
            }
            TypeBytecode::Bool => matches!(
                source.kind,
                TypeBytecode::Int
                | TypeBytecode::UnsignedInt
                | TypeBytecode::Float
                | TypeBytecode::Char
            ),
            _ => false,
        }
    }

    #[inline]
    pub const fn is_assignment_operator(op: TokenKind) -> bool {
        matches!(
            op,
            TokenKind::Equals
            | TokenKind::PlusEquals
            | TokenKind::MinusEquals
            | TokenKind::StarEquals
            | TokenKind::SlashEquals
            | TokenKind::PercentEquals
            | TokenKind::LeftShiftEquals
            | TokenKind::RightShiftEquals
            | TokenKind::AmpersandEquals
            | TokenKind::PipeEquals
            | TokenKind::HatEquals
        )
    }

    /// Type of `left op right`. Arithmetic on enumeration values or handles gives plain
    /// numbers.
    pub fn infer_binary_type(op: TokenKind, left: TypeValue, right: TypeValue) -> TypeValue {
        Self::infer_binary_kind(op, left, right).without_nominal()
    }

    fn infer_binary_kind(op: TokenKind, left: TypeValue, right: TypeValue) -> TypeValue {
        match op {
            TokenKind::EqualsEquals
            | TokenKind::BangEquals
            | TokenKind::Less
            | TokenKind::LessEquals
            | TokenKind::Greater
            | TokenKind::GreaterEquals
            | TokenKind::AmpersandAmpersand
            | TokenKind::PipePipe => Self::make_simple_type(TypeBytecode::Bool, false),
            TokenKind::Plus => {
                if left.kind == TypeBytecode::String {
                    Self::make_simple_type(TypeBytecode::String, false)
                } else if left.kind == TypeBytecode::Float || right.kind == TypeBytecode::Float {
                    Self::make_simple_type(TypeBytecode::Float, false)
                } else if left.kind == TypeBytecode::Int || right.kind == TypeBytecode::Int {
                    Self::make_simple_type(TypeBytecode::Int, false)
                } else {
                    left
                }
            }
            TokenKind::Minus | TokenKind::Star | TokenKind::Slash | TokenKind::Percent => {
                if left.kind == TypeBytecode::Float || right.kind == TypeBytecode::Float {
                    Self::make_simple_type(TypeBytecode::Float, false)
                } else if left.kind == TypeBytecode::Int || right.kind == TypeBytecode::Int {
                    Self::make_simple_type(TypeBytecode::Int, false)
                } else {
                    left
                }
            }
            _ => left,
        }
    }
}
