use crate::utils::context::Context;
use crate::utils::diagnostic::{Diagnostic, DiagnosticBag, Severity};
use crate::utils::position::Position;
use crate::utils::token::TokenKind;
use apica_common::bytecodes::TypeBytecode;
use apica_common::operations as ops;
use apica_common::results::{Element, Signal};
use apica_common::utils::InternalError;
use apica_common::constants::files::BUILTIN_PACKAGE_NAME;
use apica_common::values::{BUILTIN_TYPE_NAME, TypeValue, Value};
use std::collections::{HashMap, HashSet};
use crate::nodes::compound::NodeCompound;
use crate::nodes::declarations::enumeration::{NodeEnumChecker, NodeEnumDeclaration};
use crate::nodes::declarations::func_decl::NodeFunctionDeclaration;
use crate::nodes::declarations::type_alias::NodeTypeAlias;
use crate::nodes::declarations::structure::{MEMBER_SEPARATOR, display_name};
use crate::utils::constants::{lookup_builtin_constant, lookup_builtin_function};
use crate::utils::suggest;
use crate::utils::type_spec::{ENUM_TYPE_NAME, STRUCT_TYPE_NAME, TypeSpec, is_builtin_type_name};
use crate::nodes::node::{Node, NodeContent};
use crate::nodes::operations::certain_errors::KnownContent;
use crate::core::lints::constant_references::{self, ConstantReference};
use crate::core::{effects, flow, inline};
use crate::core::narrowing::NonNullKey;
use crate::utils::constants::errors::analyzer as anl_errors;

impl crate::utils::type_spec::TypeNames for Analyzer<'_> {
    fn enum_key(&self, written: &str) -> Option<String> {
        self.resolve_enum_name(written)
    }

    fn struct_key(&self, written: &str) -> Option<String> {
        self.resolve_struct_name(written)
    }

    fn is_flag(&self, key: &str) -> bool {
        self.enums.get(key).is_some_and(|e| e.is_flag)
    }

    fn alias(&self, written: &str) -> Option<TypeValue> {
        let key = self.resolve_alias_name(written)?;
        self.type_aliases.get(&key).cloned()
    }
}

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
/// Name of the builtin enumeration of easings, `enum<APICA::Easing>`.
pub const EASING_ENUM_NAME: &str = "APICA::Easing";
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
    EASING_ENUM_NAME,
    "APICA::ScalingMode",
    "APICA::CursorShape",
    "APICA::InputDevice",
    "APICA::MessageBoxKind",
    "APICA::SoundGroup",
    "APICA::Wave",
    "APICA::AudioEffect",
    "APICA::Direction",
    "APICA::Weekday",
    "APICA::Month",
    "APICA::Color",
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
    /// `flag Name { … }`: the members are bits, combined with `|`, `&`, `^` and `~`.
    pub is_flag: bool,
}

impl EnumSymbol {
    pub fn member(&self, name: &str) -> Option<&EnumMemberSymbol> {
        self.members.iter().find(|m| m.name == name)
    }

    pub fn has_value(&self, value: u64) -> bool {
        if self.is_flag {
            return value & !self.mask() == 0;
        }
        self.members.iter().any(|m| m.value == value)
    }

    /// Every bit used by the members of a flag.
    pub fn mask(&self) -> u64 {
        self.members.iter().fold(0, |mask, m| mask | m.value)
    }

    /// `APICA::Key`: one member per key, named after `ApicaKey` (`Space`, `Digit0`…).
    pub fn builtin_keys() -> Self {
        Self {
            name: KEY_ENUM_NAME.to_string(),
            position: None,
            is_flag: false,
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
            is_flag: false,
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
            is_flag: false,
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
            is_flag: false,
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
            is_flag: false,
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
            is_flag: false,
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
            is_flag: false,
            members: apica_common::constants::text_align::ALL_TEXT_ALIGNS
                .iter()
                .map(|&align| EnumMemberSymbol { name: format!("{align:?}"), value: align as u64, position: None })
                .collect(),
        }
    }

    /// `APICA::BlendMode`: `Alpha`, `Additive`, `Subtract` and `Multiply`.
    pub fn builtin_blend_modes() -> Self {
        Self {
            name: BLEND_MODE_ENUM_NAME.to_string(),
            position: None,
            is_flag: false,
            members: apica_common::constants::blend_mode::ALL_BLEND_MODES
                .iter()
                .map(|&mode| EnumMemberSymbol { name: format!("{mode:?}"), value: mode as u64, position: None })
                .collect(),
        }
    }

