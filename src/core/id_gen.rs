use std::collections::HashMap;
use bitflags::bitflags;
use crate::core::compiler_context::CompilerContext;
use crate::utils::diag::{Diagnostic, DiagnosticBag, DiagnosticKind};
use crate::utils::errors;
use crate::utils::position::Position;

bitflags! {
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub struct IdGeneratorModifier : u8 {
        const NONE =            0b0000_0000;
        const GLOBAL =          0b0000_0001;
        const BUILTIN =         0b0000_0010;
    }
}

pub struct IdGenerator<'a> {
    context: &'a mut CompilerContext,
    max_id: u64,
    modifier: IdGeneratorModifier,
    ids: Vec<HashMap<String, u64>>,
}

impl<'a> IdGenerator<'a> {
    pub fn new(context: &'a mut CompilerContext) -> IdGenerator<'a> {
        IdGenerator { context, max_id: 0, modifier: IdGeneratorModifier::NONE, ids: Vec::new() }
    }

    pub fn id_count(&self) -> u64 {
        self.max_id
    }

    pub fn push_context(&mut self) {
        self.ids.push(HashMap::new());
    }

    pub fn pop_context(&mut self) {
        if self.ids.len() > 1 {
            self.ids.pop();
        }
    }

    pub fn set_new_id(&mut self, name: &str, position: &Position) -> u64 {
        if self.ids.is_empty() { self.push_context(); }

        let current_context = if self.modifier.contains(IdGeneratorModifier::GLOBAL) {
            self.ids.first_mut().unwrap()
        } else {
            self.ids.last_mut().unwrap()
        };

        if current_context.contains_key(name) {
            self.context.diagnostic_bag.add(Diagnostic::with_position(
                DiagnosticKind::Error,
                errors::ANL_ERROR_NOT_UNIQUE_VAR_CONST.into(),
                Position::copy(position),
            ));
        }

        let new_id = self.max_id;
        self.max_id += 1;
        current_context.insert(name.into(), new_id);
        new_id
    }

    pub fn get_id(&self, name: &str) -> Option<u64> {
        let mut index: i64 = if self.modifier.contains(IdGeneratorModifier::GLOBAL) {
            0
        } else {
            (self.ids.len() - 1) as i64
        };

        while index >= 0 {
            if let Some(scope) = self.ids.get(index as usize) {
                if let Some(id) = scope.get(name) {
                    return Some(*id);
                }
            }

            index -= 1;
        }

        None
    }

    pub fn modifier(&self) -> &IdGeneratorModifier {
        &self.modifier
    }

    pub fn add_modifier(&mut self, modifier: IdGeneratorModifier) {
        self.modifier |= modifier;
    }

    pub fn remove_modifier(&mut self, modifier: IdGeneratorModifier) {
        self.modifier.remove(modifier);
    }

    pub fn diagnostic_bag(&mut self) -> &mut DiagnosticBag {
        &mut self.context.diagnostic_bag
    }
}