use apica_common::bytecodes::builtin_function::ApicaBuiltinFunctionBytecode;
use apica_common::bytecodes::types::ApicaTypeBytecode;

#[derive(Clone)]
pub struct FunctionParameterInfo {
    name: Option<String>,
    param_type: ApicaTypeBytecode,
}

impl FunctionParameterInfo {
    pub fn new(name: Option<String>, param_type: ApicaTypeBytecode) -> FunctionParameterInfo {
        FunctionParameterInfo { name, param_type }
    }
    
    pub fn name(&self) -> Option<&String> {
        self.name.as_ref()
    }
    
    pub fn param_type(&self) -> &ApicaTypeBytecode {
        &self.param_type
    }
}

#[derive(Clone)]
pub struct FunctionInfo {
    bytecode: ApicaBuiltinFunctionBytecode,
    return_type: ApicaTypeBytecode,
    parameters: Vec<FunctionParameterInfo>,
    expected_parameters: usize,
}

impl FunctionInfo {
    pub fn new(bytecode: ApicaBuiltinFunctionBytecode, return_type: ApicaTypeBytecode, parameters: Vec<FunctionParameterInfo>, expected_parameters: usize) -> FunctionInfo {
        FunctionInfo { bytecode, return_type, parameters, expected_parameters }
    }
    
    pub fn bytecode(&self) -> &ApicaBuiltinFunctionBytecode {
        &self.bytecode
    }
    
    pub fn return_type(&self) -> &ApicaTypeBytecode {
        &self.return_type
    }
    
    pub fn parameters(&self) -> &Vec<FunctionParameterInfo> {
        &self.parameters
    }
    
    pub fn expected_parameters(&self) -> usize {
        self.expected_parameters
    }
}