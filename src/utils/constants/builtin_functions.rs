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
    /// Enumeration of the returned value (`APICA::HourFormat`), whose type is then
    /// `enum<…>` instead of `return_type`.
    pub return_enum: Option<&'static str>,
}

impl BuiltinFunctionInfo {
    /// Type of the returned value.
    pub fn return_type_value(&self) -> TypeValue {
        match self.return_enum {
            Some(name) => TypeValue::enumeration(name, self.is_nullable),
            None => TypeValue::new(self.return_type, self.is_nullable),
        }
    }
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
const P_BIRTHDAY: &[BuiltinParamInfo] = &[BuiltinParamInfo {
    name: "birthday",
    param_type: TypeBytecode::String,
    is_nullable: false,
    is_variadic: false,
    enum_name: None,
}];
const P_HOUR_FORMAT: &[BuiltinParamInfo] = &[BuiltinParamInfo {
    name: "hour_format",
    param_type: TypeBytecode::UnsignedInt,
    is_nullable: false,
    is_variadic: false,
    enum_name: Some(crate::core::analyzer::HOUR_FORMAT_ENUM_NAME),
}];
const P_COLOR: &[BuiltinParamInfo] = &[BuiltinParamInfo {
    name: "color",
    param_type: TypeBytecode::UnsignedInt,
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
        "QuitApp" => BuiltinFunctionInfo { bytecode: B::QuitApplication, return_type: T::Null, is_nullable: true, params: &[], return_enum: None },
        "LoadApp" => BuiltinFunctionInfo { bytecode: B::LoadApplication, return_type: T::Null, is_nullable: true, params: P_PATH, return_enum: None },
        "LoadNewApicaDistribuable" => BuiltinFunctionInfo { bytecode: B::LoadNewApicaDistribuable, return_type: T::String, is_nullable: true, params: &[], return_enum: None },

        "LogInfo" => BuiltinFunctionInfo { bytecode: B::LogInfo, return_type: T::Null, is_nullable: true, params: P_VAR_ANY, return_enum: None },
        "LognInfo" => BuiltinFunctionInfo { bytecode: B::LogInfoNewLine, return_type: T::Null, is_nullable: true, params: P_VAR_ANY, return_enum: None },
        "LogSuccess" => BuiltinFunctionInfo { bytecode: B::LogSuccess, return_type: T::Null, is_nullable: true, params: P_VAR_ANY, return_enum: None },
        "LognSuccess" => BuiltinFunctionInfo { bytecode: B::LogSuccessNewLine, return_type: T::Null, is_nullable: true, params: P_VAR_ANY, return_enum: None },
        "LogWarning" => BuiltinFunctionInfo { bytecode: B::LogWarning, return_type: T::Null, is_nullable: true, params: P_VAR_ANY, return_enum: None },
        "LognWarning" => BuiltinFunctionInfo { bytecode: B::LogWarningNewLine, return_type: T::Null, is_nullable: true, params: P_VAR_ANY, return_enum: None },
        "LogError" => BuiltinFunctionInfo { bytecode: B::LogError, return_type: T::Null, is_nullable: true, params: P_VAR_ANY, return_enum: None },
        "LognError" => BuiltinFunctionInfo { bytecode: B::LogErrorNewLine, return_type: T::Null, is_nullable: true, params: P_VAR_ANY, return_enum: None },

        "SetWindowTitle" => BuiltinFunctionInfo { bytecode: B::SetWindowTitle, return_type: T::Null, is_nullable: true, params: P_TITLE, return_enum: None },
        "SetWindowResizable" => BuiltinFunctionInfo { bytecode: B::SetWindowResizable, return_type: T::Null, is_nullable: true, params: P_RESIZABLE, return_enum: None },
        "SetWindowClearColor" => BuiltinFunctionInfo { bytecode: B::SetWindowClearColor, return_type: T::Null, is_nullable: true, params: P_RGB, return_enum: None },
        "SetWindowSize" => BuiltinFunctionInfo { bytecode: B::SetWindowSize, return_type: T::Null, is_nullable: true, params: P_SIZE, return_enum: None },

        "IsKeyJustReleased" => BuiltinFunctionInfo { bytecode: B::IsKeyJustReleased, return_type: T::Bool, is_nullable: false, params: P_KEY, return_enum: None },
        "IsKeyReleased" => BuiltinFunctionInfo { bytecode: B::IsKeyReleased, return_type: T::Bool, is_nullable: false, params: P_KEY, return_enum: None },
        "IsKeyJustPressed" => BuiltinFunctionInfo { bytecode: B::IsKeyJustPressed, return_type: T::Bool, is_nullable: false, params: P_KEY, return_enum: None },
        "IsKeyPressed" => BuiltinFunctionInfo { bytecode: B::IsKeyPressed, return_type: T::Bool, is_nullable: false, params: P_KEY, return_enum: None },

        "LoadSpritesheet2D" => BuiltinFunctionInfo { bytecode: B::LoadSpritesheet2D, return_type: T::UnsignedInt, is_nullable: false, params: P_LOAD_SHEET, return_enum: None },
        "UnloadSpritesheet2D" => BuiltinFunctionInfo { bytecode: B::UnloadSpritesheet2D, return_type: T::Null, is_nullable: true, params: P_SHEET, return_enum: None },
        "DrawSprite2DAt" => BuiltinFunctionInfo { bytecode: B::DrawSprite2DAt, return_type: T::Null, is_nullable: true, params: P_DRAW_SPRITE, return_enum: None },
        "GetSpritesheet2DColumns" => BuiltinFunctionInfo { bytecode: B::GetSpritesheet2DColumns, return_type: T::UnsignedInt, is_nullable: false, params: P_SHEET, return_enum: None },
        "GetSpritesheet2DRows" => BuiltinFunctionInfo { bytecode: B::GetSpritesheet2DRows, return_type: T::UnsignedInt, is_nullable: false, params: P_SHEET, return_enum: None },
        "GetSpritesheet2DFrames" => BuiltinFunctionInfo { bytecode: B::GetSpritesheet2DFrames, return_type: T::UnsignedInt, is_nullable: false, params: P_SHEET, return_enum: None },

        "SetSystemLanguage" => BuiltinFunctionInfo { bytecode: B::SetSystemLanguage, return_type: T::Null, is_nullable: true, params: P_LANG, return_enum: None },
        "GetSystemLanguage" => BuiltinFunctionInfo { bytecode: B::GetSystemLanguage, return_type: T::String, is_nullable: false, params: &[], return_enum: None },
        "SetSystemBirthday" => BuiltinFunctionInfo { bytecode: B::SetSystemBirthday, return_type: T::Null, is_nullable: true, params: P_BIRTHDAY, return_enum: None },
        "GetSystemBirthday" => BuiltinFunctionInfo { bytecode: B::GetSystemBirthday, return_type: T::String, is_nullable: true, params: &[], return_enum: None },
        "SetSystemHourFormat" => BuiltinFunctionInfo { bytecode: B::SetSystemHourFormat, return_type: T::Null, is_nullable: true, params: P_HOUR_FORMAT, return_enum: None },
        "GetSystemHourFormat" => BuiltinFunctionInfo { bytecode: B::GetSystemHourFormat, return_type: T::UnsignedInt, is_nullable: false, params: &[], return_enum: Some(crate::core::analyzer::HOUR_FORMAT_ENUM_NAME) },
        "SetSystemFavoriteColor" => BuiltinFunctionInfo { bytecode: B::SetSystemFavoriteColor, return_type: T::Null, is_nullable: true, params: P_COLOR, return_enum: None },
        "GetSystemFavoriteColor" => BuiltinFunctionInfo { bytecode: B::GetSystemFavoriteColor, return_type: T::UnsignedInt, is_nullable: false, params: &[], return_enum: None },

        "GetDeltaTime" => BuiltinFunctionInfo { bytecode: B::GetDeltaTime, return_type: T::Float, is_nullable: false, params: &[], return_enum: None },
        "GetFormattedDateTime" => BuiltinFunctionInfo { bytecode: B::GetFormattedDateTime, return_type: T::String, is_nullable: false, params: P_FMT_DT, return_enum: None },
        "GetActualFormattedDateTime" => BuiltinFunctionInfo { bytecode: B::GetActualFormattedDateTime, return_type: T::String, is_nullable: false, params: P_FMT, return_enum: None },
        "GetActualMilliTimestamp" => BuiltinFunctionInfo { bytecode: B::GetActualMilliTimestamp, return_type: T::UnsignedInt, is_nullable: false, params: &[], return_enum: None },

        "LoadFont" => BuiltinFunctionInfo { bytecode: B::LoadFont, return_type: T::UnsignedInt, is_nullable: false, params: P_PATH, return_enum: None },
        "UnloadFont" => BuiltinFunctionInfo { bytecode: B::UnloadFont, return_type: T::Null, is_nullable: true, params: P_FONT, return_enum: None },
        "DisplayTextAt" => BuiltinFunctionInfo { bytecode: B::DisplayTextAt, return_type: T::Null, is_nullable: true, params: P_DISPLAY_TEXT, return_enum: None },

        "LoadShader" => BuiltinFunctionInfo { bytecode: B::LoadShader, return_type: T::UnsignedInt, is_nullable: false, params: P_LOAD_SHADER, return_enum: None },
        "UnloadShader" => BuiltinFunctionInfo { bytecode: B::UnloadShader, return_type: T::Null, is_nullable: true, params: P_SHADER, return_enum: None },
        "UseShader" => BuiltinFunctionInfo { bytecode: B::UseShader, return_type: T::Null, is_nullable: true, params: P_SHADER, return_enum: None },
        _ => return None,
    };
    Some(info)
}

pub const ALL_BUILTIN_NAMES: &[&str] = &[
    "QuitApp",
    "LoadApp",
    "LoadNewApicaDistribuable",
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
    "SetSystemBirthday",
    "GetSystemBirthday",
    "SetSystemHourFormat",
    "GetSystemHourFormat",
    "SetSystemFavoriteColor",
    "GetSystemFavoriteColor",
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
