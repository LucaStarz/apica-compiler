use std::collections::HashMap;
use std::env::args_os;
use apica_common::bytecodes::builtin_function::ApicaBuiltinFunctionBytecode;
use apica_common::bytecodes::specification::ApicaSpecificationBytecode;
use apica_common::bytecodes::types::ApicaTypeBytecode;
use apica_common::values::u32::ValueU32;
use apica_common::values::value::Value;
use crate::utils::diag::DiagnosticBag;
use crate::utils::options::ApicOptions;
use crate::utils::source::SourceText;
use crate::utils::token::TokenKind;

pub struct CompilerContext {
    pub source: SourceText,
    pub diagnostic_bag: DiagnosticBag,
    pub options: ApicOptions,
    pub keywords: HashMap<String, TokenKind>,
    pub specifications: HashMap<String, ApicaSpecificationBytecode>,
    pub functions: HashMap<String, ApicaBuiltinFunctionBytecode>,
    pub types: HashMap<String, ApicaTypeBytecode>,
    pub constants: HashMap<String, Value>,
}

impl CompilerContext {
    pub fn new() -> CompilerContext {
        CompilerContext {
            source: SourceText::empty(),
            diagnostic_bag: DiagnosticBag::new(),
            options: ApicOptions::new(args_os().collect()),
            keywords: CompilerContext::keywords(),
            specifications: CompilerContext::specifications(),
            functions: CompilerContext::functions(),
            types: CompilerContext::types(),
            constants: CompilerContext::constants(),
        }
    }
    
    pub fn push_source(&mut self, source: String) {
        self.source = SourceText::new(source);
    }

    fn keywords() -> HashMap<String, TokenKind> {
        HashMap::from([
            ("var".into(), TokenKind::Var),
            ("const".into(), TokenKind::Const),
            ("func".into(), TokenKind::Func),
            ("lambda".into(), TokenKind::Lambda),

            ("if".into(), TokenKind::If),
            ("else".into(), TokenKind::Else),

            ("while".into(), TokenKind::While),
            ("for".into(), TokenKind::For),

            ("break".into(), TokenKind::Break),
            ("continue".into(), TokenKind::Continue),
            ("return".into(), TokenKind::Return),

            ("true".into(), TokenKind::True),
            ("false".into(), TokenKind::False),
            ("null".into(), TokenKind::Null),

            ("entry".into(), TokenKind::Entrypoint),
            ("specs".into(), TokenKind::Specifications),

            ("global".into(), TokenKind::Global),

            ("as".into(), TokenKind::As),
            ("typeof".into(), TokenKind::Typeof),
        ])
    }

    fn specifications() -> HashMap<String, ApicaSpecificationBytecode> {
        HashMap::from([
            ("title".into(), ApicaSpecificationBytecode::Title),
            ("id".into(), ApicaSpecificationBytecode::Id),
            ("logger".into(), ApicaSpecificationBytecode::LoggerActivation),
            ("width".into(), ApicaSpecificationBytecode::WindowWidth),
            ("height".into(), ApicaSpecificationBytecode::WindowHeight),
            ("version".into(), ApicaSpecificationBytecode::Version),
        ])
    }

    fn functions() -> HashMap<String, ApicaBuiltinFunctionBytecode> {
        HashMap::from([
            ("Quit".into(), ApicaBuiltinFunctionBytecode::QuitApp),
            ("LoadApp".into(), ApicaBuiltinFunctionBytecode::LoadApp),

            ("LogInfo".into(), ApicaBuiltinFunctionBytecode::LogInfo),
            ("LognInfo".into(), ApicaBuiltinFunctionBytecode::LognInfo),
            ("LogSuccess".into(), ApicaBuiltinFunctionBytecode::LogSuccess),
            ("LognSuccess".into(), ApicaBuiltinFunctionBytecode::LognSuccess),
            ("LogWarning".into(), ApicaBuiltinFunctionBytecode::LogWarning),
            ("LognWarning".into(), ApicaBuiltinFunctionBytecode::LognWarning),
            ("LogError".into(), ApicaBuiltinFunctionBytecode::LogError),
            ("LognError".into(), ApicaBuiltinFunctionBytecode::LognError),

            ("SetTitle".into(), ApicaBuiltinFunctionBytecode::SetTitle),
            ("SetResizable".into(), ApicaBuiltinFunctionBytecode::SetResizable),

            ("IsKeyReleased".into(), ApicaBuiltinFunctionBytecode::IsKeyReleased),
            ("IsKeyJustPressed".into(), ApicaBuiltinFunctionBytecode::IsKeyJustPressed),
            ("IsKeyPressed".into(), ApicaBuiltinFunctionBytecode::IsKeyPressed),
            ("IsKeyJustReleased".into(), ApicaBuiltinFunctionBytecode::IsKeyJustReleased),

            ("LoadSpritesheet2D".into(), ApicaBuiltinFunctionBytecode::LoadSpritesheet2D),
            ("UnloadSpritesheet2D".into(), ApicaBuiltinFunctionBytecode::UnloadSpritesheet2D),
            ("DrawSprite2DAt".into(), ApicaBuiltinFunctionBytecode::DrawSprite2DAt),
        ])
    }

