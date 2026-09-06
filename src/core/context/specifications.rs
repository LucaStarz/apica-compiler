use std::collections::HashMap;
use apica_common::bytecodes::specification::ApicaSpecificationBytecode;

pub fn specifications() -> HashMap<&'static str, ApicaSpecificationBytecode> {
    HashMap::from([
        ("title", ApicaSpecificationBytecode::Title),
        ("id", ApicaSpecificationBytecode::Id),
        ("logger", ApicaSpecificationBytecode::LoggerActivation),
        ("width", ApicaSpecificationBytecode::WindowWidth),
        ("height", ApicaSpecificationBytecode::WindowHeight),
        ("version", ApicaSpecificationBytecode::Version),
    ])
}