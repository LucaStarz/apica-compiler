use apica_common::bytecodes::{BuiltinFunctionBytecode, TypeBytecode};
use apica_common::values::TypeValue;

#[derive(Debug, Clone, Copy)]
pub struct BuiltinParamInfo {
    pub name: &'static str,
    pub param_type: TypeBytecode,
    pub is_nullable: bool,
    pub is_variadic: bool,
    /// Enumeration whose values the parameter takes (`APICA::Key` for the keys).
    pub enum_name: Option<&'static str>,
}

impl BuiltinParamInfo {
    /// Type of the arguments the parameter accepts.
    pub fn type_value(&self) -> TypeValue {
        match self.enum_name {
            Some(name) => TypeValue::enumeration(name, self.is_nullable),
            None => TypeValue::new(self.param_type, self.is_nullable),
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct BuiltinFunctionInfo {
    pub bytecode: BuiltinFunctionBytecode,
    pub return_type: TypeBytecode,
    pub is_nullable: bool,
    pub params: &'static [BuiltinParamInfo],
}

const P_PATH: &[BuiltinParamInfo] = &[BuiltinParamInfo {
    name: "path",
    param_type: TypeBytecode::String,
    is_nullable: false,
    is_variadic: false,
    enum_name: None,
}];
const P_VAR_ANY: &[BuiltinParamInfo] = &[BuiltinParamInfo {
    name: "args",
    param_type: TypeBytecode::Any,
    is_nullable: true,
    is_variadic: true,
    enum_name: None,
}];
const P_TITLE: &[BuiltinParamInfo] = &[BuiltinParamInfo {
    name: "title",
    param_type: TypeBytecode::String,
    is_nullable: false,
    is_variadic: false,
    enum_name: None,
}];
const P_RESIZABLE: &[BuiltinParamInfo] = &[BuiltinParamInfo {
    name: "resizable",
    param_type: TypeBytecode::Bool,
    is_nullable: false,
    is_variadic: false,
    enum_name: None,
}];
const P_RGB: &[BuiltinParamInfo] = &[
    BuiltinParamInfo { name: "r", param_type: TypeBytecode::UnsignedInt, is_nullable: false, is_variadic: false, enum_name: None },
    BuiltinParamInfo { name: "g", param_type: TypeBytecode::UnsignedInt, is_nullable: false, is_variadic: false, enum_name: None },
    BuiltinParamInfo { name: "b", param_type: TypeBytecode::UnsignedInt, is_nullable: false, is_variadic: false, enum_name: None },
];
const P_SIZE: &[BuiltinParamInfo] = &[
    BuiltinParamInfo { name: "width", param_type: TypeBytecode::UnsignedInt, is_nullable: false, is_variadic: false, enum_name: None },
    BuiltinParamInfo { name: "height", param_type: TypeBytecode::UnsignedInt, is_nullable: false, is_variadic: false, enum_name: None },
];
const P_KEY: &[BuiltinParamInfo] = &[BuiltinParamInfo {
    name: "key",
    param_type: TypeBytecode::UnsignedInt,
    is_nullable: false,
    is_variadic: false,
    enum_name: Some(crate::core::analyzer::KEY_ENUM_NAME),
}];
const P_LOAD_SHEET: &[BuiltinParamInfo] = &[
    BuiltinParamInfo { name: "path", param_type: TypeBytecode::String, is_nullable: false, is_variadic: false, enum_name: None },
    BuiltinParamInfo { name: "columns", param_type: TypeBytecode::UnsignedInt, is_nullable: false, is_variadic: false, enum_name: None },
    BuiltinParamInfo { name: "rows", param_type: TypeBytecode::UnsignedInt, is_nullable: false, is_variadic: false, enum_name: None },
];
const P_SHEET: &[BuiltinParamInfo] = &[BuiltinParamInfo {
    name: "spritesheet",
    param_type: TypeBytecode::UnsignedInt,
    is_nullable: false,
    is_variadic: false,
    enum_name: None,
}];
const P_DRAW_SPRITE: &[BuiltinParamInfo] = &[
    BuiltinParamInfo { name: "spritesheet", param_type: TypeBytecode::UnsignedInt, is_nullable: false, is_variadic: false, enum_name: None },
    BuiltinParamInfo { name: "frame", param_type: TypeBytecode::UnsignedInt, is_nullable: false, is_variadic: false, enum_name: None },
    BuiltinParamInfo { name: "x", param_type: TypeBytecode::Float, is_nullable: false, is_variadic: false, enum_name: None },
    BuiltinParamInfo { name: "y", param_type: TypeBytecode::Float, is_nullable: false, is_variadic: false, enum_name: None },
];
const P_LANG: &[BuiltinParamInfo] = &[BuiltinParamInfo {
    name: "language",
    param_type: TypeBytecode::String,
    is_nullable: false,
    is_variadic: false,
    enum_name: None,
}];
const P_FMT_DT: &[BuiltinParamInfo] = &[
    BuiltinParamInfo { name: "timestamp", param_type: TypeBytecode::UnsignedInt, is_nullable: false, is_variadic: false, enum_name: None },
    BuiltinParamInfo { name: "format", param_type: TypeBytecode::String, is_nullable: false, is_variadic: false, enum_name: None },
];
const P_FMT: &[BuiltinParamInfo] = &[BuiltinParamInfo {
    name: "format",
    param_type: TypeBytecode::String,
    is_nullable: false,
    is_variadic: false,
    enum_name: None,
}];
const P_FONT: &[BuiltinParamInfo] = &[BuiltinParamInfo {
    name: "font",
    param_type: TypeBytecode::UnsignedInt,
    is_nullable: false,
    is_variadic: false,
    enum_name: None,
}];
const P_DISPLAY_TEXT: &[BuiltinParamInfo] = &[
    BuiltinParamInfo { name: "font", param_type: TypeBytecode::UnsignedInt, is_nullable: false, is_variadic: false, enum_name: None },
    BuiltinParamInfo { name: "text", param_type: TypeBytecode::String, is_nullable: false, is_variadic: false, enum_name: None },
    BuiltinParamInfo { name: "x", param_type: TypeBytecode::Float, is_nullable: false, is_variadic: false, enum_name: None },
    BuiltinParamInfo { name: "y", param_type: TypeBytecode::Float, is_nullable: false, is_variadic: false, enum_name: None },
    BuiltinParamInfo { name: "size", param_type: TypeBytecode::Float, is_nullable: false, is_variadic: false, enum_name: None },
];
const P_LOAD_SHADER: &[BuiltinParamInfo] = &[
    BuiltinParamInfo { name: "vertex_path", param_type: TypeBytecode::String, is_nullable: true, is_variadic: false, enum_name: None },
    BuiltinParamInfo { name: "fragment_path", param_type: TypeBytecode::String, is_nullable: true, is_variadic: false, enum_name: None },
];
const P_SHADER: &[BuiltinParamInfo] = &[BuiltinParamInfo {
    name: "shader",
    param_type: TypeBytecode::UnsignedInt,
    is_nullable: false,
    is_variadic: false,
    enum_name: None,
}];

pub fn lookup_builtin_function(name: &str) -> Option<BuiltinFunctionInfo> {
    use BuiltinFunctionBytecode as B;
    use TypeBytecode as T;
    let info = match name {
        "QuitApp" => BuiltinFunctionInfo { bytecode: B::QuitApplication, return_type: T::Null, is_nullable: true, params: &[] },
        "LoadApp" => BuiltinFunctionInfo { bytecode: B::LoadApplication, return_type: T::Null, is_nullable: true, params: P_PATH },

        "LogInfo" => BuiltinFunctionInfo { bytecode: B::LogInfo, return_type: T::Null, is_nullable: true, params: P_VAR_ANY },
        "LognInfo" => BuiltinFunctionInfo { bytecode: B::LogInfoNewLine, return_type: T::Null, is_nullable: true, params: P_VAR_ANY },
        "LogSuccess" => BuiltinFunctionInfo { bytecode: B::LogSuccess, return_type: T::Null, is_nullable: true, params: P_VAR_ANY },
        "LognSuccess" => BuiltinFunctionInfo { bytecode: B::LogSuccessNewLine, return_type: T::Null, is_nullable: true, params: P_VAR_ANY },
        "LogWarning" => BuiltinFunctionInfo { bytecode: B::LogWarning, return_type: T::Null, is_nullable: true, params: P_VAR_ANY },
        "LognWarning" => BuiltinFunctionInfo { bytecode: B::LogWarningNewLine, return_type: T::Null, is_nullable: true, params: P_VAR_ANY },
        "LogError" => BuiltinFunctionInfo { bytecode: B::LogError, return_type: T::Null, is_nullable: true, params: P_VAR_ANY },
        "LognError" => BuiltinFunctionInfo { bytecode: B::LogErrorNewLine, return_type: T::Null, is_nullable: true, params: P_VAR_ANY },

        "SetWindowTitle" => BuiltinFunctionInfo { bytecode: B::SetWindowTitle, return_type: T::Null, is_nullable: true, params: P_TITLE },
        "SetWindowResizable" => BuiltinFunctionInfo { bytecode: B::SetWindowResizable, return_type: T::Null, is_nullable: true, params: P_RESIZABLE },
        "SetWindowClearColor" => BuiltinFunctionInfo { bytecode: B::SetWindowClearColor, return_type: T::Null, is_nullable: true, params: P_RGB },
        "SetWindowSize" => BuiltinFunctionInfo { bytecode: B::SetWindowSize, return_type: T::Null, is_nullable: true, params: P_SIZE },

        "IsKeyJustReleased" => BuiltinFunctionInfo { bytecode: B::IsKeyJustReleased, return_type: T::Bool, is_nullable: false, params: P_KEY },
        "IsKeyReleased" => BuiltinFunctionInfo { bytecode: B::IsKeyReleased, return_type: T::Bool, is_nullable: false, params: P_KEY },
        "IsKeyJustPressed" => BuiltinFunctionInfo { bytecode: B::IsKeyJustPressed, return_type: T::Bool, is_nullable: false, params: P_KEY },
        "IsKeyPressed" => BuiltinFunctionInfo { bytecode: B::IsKeyPressed, return_type: T::Bool, is_nullable: false, params: P_KEY },

        "LoadSpritesheet2D" => BuiltinFunctionInfo { bytecode: B::LoadSpritesheet2D, return_type: T::UnsignedInt, is_nullable: false, params: P_LOAD_SHEET },
        "UnloadSpritesheet2D" => BuiltinFunctionInfo { bytecode: B::UnloadSpritesheet2D, return_type: T::Null, is_nullable: true, params: P_SHEET },
        "DrawSprite2DAt" => BuiltinFunctionInfo { bytecode: B::DrawSprite2DAt, return_type: T::Null, is_nullable: true, params: P_DRAW_SPRITE },
        "GetSpritesheet2DColumns" => BuiltinFunctionInfo { bytecode: B::GetSpritesheet2DColumns, return_type: T::UnsignedInt, is_nullable: false, params: P_SHEET },
        "GetSpritesheet2DRows" => BuiltinFunctionInfo { bytecode: B::GetSpritesheet2DRows, return_type: T::UnsignedInt, is_nullable: false, params: P_SHEET },
        "GetSpritesheet2DFrames" => BuiltinFunctionInfo { bytecode: B::GetSpritesheet2DFrames, return_type: T::UnsignedInt, is_nullable: false, params: P_SHEET },

        "SetSystemLanguage" => BuiltinFunctionInfo { bytecode: B::SetSystemLanguage, return_type: T::Null, is_nullable: true, params: P_LANG },
        "GetSystemLanguage" => BuiltinFunctionInfo { bytecode: B::GetSystemLanguage, return_type: T::String, is_nullable: false, params: &[] },

        "GetDeltaTime" => BuiltinFunctionInfo { bytecode: B::GetDeltaTime, return_type: T::Float, is_nullable: false, params: &[] },
        "GetFormattedDateTime" => BuiltinFunctionInfo { bytecode: B::GetFormattedDateTime, return_type: T::String, is_nullable: false, params: P_FMT_DT },
        "GetActualFormattedDateTime" => BuiltinFunctionInfo { bytecode: B::GetActualFormattedDateTime, return_type: T::String, is_nullable: false, params: P_FMT },
        "GetActualMilliTimestamp" => BuiltinFunctionInfo { bytecode: B::GetActualMilliTimestamp, return_type: T::UnsignedInt, is_nullable: false, params: &[] },

        "LoadFont" => BuiltinFunctionInfo { bytecode: B::LoadFont, return_type: T::UnsignedInt, is_nullable: false, params: P_PATH },
        "UnloadFont" => BuiltinFunctionInfo { bytecode: B::UnloadFont, return_type: T::Null, is_nullable: true, params: P_FONT },
        "DisplayTextAt" => BuiltinFunctionInfo { bytecode: B::DisplayTextAt, return_type: T::Null, is_nullable: true, params: P_DISPLAY_TEXT },

        "LoadShader" => BuiltinFunctionInfo { bytecode: B::LoadShader, return_type: T::UnsignedInt, is_nullable: false, params: P_LOAD_SHADER },
        "UnloadShader" => BuiltinFunctionInfo { bytecode: B::UnloadShader, return_type: T::Null, is_nullable: true, params: P_SHADER },
        "UseShader" => BuiltinFunctionInfo { bytecode: B::UseShader, return_type: T::Null, is_nullable: true, params: P_SHADER },
        _ => return None,
    };
    Some(info)
}

pub const ALL_BUILTIN_NAMES: &[&str] = &[
    "QuitApp",
    "LoadApp",
    "LogInfo",
    "LognInfo",
    "LogSuccess",
    "LognSuccess",
    "LogWarning",
    "LognWarning",
    "LogError",
    "LognError",
    "SetWindowTitle",
    "SetWindowResizable",
    "SetWindowClearColor",
    "SetWindowSize",
    "IsKeyJustReleased",
    "IsKeyReleased",
    "IsKeyJustPressed",
    "IsKeyPressed",
    "LoadSpritesheet2D",
    "UnloadSpritesheet2D",
    "DrawSprite2DAt",
    "GetSpritesheet2DColumns",
    "GetSpritesheet2DRows",
    "GetSpritesheet2DFrames",
    "SetSystemLanguage",
    "GetSystemLanguage",
    "GetDeltaTime",
    "GetFormattedDateTime",
    "GetActualFormattedDateTime",
    "GetActualMilliTimestamp",
    "LoadFont",
    "UnloadFont",
    "DisplayTextAt",
    "LoadShader",
    "UnloadShader",
    "UseShader",
];

/// Name of the builtin error constructor: `error(name: string!, details: string = null): error!`.
pub const ERROR_CONSTRUCTOR_NAME: &str = "error";
