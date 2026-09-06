use std::collections::HashMap;
use apica_common::bytecodes::builtin_function::ApicaBuiltinFunctionBytecode;
use apica_common::bytecodes::types::ApicaTypeBytecode;
use crate::utils::info::function_info::{FunctionInfo, FunctionParameterInfo};

pub fn functions() -> HashMap<&'static str, FunctionInfo> {
    HashMap::from([
        ("Quit", FunctionInfo::new(
            ApicaBuiltinFunctionBytecode::QuitApp,
            ApicaTypeBytecode::Null,
            vec![],
            0
        )),

        ("LoadApp", FunctionInfo::new(
            ApicaBuiltinFunctionBytecode::LoadApp,
            ApicaTypeBytecode::Null,
            vec![
                FunctionParameterInfo::new(
                    Some("name"),
                    ApicaTypeBytecode::String,
                ),
            ],
            1
        )),

        ("LogInfo", FunctionInfo::new(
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

        ("LognInfo", FunctionInfo::new(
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

        ("LogSuccess", FunctionInfo::new(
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

        ("LognSuccess", FunctionInfo::new(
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

        ("LogWarning", FunctionInfo::new(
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

        ("LognWarning", FunctionInfo::new(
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

        ("LogError", FunctionInfo::new(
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

        ("LognError", FunctionInfo::new(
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

        ("SetTitle", FunctionInfo::new(
            ApicaBuiltinFunctionBytecode::SetTitle,
            ApicaTypeBytecode::Null,
            vec![
                FunctionParameterInfo::new(
                    Some("title"),
                    ApicaTypeBytecode::String,
                ),
            ],
            1
        )),

        ("SetResizable", FunctionInfo::new(
            ApicaBuiltinFunctionBytecode::SetResizable,
            ApicaTypeBytecode::Null,
            vec![
                FunctionParameterInfo::new(
                    Some("resizable"),
                    ApicaTypeBytecode::Bool,
                ),
            ],
            1
        )),

        ("IsKeyReleased", FunctionInfo::new(
            ApicaBuiltinFunctionBytecode::IsKeyReleased,
            ApicaTypeBytecode::Bool,
            vec![
                FunctionParameterInfo::new(
                    Some("key_code"),
                    ApicaTypeBytecode::U32,
                ),
            ],
            1
        )),

        ("IsKeyJustPressed", FunctionInfo::new(
            ApicaBuiltinFunctionBytecode::IsKeyJustPressed,
            ApicaTypeBytecode::Bool,
            vec![
                FunctionParameterInfo::new(
                    Some("key_code"),
                    ApicaTypeBytecode::U32,
                ),
            ],
            1
        )),

        ("IsKeyPressed", FunctionInfo::new(
            ApicaBuiltinFunctionBytecode::IsKeyPressed,
            ApicaTypeBytecode::Bool,
            vec![
                FunctionParameterInfo::new(
                    Some("key_code"),
                    ApicaTypeBytecode::U32,
                ),
            ],
            1
        )),

        ("IsKeyJustReleased", FunctionInfo::new(
            ApicaBuiltinFunctionBytecode::IsKeyJustReleased,
            ApicaTypeBytecode::Bool,
            vec![
                FunctionParameterInfo::new(
                    Some("key_code"),
                    ApicaTypeBytecode::U32,
                ),
            ],
            1
        )),

        ("LoadSpritesheet2D", FunctionInfo::new(
            ApicaBuiltinFunctionBytecode::LoadSpritesheet2D,
            ApicaTypeBytecode::Null,
            vec![
                FunctionParameterInfo::new(
                    Some("spritesheet"),
                    ApicaTypeBytecode::String,
                ),
                FunctionParameterInfo::new(
                    Some("path"),
                    ApicaTypeBytecode::String,
                ),
                FunctionParameterInfo::new(
                    Some("sprite_width"),
                    ApicaTypeBytecode::U32,
                ),
                FunctionParameterInfo::new(
                    Some("sprite_height"),
                    ApicaTypeBytecode::U32,
                ),
                FunctionParameterInfo::new(
                    Some("is_linear"),
                    ApicaTypeBytecode::Bool,
                ),
            ],
            5
        )),

        ("UnloadSpritesheet2D", FunctionInfo::new(
            ApicaBuiltinFunctionBytecode::UnloadSpritesheet2D,
            ApicaTypeBytecode::Null,
            vec![
                FunctionParameterInfo::new(
                    Some("spritesheet"),
                    ApicaTypeBytecode::String,
                ),
            ],
            1
        )),

        ("DrawSprite2DAt", FunctionInfo::new(
            ApicaBuiltinFunctionBytecode::DrawSprite2DAt,
            ApicaTypeBytecode::Null,
            vec![
                FunctionParameterInfo::new(
                    Some("spritesheet"),
                    ApicaTypeBytecode::String,
                ),
                FunctionParameterInfo::new(
                    Some("frame"),
                    ApicaTypeBytecode::U32,
                ),
                FunctionParameterInfo::new(
                    Some("x"),
                    ApicaTypeBytecode::F32,
                ),
                FunctionParameterInfo::new(
                    Some("y"),
                    ApicaTypeBytecode::U32,
                ),
            ],
            4
        )),

        ("GetDeltaTime", FunctionInfo::new(
            ApicaBuiltinFunctionBytecode::GetDeltaTime,
            ApicaTypeBytecode::F64,
            vec![],
            0
        )),

        ("GetSpritesheet2DColumns", FunctionInfo::new(
            ApicaBuiltinFunctionBytecode::GetSpritesheet2DColumns,
            ApicaTypeBytecode::U32,
            vec![
                FunctionParameterInfo::new(
                    Some("spritesheet"),
                    ApicaTypeBytecode::String
                ),
            ],
            1
        )),

        ("GetSpritesheet2DRows", FunctionInfo::new(
            ApicaBuiltinFunctionBytecode::GetSpritesheet2DRows,
            ApicaTypeBytecode::U32,
            vec![
                FunctionParameterInfo::new(
                    Some("spritesheet"),
                    ApicaTypeBytecode::String
                ),
            ],
            1
        )),

        ("GetSpritesheet2DFrames", FunctionInfo::new(
            ApicaBuiltinFunctionBytecode::GetSpritesheet2DFrames,
            ApicaTypeBytecode::U32,
            vec![
                FunctionParameterInfo::new(
                    Some("spritesheet"),
                    ApicaTypeBytecode::String
                ),
            ],
            1
        )),

        ("SetClearColor", FunctionInfo::new(
            ApicaBuiltinFunctionBytecode::SetClearColor,
            ApicaTypeBytecode::Null,
            vec![
                FunctionParameterInfo::new(
                    Some("r"),
                    ApicaTypeBytecode::F64,
                ),
                FunctionParameterInfo::new(
                    Some("g"),
                    ApicaTypeBytecode::F64,
                ),
                FunctionParameterInfo::new(
                    Some("b"),
                    ApicaTypeBytecode::F64,
                )
            ],
            3
        )),

        ("SetWindowSize", FunctionInfo::new(
            ApicaBuiltinFunctionBytecode::SetWindowSize,
            ApicaTypeBytecode::Null,
            vec![
                FunctionParameterInfo::new(
                    Some("width"),
                    ApicaTypeBytecode::U32,
                ),
                FunctionParameterInfo::new(
                    Some("height"),
                    ApicaTypeBytecode::U32,
                )
            ],
            2
        )),

        ("SetSystemLanguage", FunctionInfo::new(
            ApicaBuiltinFunctionBytecode::SetSystemLanguage,
            ApicaTypeBytecode::Null,
            vec![
                FunctionParameterInfo::new(
                    Some("language"),
                    ApicaTypeBytecode::String
                ),
            ],
            1
        )),
        
        ("GetSystemLanguage", FunctionInfo::new(
            ApicaBuiltinFunctionBytecode::GetSystemLanguage,
            ApicaTypeBytecode::String,
            vec![],
            0
        )),
        
        ("GetFormattedDateTime", FunctionInfo::new(
            ApicaBuiltinFunctionBytecode::GetFormattedDateTime,
            ApicaTypeBytecode::String,
            vec![
                FunctionParameterInfo::new(
                    Some("format"),
                    ApicaTypeBytecode::String,
                ),
                FunctionParameterInfo::new(
                    Some("timestamp"),
                    ApicaTypeBytecode::I64,
                ),
            ],
            2
        )),

        ("GetActualFormattedDateTime", FunctionInfo::new(
            ApicaBuiltinFunctionBytecode::GetActualFormattedDateTime,
            ApicaTypeBytecode::String,
            vec![
                FunctionParameterInfo::new(
                    Some("format"),
                    ApicaTypeBytecode::String,
                ),
            ],
            1
        )),

        ("LoadFont", FunctionInfo::new(
            ApicaBuiltinFunctionBytecode::LoadFont,
            ApicaTypeBytecode::Null,
            vec![
                FunctionParameterInfo::new(
                    Some("font"),
                    ApicaTypeBytecode::String,
                ),
                FunctionParameterInfo::new(
                    Some("path"),
                    ApicaTypeBytecode::String,
                ),
            ],
            2
        )),

        ("UnloadFont", FunctionInfo::new(
            ApicaBuiltinFunctionBytecode::UnloadFont,
            ApicaTypeBytecode::Null,
            vec![
                FunctionParameterInfo::new(
                    Some("font"),
                    ApicaTypeBytecode::String,
                ),
            ],
            1
        )),

        ("DisplayTextAt", FunctionInfo::new(
            ApicaBuiltinFunctionBytecode::DisplayTextAt,
            ApicaTypeBytecode::Null,
            vec![
                FunctionParameterInfo::new(
                    Some("font"),
                    ApicaTypeBytecode::String,
                ),
                FunctionParameterInfo::new(
                    Some("text"),
                    ApicaTypeBytecode::String,
                ),
                FunctionParameterInfo::new(
                    Some("size"),
                    ApicaTypeBytecode::F32,
                ),
                FunctionParameterInfo::new(
                    Some("x"),
                    ApicaTypeBytecode::F32,
                ),
                FunctionParameterInfo::new(
                    Some("y"),
                    ApicaTypeBytecode::F32,
                ),
            ],
            5
        )),

        ("GetActualMilliTimestamp", FunctionInfo::new(
            ApicaBuiltinFunctionBytecode::GetActualMilliTimestamp,
            ApicaTypeBytecode::I64,
            vec![],
            0
        )),
    ])
}