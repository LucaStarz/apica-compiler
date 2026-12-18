//! Variables, scopes and functions: where each one is.

use std::collections::HashMap;
use apica_common::bytecodes::ApicaBytecode;
use apica_common::utils::InternalError;
use crate::nodes::node::Node;
use super::{Emitter, HoistedValue};
use super::loops::{LoopContext, TryContext};

#[derive(Debug, Clone, Copy, Default)]
pub struct VariableEntry {
    pub slot: u16,
    pub is_global: bool,
}

/// State of the code enclosing a lambda body, see [`Emitter::enter_function_body`].
pub struct FunctionBodyContext {
    pub(super) scopes: Vec<HashMap<String, VariableEntry>>,
    pub(super) next_local_slot: u16,
    pub(super) is_global_scope: bool,
    pub(super) loop_stack: Vec<LoopContext>,
    pub(super) try_stack: Vec<TryContext>,
    pub(super) hoisted: Vec<HoistedValue>,
}

impl<'a> Emitter<'a> {
    /// Records that the global `name` never changes.
    pub fn declare_constant_global(&mut self, name: &str) {
        self.constant_globals.insert(self.global_key(name));
    }

    pub fn is_constant_global(&self, name: &str) -> bool {
        self.constant_globals.contains(&self.global_key(name))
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

    pub(super) fn store_named_temporary(&mut self) -> Result<(VariableEntry, String), InternalError> {
        self.temporaries += 1;
        let name = format!("@temporary{}", self.temporaries);
        let entry = self.declare_variable(&name);
        self.write_op(ApicaBytecode::DeclareVar)?;
        self.write_u16(entry.slot)?;
        self.write_bool(entry.is_global)?;
        Ok((entry, name))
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

    pub fn register_function(&mut self, func_index: u16, start_offset: u64) {
        self.functions.insert(func_index, start_offset);
    }
}
