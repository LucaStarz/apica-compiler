use crate::core::context::compiler_context::CompilerContext;
use crate::utils::diag::{Diagnostic, DiagnosticKind};
use crate::utils::constants::errors;
use apica_common::bytecodes::apica::ApicaBytecode;
use apica_common::bytecodes::builtin_function::ApicaBuiltinFunctionBytecode;
use apica_common::bytecodes::entrypoint::ApicaEntrypointBytecode;
use apica_common::bytecodes::specification::ApicaSpecificationBytecode;
use apica_common::bytecodes::types::ApicaTypeBytecode;
use std::fs;
use std::io::Write;

pub struct Emitter {
    output_path: String,
    output_file: Option<fs::File>,
    write_error_happened: bool,
    is_mock: bool,
}

impl Emitter {
    pub fn new(context: &mut CompilerContext, output_path: String) -> Emitter {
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

        Emitter { output_path, output_file: file, write_error_happened: false, is_mock: false }
    }

    pub fn mock() -> Emitter {
        Emitter { output_path: String::new(), output_file: None, write_error_happened: false, is_mock: true }
    }

    pub fn process_result(&mut self, context: &mut CompilerContext) {
        if self.is_mock { return; }

        if context.diagnostic_bag.has_errors() {
            self.output_file = None;
            _ = fs::remove_file(self.output_path.as_str());
        } else {
            self.write_bytecode(context, ApicaBytecode::EndOfFile);
            context.diagnostic_bag.add(Diagnostic::simple_message(
                DiagnosticKind::Success,
                "apic : source code emitted successfully".into(),
            ));
        }
    }

    pub fn write_u8(&mut self, context: &mut CompilerContext, data: u8) {
        if self.is_mock { return; }

        if let Some(file) = &mut self.output_file {
            if let Err(_) = file.write_all(&[data]) && !self.write_error_happened {
                self.write_error_happened = true;
                context.diagnostic_bag.add(Diagnostic::simple_message(
                    DiagnosticKind::Error,
                    errors::EMT_ERROR_WRITING_U8.into(),
                ))
            }
        }
    }

    pub fn write_u16(&mut self, context: &mut CompilerContext, data: u16) {
        if self.is_mock { return; }

        if let Some(file) = &mut self.output_file {
            if let Err(_) = file.write_all(&data.to_le_bytes()) && !self.write_error_happened {
                self.write_error_happened = true;
                context.diagnostic_bag.add(Diagnostic::simple_message(
                    DiagnosticKind::Error,
                    errors::EMT_ERROR_WRITING_U16.into(),
                ))
            }
        }
    }

    pub fn write_u32(&mut self, context: &mut CompilerContext, data: u32) {
        if self.is_mock { return; }

        if let Some(file) = &mut self.output_file {
            if let Err(_) = file.write_all(&data.to_le_bytes()) && !self.write_error_happened {
                self.write_error_happened = true;
                context.diagnostic_bag.add(Diagnostic::simple_message(
                    DiagnosticKind::Error,
                    errors::EMT_ERROR_WRITING_U32.into(),
                ))
            }
        }
    }

    pub fn write_u64(&mut self, context: &mut CompilerContext, data: u64) {
        if self.is_mock { return; }

        if let Some(file) = &mut self.output_file {
            if let Err(_) = file.write_all(&data.to_le_bytes()) && !self.write_error_happened {
                self.write_error_happened = true;
                context.diagnostic_bag.add(Diagnostic::simple_message(
                    DiagnosticKind::Error,
                    errors::EMT_ERROR_WRITING_U64.into(),
                ));
            }
        }
    }

    pub fn write_f32(&mut self, context: &mut CompilerContext, data: f32) {
        if self.is_mock { return; }

        if let Some(file) = &mut self.output_file {
            if let Err(_) = file.write_all(&data.to_le_bytes()) && !self.write_error_happened {
                self.write_error_happened = true;
                context.diagnostic_bag.add(Diagnostic::simple_message(
                    DiagnosticKind::Error,
                    errors::EMT_ERROR_WRITING_F32.into(),
                ))
            }
        }
    }

    pub fn write_f64(&mut self, context: &mut CompilerContext, data: f64) {
        if self.is_mock { return; }

        if let Some(file) = &mut self.output_file {
            if let Err(_) = file.write_all(&data.to_le_bytes()) && !self.write_error_happened {
                self.write_error_happened = true;
                context.diagnostic_bag.add(Diagnostic::simple_message(
                    DiagnosticKind::Error,
                    errors::EMT_ERROR_WRITING_F64.into(),
                ))
            }
        }
    }

    pub fn write_string(&mut self, context: &mut CompilerContext, data: &str) {
        if self.is_mock { return; }

        if let Some(file) = &mut self.output_file {
            if let Err(_) = file.write_all(data.as_bytes()) && !self.write_error_happened {
                self.write_error_happened = true;
                context.diagnostic_bag.add(Diagnostic::simple_message(
                    DiagnosticKind::Error,
                    errors::EMT_ERROR_WRITING_STRING.into(),
                ));
            }

            if let Err(_) = file.write_all(&[b'\0']) && !self.write_error_happened {
                self.write_error_happened = true;
                context.diagnostic_bag.add(Diagnostic::simple_message(
                    DiagnosticKind::Error,
                    errors::EMT_ERROR_WRITING_STRING.into(),
                ));
            }
        }
    }

    pub fn write_bytecode(&mut self, context: &mut CompilerContext, data: ApicaBytecode) {
        if self.is_mock { return; }

        self.write_u32(context, data.into());
    }
    
    pub fn write_builtin_func_bytecode(&mut self, context: &mut CompilerContext, data: ApicaBuiltinFunctionBytecode) {
        if self.is_mock { return; }
        
        self.write_u32(context, data.into());
    }
    
    pub fn write_type_bytecode(&mut self, context: &mut CompilerContext, data: ApicaTypeBytecode) {
        if self.is_mock { return; }
        
        self.write_u8(context, data.into());
    }
    
    pub fn write_spec_bytecode(&mut self, context: &mut CompilerContext, data: ApicaSpecificationBytecode) {
        if self.is_mock { return; }
        
        self.write_u16(context, data.into());
    }
    
    pub fn write_entrypoint_bytecode(&mut self, context: &mut CompilerContext, data: ApicaEntrypointBytecode) {
        if self.is_mock { return; }
        
        self.write_u8(context, data.into());
    }
}