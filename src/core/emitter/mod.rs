pub mod fused;
mod loops;
pub mod places;
mod references;
mod variables;
mod writer;

use std::collections::{HashMap, HashSet};
use apica_common::bytecodes::{ApicaBytecode, TypeBytecode};
use apica_common::bytecodes::debug::{DebugFunction, DebugInfo, DebugLine};
use apica_common::bytecodes::format::{BYTECODE_VERSION, MAX_STRING_BYTES};
use apica_common::utils::InternalError;
use apica_common::values::Text;
use loops::{LoopContext, TryContext};
use crate::core::analyzer::effects;
use crate::core::optimizer::inline::inlined_expression;
use crate::core::walk::{is_repeatable, live_children, place_root};
use crate::nodes::calls::var_const_call::NodeVarConstCall;
use crate::nodes::compound::NodeCompound;
use crate::nodes::declarations::structure::{MemberKind, THIS_NAME};
use crate::nodes::node::{Node, NodeContent};
use crate::utils::position::Position;
use crate::utils::source::SourceText;

pub use variables::VariableEntry;

/// Size of the format version before the first instruction.
const HEADER_BYTES: usize = size_of::<u64>();

/// `name` without the file it comes from.
fn last_name(name: &str) -> &str {
    name.rsplit("::").next().unwrap_or(name)
}

/// A file of the program being emitted.
pub struct EmittedModule<'a> {
    /// Prefix of the internal names of its top-level declarations.
    pub prefix: &'a str,
    pub root: &'a NodeCompound,
    /// Path and text of the file, for the debug information.
    pub source: Option<(&'a str, &'a SourceText)>,
}

/// A value computed once before a loop that uses it, see [`crate::core::optimizer::invariants`].
pub(crate) struct HoistedValue {
    /// What it is.
    pub key: String,
    pub entry: VariableEntry,
}

/// A function whose calls are replaced with the expression it returns.
#[derive(Clone)]
struct InlinedFunction<'a> {
    /// Prefix of the names of its file.
    prefix: &'a str,
    params: Vec<&'a str>,
    is_method: bool,
    expression: &'a Node,
}

pub struct Emitter<'a> {
    pub buffer: Vec<u8>,
    /// Names and source lines of the code in `buffer`.
    pub debug: DebugInfo,
    /// Text of the file being emitted, `None` without debug information.
    source: Option<&'a SourceText>,
    /// Line of the source the next instructions come from, counted from 1.
    current_line: Option<u32>,
    /// Lexical scopes, innermost last. `scopes[0]` holds the globals.
    scopes: Vec<HashMap<String, VariableEntry>>,
    /// Emitted index of each used function, by analyzer `func_index`. Unused functions
    /// are not emitted and the VM numbers functions in emission order.
    function_slots: HashMap<u16, u16>,
    /// Emitted index of the checker function of each enumeration used in `as enum<…>`.
    enum_checker_slots: HashMap<String, u16>,
    /// Prefix of the top-level names of the module being emitted (see
    /// `Analyzer::qualify`): globals are keyed by their internal name in `scopes[0]`.
    module_prefix: String,
    pub next_local_slot: u16,
    pub next_global_slot: u16,
    pub is_global_scope: bool,
    loop_stack: Vec<LoopContext>,
    try_stack: Vec<TryContext>,
    pub functions: HashMap<u16, u64>,
    /// Values computed before the loops being emitted.
    pub(crate) hoisted: Vec<HoistedValue>,
    /// Functions whose calls are replaced, by analyzer `func_index`.
    inlined: HashMap<u16, InlinedFunction<'a>>,
    /// Number of hidden variables created for temporary method receivers.
    temporaries: u32,
    /// Texts of the program, written once at its start, with their index.
    texts: HashMap<Text, u16>,
    text_table: Vec<u8>,
    /// Names of the variables that a reference designates somewhere in the program.
    referenced: HashSet<&'a str>,
    /// Internal names of the globals that never change once initialized.
    constant_globals: HashSet<String>,
    /// Offset of the distance of each forward jump, and whether the jump is unconditional
    /// (`Jump`): the jumps that land on a `Jump` are sent straight to its destination.
    jump_sites: Vec<(u64, bool)>,
    /// Offset and opcode of the last instruction written.
    last_op: (u64, u8),
    /// Where the last forward jump patched lands.
    last_landing: u64,
    /// Number of jumps sent straight to their destination.
    pub threaded_jumps: usize,
    /// `SwitchTable` instructions emitted so far.
    switch_tables: u16,
}

