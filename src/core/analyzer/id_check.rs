use crate::core::compiler_context::CompilerContext;
use crate::utils::diag::{Diagnostic, DiagnosticKind};
use crate::utils::info::id_info::IdInfo;
use crate::utils::position::Position;
use crate::utils::constants::{errors, warnings};
use std::collections::HashMap;
use crate::utils::modifiers::id::IdCheckerModifier;

pub struct IdChecker {
    max_id: u32,
    modifier: IdCheckerModifier,
    ids: Vec<HashMap<String, IdInfo>>,
}

impl IdChecker {
    pub fn new() -> IdChecker {
        IdChecker { max_id: 0, modifier: IdCheckerModifier::NONE, ids: Vec::new() }
    }

    pub fn id_count(&self) -> u32 {
        self.max_id
    }

    pub fn push_context(&mut self) {
        self.ids.push(HashMap::new());
    }

    pub fn pop_context(&mut self, context: &mut CompilerContext) {
        if let Some(id_context) = self.ids.pop() {
            for id_info in id_context.iter() {
                if !id_info.1.is_used {
                    context.diagnostic_bag.add(Diagnostic::with_position(
                        DiagnosticKind::Warning,
                        warnings::IDG_WRN_UNUSED_VAR_CONST.into(),
                        Position::copy(&id_info.1.position),
                    ));
                }
            }
        }
    }

    pub fn set_new_id(&mut self, context: &mut CompilerContext, name: &str, position: &Position, is_const: bool) -> u32 {
        if self.ids.is_empty() { self.push_context(); }

        let current_context = if self.modifier.contains(IdCheckerModifier::GLOBAL) {
            self.ids.first_mut().unwrap()
        } else {
            self.ids.last_mut().unwrap()
        };

        if current_context.contains_key(name) {
            context.diagnostic_bag.add(Diagnostic::with_position(
                DiagnosticKind::Error,
                errors::IDG_ERROR_NOT_UNIQUE_VAR_CONST.into(),
                Position::copy(position),
            ));
        }

        let new_id = self.max_id;
        self.max_id += 1;
        let id_info = IdInfo::new(new_id, Position::copy(position), is_const);

        current_context.insert(name.into(), id_info);
        new_id
    }

    pub fn get_id_info(&mut self, name: &str) -> Option<(u32, bool)> {
        let mut index: i64 = if self.modifier.contains(IdCheckerModifier::GLOBAL) {
            0
        } else {
            (self.ids.len() - 1) as i64
        };

        while index >= 0 {
            if let Some(scope) = self.ids.get_mut(index as usize) {
                if let Some(id_info) = scope.get_mut(name) {
                    id_info.is_used = true;
                    return Some((id_info.id, id_info.is_const));
                }
            }

            index -= 1;
        }

        None
    }

    pub fn modifier(&self) -> &IdCheckerModifier {
        &self.modifier
    }

    pub fn add_modifier(&mut self, modifier: IdCheckerModifier) {
        self.modifier |= modifier;
    }

    pub fn remove_modifier(&mut self, modifier: IdCheckerModifier) {
        self.modifier.remove(modifier);
    }
}