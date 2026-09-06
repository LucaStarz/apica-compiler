use std::collections::HashMap;
use std::env::args_os;
use apica_common::bytecodes::specification::ApicaSpecificationBytecode;
use apica_common::bytecodes::types::ApicaTypeBytecode;
use apica_common::values::value::Value;
use crate::core::context::{constants, functions, keywords, specifications, types};
use crate::utils::diag::DiagnosticBag;
use crate::utils::info::function_info::FunctionInfo;
use crate::utils::options::ApicOptions;
use crate::utils::source::SourceText;
use crate::utils::token::TokenKind;

pub struct CompilerContext {
    pub source: SourceText,
    pub diagnostic_bag: DiagnosticBag,
    pub options: ApicOptions,
    pub keywords: HashMap<&'static str, TokenKind>,
    pub specifications: HashMap<&'static str, ApicaSpecificationBytecode>,
    pub functions: HashMap<&'static str, FunctionInfo>,
    pub types: HashMap<&'static str, ApicaTypeBytecode>,
    pub constants: HashMap<&'static str, Value>,
}

impl CompilerContext {
    pub fn new() -> CompilerContext {
        CompilerContext {
            source: SourceText::empty(),
            diagnostic_bag: DiagnosticBag::new(),
            options: ApicOptions::new(args_os().collect()),
            keywords: keywords::keywords(),
            specifications: specifications::specifications(),
            functions: functions::functions(),
            types: types::types(),
            constants: constants::constants(),
        }
    }
    
    pub fn push_source(&mut self, source: String) {
        self.source = SourceText::new(source);
    }
}