impl Default for Emitter<'_> {
    fn default() -> Self {
        Self::init()
    }
}

impl<'a> Emitter<'a> {
    pub fn init() -> Self {
        Self {
            buffer: Vec::with_capacity(4096),
            debug: DebugInfo::default(),
            source: None,
            current_line: None,
            scopes: vec![HashMap::new()],
            function_slots: HashMap::new(),
            enum_checker_slots: HashMap::new(),
            module_prefix: String::new(),
            next_local_slot: 0,
            next_global_slot: 0,
            is_global_scope: true,
            loop_stack: Vec::new(),
            try_stack: Vec::new(),
            functions: HashMap::new(),
            hoisted: Vec::new(),
            inlined: HashMap::new(),
            temporaries: 0,
            texts: HashMap::new(),
            text_table: Vec::new(),
            referenced: HashSet::new(),
            constant_globals: HashSet::new(),
            jump_sites: Vec::new(),
            last_op: (u64::MAX, 0),
            last_landing: u64::MAX,
            threaded_jumps: 0,
            switch_tables: 0,
        }
    }

    #[inline(always)]
    pub fn current_offset(&self) -> u64 {
        self.buffer.len() as u64
    }

    /// The number of a new `SwitchTable`, `None` when there are too many.
    pub fn next_switch_table(&mut self) -> Option<u16> {
        let table = self.switch_tables;
        self.switch_tables = self.switch_tables.checked_add(1)?;
        Some(table)
    }

    /// Writes, at `site`, the distance from `base` to the current offset: an entry of a
    /// `SwitchTable`.
    pub fn patch_table_entry(&mut self, site: u64, base: u64) {
        let distance = (self.current_offset() - base) as u32;
        let site = site as usize;
        self.buffer[site..site + 4].copy_from_slice(&distance.to_le_bytes());
        self.last_landing = self.current_offset();
    }

    #[cfg(test)]
    pub fn emit_root(&mut self, root: &'a NodeCompound) -> Result<(), InternalError> {
        self.emit_program(&[EmittedModule { prefix: "", root, source: None }])
    }

