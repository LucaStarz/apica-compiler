use std::collections::HashMap;
use std::env::args_os;
use apica_common::bytecodes::builtin_function::ApicaBuiltinFunctionBytecode;
use apica_common::bytecodes::specification::ApicaSpecificationBytecode;
use apica_common::bytecodes::types::ApicaTypeBytecode;
use apica_common::values::u32::ValueU32;
use apica_common::values::value::Value;
use crate::utils::diag::DiagnosticBag;
use crate::utils::info::function_info::{FunctionInfo, FunctionParameterInfo};
use crate::utils::options::ApicOptions;
use crate::utils::source::SourceText;
use crate::utils::token::TokenKind;

pub struct CompilerContext {
    pub source: SourceText,
    pub diagnostic_bag: DiagnosticBag,
    pub options: ApicOptions,
    pub keywords: HashMap<String, TokenKind>,
    pub specifications: HashMap<String, ApicaSpecificationBytecode>,
    pub functions: HashMap<String, FunctionInfo>,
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
            (String::from("var"), TokenKind::Var),
            (String::from("const"), TokenKind::Const),
            (String::from("func"), TokenKind::Func),
            (String::from("lambda"), TokenKind::Lambda),

            (String::from("if"), TokenKind::If),
            (String::from("else"), TokenKind::Else),

            (String::from("while"), TokenKind::While),
            (String::from("for"), TokenKind::For),

            (String::from("break"), TokenKind::Break),
            (String::from("continue"), TokenKind::Continue),
            (String::from("return"), TokenKind::Return),

            (String::from("true"), TokenKind::True),
            (String::from("false"), TokenKind::False),
            (String::from("null"), TokenKind::Null),

            (String::from("entry"), TokenKind::Entrypoint),
            (String::from("specs"), TokenKind::Specifications),

            (String::from("global"), TokenKind::Global),

