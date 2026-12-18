use apica_common::bytecodes::debug::{DebugFunction, DebugInfo, DebugLine};
use apica_common::bytecodes::{ApicaBytecode, OperandKind, TypeBytecode};
use apica_common::utils::InternalError;
use apica_common::values::{Text, TypeValue, Value};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use apica_common::bytecodes::format::{BYTECODE_VERSION, MAX_STRING_BYTES, MAX_TYPE_CHILDREN};
use crate::core::effects;
use crate::core::inline::inlined_expression;
use crate::core::walk::{is_repeatable, live_children, place_root};
use crate::nodes::declarations::structure::THIS_NAME;
use crate::nodes::compound::NodeCompound;
use crate::nodes::calls::var_const_call::NodeVarConstCall;
use crate::nodes::declarations::structure::MemberKind;
use crate::nodes::node::{Node, NodeContent};
use crate::utils::position::Position;
use crate::utils::source::SourceText;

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

#[derive(Debug, Clone, Default)]
struct LoopContext {
    /// Where `continue` jumps; `None` while it is not emitted yet (the step of a `for`).
    continue_target: Option<u64>,
    /// Forward `continue` jumps waiting for `continue_target`.
    continue_patches: Vec<u64>,
    break_patches: Vec<u64>,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct VariableEntry {
    pub slot: u16,
    pub is_global: bool,
}

/// A `try` whose body, or one of whose `catch` clauses, is being emitted: a handler is
/// active, which a `return`, `break` or `continue` has to leave.
#[derive(Debug, Clone)]
struct TryContext {
    finally_body: Option<Rc<Node>>,
    /// Number of lexical scopes and loops around the `try`.
    scopes: usize,
    loops: usize,
    /// Number of values computed before the loops around the `try`.
    hoisted: usize,
}

/// State of the code enclosing a lambda body, see [`Emitter::enter_function_body`].
pub struct FunctionBodyContext {
    scopes: Vec<HashMap<String, VariableEntry>>,
    next_local_slot: u16,
    is_global_scope: bool,
    loop_stack: Vec<LoopContext>,
    try_stack: Vec<TryContext>,
    hoisted: Vec<HoistedValue>,
}

/// A value computed once before a loop that uses it, see [`crate::core::invariants`].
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

/// The type and the bits of a number that `LoadSmall` can load.
fn small_number(value: &Value) -> Option<(TypeBytecode, i16)> {
    match *value {
        Value::Integer(Some(v)) => Some((TypeBytecode::Int, i16::try_from(v).ok()?)),
        Value::UnsignedInteger(Some(v)) => Some((TypeBytecode::UnsignedInt, i16::try_from(v).ok()?)),
        Value::Character(Some(v)) => Some((TypeBytecode::Char, i16::try_from(v).ok()?)),
        // The same bits, so not `-0.0`.
        Value::Float(Some(v)) => {
            let small = v as i16;
            (f64::from(small).to_bits() == v.to_bits()).then_some((TypeBytecode::Float, small))
        }
        _ => None,
    }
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

    /// Records that the global `name` never changes.
    pub fn declare_constant_global(&mut self, name: &str) {
        self.constant_globals.insert(self.global_key(name));
    }

    pub fn is_constant_global(&self, name: &str) -> bool {
        self.constant_globals.contains(&self.global_key(name))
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

    /// Key of the global `name` in `scopes[0]`: its internal name (`src/x::name`).
    fn global_key(&self, name: &str) -> String {
        if name.contains("::") {
            name.to_string()
        } else {
            format!("{}{name}", self.module_prefix)
        }
    }

    /// Index under which the VM knows the function the analyzer numbered `func_index`.
    #[inline]
    pub fn function_slot(&self, func_index: u16) -> u16 {
        debug_assert!(self.function_slots.contains_key(&func_index), "function {func_index} is not emitted");
        self.function_slots.get(&func_index).copied().unwrap_or(func_index)
    }

    /// Starts emitting the body of a lambda: a new frame whose only visible names are
    /// the globals (lambdas do not capture). Returns the enclosing state for
    /// [`Self::exit_function_body`].
    pub fn enter_function_body(&mut self) -> FunctionBodyContext {
        let outer = FunctionBodyContext {
            scopes: self.scopes.split_off(1),
            next_local_slot: self.next_local_slot,
            is_global_scope: self.is_global_scope,
            loop_stack: std::mem::take(&mut self.loop_stack),
            try_stack: std::mem::take(&mut self.try_stack),
            hoisted: std::mem::take(&mut self.hoisted),
        };
        self.next_local_slot = 0;
        self.is_global_scope = false;
        self.enter_scope();
        outer
    }

    pub fn exit_function_body(&mut self, outer: FunctionBodyContext) {
        self.scopes.truncate(1);
        self.scopes.extend(outer.scopes);
        self.next_local_slot = outer.next_local_slot;
        self.is_global_scope = outer.is_global_scope;
        self.loop_stack = outer.loop_stack;
        self.try_stack = outer.try_stack;
        self.hoisted = outer.hoisted;
    }

    /// Index under which the VM knows the checker function of `enum_name`.
    #[inline]
    pub fn enum_checker_slot(&self, enum_name: &str) -> u16 {
        self.enum_checker_slots.get(enum_name).copied().unwrap_or_default()
    }

    /// Opens a lexical scope: names declared until [`Self::exit_scope`] shadow outer ones.
    #[inline]
    pub fn enter_scope(&mut self) {
        self.scopes.push(HashMap::new());
    }

    /// Closes the innermost scope. Its slots are not reused, so a value cannot alias a
    /// variable that is still alive in the same frame.
    #[inline]
    pub fn exit_scope(&mut self) {
        if self.scopes.len() > 1 {
            self.scopes.pop();
        }
    }

    /// Emits `++` / `--` on `*reference`, as `*reference = *reference ± 1`.
    ///
    /// The VM only writes increments back when the operand comes straight from a
    /// variable, so increments through a reference are lowered to an explicit
    /// assignment. Leaves the old value (postfix) or the new value (prefix) on the stack.
    pub fn emit_reference_step(
        &mut self,
        reference: &Node,
        increment: bool,
        postfix: bool,
    ) -> Result<(), InternalError> {
        reference.emit(self)?;
        self.write_op(ApicaBytecode::Dereference)?;
        if postfix {
            self.write_op(ApicaBytecode::Dup)?;
        }
        self.write_value(&Value::UnsignedInteger(Some(1)))?;
        self.write_op(if increment {
            ApicaBytecode::Add
        } else {
            ApicaBytecode::Subtract
        })?;
        reference.emit(self)?;
        self.write_op(ApicaBytecode::Assign)?;
        if postfix {
            self.write_op(ApicaBytecode::Pop)?;
        }
        Ok(())
    }

    /// Pushes a reference to the instance `node` designates, the receiver of a method or
    /// the owner of an attribute: a variable (`ReferenceOf`), a reference (`this`, `r`,
    /// `*r`), an attribute (`FieldRef`) or an element (`ElementRef`) of one of them, or a
    /// temporary value, stored in a hidden variable first.
    pub fn emit_place_ref(&mut self, node: &Node) -> Result<(), InternalError> {
        let target = node.effective();
        if target.info.associated_type.kind == TypeBytecode::Reference {
            return target.emit(self);
        }
        self.emit_slot_ref(node)
    }

    /// Like [`Self::emit_place_ref`], but a place that holds a reference is designated
    /// itself, not what its reference designates (`&list_of_references[0]`).
    pub fn emit_slot_ref(&mut self, node: &Node) -> Result<(), InternalError> {
        use crate::utils::token::TokenKind;
        let target = node.effective();
        match &target.content {
            NodeContent::VarConstCall(vc) if vc.function.is_none() => {
                let entry = self.get_variable(&vc.name);
                self.write_op(ApicaBytecode::ReferenceOf)?;
                self.write_bool(entry.is_global)?;
                self.write_u16(entry.slot)
            }
            NodeContent::UnaryOp(op) if op.operator == TokenKind::Star => op.operand.emit(self),
            NodeContent::BinaryOp(op) if op.field_index.is_some() => {
                self.emit_place_ref(&op.left)?;
                self.write_op(ApicaBytecode::FieldRef)?;
                self.write_u16(op.field_index.unwrap_or_default())
            }
            NodeContent::BinaryOp(op) if op.operator == TokenKind::LeftBracket && op.right.is_some() => {
                self.emit_place_ref(&op.left)?;
                if let Some(index) = &op.right {
                    index.emit(self)?;
                }
                self.write_op(ApicaBytecode::ElementRef)
            }
            _ => {
                node.emit(self)?;
                let entry = self.store_temporary()?;
                self.write_op(ApicaBytecode::ReferenceOf)?;
                self.write_bool(entry.is_global)?;
                self.write_u16(entry.slot)
            }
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

    /// Puts the value of `node`, before its own conversion, in a new hidden variable of the current
    /// scope.
    pub fn store_value(&mut self, node: &Node) -> Result<VariableEntry, InternalError> {
        let mut entry = None;
        if node.info.coerce_to.is_none() && !self.is_global_scope {
            self.emit_computed(&node.effective().info.associated_type, node, |emitter| {
                emitter.temporaries += 1;
                let declared = emitter.declare_variable(&format!("@temporary{}", emitter.temporaries));
                *entry.insert(declared)
            })?;
        }
        match entry {
            Some(entry) => Ok(entry),
            None => {
                node.emit_value(self)?;
                self.store_temporary()
            }
        }
    }

    /// Pops the value on the stack into a new hidden variable of the current scope.
    pub fn store_temporary(&mut self) -> Result<VariableEntry, InternalError> {
        Ok(self.store_named_temporary()?.0)
    }

    fn store_named_temporary(&mut self) -> Result<(VariableEntry, String), InternalError> {
        self.temporaries += 1;
        let name = format!("@temporary{}", self.temporaries);
        let entry = self.declare_variable(&name);
        self.write_op(ApicaBytecode::DeclareVar)?;
        self.write_u16(entry.slot)?;
        self.write_bool(entry.is_global)?;
        Ok((entry, name))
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

    /// Opens a lexical scope. The VM gives each variable its slot for the whole function, so
    /// `EnterScope`, which does nothing there, is not written.
    pub fn write_enter_scope(&mut self) -> Result<(), InternalError> {
        self.enter_scope();
        Ok(())
    }

    /// Closes the innermost lexical scope; `ExitScope`, which does nothing in the VM, is not
    /// written.
    pub fn write_exit_scope(&mut self) -> Result<(), InternalError> {
        self.exit_scope();
        Ok(())
    }

    #[inline(always)]
    pub fn write_op(&mut self, op: ApicaBytecode) -> Result<(), InternalError> {
        self.record_line();
        self.last_op = (self.current_offset(), op as u8);
        self.write_u8(op as u8)
    }

    #[inline(always)]
    pub fn write_u8(&mut self, val: u8) -> Result<(), InternalError> {
        self.buffer.push(val);
        Ok(())
    }

    #[inline(always)]
    pub fn write_bool(&mut self, val: bool) -> Result<(), InternalError> {
        self.write_u8(u8::from(val))
    }

    #[inline(always)]
    pub fn write_u16(&mut self, val: u16) -> Result<(), InternalError> {
        self.buffer.extend_from_slice(&val.to_le_bytes());
        Ok(())
    }

    #[inline(always)]
    pub fn write_u32(&mut self, val: u32) -> Result<(), InternalError> {
        self.buffer.extend_from_slice(&val.to_le_bytes());
        Ok(())
    }

    #[inline(always)]
    pub fn write_u64(&mut self, val: u64) -> Result<(), InternalError> {
        self.buffer.extend_from_slice(&val.to_le_bytes());
        Ok(())
    }

    #[inline(always)]
    pub fn write_f64(&mut self, val: f64) -> Result<(), InternalError> {
        self.write_u64(val.to_bits())
    }

    #[inline(always)]
    pub fn write_bytes(&mut self, bytes: &[u8]) -> Result<(), InternalError> {
        self.buffer.extend_from_slice(bytes);
        Ok(())
    }

    pub fn write_string(&mut self, s: &str) -> Result<(), InternalError> {
        if s.len() > MAX_STRING_BYTES {
            return Err(InternalError::LimitExceeded);
        }

        self.write_u32(s.len() as u32)?;
        self.write_bytes(s.as_bytes())
    }

    pub fn write_type_value(&mut self, tv: &TypeValue) -> Result<(), InternalError> {
        if tv.contained.len() > MAX_TYPE_CHILDREN {
            return Err(InternalError::LimitExceeded);
        }

        self.write_op(ApicaBytecode::BuildType)?;
        self.write_u8(tv.kind as u8)?;
        self.write_bool(tv.is_nullable)?;
        self.write_u8(tv.contained.len() as u8)?;
        for child in &tv.contained {
            self.write_type_value(child)?;
        }
        if tv.kind == TypeBytecode::Struct {
            self.write_string(tv.struct_name.as_deref().unwrap_or_default())?;
        }
        Ok(())
    }

    pub fn write_value(&mut self, val: &Value) -> Result<(), InternalError> {
        if let Some((ty, small)) = small_number(val) {
            self.write_op(ApicaBytecode::LoadSmall)?;
            self.write_u8(ty as u8)?;
            return self.write_u16(small as u16);
        }
        match val {
            Value::Null => self.write_op(ApicaBytecode::LoadNull),
            Value::Boolean(Some(b)) => self.write_op(if *b {
                ApicaBytecode::LoadTrue
            } else {
                ApicaBytecode::LoadFalse
            }),
            Value::Boolean(None) => self.write_op(ApicaBytecode::LoadNull),
            Value::Integer(Some(v)) => {
                self.write_op(ApicaBytecode::LoadConst)?;
                self.write_u8(TypeBytecode::Int as u8)?;
                self.write_u64(*v as u64)
            }
            Value::Integer(None) => self.write_op(ApicaBytecode::LoadNull),
            Value::UnsignedInteger(Some(v)) => {
                self.write_op(ApicaBytecode::LoadConst)?;
                self.write_u8(TypeBytecode::UnsignedInt as u8)?;
                self.write_u64(*v)
            }
            Value::UnsignedInteger(None) => self.write_op(ApicaBytecode::LoadNull),
            Value::Float(Some(v)) => {
                self.write_op(ApicaBytecode::LoadConst)?;
                self.write_u8(TypeBytecode::Float as u8)?;
                self.write_f64(*v)
            }
            Value::Float(None) => self.write_op(ApicaBytecode::LoadNull),
            Value::Character(Some(v)) => {
                self.write_op(ApicaBytecode::LoadConst)?;
                self.write_u8(TypeBytecode::Char as u8)?;
                self.write_u32(*v)
            }
            Value::Character(None) => self.write_op(ApicaBytecode::LoadNull),
            Value::String(Some(v)) if let Some(index) = self.intern(v) => {
                self.write_op(ApicaBytecode::LoadText)?;
                self.write_u16(index)
            }
            Value::String(Some(v)) => {
                self.write_op(ApicaBytecode::LoadConst)?;
                self.write_u8(TypeBytecode::String as u8)?;
                self.write_string(v)
            }
            Value::String(None) => self.write_op(ApicaBytecode::LoadNull),
            Value::Type(tv) => self.write_type_value(tv),
            // A list of constants (`Enum.values()`).
            Value::List(list) if let Some(items) = &list.items => {
                for item in items {
                    self.write_value(item)?;
                }
                self.write_op(ApicaBytecode::BuildList)?;
                self.write_u32(items.len() as u32)?;
                self.write_type_value(&list.r#type)
            }
            _ => self.write_op(ApicaBytecode::LoadNull),
        }
    }

    /// Writes the distance of a forward jump, patched by [`Self::patch_jump`].
    #[inline]
    pub fn emit_jump_placeholder(&mut self) -> Result<u64, InternalError> {
        let offset = self.current_offset();
        let is_unconditional = self.last_op == (offset.wrapping_sub(1), ApicaBytecode::Jump as u8);
        self.jump_sites.push((offset, is_unconditional));
        self.write_u32(0xFFFF_FFFF)?;
        Ok(offset)
    }

    /// Writes a length or a distance that is not a jump (`TryBegin`, `Lambda`, an
    /// entrypoint…), patched by [`Self::patch_jump`].
    #[inline]
    pub fn emit_length_placeholder(&mut self) -> Result<u64, InternalError> {
        let offset = self.current_offset();
        self.write_u32(0xFFFF_FFFF)?;
        Ok(offset)
    }

    fn read_u32_at(&self, offset: u64) -> Option<u64> {
        let offset = offset as usize;
        let bytes = self.buffer.get(offset..offset + 4)?;
        Some(u64::from(u32::from_le_bytes(bytes.try_into().ok()?)))
    }

    /// Sends the jumps that land on a `Jump` straight to where it goes, and turns a `Jump` that
    /// lands on a `LoopBack` into that `LoopBack`. Called before anything moves the code.
    fn thread_jumps(&mut self) {
        const JUMP: u8 = ApicaBytecode::Jump as u8;
        const LOOP_BACK: u8 = ApicaBytecode::LoopBack as u8;
        for (site, is_unconditional) in std::mem::take(&mut self.jump_sites) {
            let Some(distance) = self.read_u32_at(site) else { continue };
            let mut target = site + 4 + distance;
            // A chain of jumps is short; the bound guards against a loop of jumps.
            for _ in 0..16 {
                match self.buffer.get(target as usize) {
                    Some(&JUMP) => match self.read_u32_at(target + 1) {
                        Some(next) if target + 5 + next != target => target = target + 5 + next,
                        _ => break,
                    },
                    Some(&LOOP_BACK) if is_unconditional => {
                        let Some(back) = self.read_u32_at(target + 1) else { break };
                        let destination = target + 5 - back;
                        self.buffer[site as usize - 1] = LOOP_BACK;
                        let distance = (site + 4 - destination) as u32;
                        self.buffer[site as usize..site as usize + 4].copy_from_slice(&distance.to_le_bytes());
                        target = u64::MAX;
                        break;
                    }
                    _ => break,
                }
            }
            if target != site + 4 + distance {
                self.threaded_jumps += 1;
            }
            if target != u64::MAX {
                let distance = (target - (site + 4)) as u32;
                self.buffer[site as usize..site as usize + 4].copy_from_slice(&distance.to_le_bytes());
            }
        }
    }

    #[inline]
    pub fn patch_jump(&mut self, patch_offset: u64) -> Result<(), InternalError> {
        let end_offset = self.current_offset();
        let jump_distance = (end_offset - (patch_offset + 4)) as u32;
        let idx = patch_offset as usize;
        self.buffer[idx..idx + 4].copy_from_slice(&jump_distance.to_le_bytes());
        self.last_landing = end_offset;
        Ok(())
    }

    /// When the last instruction changes the local variable that the loop starting at `target`
    /// first tests (`i++`, then `i < n`): the offset of that instruction, the one of the code
    /// after the test and the operands of the `StepLoop` that does both.
    fn fused_step(&self, target: u64) -> Option<(u64, u64, Vec<u8>)> {
        const IS_LOCAL: u8 = 0;
        let (start, opcode) = self.last_op;
        // A jump that lands after the update would skip the test.
        if opcode != ApicaBytecode::UpdateVariable as u8 || self.last_landing == self.current_offset() || start <= target {
            return None;
        }
        let &[_, step_operator, IS_LOCAL, slot_low, slot_high, step_kind, ref step @ ..] = self.buffer.get(start as usize..)?
        else {
            return None;
        };
        let &[op, comparison, 0, kinds, left_low, left_high, ref rest @ ..] = self.buffer.get(target as usize..)? else {
            return None;
        };
        let is_tested = op == ApicaBytecode::JumpOnOperation as u8
            && kinds & 0x0F == OperandKind::Local as u8
            && [left_low, left_high] == [slot_low, slot_high];
        let limit_kind = OperandKind::from_u8(kinds >> 4)?;
        if !is_tested || limit_kind == OperandKind::Stack || step_kind == OperandKind::Stack as u8 {
            return None;
        }
        let limit_size = match limit_kind {
            OperandKind::Place => 1 + usize::from(*rest.first()?),
            kind => kind.size(),
        };
        let mut operands = vec![step_operator, slot_low, slot_high, comparison, step_kind | kinds & 0xF0];
        operands.extend_from_slice(step);
        operands.extend_from_slice(rest.get(..limit_size)?);
        // The test ends with its distance.
        Some((start, target + 6 + limit_size as u64 + 4, operands))
    }

    #[inline]
    pub fn emit_loop_back(&mut self, target_offset: u64) -> Result<(), InternalError> {
        if let Some(step_loop) = self.fused_step(target_offset) {
            // The update of the variable is part of the new instruction.
            let (start, body, operands) = step_loop;
            self.buffer.truncate(start as usize);
            self.write_op(ApicaBytecode::StepLoop)?;
            operands.iter().try_for_each(|&byte| self.write_u8(byte))?;
            let distance = (self.current_offset() + 4 - body) as u32;
            return self.write_u32(distance);
        }
        self.write_op(ApicaBytecode::LoopBack)?;
        let distance = (self.current_offset() + 4 - target_offset) as u32;
        self.write_u32(distance)
    }

    pub fn declare_variable(&mut self, name: &str) -> VariableEntry {
        // A global (also one declared with `global` inside a block) lives in
        // `scopes[0]`, so that every function and entrypoint finds it.
        let (key, scope_index) = if self.is_global_scope {
            (self.global_key(name), 0)
        } else {
            (name.to_string(), self.scopes.len() - 1)
        };
        if let Some(&existing) = self.scopes[scope_index].get(&key) {
            return existing;
        }
        let entry = if self.is_global_scope {
            let slot = self.next_global_slot;
            self.next_global_slot += 1;
            VariableEntry {
                slot,
                is_global: true,
            }
        } else {
            let slot = self.next_local_slot;
            self.next_local_slot += 1;
            VariableEntry {
                slot,
                is_global: false,
            }
        };
        self.scopes[scope_index].insert(key, entry);
        entry
    }

    /// Resolves `name` from the innermost scope outwards; the globals of the current
    /// module are found by their internal name.
    pub fn get_variable(&self, name: &str) -> VariableEntry {
        self.find_variable(name).unwrap_or_default()
    }

    pub fn find_variable(&self, name: &str) -> Option<VariableEntry> {
        self.scopes[1..]
            .iter()
            .rev()
            .find_map(|scope| scope.get(name).copied())
            .or_else(|| self.scopes[0].get(&self.global_key(name)).copied())
    }

    /// Opens a loop whose `continue` jumps back to `continue_target`.
    pub fn push_loop(&mut self, continue_target: u64) {
        self.loop_stack.push(LoopContext {
            continue_target: Some(continue_target),
            ..Default::default()
        });
    }

    /// Opens a loop whose `continue` target comes after the body (`for` step):
    /// call [`Self::set_loop_continue_target`] once it is reached.
    pub fn push_loop_with_deferred_continue(&mut self) {
        self.loop_stack.push(LoopContext::default());
    }

    /// Marks the current offset as the `continue` target and patches pending jumps to it.
    pub fn set_loop_continue_target(&mut self) -> Result<(), InternalError> {
        let target = self.current_offset();
        let Some(top) = self.loop_stack.last_mut() else {
            return Ok(());
        };
        top.continue_target = Some(target);
        for patch in std::mem::take(&mut top.continue_patches) {
            self.patch_jump(patch)?;
        }
        Ok(())
    }

    pub fn pop_loop(&mut self) -> Result<(), InternalError> {
        let Some(loop_ctx) = self.loop_stack.pop() else {
            return Ok(());
        };
        for patch_offset in loop_ctx.break_patches {
            self.patch_jump(patch_offset)?;
        }
        Ok(())
    }

    pub fn register_function(&mut self, func_index: u16, start_offset: u64) {
        self.functions.insert(func_index, start_offset);
    }

    /// Opens the code protected by the handler of a `try`; `finally_body` runs when it is
    /// left by a jump.
    pub fn push_try(&mut self, finally_body: Option<Rc<Node>>) {
        self.try_stack.push(TryContext {
            finally_body,
            scopes: self.scopes.len(),
            loops: self.loop_stack.len(),
            hoisted: self.hoisted.len(),
        });
    }

    pub fn pop_try(&mut self) {
        self.try_stack.pop();
    }

    /// Index of the first `try` inside the innermost loop.
    fn tries_of_loop(&self) -> usize {
        self.try_stack.iter().position(|t| t.loops >= self.loop_stack.len()).unwrap_or(self.try_stack.len())
    }

    /// Whether a `return` has `finally` blocks to run.
    pub fn returns_through_finally(&self) -> bool {
        self.try_stack.iter().any(|t| t.finally_body.is_some())
    }

    /// Emits what a `return` does before it leaves the function: the `finally` blocks
    /// around it.
    pub fn leave_every_try(&mut self) -> Result<(), InternalError> {
        self.leave_tries(0)
    }

    /// Closes the handlers of the `try` from the innermost one to `first`, and emits their
    /// `finally` blocks where they are left. Each block sees the variables, the loops and the
    /// handlers around its `try`, not those of the jump. Nothing is emitted without a
    /// `finally`: the runtime discards the handlers that a jump leaves.
    fn leave_tries(&mut self, first: usize) -> Result<(), InternalError> {
        if self.try_stack[first..].iter().all(|t| t.finally_body.is_none()) {
            return Ok(());
        }
        let left = self.try_stack.split_off(first);
        for (i, context) in left.iter().enumerate().rev() {
            self.write_op(ApicaBytecode::TryEnd)?;
            let Some(body) = &context.finally_body else {
                continue;
            };
            let scopes = self.scopes.split_off(context.scopes);
            let loops = self.loop_stack.split_off(context.loops);
            // The block can change what the loops left by the jump do not.
            let hoisted = self.hoisted.split_off(context.hoisted);
            self.try_stack.extend_from_slice(&left[..i]);
            let result = self.emit_statement(body);
            self.try_stack.truncate(first);
            self.loop_stack.extend(loops);
            self.scopes.extend(scopes);
            self.hoisted.extend(hoisted);
            result?;
        }
        self.try_stack.extend(left);
        Ok(())
    }

    pub fn register_break(&mut self) -> Result<(), InternalError> {
        if self.loop_stack.is_empty() {
            return Ok(());
        }
        self.leave_tries(self.tries_of_loop())?;
        self.write_op(ApicaBytecode::Jump)?;
        let patch = self.emit_jump_placeholder()?;
        if let Some(top) = self.loop_stack.last_mut() {
            top.break_patches.push(patch);
        }
        Ok(())
    }

    pub fn emit_continue(&mut self) -> Result<(), InternalError> {
        self.leave_tries(self.tries_of_loop())?;
        let Some(top) = self.loop_stack.last() else {
            return Ok(());
        };
        if let Some(target) = top.continue_target {
            return self.emit_loop_back(target);
        }
        self.write_op(ApicaBytecode::Jump)?;
        let patch = self.emit_jump_placeholder()?;
        if let Some(top) = self.loop_stack.last_mut() {
            top.continue_patches.push(patch);
        }
        Ok(())
    }
}