    fn types() -> HashMap<String, ApicaTypeBytecode> {
        HashMap::from([
            ("any".into(), ApicaTypeBytecode::Any),

            ("i8".into(), ApicaTypeBytecode::I8),
            ("i16".into(), ApicaTypeBytecode::I16),
            ("i32".into(), ApicaTypeBytecode::I32),
            ("i64".into(), ApicaTypeBytecode::I64),
            ("u8".into(), ApicaTypeBytecode::U8),
            ("u16".into(), ApicaTypeBytecode::U16),
            ("u32".into(), ApicaTypeBytecode::U32),
            ("u64".into(), ApicaTypeBytecode::U64),

            ("f32".into(), ApicaTypeBytecode::F32),
            ("f64".into(), ApicaTypeBytecode::F64),

            ("bool".into(), ApicaTypeBytecode::Bool),

            ("char".into(), ApicaTypeBytecode::Char),
            ("string".into(), ApicaTypeBytecode::String),

            ("error".into(), ApicaTypeBytecode::Error),
            ("type".into(), ApicaTypeBytecode::Type),
        ])
    }
    
    fn constants() -> HashMap<String, Value> {
        HashMap::from([
            ("KEY_Q".into(), Value::U32(ValueU32::with_value(16))),
            ("KEY_W".into(), Value::U32(ValueU32::with_value(17))),
            ("KEY_E".into(), Value::U32(ValueU32::with_value(18))),
            ("KEY_R".into(), Value::U32(ValueU32::with_value(19))),
            ("KEY_T".into(), Value::U32(ValueU32::with_value(20))),
            ("KEY_Y".into(), Value::U32(ValueU32::with_value(21))),
            ("KEY_U".into(), Value::U32(ValueU32::with_value(22))),
            ("KEY_I".into(), Value::U32(ValueU32::with_value(23))),
            ("KEY_O".into(), Value::U32(ValueU32::with_value(24))),
            ("KEY_P".into(), Value::U32(ValueU32::with_value(25))),

            ("KEY_A".into(), Value::U32(ValueU32::with_value(30))),
            ("KEY_S".into(), Value::U32(ValueU32::with_value(31))),
            ("KEY_D".into(), Value::U32(ValueU32::with_value(32))),
            ("KEY_F".into(), Value::U32(ValueU32::with_value(33))),
            ("KEY_G".into(), Value::U32(ValueU32::with_value(34))),
            ("KEY_H".into(), Value::U32(ValueU32::with_value(35))),
            ("KEY_J".into(), Value::U32(ValueU32::with_value(36))),
            ("KEY_K".into(), Value::U32(ValueU32::with_value(37))),
            ("KEY_L".into(), Value::U32(ValueU32::with_value(38))),

            ("KEY_Z".into(), Value::U32(ValueU32::with_value(44))),
            ("KEY_X".into(), Value::U32(ValueU32::with_value(45))),
            ("KEY_C".into(), Value::U32(ValueU32::with_value(46))),
            ("KEY_V".into(), Value::U32(ValueU32::with_value(47))),
            ("KEY_B".into(), Value::U32(ValueU32::with_value(48))),
            ("KEY_N".into(), Value::U32(ValueU32::with_value(49))),
            ("KEY_M".into(), Value::U32(ValueU32::with_value(50))),
        ])
    }
}