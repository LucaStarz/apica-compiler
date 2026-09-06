use crate::core::context::compiler_context::CompilerContext;
use crate::utils::diag::{Diagnostic, DiagnosticKind};
use crate::utils::constants::errors;

pub struct SpecificationChecker {
    has_title: bool,
    has_id: bool,
    has_version: bool,
    
    specs: u8,
}

impl SpecificationChecker {
    pub fn new() -> SpecificationChecker {
        SpecificationChecker {
            has_title: false,
            has_id: false,
            has_version: false,
            
            specs: 0,
        }
    }
    
    pub fn detect_title(&mut self) {
        self.has_title = true;
    }
    
    pub fn detect_id(&mut self) {
        self.has_id = true;
    }
    
    pub fn detect_version(&mut self) {
        self.has_version = true;
    }
    
    pub fn detect_specs(&mut self) {
        self.specs = if self.specs == 0 { 1 } else { 2 };
    }
    
    pub fn check_is_ok(&self, context: &mut CompilerContext) {
        if !self.has_title {
            context.diagnostic_bag.add(Diagnostic::simple_message(
                DiagnosticKind::Error,
                errors::SPC_ERROR_NO_TITLE_SPECIFICATION.into(),
            ));
        }
        
        if !self.has_id {
            context.diagnostic_bag.add(Diagnostic::simple_message(
                DiagnosticKind::Error,
                errors::SPC_ERROR_NO_ID_SPECIFICATION.into(),
            ));
        }
        
        if !self.has_version {
            context.diagnostic_bag.add(Diagnostic::simple_message(
                DiagnosticKind::Error,
                errors::SPC_ERROR_NO_VERSION_SPECIFICATION.into(),
            ));
        }
        
        if self.specs != 1 {
            context.diagnostic_bag.add(Diagnostic::simple_message(
                DiagnosticKind::Error,
                errors::SPC_ERROR_NO_UNIQUE_SPECIFICATIONS.into(),
            ));
        }
    }
}