            (String::from("as"), TokenKind::As),
            (String::from("typeof"), TokenKind::Typeof),
        ])
    }

    fn specifications() -> HashMap<String, ApicaSpecificationBytecode> {
        HashMap::from([
            (String::from("title"), ApicaSpecificationBytecode::Title),
            (String::from("id"), ApicaSpecificationBytecode::Id),
            (String::from("logger"), ApicaSpecificationBytecode::LoggerActivation),
            (String::from("width"), ApicaSpecificationBytecode::WindowWidth),
            (String::from("height"), ApicaSpecificationBytecode::WindowHeight),
            (String::from("version"), ApicaSpecificationBytecode::Version),
        ])
    }

    fn functions() -> HashMap<String, FunctionInfo> {
        HashMap::from([
            (String::from("Quit"), FunctionInfo::new(
                ApicaBuiltinFunctionBytecode::QuitApp,
                ApicaTypeBytecode::Null,
                vec![],
                0
            )),

            (String::from("LoadApp"), FunctionInfo::new(
                ApicaBuiltinFunctionBytecode::LoadApp,
                ApicaTypeBytecode::Null,
                vec![
                    FunctionParameterInfo::new(
                        Some(String::from("name")),
                        ApicaTypeBytecode::String,
                    ),
                ],
                1
            )),

            (String::from("LogInfo"), FunctionInfo::new(
                ApicaBuiltinFunctionBytecode::LogInfo,
                ApicaTypeBytecode::Null,
                vec![
                    FunctionParameterInfo::new(
                        None,
                        ApicaTypeBytecode::Any,
                    ),
                ],
                0
            )),

            (String::from("LognInfo"), FunctionInfo::new(
                ApicaBuiltinFunctionBytecode::LognInfo,
                ApicaTypeBytecode::Null,
                vec![
                    FunctionParameterInfo::new(
                        None,
                        ApicaTypeBytecode::Any,
                    ),
                ],
                0
            )),

            (String::from("LogSuccess"), FunctionInfo::new(
                ApicaBuiltinFunctionBytecode::LogSuccess,
                ApicaTypeBytecode::Null,
                vec![
                    FunctionParameterInfo::new(
                        None,
                        ApicaTypeBytecode::Any,
                    ),
                ],
                0
            )),

            (String::from("LognSuccess"), FunctionInfo::new(
                ApicaBuiltinFunctionBytecode::LognSuccess,
                ApicaTypeBytecode::Null,
                vec![
                    FunctionParameterInfo::new(
                        None,
                        ApicaTypeBytecode::Any,
                    ),
                ],
                0
            )),

            (String::from("LogWarning"), FunctionInfo::new(
                ApicaBuiltinFunctionBytecode::LogWarning,
                ApicaTypeBytecode::Null,
                vec![
                    FunctionParameterInfo::new(
                        None,
                        ApicaTypeBytecode::Any,
                    ),
                ],
                0
            )),

            (String::from("LognWarning"), FunctionInfo::new(
                ApicaBuiltinFunctionBytecode::LognWarning,
                ApicaTypeBytecode::Null,
                vec![
                    FunctionParameterInfo::new(
                        None,
                        ApicaTypeBytecode::Any,
                    ),
                ],
                0
            )),

            (String::from("LogError"), FunctionInfo::new(
                ApicaBuiltinFunctionBytecode::LogError,
                ApicaTypeBytecode::Null,
                vec![
                    FunctionParameterInfo::new(
                        None,
                        ApicaTypeBytecode::Any,
                    ),
                ],
                0
            )),

            (String::from("LognError"), FunctionInfo::new(
                ApicaBuiltinFunctionBytecode::LognError,
                ApicaTypeBytecode::Null,
                vec![
                    FunctionParameterInfo::new(
                        None,
                        ApicaTypeBytecode::Any,
                    ),
                ],
                0
            )),

            (String::from("SetTitle"), FunctionInfo::new(
                ApicaBuiltinFunctionBytecode::SetTitle,
                ApicaTypeBytecode::Null,
                vec![
                    FunctionParameterInfo::new(
                        Some(String::from("title")),
                        ApicaTypeBytecode::String,
                    ),
                ],
                1
            )),

            (String::from("SetResizable"), FunctionInfo::new(
                ApicaBuiltinFunctionBytecode::SetResizable,
                ApicaTypeBytecode::Null,
                vec![
                    FunctionParameterInfo::new(
                        Some(String::from("resizable")),
                        ApicaTypeBytecode::Bool,
                    ),
                ],
                1
            )),

            (String::from("IsKeyReleased"), FunctionInfo::new(
                ApicaBuiltinFunctionBytecode::IsKeyReleased,
                ApicaTypeBytecode::Bool,
                vec![
                    FunctionParameterInfo::new(
                        Some(String::from("key_code")),
                        ApicaTypeBytecode::U32,
                    ),
                ],
                1
            )),

            (String::from("IsKeyJustPressed"), FunctionInfo::new(
                ApicaBuiltinFunctionBytecode::IsKeyJustPressed,
                ApicaTypeBytecode::Bool,
                vec![
                    FunctionParameterInfo::new(
                        Some(String::from("key_code")),
                        ApicaTypeBytecode::U32,
                    ),
                ],
                1
            )),

            (String::from("IsKeyPressed"), FunctionInfo::new(
                ApicaBuiltinFunctionBytecode::IsKeyPressed,
                ApicaTypeBytecode::Bool,
                vec![
                    FunctionParameterInfo::new(
                        Some(String::from("key_code")),
                        ApicaTypeBytecode::U32,
                    ),
                ],
                1
            )),

            (String::from("IsKeyJustReleased"), FunctionInfo::new(
                ApicaBuiltinFunctionBytecode::IsKeyJustReleased,
                ApicaTypeBytecode::Bool,
                vec![
                    FunctionParameterInfo::new(
                        Some(String::from("key_code")),
                        ApicaTypeBytecode::U32,
                    ),
                ],
                1
            )),

            (String::from("LoadSpritesheet2D"), FunctionInfo::new(
                ApicaBuiltinFunctionBytecode::LoadSpritesheet2D,
                ApicaTypeBytecode::Null,
                vec![
                    FunctionParameterInfo::new(
                        Some(String::from("spritesheet")),
                        ApicaTypeBytecode::String,
                    ),
                    FunctionParameterInfo::new(
                        Some(String::from("path")),
                        ApicaTypeBytecode::String,
                    ),
                    FunctionParameterInfo::new(
                        Some(String::from("sprite_width")),
                        ApicaTypeBytecode::U32,
                    ),
                    FunctionParameterInfo::new(
                        Some(String::from("sprite_height")),
                        ApicaTypeBytecode::U32,
                    ),
                    FunctionParameterInfo::new(
                        Some(String::from("is_linear")),
                        ApicaTypeBytecode::Bool,
                    ),
                ],
                5
            )),

            (String::from("UnloadSpritesheet2D"), FunctionInfo::new(
                ApicaBuiltinFunctionBytecode::UnloadSpritesheet2D,
                ApicaTypeBytecode::Null,
                vec![
                    FunctionParameterInfo::new(
                        Some(String::from("spritesheet")),
                        ApicaTypeBytecode::String,
                    ),
                ],
                1
            )),

            (String::from("DrawSprite2DAt"), FunctionInfo::new(
                ApicaBuiltinFunctionBytecode::DrawSprite2DAt,
                ApicaTypeBytecode::Null,
                vec![
                    FunctionParameterInfo::new(
                        Some(String::from("spritesheet")),
                        ApicaTypeBytecode::String,
                    ),
                    FunctionParameterInfo::new(
                        Some(String::from("frame")),
                        ApicaTypeBytecode::U32,
                    ),
                    FunctionParameterInfo::new(
                        Some(String::from("x")),
                        ApicaTypeBytecode::F32,
                    ),
                    FunctionParameterInfo::new(
                        Some(String::from("y")),
                        ApicaTypeBytecode::U32,
                    ),
                ],
                4
            )),

            (String::from("GetDeltaTime"), FunctionInfo::new(
                ApicaBuiltinFunctionBytecode::GetDeltaTime,
                ApicaTypeBytecode::F64,
                vec![],
                0
            )),

            (String::from("GetSpritesheet2DColumns"), FunctionInfo::new(
                ApicaBuiltinFunctionBytecode::GetSpritesheet2DColumns,
                ApicaTypeBytecode::U32,
                vec![
                    FunctionParameterInfo::new(
                        Some(String::from("spritesheet")),
                        ApicaTypeBytecode::String
                    ),
                ],
                1
            )),

            (String::from("GetSpritesheet2DRows"), FunctionInfo::new(
                ApicaBuiltinFunctionBytecode::GetSpritesheet2DRows,
                ApicaTypeBytecode::U32,
                vec![
                    FunctionParameterInfo::new(
                        Some(String::from("spritesheet")),
                        ApicaTypeBytecode::String
                    ),
                ],
                1
            )),

            (String::from("GetSpritesheet2DFrames"), FunctionInfo::new(
                ApicaBuiltinFunctionBytecode::GetSpritesheet2DFrames,
                ApicaTypeBytecode::U32,
                vec![
                    FunctionParameterInfo::new(
                        Some(String::from("spritesheet")),
                        ApicaTypeBytecode::String
                    ),
                ],
                1
            )),
        ])
    }

    fn types() -> HashMap<String, ApicaTypeBytecode> {
        HashMap::from([
            (String::from("any"), ApicaTypeBytecode::Any),

            (String::from("i8"), ApicaTypeBytecode::I8),
            (String::from("i16"), ApicaTypeBytecode::I16),
            (String::from("i32"), ApicaTypeBytecode::I32),
            (String::from("i64"), ApicaTypeBytecode::I64),
            (String::from("u8"), ApicaTypeBytecode::U8),
            (String::from("u16"), ApicaTypeBytecode::U16),
            (String::from("u32"), ApicaTypeBytecode::U32),
            (String::from("u64"), ApicaTypeBytecode::U64),

            (String::from("f32"), ApicaTypeBytecode::F32),
            (String::from("f64"), ApicaTypeBytecode::F64),

            (String::from("bool"), ApicaTypeBytecode::Bool),

            (String::from("char"), ApicaTypeBytecode::Char),
            (String::from("string"), ApicaTypeBytecode::String),

            (String::from("error"), ApicaTypeBytecode::Error),
            (String::from("type"), ApicaTypeBytecode::Type),
        ])
    }
    
    fn constants() -> HashMap<String, Value> {
        HashMap::from([
            (String::from("KEY_Q"), Value::U32(ValueU32::with_value(16))),
            (String::from("KEY_W"), Value::U32(ValueU32::with_value(17))),
            (String::from("KEY_E"), Value::U32(ValueU32::with_value(18))),
            (String::from("KEY_R"), Value::U32(ValueU32::with_value(19))),
            (String::from("KEY_T"), Value::U32(ValueU32::with_value(20))),
            (String::from("KEY_Y"), Value::U32(ValueU32::with_value(21))),
            (String::from("KEY_U"), Value::U32(ValueU32::with_value(22))),
            (String::from("KEY_I"), Value::U32(ValueU32::with_value(23))),
            (String::from("KEY_O"), Value::U32(ValueU32::with_value(24))),
            (String::from("KEY_P"), Value::U32(ValueU32::with_value(25))),

            (String::from("KEY_A"), Value::U32(ValueU32::with_value(30))),
            (String::from("KEY_S"), Value::U32(ValueU32::with_value(31))),
            (String::from("KEY_D"), Value::U32(ValueU32::with_value(32))),
            (String::from("KEY_F"), Value::U32(ValueU32::with_value(33))),
            (String::from("KEY_G"), Value::U32(ValueU32::with_value(34))),
            (String::from("KEY_H"), Value::U32(ValueU32::with_value(35))),
            (String::from("KEY_J"), Value::U32(ValueU32::with_value(36))),
            (String::from("KEY_K"), Value::U32(ValueU32::with_value(37))),
            (String::from("KEY_L"), Value::U32(ValueU32::with_value(38))),

            (String::from("KEY_Z"), Value::U32(ValueU32::with_value(44))),
            (String::from("KEY_X"), Value::U32(ValueU32::with_value(45))),
            (String::from("KEY_C"), Value::U32(ValueU32::with_value(46))),
            (String::from("KEY_V"), Value::U32(ValueU32::with_value(47))),
            (String::from("KEY_B"), Value::U32(ValueU32::with_value(48))),
            (String::from("KEY_N"), Value::U32(ValueU32::with_value(49))),
            (String::from("KEY_M"), Value::U32(ValueU32::with_value(50))),
        ])
    }
}