    /// `APICA::Easing`: how `APICA::Tween` goes from a value to another.
    pub fn builtin_easings() -> Self {
        Self {
            name: EASING_ENUM_NAME.to_string(),
            position: None,
            is_flag: false,
            members: apica_common::constants::easing::ALL_EASINGS
                .iter()
                .map(|&easing| EnumMemberSymbol { name: format!("{easing:?}"), value: easing as u64, position: None })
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
            Self::builtin_easings(),
        ]
            .into_iter()
            .chain(apica_common::constants::enums::BUILTIN_ENUMS.iter().map(|builtin| Self {
                name: builtin.name.to_string(),
                position: None,
                is_flag: false,
                members: (builtin.members)()
                    .into_iter()
                    .map(|(name, value)| EnumMemberSymbol { name: name.to_string(), value, position: None })
                    .collect(),
            }))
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
    /// Set in the code that a condition known at compile time excludes: an operation that
    /// always fails is not a mistake there (`if (STEP != 0) x / STEP`).
    pub in_dead_code: bool,
    /// Variables and constants (by position) of the current file whose reference is taken.
    pub referenced_symbols: HashSet<Position>,
    /// Every `&constant` of the program, checked once every function is known.
    pub constant_references: Vec<ConstantReference>,
    /// Parameters that nothing reads: their file, their function, their position and name.
    unused_parameters: Vec<(usize, String, Position, String)>,
    /// Functions used as values: something else decides their parameters.
    pub functions_as_values: HashSet<String>,
    /// Attributes used outside their declaration, `structure.attribute`.
    pub used_attributes: HashSet<String>,
    /// Numbers of the functions to emit.
    emitted_functions: HashSet<u16>,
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
    /// Variables known not to be null, one frame per scope or guarded branch (see
    /// [`crate::core::narrowing`]).
    non_null: Vec<Vec<NonNullKey>>,
    /// Set while the `else if` of an `if` whose branch always leaves is analyzed: the `else`
    /// that is not needed is reported once, for the whole chain.
    pub in_needless_else_chain: bool,
    /// Members of enumerations named in the code, `Key.Member`.
    pub used_enum_members: HashSet<String>,
    /// Type aliases, by internal name: `typealias Grid = list<list<int!>!>!`.
    pub type_aliases: HashMap<String, TypeValue>,
    /// Declarations marked `#deprecated`, by internal name.
    pub deprecations: HashMap<String, crate::core::lints::deprecation::Deprecation>,
    /// Analyzed functions that calls with constant arguments may be computed with, by function
    /// index: every `const func`, and the plain functions, which are only computed when they
    /// turn out to compute and nothing else.
    pub const_functions: HashMap<u16, crate::core::const_eval::ConstFunction>,
    /// Indexes of the `const func`s of the program, known before their bodies are analyzed.
    pub const_function_indices: HashSet<u16>,
    /// Set while the body of a `const func` is analyzed.
    pub in_const_function: bool,
    /// Local `var`s given a constant that nothing changes, by module and declaration start:
    /// their uses are replaced with the constant (see [`crate::core::simplify`]).
    pub unchanged_locals: HashMap<(usize, u32), Value>,
    /// Number of uses of each local `var`, by the same key.
    pub local_uses: HashMap<(usize, u32), usize>,
    /// Whether the program is built with `--release`: what would change its stack traces is
    /// only done then.
    pub release: bool,
    /// Globals of the current file, which a `const func` cannot use.
    pub module_globals: HashSet<String>,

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
            in_dead_code: false,
            referenced_symbols: HashSet::new(),
            constant_references: Vec::new(),
            unused_parameters: Vec::new(),
            functions_as_values: HashSet::new(),
            used_attributes: HashSet::new(),
            emitted_functions: HashSet::new(),
            declarations: Vec::new(),
            references: Vec::new(),
            next_func_index: 0,
            current_return_type: None,
            current_function_name: None,
            in_function: false,
            lambda_outer_scopes: Vec::new(),
            non_null: vec![Vec::new()],
            in_needless_else_chain: false,
            used_enum_members: HashSet::new(),
            deprecations: HashMap::new(),
            const_functions: HashMap::new(),
            const_function_indices: HashSet::new(),
            in_const_function: false,
            module_globals: HashSet::new(),
            unchanged_locals: HashMap::new(),
            release: false,
            local_uses: HashMap::new(),
            type_aliases: HashMap::new(),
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

        // What is now known is computed (see `simplify`); the functions only the calls replaced
        // used are then not emitted.
        let mut simplifier = crate::core::simplify::Simplifier::new(
            &self.const_functions,
            &self.unchanged_locals,
            &self.local_uses,
        );
        for unit in units.iter_mut() {
            unit.root.nodes.iter_mut().for_each(|node| simplifier.simplify(node));
        }
        if self.release {
            let mut roots: Vec<&mut NodeCompound> = units.iter_mut().map(|unit| &mut *unit.root).collect();
            crate::core::simplify::inline_single_calls(&mut roots);
        }
        for unit in units.iter_mut() {
            unit.root.nodes.iter_mut().for_each(crate::core::simplify::merge_all_branch_tails);
            unit.root.nodes.iter_mut().for_each(|node| simplifier.count_accesses(node));
        }
        for unit in units.iter_mut() {
            unit.root.nodes.iter_mut().for_each(|node| simplifier.remove_dead_stores(node));
        }
        for unit in units.iter_mut() {
            unit.root.nodes.iter_mut().for_each(|node| simplifier.drop_declarations(node));
        }

        // 1. Propagate transitive function usage starting from root/entrypoint calls.
        self.propagate_function_usage();
        let mutating_methods = self.mutating_methods();
        let roots: Vec<&NodeCompound> = units.iter().map(|unit| &*unit.root).collect();
        self.emitted_functions = inline::reachable_functions(&roots);
        let nodes: Vec<&[Node]> = roots.iter().map(|root| &*root.nodes).collect();
        let reference_errors = constant_references::check(&nodes, &self.constant_references, &mutating_methods);

        for (k, unit) in units.iter_mut().enumerate() {
            self.enter_module(k, unit);
            // 2. Emit warnings for unused global variables/constants and unused functions.
            self.report_unused_globals_and_functions();
            self.report_unused_parameters_and_members();
            self.report_unused_enum_members();
            self.report_receiver_checks(&mutating_methods);
            for error in reference_errors.iter().filter(|error| error.module == k) {
                self.report_error(error.position, &*error.message);
            }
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
                        mask: e.is_flag.then(|| e.mask()),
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
        self.register_type_aliases(&root.nodes);
        self.register_struct_fields(&mut root.nodes);
        self.register_static_attributes(&root.nodes);
        for node in &mut root.nodes {
            let pos = node.position;
            if let NodeContent::FunctionDecl(decl) = &mut node.content
                && self.register_function_signature(pos, decl)?
            {
                self.register_struct_member(pos, decl);
            }
        }
        self.check_struct_constructors(&root.nodes);

        // `const func`s first: the code can then compute their calls.
        self.module_globals = global_names(&root.nodes);
        for node in &root.nodes {
            if let NodeContent::FunctionDecl(decl) = &node.content
                && decl.is_const
                && let Some(function) = self.lookup_function(&decl.name)
            {
                self.const_function_indices.insert(function.func_index);
            }
        }
        for node in &mut root.nodes {
            if matches!(&node.content, NodeContent::FunctionDecl(decl) if decl.is_const) {
                self.analyze_statement(node)?;
            }
        }

        let is_main = self.modules[self.current_module].is_main;
        for node in &mut root.nodes {
            if matches!(&node.content, NodeContent::FunctionDecl(decl) if decl.is_const) {
                continue;
            }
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
            self.analyze_statement(node)?;
        }

        self.referenced_symbols.clear();
        Ok(())
    }

    /// Whether `func_index` is a `const func`.
    pub fn is_const_function(&self, func_index: u16) -> bool {
        self.const_function_indices.contains(&func_index)
    }

    /// Reports a function that can end without the value its return type requires. Called
    /// after its body is analyzed, while its return type is still the current one.
    pub fn check_returns(&mut self, function: &str, pos: Position, body: &Node) {
        if let Some(return_type) = &self.current_return_type
            && !return_type.is_nullable
            && return_type.kind != TypeBytecode::Null
            && flow::completes(body)
        {
            let return_type = ops::repr_type(return_type);
            self.report_error(
                pos,
                format!("{function} must return a value of type {return_type} but can end without `return`"),
            );
        }
    }

    /// Analyzes a node whose value, if it has one, is not used, and warns when it is an
    /// expression that does nothing else.
    pub fn analyze_statement(&mut self, node: &mut Node) -> Result<(), InternalError> {
        let reported = self.context.diagnostic_bag.diagnostics.len();
        node.analyze(self)?;
        // `value.` being typed, an unknown name…: the error is enough.
        let has_error = self.context.diagnostic_bag.diagnostics[reported..]
            .iter()
            .any(|d| d.severity == Severity::Error);
        if has_error || effects::has_effect(node) {
            return Ok(());
        }
        let mut message = if effects::is_inert(node) {
            "This expression has no effect and is not compiled"
        } else {
            "The result of this expression is not used"
        }
        .to_string();
        if matches!(&node.content, NodeContent::BinaryOp(op) if op.operator == TokenKind::EqualsEquals) {
            message.push_str(" (`==` compares, `=` assigns)");
        }
        self.report_warning(node.position, message);
        Ok(())
    }

    /// Runs `analyze` on code that `is_dead` tells never to run.
    pub fn analyze_branch<T>(&mut self, is_dead: bool, analyze: impl FnOnce(&mut Self) -> T) -> T {
        let outer = self.in_dead_code;
        self.in_dead_code |= is_dead;
        let result = analyze(self);
        self.in_dead_code = outer;
        result
    }

    /// Reports an operation that always fails, unless it never runs.
    pub fn report_certain_failure(&mut self, pos: Position, msg: impl Into<String>) {
        if !self.in_dead_code {
            self.report_error(pos, msg);
        }
    }

    /// Analyzes a condition, and warns when it assigns a value instead of comparing it.
    pub fn analyze_condition(&mut self, node: &mut Node) -> Result<(), InternalError> {
        node.analyze(self)?;
        self.check_condition_assignment(node);
        Ok(())
    }

    fn check_condition_assignment(&mut self, node: &Node) {
        match &node.content {
            NodeContent::UnaryOp(op) if op.operator == TokenKind::Bang => {
                self.check_condition_assignment(&op.operand);
            }
            NodeContent::BinaryOp(op) => {
                if op.operator == TokenKind::Equals {
                    self.report_warning(node.position, "This condition assigns a value instead of comparing it with `==`");
                } else if matches!(op.operator, TokenKind::AmpersandAmpersand | TokenKind::PipePipe) {
                    self.check_condition_assignment(&op.left);
                    op.right.iter().for_each(|right| self.check_condition_assignment(right));
                }
            }
            _ => {}
        }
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

    /// Hint for `name`, which is not declared: a variable, a function or a type of the current
    /// file that looks like it, or the builtin that has this name.
    pub fn name_hint(&self, name: &str) -> String {
        if lookup_builtin_function(name).is_some() || lookup_builtin_constant(name).is_some() {
            return suggest::did_you_mean(&format!("{BUILTIN_PACKAGE_NAME}::{name}"));
        }
        let mut names: Vec<&str> = Vec::new();
        let mut scope = Some(self.current_scope);
        while let Some(index) = scope {
            names.extend(self.scopes[index].symbols.keys().map(String::as_str));
            scope = self.scopes[index].parent;
        }
        let functions = self.functions.keys();
        names.extend(functions.chain(self.structs.keys()).chain(self.enums.keys()).filter_map(|key| self.local_name(key)));
        suggest::hint(name, names)
    }

    /// Hint for the type `spec`, which does not exist.
    pub fn type_hint(&self, spec: &TypeSpec) -> String {
        let hint = |name: &str, keys: &mut dyn Iterator<Item = &String>| {
            suggest::hint(name, keys.filter_map(|key| match key.starts_with(BUILTIN_PACKAGE_NAME) {
                true => Some(key.as_str()),
                false => self.local_name(key),
            }))
        };
        if let [inner] = spec.contained.as_slice() {
            if spec.name == ENUM_TYPE_NAME && self.resolve_enum_name(&inner.name).is_none() {
                return hint(&inner.name, &mut self.enums.keys());
            }
            if spec.name == STRUCT_TYPE_NAME && self.resolve_struct_name(&inner.name).is_none() {
                return hint(&inner.name, &mut self.structs.keys());
            }
            if spec.name == crate::utils::type_spec::TYPEALIAS_TYPE_NAME && self.resolve_alias_name(&inner.name).is_none() {
                return hint(&inner.name, &mut self.type_aliases.keys());
            }
            if spec.name == crate::utils::type_spec::FLAG_TYPE_NAME
                && let Some(key) = self.resolve_enum_name(&inner.name)
                && !self.enums[&key].is_flag
            {
                return suggest::did_you_mean(&format!("{ENUM_TYPE_NAME}<{}>", inner.name));
            }
            if spec.name == ENUM_TYPE_NAME
                && let Some(key) = self.resolve_enum_name(&inner.name)
                && self.enums[&key].is_flag
            {
                return suggest::did_you_mean(&format!("{}<{}>", crate::utils::type_spec::FLAG_TYPE_NAME, inner.name));
            }
        }
        if matches!(
            spec.name.as_str(),
            ENUM_TYPE_NAME | STRUCT_TYPE_NAME | BUILTIN_TYPE_NAME | crate::utils::type_spec::FLAG_TYPE_NAME | crate::utils::type_spec::TYPEALIAS_TYPE_NAME
        ) {
            return String::new();
        }
        if is_builtin_type_name(&spec.name) {
            return spec.contained.iter().map(|inner| self.type_hint(inner)).find(|hint| !hint.is_empty()).unwrap_or_default();
        }
        if self.resolve_struct_name(&spec.name).is_some() {
            return suggest::did_you_mean(&format!("{STRUCT_TYPE_NAME}<{}>", spec.name));
        }
        if let Some(key) = self.resolve_enum_name(&spec.name) {
            let kind = if self.enums[&key].is_flag { crate::utils::type_spec::FLAG_TYPE_NAME } else { ENUM_TYPE_NAME };
            return suggest::did_you_mean(&format!("{kind}<{}>", spec.name));
        }
        if self.resolve_alias_name(&spec.name).is_some() {
            return suggest::did_you_mean(&format!("{}<{}>", crate::utils::type_spec::TYPEALIAS_TYPE_NAME, spec.name));
        }
        suggest::hint(&spec.name, TypeBytecode::SOURCE_NAMEABLE.iter().map(|kind| kind.repr()))
    }

    /// Name that the current file gives to the internal name `key`, `None` for one of another
    /// file or one that cannot be written.
    fn local_name<'k>(&self, key: &'k str) -> Option<&'k str> {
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
            if name.contains(MEMBER_SEPARATOR) {
                continue;
            }
            let kind = if is_const { "constant" } else { "variable" };
            self.report_warning(pos, format!("Unused global {kind} `{name}`"));
        }

