pub mod effects;
mod enums;
pub mod flow;
mod functions;
mod modules;
pub mod narrowing;
mod operators;
mod reports;
mod scopes;
pub mod structures;
mod types;
mod unused;

use crate::utils::context::Context;
use crate::utils::diagnostic::Severity;
use crate::utils::position::Position;
use crate::utils::token::TokenKind;
use apica_common::utils::InternalError;
use apica_common::values::{TypeValue, Value};
use std::collections::{HashMap, HashSet};
use crate::nodes::compound::NodeCompound;
use crate::nodes::declarations::enumeration::NodeEnumChecker;
use crate::nodes::node::{Node, NodeContent};
use crate::core::lints::constant_references::{self, ConstantReference};
use crate::core::optimizer::inline;
use crate::core::analyzer::narrowing::NonNullKey;
use crate::utils::constants::errors::analyzer as anl_errors;
use modules::ModuleState;
use scopes::global_names;

pub use enums::{
    BLEND_MODE_ENUM_NAME, BUILTIN_ENUM_NAMES, EASING_ENUM_NAME, EnumSymbol,
    FILE_MODE_ENUM_NAME, GAMEPAD_AXIS_ENUM_NAME, GAMEPAD_BUTTON_ENUM_NAME, HOUR_FORMAT_ENUM_NAME,
    KEY_ENUM_NAME, MOUSE_BUTTON_ENUM_NAME, TEXT_ALIGN_ENUM_NAME,
};
pub use functions::FunctionSymbol;
pub use modules::{ExportKind, ExportedItem, ModuleInfo, ModuleUnit};
pub use scopes::{Scope, Symbol, SymbolReference};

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
    pub structs: HashMap<String, crate::core::analyzer::structures::StructSymbol>,
    /// Constructor or method being analyzed.
    pub current_member: Option<crate::core::analyzer::structures::CurrentMember>,
    /// What each method does to its instance, by internal function name.
    pub method_effects: HashMap<String, crate::core::analyzer::structures::MethodEffects>,
    /// Method calls on receivers that must not change, checked once every method is known.
    pub receiver_checks: Vec<crate::core::analyzer::structures::ReceiverCheck>,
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
    /// [`crate::core::analyzer::narrowing`]).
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
    pub const_functions: HashMap<u16, crate::core::optimizer::const_eval::ConstFunction>,
    /// Indexes of the `const func`s of the program, known before their bodies are analyzed.
    pub const_function_indices: HashSet<u16>,
    /// Set while the body of a `const func` is analyzed.
    pub in_const_function: bool,
    /// Local `var`s given a constant that nothing changes, by module and declaration start:
    /// their uses are replaced with the constant (see [`crate::core::optimizer::simplify`]).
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
            structs: crate::core::analyzer::structures::StructSymbol::builtins(),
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
        let mut simplifier = crate::core::optimizer::simplify::Simplifier::new(
            &self.const_functions,
            &self.unchanged_locals,
            &self.local_uses,
        );
        for unit in units.iter_mut() {
            unit.root.nodes.iter_mut().for_each(|node| simplifier.simplify(node));
        }
        if self.release {
            let mut roots: Vec<&mut NodeCompound> = units.iter_mut().map(|unit| &mut *unit.root).collect();
            crate::core::optimizer::simplify::inline_single_calls(&mut roots);
        }
        for unit in units.iter_mut() {
            unit.root.nodes.iter_mut().for_each(crate::core::optimizer::simplify::merge_all_branch_tails);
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
}
