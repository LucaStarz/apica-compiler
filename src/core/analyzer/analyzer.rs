use crate::core::analyzer::entry_check::EntrypointChecker;
use crate::core::analyzer::id_check::IdChecker;
use crate::core::analyzer::spec_check::SpecificationChecker;
use crate::core::analyzer::type_check::TypeChecker;
use crate::core::compiler_context::CompilerContext;

pub struct Analyzer {
    id_check: IdChecker,
    type_check: TypeChecker,
    spec_check: SpecificationChecker,
    entry_check: EntrypointChecker,
    
    pub is_main_scope: bool,
}

impl Analyzer {
    pub fn new() -> Analyzer {
        Analyzer {
            id_check: IdChecker::new(), 
            type_check: TypeChecker::new(),
            spec_check: SpecificationChecker::new(),
            entry_check: EntrypointChecker::new(),
            
            is_main_scope: true,
        }
    }
    
    pub fn id_check(&mut self) -> &mut IdChecker {
        &mut self.id_check
    }
    
    pub fn type_check(&mut self) -> &mut TypeChecker {
        &mut self.type_check
    }
    
    pub fn spec_check(&mut self) -> &mut SpecificationChecker {
        &mut self.spec_check
    }
    
    pub fn entry_check(&mut self) -> &mut EntrypointChecker {
        &mut self.entry_check
    }
    
    pub fn check_is_ok(&self, context: &mut CompilerContext) {
        self.entry_check.check_is_ok(context);
        self.spec_check.check_is_ok(context);
    }
}