        let mut unmutated_globals: Vec<(Position, String)> = self.scopes[self.global_scope]
            .symbols
            .values()
            .filter(|s| !s.is_const && s.used && !s.mutated && !s.name.starts_with('_'))
            .filter(|s| !s.name.split_once(MEMBER_SEPARATOR).is_some_and(|(_, member)| member.starts_with('_')))
            .map(|s| (s.position, s.name.clone()))
            .collect();
        unmutated_globals.sort_by_key(|(pos, _)| pos.start);

        for (pos, name) in unmutated_globals {
            self.report_warning(
                pos,
                format!(
                    "{} `{}` is never mutated; consider declaring it as `const`",
                    if name.contains(MEMBER_SEPARATOR) { "Static attribute" } else { "Global variable" },
                    display_name(&name)
                ),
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

    /// Reports what the functions and the structures of the current module declare for nothing:
    /// parameters, and private attributes and methods.
    /// Warns about the members of the enumerations of the current file that nothing names. An
    /// exported enumeration is left alone: other files can use its members.
    fn report_unused_enum_members(&mut self) {
        let module = self.current_module;
        let prefix = self.modules[module].prefix.clone();
        let mut unused = Vec::new();
        for (key, enumeration) in &self.enums {
            let Some(plain) = key.strip_prefix(prefix.as_str()).filter(|plain| !plain.contains("::")) else {
                continue;
            };
            // A value converted at run time (`n as enum<Name>`) can be any member.
            if enumeration.position.is_none() || self.is_exported(module, plain) || self.enum_checkers.contains(key) {
                continue;
            }
            for member in &enumeration.members {
                if !member.name.starts_with('_')
                    && !self.used_enum_members.contains(&format!("{key}.{}", member.name))
                    && let Some(position) = member.position
                {
                    let kind = if enumeration.is_flag { "flag" } else { "enumeration" };
                    unused.push((position, format!("Unused member `{}` of {kind} `{plain}`", member.name)));
                }
            }
        }
        unused.sort_by_key(|(position, _)| position.start);
        for (position, message) in unused {
            self.report_warning(position, message);
        }
    }

    fn report_unused_parameters_and_members(&mut self) {
        let module = self.current_module;
        let mut unused: Vec<(Position, String)> = self
            .unused_parameters
            .iter()
            .filter(|(k, function, ..)| *k == module && !self.functions_as_values.contains(function))
            .map(|(_, _, position, name)| (*position, format!("Unused parameter `{name}`")))
            .collect();

        let called: HashSet<&String> = self.functions.values().flat_map(|function| &function.callees).collect();
        let is_called = |key: &String| called.contains(key) || self.functions.get(key).is_some_and(|f| f.used);
        let prefix = &self.modules[module].prefix;
        let is_local = |name: &str| name.strip_prefix(prefix.as_str()).is_some_and(|plain| !plain.contains("::"));
        for symbol in self.structs.values().filter(|symbol| is_local(&symbol.name)) {
            let attributes = symbol
                .fields
                .iter()
                .filter(|field| !field.is_public)
                .filter(|field| !self.used_attributes.contains(&format!("{}.{}", symbol.name, field.name)))
                .map(|field| (field.position, "attribute", &field.name));
            let methods = symbol
                .methods
                .iter()
                .filter(|method| !method.is_public && !is_called(&method.function_key))
                .map(|method| (method.position, "method", &method.name));
            let statics = symbol
                .statics
                .iter()
                .filter(|member| {
                    !member.is_public
                        && match member.is_function {
                            true => !is_called(&member.key),
                            false => self.lookup_symbol(&self.name_here(&member.key)).is_some_and(|s| !s.used),
                        }
                })
                .map(|member| {
                    (member.position, if member.is_function { "static method" } else { "static attribute" }, &member.name)
                });
            for (position, kind, name) in attributes.chain(methods).chain(statics).filter(|(.., name)| !name.starts_with('_')) {
                unused.push((position, format!("Unused private {kind} `{name}` of `{}`", symbol.plain_name())));
            }
        }
        unused.sort_by_key(|(position, _)| position.start);
        for (position, message) in unused {
            self.report_warning(position, message);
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
                // A declaration may already be left out (see `simplify`).
                if let Some(sym) = self.find_symbol_by_position(&decl.name, node.position) {
                    decl.is_used &= sym.used;
                }
            }
            NodeContent::FunctionDecl(decl) => {
                decl.is_used = self.emitted_functions.contains(&decl.func_index);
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
        if let Some(first) = self.enums.get(&key) {
            let related = Self::first_place(first.position.unwrap_or_else(Position::empty));
            let kind = if decl.is_flag { "Flag" } else { "Enumeration" };
            self.report_error_with(pos, format!("{kind} `{}` is already declared", decl.name), related);
            return Ok(());
        }
        if decl.is_exported {
            self.export_name(&decl.name);
        }
        if decl.members.is_empty() {
            let kind = if decl.is_flag { "Flag" } else { "Enumeration" };
            self.report_error(pos, format!("{kind} `{}` has no member", decl.name));
        }
        crate::core::lints::naming::check(crate::core::lints::naming::NameKind::Type, &decl.name, pos, self);
        self.note_deprecation(pos, &key, &decl.name);
        self.add_reference(pos, pos, false);

        let mut members: Vec<EnumMemberSymbol> = Vec::with_capacity(decl.members.len());
        let mut next = Some(if decl.is_flag { 1u64 } else { 0 });
        for member in &mut decl.members {
            if let Some(first) = members.iter().find(|m| m.name == member.name) {
                let related = Self::first_place(first.position.unwrap_or_else(Position::empty));
                self.report_error_with(
                    member.position,
                    format!("Member `{}` is already declared in `{}`", member.name, decl.name),
                    related,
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
                    let message = match decl.is_flag {
                        true => format!("`{}.{}` needs a 65th bit: a flag has 64 members at most", decl.name, member.name),
                        false => format!("Value of `{}.{}` overflows a <uint>", decl.name, member.name),
                    };
                    self.report_error(member.position, message);
                }
                next
            };
            let value = value.unwrap_or(0);
            next = if decl.is_flag {
                // The next bit above every bit used so far.
                let used = members.iter().fold(value, |bits, m| bits | m.value);
                match used {
                    0 => Some(1),
                    _ => 1u64.checked_shl(64 - used.leading_zeros()),
                }
            } else {
                value.checked_add(1)
            };
            if let Some(twin) = members.iter().find(|m| m.value == value) {
                let related = twin.position.map(|p| vec![(p, format!("`{}` has the value {value} here", twin.name))]).unwrap_or_default();
                self.report_error_with(
                    member.position,
                    format!(
                        "`{0}.{1}` has the value {value}, like `{0}.{2}`: each member needs its own value",
                        decl.name, member.name, twin.name
                    ),
                    related,
                );
            }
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
                is_flag: decl.is_flag,
            },
        );
        Ok(())
    }

    /// Registers the type aliases of the current module. An alias can use another one,
    /// declared before or after it, but not itself.
    fn register_type_aliases(&mut self, root: &[Node]) {
        let mut pending: Vec<(&NodeTypeAlias, Position)> = Vec::new();
        for node in root {
            let NodeContent::TypeAlias(alias) = &node.content else {
                continue;
            };
            let key = self.qualify(&alias.name);
            let first = self.structs.get(&key).map(|s| s.position)
                .or_else(|| self.enums.get(&key).and_then(|e| e.position))
                .or_else(|| pending.iter().find(|(other, _)| other.name == alias.name).map(|(_, p)| *p));
            if let Some(first) = first {
                self.report_error_with(node.position, format!("`{}` is already declared", alias.name), Self::first_place(first));
                continue;
            }
            if is_builtin_type_name(&alias.name) {
                self.report_error(node.position, format!("`{}` is a builtin type name and cannot be used as an alias name", alias.name));
                continue;
            }
            crate::core::lints::naming::check(crate::core::lints::naming::NameKind::Type, &alias.name, node.position, self);
            if alias.is_exported {
                self.export_name(&alias.name);
            }
            self.add_reference(node.position, node.position, false);
            pending.push((alias, node.position));
        }
        // Each round resolves the aliases whose aliases are known.
        while !pending.is_empty() {
            let before = pending.len();
            pending.retain(|(alias, _)| match self.resolve_type(&alias.aliased) {
                Some(resolved) => {
                    self.type_aliases.insert(self.qualify(&alias.name), resolved);
                    false
                }
                None => true,
            });
            if pending.len() == before {
                break;
            }
        }
        fn mentions(spec: &TypeSpec, names: &[&str]) -> bool {
            let named = spec.name == crate::utils::type_spec::TYPEALIAS_TYPE_NAME
                && spec.contained.first().is_some_and(|inner| names.contains(&inner.name.as_str()));
            named || spec.contained.iter().any(|inner| mentions(inner, names))
        }
        let unresolved: Vec<&str> = pending.iter().map(|(alias, _)| alias.name.as_str()).collect();
        for (alias, pos) in &pending {
            let message = if mentions(&alias.aliased, &unresolved) {
                format!("The alias `{}` stands for itself, directly or through another alias", alias.name)
            } else {
                format!("Invalid type {} for the alias `{}`{}", alias.aliased.repr(), alias.name, self.type_hint(&alias.aliased))
            };
            self.report_error(*pos, message);
        }
    }

    /// Resolves a written type, `enum<Name>` included.
    pub fn resolve_type(&self, spec: &TypeSpec) -> Option<TypeValue> {
        spec.resolve(self)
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
            let first = self.functions.get(&key).map_or_else(Position::empty, |f| f.position);
            self.report_error_with(pos, message, Self::first_place(first));
            return Ok(false);
        }
        if decl.member.is_none() && self.structs.contains_key(&key) {
            self.report_error(pos, format!("`{}` is already declared as a structure", decl.name));
            return Ok(false);
        }
        match &decl.member {
            Some(m) if m.kind == crate::nodes::declarations::structure::MemberKind::Constructor => {
                self.note_deprecation(pos, &key, &format!("constructor of {}", m.struct_name));
            }
            Some(m) => {
                crate::core::lints::naming::check(crate::core::lints::naming::NameKind::Function, &m.member_name, pos, self);
                self.note_deprecation(pos, &key, &format!("{}.{}", m.struct_name, m.member_name));
            }
            None => {
                crate::core::lints::naming::check(crate::core::lints::naming::NameKind::Function, &decl.name, pos, self);
                self.note_deprecation(pos, &key, &decl.name);
            }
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
                        "Invalid type {} for parameter `{}` in function `{}`{}",
                        p.param_type.repr(), p.name, decl.name, self.type_hint(&p.param_type)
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
                        "Invalid return type {} for function `{}`{}",
                        rt.repr(), decl.name, self.type_hint(rt)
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
        self.non_null.push(Vec::new());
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

    /// `[1, 2]` where a `set` is expected: converted into the set, its repeated elements
    /// dropped. Whether `node` is such a list literal, now typed as the set.
    pub fn list_literal_as_set(node: &mut Node, target: &TypeValue) -> bool {
        if target.kind != TypeBytecode::Set || !matches!(node.effective().content, NodeContent::ListLiteral(_)) {
            return false;
        }
        let source = node.effective().info.associated_type.clone();
        if !crate::nodes::operations::binary_op::NodeBinaryOperation::cast_can_succeed(&source, target) {
            return false;
        }
        let mut set = target.clone();
        set.is_nullable = false;
        node.info.coerce_to = Some(set.clone());
        node.info.associated_type = set;
        true
    }

    /// Makes a value stored into a `target`-typed slot (declaration, argument, return)
    /// actually hold that numeric type: integer literals are `uint`, so without this
    /// `const x: int! = 0` would store a `uint` and `~x` would not be `-1`.
    /// Literals are converted at compile time; other values get a `Cast` when emitted.
    /// A literal collection takes the types of its elements from the target: `[1, 2]` given to a
    /// `list<int!>` holds `int`.
    pub fn coerce(node: &mut Node, target: &TypeValue) {
        match &mut node.content {
            NodeContent::ListLiteral(list) if target.kind == TypeBytecode::List => {
                if let Some(element_type) = target.contained.first() {
                    list.element_type = element_type.clone();
                }
                node.info.associated_type = target.clone();
                return;
            }
            NodeContent::DictLiteral(dict) if target.kind == TypeBytecode::Dict => {
                if let [key_type, value_type] = &target.contained[..] {
                    dict.key_type = key_type.clone();
                    dict.value_type = value_type.clone();
                }
                node.info.associated_type = target.clone();
                return;
            }
            _ => {}
        }
        // A value of unknown type (an element of a `list<any>`…) is checked when it is
        // stored: the conversion throws when it does not fit.
        if Self::needs_runtime_check(target, &node.effective().info.associated_type) {
            node.info.coerce_to = Some(target.clone());
            return;
        }
        const NUMERIC: [TypeBytecode; 3] =
            [TypeBytecode::Int, TypeBytecode::UnsignedInt, TypeBytecode::Float];
        let source_kind = node.effective().info.associated_type.kind;
        if !NUMERIC.contains(&target.kind)
            || !NUMERIC.contains(&source_kind)
            || source_kind == target.kind
        {
            return;
        }

        // The converted value is null only if the value was.
        let source_is_nullable = node.effective().info.associated_type.is_nullable;
        let target = &TypeValue { is_nullable: target.is_nullable && source_is_nullable, ..target.clone() };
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
        for name in crate::core::narrowing::reassigned_names(node) {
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

    pub fn report_error(&mut self, pos: Position, msg: impl Into<String>) {
        self.context.diagnostic_bag.add_diagnostic(Diagnostic {
            severity: Severity::Error,
            message: msg.into(),
            position: Some(pos),
            related: Vec::new(),
        });
    }

    /// The place of a first declaration, for the message about a second one; nothing for a
    /// builtin, which has no place.
    pub fn first_place(position: Position) -> Vec<(Position, String)> {
        if position == Position::empty() {
            Vec::new()
        } else {
            vec![(position, "first declared here".to_string())]
        }
    }

    /// Reports an error that refers to other places: `related` gives each one with its note.
    pub fn report_error_with(&mut self, pos: Position, msg: impl Into<String>, related: Vec<(Position, String)>) {
        let mut diagnostic = Diagnostic::at(Severity::Error, msg, Some(pos));
        diagnostic.related = related;
        self.context.diagnostic_bag.add_diagnostic(diagnostic);
    }

    /// Reports a warning that refers to other places, like [`Self::report_error_with`].
    pub fn report_warning_with(&mut self, pos: Position, msg: impl Into<String>, related: Vec<(Position, String)>) {
        let mut diagnostic = Diagnostic::at(Severity::Warning, msg, Some(pos));
        diagnostic.related = related;
        self.context.diagnostic_bag.add_diagnostic(diagnostic);
    }

    pub fn report_warning(&mut self, pos: Position, msg: impl Into<String>) {
        self.context.diagnostic_bag.add_diagnostic(Diagnostic {
            severity: Severity::Warning,
            message: msg.into(),
            position: Some(pos),
            related: Vec::new(),
        });
    }

    /// Records code that never runs, for the editors.
    pub fn mark_unused_code(&mut self, code: Position) {
        self.context.diagnostic_bag.unused_code.push(code);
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

    /// Result of an operator on two known values, `None` when it cannot be computed at
    /// compile time.
    pub fn evaluate_binary(op: TokenKind, left: &Value, right: &Value) -> Option<Result<Value, Signal>> {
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
        Some(res.map(|element| element.value))
    }

    pub fn fold_binary(
        &mut self,
        op: TokenKind,
        left: &Value,
        right: &Value,
        pos: Position,
    ) -> Option<Value> {
        match Self::evaluate_binary(op, left, right)? {
            Ok(value) => {
                self.check_overflow(op, left, right, &value, pos);
                Some(value)
            }
            Err(sig) => {
                let details = if let Value::Error(e) = &sig.value {
                    e.details.as_deref().unwrap_or(anl_errors::ANL_INVALID_CONSTANT_OPERATION)
                } else {
                    anl_errors::ANL_INVALID_CONSTANT_OPERATION
                };
                self.report_certain_failure(pos, details.to_string());
                None
            }
        }
    }

    /// Warns when the result of an operation on two integer constants does not fit its type.
    fn check_overflow(&mut self, op: TokenKind, left: &Value, right: &Value, result: &Value, pos: Position) {
        let number = |value: &Value| match value {
            Value::Integer(Some(value)) => Some(i128::from(*value)),
            Value::UnsignedInteger(Some(value)) => Some(i128::from(*value)),
            _ => None,
        };
        let (Some(left), Some(right), Some(result)) = (number(left), number(right), number(result)) else {
            return;
        };
        let exact = match op {
            TokenKind::Plus => left.checked_add(right),
            TokenKind::Minus => left.checked_sub(right),
            TokenKind::Star => left.checked_mul(right),
            _ => return,
        };
        if exact != Some(result) && !self.in_dead_code {
            let exact = exact.map_or_else(|| "a larger number".to_string(), |value| value.to_string());
            self.report_warning(
                pos,
                format!("This operation overflows its integer type: it gives {result} instead of {exact}"),
            );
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
            Value::Set(v) => TypeValue::with_contained(TypeBytecode::Set, v.items.is_none(), vec![v.r#type.clone()]),
        }
    }

    pub fn is_type_compatible(target: &TypeValue, source: &TypeValue) -> bool {
        if !Self::nullability_fits(target, source) {
            return false;
        }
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

    /// Whether a value of type `source` stored where `target` is expected must be checked
    /// at runtime, because the compiler does not know its type (`any`) at some depth.
    pub fn needs_runtime_check(target: &TypeValue, source: &TypeValue) -> bool {
        if matches!(target.kind, TypeBytecode::Any | TypeBytecode::Null) {
            return false;
        }
        if source.kind == TypeBytecode::Any {
            return true;
        }
        matches!(target.kind, TypeBytecode::List | TypeBytecode::Dict)
            && target.kind == source.kind
            && target.contained.iter().zip(&source.contained).any(|(t, s)| Self::needs_runtime_check(t, s))
    }

    /// Whether a value of type `source` can never bring a null where `target` excludes it,
    /// at any depth: `list<int!>` does not accept a `list<int>`. Lists and dicts are copied,
    /// so a `list<int>` accepts a `list<int!>` (and a `reference<int>` a `reference<int!>`); a
    /// function accepts parameters at least as nullable as expected.
    pub fn nullability_fits(target: &TypeValue, source: &TypeValue) -> bool {
        if target.kind == TypeBytecode::Any || source.kind == TypeBytecode::Any {
            return true;
        }
        if !target.is_nullable && source.is_nullable {
            return false;
        }
        match target.kind {
            TypeBytecode::Function if source.kind == TypeBytecode::Function => {
                let (Some(expected_ret), Some(actual_ret)) = (target.contained.first(), source.contained.first()) else {
                    return true;
                };
                let return_fits = expected_ret.kind == TypeBytecode::Null || Self::nullability_fits(expected_ret, actual_ret);
                return_fits
                    && target.contained[1..]
                        .iter()
                        .zip(&source.contained[1..])
                        .all(|(expected, actual)| Self::nullability_fits(actual, expected))
            }
            _ => target.contained.iter().zip(&source.contained).all(|(t, s)| Self::nullability_fits(t, s)),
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

/// Names of the globals declared in `nodes`, the top-level nodes of a file.
fn global_names(nodes: &[Node]) -> HashSet<String> {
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