    /// Emits the modules of a program, dependencies first and the main file last: the globals of an imported file are initialized before
    /// the code that imports it.
    pub fn emit_program(&mut self, modules: &[EmittedModule<'a>]) -> Result<(), InternalError> {
        // The VM numbers functions in emission order, across every module.
        let mut next_slot = 0u16;
        for module in modules {
            for node in &module.root.nodes {
                self.collect_referenced(node);
                if let NodeContent::FunctionDecl(decl) = &node.content
                    && let Some(expression) = inlined_expression(decl)
                {
                    let function = InlinedFunction {
                        prefix: module.prefix,
                        params: decl.params.iter().map(|param| param.name.as_str()).collect(),
                        is_method: decl.member.as_ref().is_some_and(|member| member.kind == MemberKind::Method),
                        expression,
                    };
                    self.inlined.insert(decl.func_index, function);
                }
                match &node.content {
                    NodeContent::FunctionDecl(decl) if decl.is_used => {
                        self.function_slots.insert(decl.func_index, next_slot);
                        next_slot += 1;
                    }
                    NodeContent::EnumChecker(checker) => {
                        self.enum_checker_slots.insert(checker.enum_name.clone(), next_slot);
                        next_slot += 1;
                    }
                    _ => {}
                }
            }
        }

        self.write_u64(BYTECODE_VERSION)?;
        for (i, module) in modules.iter().enumerate() {
            let is_last = i + 1 == modules.len();
            self.module_prefix = module.prefix.to_string();
            self.source = module.source.map(|(path, text)| {
                self.debug.files.push(path.to_string());
                text
            });
            for node in &module.root.nodes {
                // Only the end of the last module stops the program.
                if !is_last && matches!(node.content, NodeContent::EndOfFile) {
                    continue;
                }
                self.emit_statement(node)?;
            }
        }
        self.thread_jumps();
        self.insert_text_table();
        Ok(())
    }

    /// Writes the table of the texts before the first instruction: what is already emitted
    /// moves, which its jumps, being relative, do not see.
    fn insert_text_table(&mut self) {
        if self.texts.is_empty() {
            return;
        }
        let mut table = vec![ApicaBytecode::TextTable as u8];
        table.extend_from_slice(&(self.texts.len() as u16).to_le_bytes());
        table.append(&mut self.text_table);
        let added = table.len() as u32;
        self.buffer.splice(HEADER_BYTES..HEADER_BYTES, table);
        for function in &mut self.debug.functions {
            function.start += added;
            function.end += added;
        }
        self.debug.lines.iter_mut().for_each(|line| line.offset += added);
    }

    /// Index of `text` in the table, `None` when the table is full or the text too long.
    pub fn intern(&mut self, text: &str) -> Option<u16> {
        if let Some(&index) = self.texts.get(text) {
            return Some(index);
        }
        if text.len() > MAX_STRING_BYTES {
            return None;
        }
        // The table holds at most `u16::MAX` texts.
        let index = u16::try_from(self.texts.len()).ok().filter(|index| *index < u16::MAX)?;
        self.text_table.extend_from_slice(&(text.len() as u32).to_le_bytes());
        self.text_table.extend_from_slice(text.as_bytes());
        self.texts.insert(text.into(), index);
        Some(index)
    }

    /// Records the variables whose reference `node` takes.
    fn collect_referenced(&mut self, node: &'a Node) {
        use crate::utils::token::TokenKind;
        let target = node.effective();
        if let NodeContent::UnaryOp(op) = &target.content
            && op.operator == TokenKind::Ampersand
            && let Some((name, _)) = place_root(&op.operand)
        {
            self.referenced.insert(last_name(name));
        }
        live_children(target, &mut |child| self.collect_referenced(child));
    }

    /// Whether a reference may designate the variable `name`, whatever its file.
    pub fn is_referenced(&self, name: &str) -> bool {
        self.referenced.contains(last_name(name))
    }

    /// Runs `emit` for a node at `position`: its instructions, except those of the nodes
    /// it contains, come from the line where it starts.
    pub fn at_position<T>(
        &mut self,
        position: Position,
        emit: impl FnOnce(&mut Self) -> Result<T, InternalError>,
    ) -> Result<T, InternalError> {
        let outer = self.current_line;
        // Nodes made by the compiler have no position: they keep the enclosing one.
        if let Some(source) = self.source
            && position != Position::empty()
        {
            self.current_line = Some(source.line_at_offset(position.start) + 1);
        }
        let result = emit(self);
        self.current_line = outer;
        result
    }

    /// Runs `emit` for a node written elsewhere (the default value of a parameter,
    /// possibly in another file): its instructions come from the current line.
    pub fn at_current_position(
        &mut self,
        emit: impl FnOnce(&mut Self) -> Result<(), InternalError>,
    ) -> Result<(), InternalError> {
        let source = self.source.take();
        let result = emit(self);
        self.source = source;
        result
    }

    /// Names the code emitted since `start`, for the debug information.
    pub fn name_code(&mut self, start: u64, name: impl Into<String>) {
        self.debug.functions.push(DebugFunction {
            name: name.into(),
            start: start as u32,
            end: self.current_offset() as u32,
        });
    }

    fn record_line(&mut self) {
        let Some(file) = self.debug.files.len().checked_sub(1) else {
            return;
        };
        let file = file as u32;
        // Code that no source line corresponds to (the checker of an enumeration).
        let line = self.current_line.unwrap_or(0);
        if self.debug.lines.last().is_none_or(|last| (last.file, last.line) != (file, line)) {
            let offset = self.current_offset() as u32;
            self.debug.lines.push(DebugLine { offset, file, line });
        }
    }

    /// Prepares a place that is read then written. When it depends on expressions that must be
    /// evaluated only once (the indexes of `grid[next()][0]`, the reference of `*next()`),
    /// stores them in hidden variables and returns the same place using them.
    pub fn settle_place(&mut self, place: &Node) -> Result<Option<Node>, InternalError> {
        if is_repeatable(place) {
            return Ok(None);
        }
        let mut settled = place.clone();
        self.settle_expressions(&mut settled)?;
        Ok(Some(settled))
    }

    fn settle_expressions(&mut self, place: &mut Node) -> Result<(), InternalError> {
        use crate::utils::token::TokenKind;
        match &mut place.content {
            NodeContent::BinaryOp(op) if op.field_index.is_some() => self.settle_expressions(&mut op.left),
            NodeContent::BinaryOp(op) if op.operator == TokenKind::LeftBracket => {
                self.settle_expressions(&mut op.left)?;
                match &mut op.right {
                    Some(index) => self.settle_value(index),
                    None => Ok(()),
                }
            }
            NodeContent::UnaryOp(op) if op.operator == TokenKind::Star => self.settle_value(&mut op.operand),
            _ if place.info.associated_type.kind == TypeBytecode::Reference => self.settle_value(place),
            _ => Ok(()),
        }
    }

    /// Evaluates `node` into a hidden variable that replaces it, unless evaluating it again
    /// makes no difference.
    pub(crate) fn settle_value(&mut self, node: &mut Node) -> Result<(), InternalError> {
        if is_repeatable(node) {
            return Ok(());
        }
        node.emit(self)?;
        let (_, name) = self.store_named_temporary()?;
        node.content = NodeContent::VarConstCall(NodeVarConstCall::new(name));
        node.info.optimized_result = None;
        if let Some(target) = node.info.coerce_to.take() {
            node.info.associated_type = target;
        }
        Ok(())
    }

    /// Whether a call to the function `func_index` is replaced with its expression.
    pub fn is_inlined(&self, func_index: u16) -> bool {
        !self.is_global_scope && self.inlined.contains_key(&func_index)
    }

    /// Emits the expression of an inlined function, whose arguments (and the reference to the
    /// instance before them, for a method) are on the stack: they go to new variables, which
    /// nothing uses afterwards.
    pub fn emit_inlined(&mut self, func_index: u16) -> Result<(), InternalError> {
        let Some(function) = self.inlined.get(&func_index).cloned() else {
            return Ok(());
        };
        let next_slot = self.next_local_slot;
        let scopes = self.scopes.split_off(1);
        let prefix = std::mem::replace(&mut self.module_prefix, function.prefix.to_string());
        self.enter_scope();
        let receiver = function.is_method.then_some(THIS_NAME);
        let names: Vec<&str> = receiver.into_iter().chain(function.params.iter().copied()).collect();
        for name in &names {
            self.declare_variable(name);
        }
        for name in names.iter().rev() {
            let entry = self.get_variable(name);
            self.write_op(ApicaBytecode::DeclareVar)?;
            self.write_u16(entry.slot)?;
            self.write_bool(false)?;
        }
        let result = self.at_current_position(|emitter| function.expression.emit(emitter));
        self.module_prefix = prefix;
        self.scopes.truncate(1);
        self.scopes.extend(scopes);
        self.next_local_slot = next_slot;
        result
    }

    /// Emits `node` as a statement: a value it leaves on the stack is popped, so loops
    /// and function bodies keep the stack balanced.
    pub fn emit_statement(&mut self, node: &Node) -> Result<(), InternalError> {
        if effects::is_useless_statement(node) {
            return Ok(());
        }
        let outer = self.hoist_common(node)?;
        let result = self.emit_hoisted_statement(node);
        self.end_hoisting(outer);
        result
    }

    fn emit_hoisted_statement(&mut self, node: &Node) -> Result<(), InternalError> {
        if self.emit_variable_statement(node)? || self.emit_place_statement(node)? {
            return Ok(());
        }
        if let NodeContent::BinaryOp(op) = &node.effective().content
            && op.consumes_its_value()
        {
            return self.at_position(node.position, |emitter| op.emit(emitter));
        }
        node.emit(self)?;
        if node.leaves_value_as_statement() {
            self.write_op(ApicaBytecode::Pop)?;
        }
        Ok(())
    }

    /// Leaves out a statement that never runs. Its `global` variables keep a slot, as the rest
    /// of the program can name them.
    pub fn skip_dead_code(&mut self, node: &Node) {
        match &node.content {
            NodeContent::GlobalScope(global) => {
                let previous = std::mem::replace(&mut self.is_global_scope, true);
                if let NodeContent::VarConstDecl(decl) = &global.contained.content {
                    self.declare_variable(&decl.name);
                }
                self.is_global_scope = previous;
            }
            NodeContent::Compound(compound) => compound.nodes.iter().for_each(|n| self.skip_dead_code(n)),
            NodeContent::IfElse(if_else) => {
                self.skip_dead_code(&if_else.if_body);
                if_else.else_body.iter().for_each(|n| self.skip_dead_code(n));
            }
            NodeContent::Switch(switch) => {
                switch.cases.iter().for_each(|case| self.skip_dead_code(&case.body));
                switch.default_body.iter().for_each(|n| self.skip_dead_code(n));
            }
            NodeContent::While(node) => self.skip_dead_code(&node.body),
            NodeContent::Foreach(node) => self.skip_dead_code(&node.body),
            NodeContent::For(node) => {
                node.init.iter().for_each(|n| self.skip_dead_code(n));
                self.skip_dead_code(&node.body);
            }
            NodeContent::TryCatch(node) => {
                self.skip_dead_code(&node.try_body);
                node.catches.iter().for_each(|clause| self.skip_dead_code(&clause.body));
                node.finally_body.iter().for_each(|n| self.skip_dead_code(n));
            }
            _ => {}
        }
    }
}
