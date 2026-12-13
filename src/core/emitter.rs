use apica_common::bytecodes::debug::{DebugFunction, DebugInfo, DebugLine};
use apica_common::bytecodes::{ApicaBytecode, TypeBytecode};
use apica_common::utils::InternalError;
use apica_common::values::{TypeValue, Value};
use std::collections::HashMap;
use std::rc::Rc;
use apica_common::bytecodes::format::{BYTECODE_VERSION, MAX_STRING_BYTES, MAX_TYPE_CHILDREN};
use crate::nodes::compound::NodeCompound;
use crate::nodes::calls::var_const_call::NodeVarConstCall;
use crate::nodes::node::{Node, NodeContent};
use crate::utils::position::Position;
use crate::utils::source::SourceText;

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
}

/// State of the code enclosing a lambda body, see [`Emitter::enter_function_body`].
pub struct FunctionBodyContext {
    scopes: Vec<HashMap<String, VariableEntry>>,
    next_local_slot: u16,
    is_global_scope: bool,
    loop_stack: Vec<LoopContext>,
    try_stack: Vec<TryContext>,
}

/// Whether evaluating `node` again gives the same value and does nothing else: constants,
/// variables, and what is read or computed from them.
fn is_repeatable(node: &Node) -> bool {
    use crate::utils::token::TokenKind;
    let node = node.effective();
    match &node.content {
        NodeContent::Literal(_) | NodeContent::VarConstCall(_) => true,
        NodeContent::UnaryOp(op) => {
            !matches!(op.operator, TokenKind::PlusPlus | TokenKind::MinusMinus) && is_repeatable(&op.operand)
        }
        NodeContent::BinaryOp(op) => {
            !crate::core::analyzer::Analyzer::is_assignment_operator(op.operator)
                && is_repeatable(&op.left)
                && (op.field_index.is_some()
                    || match op.right.as_deref() {
                        Some(right) => is_repeatable(right),
                        None => false,
                    })
        }
        _ => false,
    }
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
    /// Number of hidden variables created for temporary method receivers.
    temporaries: u32,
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
            temporaries: 0,
        }
    }

    #[inline(always)]
    pub fn current_offset(&self) -> u64 {
        self.buffer.len() as u64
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
                node.emit(self)?;
            }
        }
        Ok(())
    }

    /// Runs `emit` for a node at `position`: its instructions, except those of the nodes
    /// it contains, come from the line where it starts.
    pub fn at_position(
        &mut self,
        position: Position,
        emit: impl FnOnce(&mut Self) -> Result<(), InternalError>,
    ) -> Result<(), InternalError> {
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
    fn settle_value(&mut self, node: &mut Node) -> Result<(), InternalError> {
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

    /// Emits `node` as a statement: a value it leaves on the stack is popped, so loops
    /// and function bodies keep the stack balanced.
    pub fn emit_statement(&mut self, node: &Node) -> Result<(), InternalError> {
        node.emit(self)?;
        if node.leaves_value_as_statement() {
            self.write_op(ApicaBytecode::Pop)?;
        }
        Ok(())
    }

    /// Writes `EnterScope` and opens a lexical scope.
    pub fn write_enter_scope(&mut self) -> Result<(), InternalError> {
        self.enter_scope();
        self.write_op(ApicaBytecode::EnterScope)
    }

    /// Writes `ExitScope` and closes the innermost lexical scope.
    pub fn write_exit_scope(&mut self) -> Result<(), InternalError> {
        self.exit_scope();
        self.write_op(ApicaBytecode::ExitScope)
    }

    #[inline(always)]
    pub fn write_op(&mut self, op: ApicaBytecode) -> Result<(), InternalError> {
        self.record_line();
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
            Value::String(Some(v)) => {
                self.write_op(ApicaBytecode::LoadConst)?;
                self.write_u8(TypeBytecode::String as u8)?;
                self.write_string(v)
            }
            Value::String(None) => self.write_op(ApicaBytecode::LoadNull),
            Value::Type(tv) => self.write_type_value(tv),
            _ => self.write_op(ApicaBytecode::LoadNull),
        }
    }

    #[inline]
    pub fn emit_jump_placeholder(&mut self) -> Result<u64, InternalError> {
        let offset = self.current_offset();
        self.write_u32(0xFFFF_FFFF)?;
        Ok(offset)
    }

    #[inline]
    pub fn patch_jump(&mut self, patch_offset: u64) -> Result<(), InternalError> {
        let end_offset = self.current_offset();
        let jump_distance = (end_offset - (patch_offset + 4)) as u32;
        let idx = patch_offset as usize;
        self.buffer[idx..idx + 4].copy_from_slice(&jump_distance.to_le_bytes());
        Ok(())
    }

    #[inline]
    pub fn emit_loop_back(&mut self, target_offset: u64) -> Result<(), InternalError> {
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
        self.scopes[1..]
            .iter()
            .rev()
            .find_map(|scope| scope.get(name).copied())
            .or_else(|| self.scopes[0].get(&self.global_key(name)).copied())
            .unwrap_or_default()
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
            self.try_stack.extend_from_slice(&left[..i]);
            let result = self.emit_statement(body);
            self.try_stack.truncate(first);
            self.loop_stack.extend(loops);
            self.scopes.extend(scopes);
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