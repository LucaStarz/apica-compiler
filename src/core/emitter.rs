use apica_common::bytecodes::{ApicaBytecode, TypeBytecode};
use apica_common::utils::InternalError;
use apica_common::values::{TypeValue, Value};
use std::collections::HashMap;
use apica_common::bytecodes::format::{BYTECODE_VERSION, MAX_STRING_BYTES, MAX_TYPE_CHILDREN};
use crate::nodes::compound::NodeCompound;
use crate::nodes::node::NodeContent;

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

/// State of the code enclosing a lambda body, see [`Emitter::enter_function_body`].
pub struct FunctionBodyContext {
    scopes: Vec<HashMap<String, VariableEntry>>,
    next_local_slot: u16,
    is_global_scope: bool,
    loop_stack: Vec<LoopContext>,
}

pub struct Emitter {
    pub buffer: Vec<u8>,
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
    pub functions: HashMap<u16, u64>,
    /// Number of hidden variables created for temporary method receivers.
    temporaries: u32,
}

impl Default for Emitter {
    fn default() -> Self {
        Self::init()
    }
}

impl Emitter {
    pub fn init() -> Self {
        Self {
            buffer: Vec::with_capacity(4096),
            scopes: vec![HashMap::new()],
            function_slots: HashMap::new(),
            enum_checker_slots: HashMap::new(),
            module_prefix: String::new(),
            next_local_slot: 0,
            next_global_slot: 0,
            is_global_scope: true,
            loop_stack: Vec::new(),
            functions: HashMap::new(),
            temporaries: 0,
        }
    }

    #[inline(always)]
    pub fn current_offset(&self) -> u64 {
        self.buffer.len() as u64
    }

    #[cfg(test)]
    pub fn emit_root(&mut self, root: &NodeCompound) -> Result<(), InternalError> {
        self.emit_program(&[("", root)])
    }

    /// Emits the modules of a program, given as `(name prefix, root)`, dependencies first
    /// and the main file last: the globals of an imported file are initialized before
    /// the code that imports it.
    pub fn emit_program(&mut self, modules: &[(&str, &NodeCompound)]) -> Result<(), InternalError> {
        // The VM numbers functions in emission order, across every module.
        let mut next_slot = 0u16;
        for (_, root) in modules {
            for node in &root.nodes {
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
        for (i, (prefix, root)) in modules.iter().enumerate() {
            let is_last = i + 1 == modules.len();
            self.module_prefix = prefix.to_string();
            for node in &root.nodes {
                // Only the end of the last module stops the program.
                if !is_last && matches!(node.content, NodeContent::EndOfFile) {
                    continue;
                }
                node.emit(self)?;
            }
        }
        Ok(())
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
        reference: &crate::nodes::node::Node,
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
    /// `*r`), an attribute of one of them (`FieldRef`), or a temporary value, stored in a
    /// hidden variable first.
    pub fn emit_place_ref(&mut self, node: &crate::nodes::node::Node) -> Result<(), InternalError> {
        use crate::utils::token::TokenKind;
        let target = node.effective();
        match &target.content {
            NodeContent::VarConstCall(vc) if vc.function.is_none() => {
                if target.info.associated_type.kind == TypeBytecode::Reference {
                    return target.emit(self);
                }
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
            _ => {
                node.emit(self)?;
                let entry = self.store_temporary()?;
                self.write_op(ApicaBytecode::ReferenceOf)?;
                self.write_bool(entry.is_global)?;
                self.write_u16(entry.slot)
            }
        }
    }

    /// Pops the value on the stack into a new hidden variable of the current scope.
    pub fn store_temporary(&mut self) -> Result<VariableEntry, InternalError> {
        self.temporaries += 1;
        let entry = self.declare_variable(&format!("@temporary{}", self.temporaries));
        self.write_op(ApicaBytecode::DeclareVar)?;
        self.write_u16(entry.slot)?;
        self.write_bool(entry.is_global)?;
        Ok(entry)
    }

    /// Emits `node` as a statement: a value it leaves on the stack is popped, so loops
    /// and function bodies keep the stack balanced.
    pub fn emit_statement(&mut self, node: &crate::nodes::node::Node) -> Result<(), InternalError> {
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

    pub fn register_break(&mut self) -> Result<(), InternalError> {
        if self.loop_stack.is_empty() {
            return Ok(());
        }
        self.write_op(ApicaBytecode::Jump)?;
        let patch = self.emit_jump_placeholder()?;
        if let Some(top) = self.loop_stack.last_mut() {
            top.break_patches.push(patch);
        }
        Ok(())
    }

    pub fn emit_continue(&mut self) -> Result<(), InternalError> {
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