use std::collections::HashMap;
use apica_common::values::value::Value;
use bitflags::bitflags;
use crate::core::compiler_context::CompilerContext;
use crate::utils::diag::DiagnosticBag;

bitflags! {
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub struct OptimizerModifier: u8 {
        const NONE =                0b0000_0000;
        const BUILTIN =             0b0000_0001;
        const IGNORE_COMPOUND =  0b0000_0010;
    }
}

pub struct Optimizer<'a> {
    modifier: OptimizerModifier,
    context: &'a mut CompilerContext,
}

impl<'a> Optimizer<'a> {
    pub fn new(context: &'a mut CompilerContext) -> Optimizer<'a> {
        Optimizer { modifier: OptimizerModifier::NONE, context }
    }

    pub fn has_modifier(&self, modifier: OptimizerModifier) -> bool {
        self.modifier.contains(modifier)
    }

    pub fn add_modifier(&mut self, modifier: OptimizerModifier) {
        self.modifier |= modifier;
    }

    pub fn remove_modifier(&mut self, modifier: OptimizerModifier) {
        self.modifier.remove(modifier);
    }

    pub fn diagnostic_bag(&mut self) -> &mut DiagnosticBag {
        &mut self.context.diagnostic_bag
    }

    pub fn constants(&self) -> &HashMap<String, Value> {
        &self.context.constants
    }
}