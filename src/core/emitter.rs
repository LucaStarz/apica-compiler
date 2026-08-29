use std::collections::HashMap;
use bitflags::bitflags;
use std::fs;
use std::io::Write;
use apica_common::bytecodes::apica::ApicaBytecode;
use apica_common::bytecodes::builtin_function::ApicaBuiltinFunctionBytecode;
use apica_common::bytecodes::entrypoint::ApicaEntrypointBytecode;
use apica_common::bytecodes::specification::ApicaSpecificationBytecode;
use apica_common::bytecodes::types::ApicaTypeBytecode;
use apica_common::values::value::Value;
use crate::core::compiler_context::CompilerContext;
use crate::utils::diag::{Diagnostic, DiagnosticBag, DiagnosticKind};
use crate::utils::errors;

bitflags! {
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub struct EmitterModifier : u8 {
        const NONE =            0b0000_0000;
        const BUILTIN =         0b0000_0001;
    }
}

pub struct Emitter<'a> {
    context: &'a mut CompilerContext,
    output_path: String,
    output_file: Option<fs::File>,
    modifier: EmitterModifier,
    write_error_happened: bool,
    is_mock: bool,
}

impl<'a> Emitter<'a> {
    pub fn new(context: &'a mut CompilerContext, output_path: String) -> Emitter<'a> {
        let file = match fs::File::create(output_path.as_str()) {
            Ok(f) => Some(f),
            Err(_) => {
                context.diagnostic_bag.add(Diagnostic::simple_message(
                    DiagnosticKind::Error,
                    format!("{}: `{}`", errors::EMT_ERROR_OUTPUT_FILE, output_path),
                ));
                None
            },
        };

        Emitter { context, output_path, output_file: file, modifier: EmitterModifier::NONE, write_error_happened: false, is_mock: false }
    }

    pub fn mock(context: &'a mut CompilerContext) -> Emitter<'a> {
        Emitter { context, output_path: String::new(), output_file: None, modifier: EmitterModifier::NONE, write_error_happened: false, is_mock: true }
    }

    pub fn process_result(&mut self) {
        if self.is_mock { return; }

        if self.context.diagnostic_bag.has_errors() {
            self.output_file = None;
            _ = fs::remove_file(self.output_path.as_str());
        } else {
            self.write_bytecode(ApicaBytecode::EndOfFile);
            self.context.diagnostic_bag.add(Diagnostic::simple_message(
                DiagnosticKind::Success,
                "apic : source code emitted successfully".into(),
            ));
        }
    }

    pub fn modifier(&self) -> &EmitterModifier {
        &self.modifier
    }

    pub fn add_modifier(&mut self, modifier: EmitterModifier) {
        self.modifier |= modifier;
    }

    pub fn remove_modifier(&mut self, modifier: EmitterModifier) {
        self.modifier.remove(modifier);
    }

    pub fn diagnostic_bag(&mut self) -> &mut DiagnosticBag {
        &mut self.context.diagnostic_bag
    }

    pub fn builtin_functions(&self) -> &HashMap<String, ApicaBuiltinFunctionBytecode> {
        &self.context.functions
    }

    pub fn types(&self) -> &HashMap<String, ApicaTypeBytecode> {
        &self.context.types
    }

    pub fn constants(&self) -> &HashMap<String, Value> {
        &self.context.constants
    }

    pub fn write_u8(&mut self, data: u8) {
        if self.is_mock { return; }

        if let Some(file) = &mut self.output_file {
            if let Err(_) = file.write_all(&[data]) && !self.write_error_happened {
                self.write_error_happened = true;
                self.context.diagnostic_bag.add(Diagnostic::simple_message(
                    DiagnosticKind::Error,
                    errors::EMT_ERROR_WRITING_U8.into(),
                ))
            }
        }
    }

    pub fn write_u16(&mut self, data: u16) {
        if self.is_mock { return; }

        if let Some(file) = &mut self.output_file {
            if let Err(_) = file.write_all(&data.to_le_bytes()) && !self.write_error_happened {
                self.write_error_happened = true;
                self.context.diagnostic_bag.add(Diagnostic::simple_message(
                    DiagnosticKind::Error,
                    errors::EMT_ERROR_WRITING_U16.into(),
                ))
            }
        }
    }

    pub fn write_u32(&mut self, data: u32) {
        if self.is_mock { return; }

        if let Some(file) = &mut self.output_file {
            if let Err(_) = file.write_all(&data.to_le_bytes()) && !self.write_error_happened {
                self.write_error_happened = true;
                self.context.diagnostic_bag.add(Diagnostic::simple_message(
                    DiagnosticKind::Error,
                    errors::EMT_ERROR_WRITING_U32.into(),
                ))
            }
        }
    }

    pub fn write_u64(&mut self, data: u64) {
        if self.is_mock { return; }

        if let Some(file) = &mut self.output_file {
            if let Err(_) = file.write_all(&data.to_le_bytes()) && !self.write_error_happened {
                self.write_error_happened = true;
                self.context.diagnostic_bag.add(Diagnostic::simple_message(
                    DiagnosticKind::Error,
                    errors::EMT_ERROR_WRITING_U64.into(),
                ));
            }
        }
    }

    pub fn write_f32(&mut self, data: f32) {
        if self.is_mock { return; }

        if let Some(file) = &mut self.output_file {
            if let Err(_) = file.write_all(&data.to_le_bytes()) && !self.write_error_happened {
                self.write_error_happened = true;
                self.context.diagnostic_bag.add(Diagnostic::simple_message(
                    DiagnosticKind::Error,
                    errors::EMT_ERROR_WRITING_F32.into(),
                ))
            }
        }
    }

    pub fn write_f64(&mut self, data: f64) {
        if self.is_mock { return; }

        if let Some(file) = &mut self.output_file {
            if let Err(_) = file.write_all(&data.to_le_bytes()) && !self.write_error_happened {
                self.write_error_happened = true;
                self.context.diagnostic_bag.add(Diagnostic::simple_message(
                    DiagnosticKind::Error,
                    errors::EMT_ERROR_WRITING_F64.into(),
                ))
            }
        }
    }

    pub fn write_string(&mut self, data: &str) {
        if self.is_mock { return; }

        if let Some(file) = &mut self.output_file {
            if let Err(_) = file.write_all(data.as_bytes()) && !self.write_error_happened {
                self.write_error_happened = true;
                self.context.diagnostic_bag.add(Diagnostic::simple_message(
                    DiagnosticKind::Error,
                    errors::EMT_ERROR_WRITING_STRING.into(),
                ));
            }

            if let Err(_) = file.write_all(&[b'\0']) && !self.write_error_happened {
                self.write_error_happened = true;
                self.context.diagnostic_bag.add(Diagnostic::simple_message(
                    DiagnosticKind::Error,
                    errors::EMT_ERROR_WRITING_STRING.into(),
                ));
            }
        }
    }

    pub fn write_bytecode(&mut self, data: ApicaBytecode) {
        if self.is_mock { return; }

        self.write_u32(data.into());
    }
    
    pub fn write_builtin_func_bytecode(&mut self, data: ApicaBuiltinFunctionBytecode) {
        if self.is_mock { return; }
        
        self.write_u32(data.into());
    }
    
    pub fn write_type_bytecode(&mut self, data: ApicaTypeBytecode) {
        if self.is_mock { return; }
        
        self.write_u8(data.into());
    }
    
    pub fn write_spec_bytecode(&mut self, data: ApicaSpecificationBytecode) {
        if self.is_mock { return; }
        
        self.write_u16(data.into());
    }
    
    pub fn write_entrypoint_bytecode(&mut self, data: ApicaEntrypointBytecode) {
        if self.is_mock { return; }
        
        self.write_u8(data.into());
    }
}