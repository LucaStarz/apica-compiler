use crate::core::context::compiler_context::CompilerContext;
use crate::utils::diag::{Diagnostic, DiagnosticKind};
use crate::utils::constants::errors;

pub struct EntrypointChecker {
    inits: u8,
    updates: u8,
    quits: u8,
}

impl EntrypointChecker {
    pub fn new() -> EntrypointChecker {
        EntrypointChecker {
            inits: 0, updates: 0, quits: 0,
        }
    }
    
    pub fn detect_init(&mut self) {
        self.inits = if self.inits == 0 { 1 } else { 2 };
    }
    
    pub fn detect_update(&mut self) {
        self.updates = if self.updates == 0 { 1 } else { 2 };
    }
    
    pub fn detect_quit(&mut self) {
        self.quits = if self.quits == 0 { 1 } else { 2 };
    }
    
    pub fn check_is_ok(&self, context: &mut CompilerContext) {
        if self.inits != 1 {
            context.diagnostic_bag.add(Diagnostic::simple_message(
                DiagnosticKind::Error,
                errors::EPC_ERROR_NO_UNIQUE_INIT.into(),
            ));
        }
        
        if self.updates != 1 {
            context.diagnostic_bag.add(Diagnostic::simple_message(
                DiagnosticKind::Error,
                errors::EPC_ERROR_NO_UNIQUE_UPDATE.into(),
            ));
        }
        
        if self.quits != 1 {
            context.diagnostic_bag.add(Diagnostic::simple_message(
                DiagnosticKind::Error,
                errors::EPC_ERROR_NO_UNIQUE_QUIT.into(),
            ));
        }
    }
}