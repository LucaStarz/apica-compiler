use apica_common::bytecodes::{BuiltinFunctionBytecode, TypeBytecode};
use apica_common::constants::app_info::APP_INFO_STRUCT_NAME;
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
    /// What `return_type` alone does not say about the returned value.
    pub return_detail: ReturnDetail,
}

/// Precision on the type returned by a builtin function.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReturnDetail {
    /// `return_type` as is.
    Plain,
    /// An enumeration (`APICA::HourFormat`): the type is `enum<…>`.
    Enumeration(&'static str),
    /// A list of non-null instances of this structure: `return_type` is `list`.
    StructList(&'static str),
    /// Numeric builtin (`APICA::Abs`, `APICA::Min`…): every parameter takes a non-null
    /// `int`, `uint` or `float`, and the result is a `float` if an argument is a
    /// float, else an `int` if one is an int, else a `uint`. `return_type` (`any`) is
    /// only the fallback when the arguments are unknown.
    Numeric,
}

impl BuiltinFunctionInfo {
    /// Type of the returned value.
    pub fn return_type_value(&self) -> TypeValue {
        match self.return_detail {
            ReturnDetail::Plain | ReturnDetail::Numeric => {
                TypeValue::new(self.return_type, self.is_nullable)
            }
            ReturnDetail::Enumeration(name) => TypeValue::enumeration(name, self.is_nullable),
            ReturnDetail::StructList(name) => TypeValue::with_contained(
                self.return_type,
                self.is_nullable,
                vec![TypeValue::structure(name.to_string(), false)],
            ),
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
const P_APP_NAME: &[BuiltinParamInfo] = &[BuiltinParamInfo {
    name: "app_name",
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
const P_DRAW_RECT: &[BuiltinParamInfo] = &[
    BuiltinParamInfo { name: "x", param_type: TypeBytecode::Float, is_nullable: false, is_variadic: false, enum_name: None },
    BuiltinParamInfo { name: "y", param_type: TypeBytecode::Float, is_nullable: false, is_variadic: false, enum_name: None },
    BuiltinParamInfo { name: "width", param_type: TypeBytecode::Float, is_nullable: false, is_variadic: false, enum_name: None },
    BuiltinParamInfo { name: "height", param_type: TypeBytecode::Float, is_nullable: false, is_variadic: false, enum_name: None },
    BuiltinParamInfo { name: "color", param_type: TypeBytecode::UnsignedInt, is_nullable: false, is_variadic: false, enum_name: None },
];
const P_DRAW_RECT_OUTLINE: &[BuiltinParamInfo] = &[
    BuiltinParamInfo { name: "x", param_type: TypeBytecode::Float, is_nullable: false, is_variadic: false, enum_name: None },
    BuiltinParamInfo { name: "y", param_type: TypeBytecode::Float, is_nullable: false, is_variadic: false, enum_name: None },
    BuiltinParamInfo { name: "width", param_type: TypeBytecode::Float, is_nullable: false, is_variadic: false, enum_name: None },
    BuiltinParamInfo { name: "height", param_type: TypeBytecode::Float, is_nullable: false, is_variadic: false, enum_name: None },
    BuiltinParamInfo { name: "thickness", param_type: TypeBytecode::Float, is_nullable: false, is_variadic: false, enum_name: None },
    BuiltinParamInfo { name: "color", param_type: TypeBytecode::UnsignedInt, is_nullable: false, is_variadic: false, enum_name: None },
];
const P_DRAW_CIRCLE: &[BuiltinParamInfo] = &[
    BuiltinParamInfo { name: "x", param_type: TypeBytecode::Float, is_nullable: false, is_variadic: false, enum_name: None },
    BuiltinParamInfo { name: "y", param_type: TypeBytecode::Float, is_nullable: false, is_variadic: false, enum_name: None },
    BuiltinParamInfo { name: "radius", param_type: TypeBytecode::Float, is_nullable: false, is_variadic: false, enum_name: None },
    BuiltinParamInfo { name: "color", param_type: TypeBytecode::UnsignedInt, is_nullable: false, is_variadic: false, enum_name: None },
];
const P_DRAW_CIRCLE_OUTLINE: &[BuiltinParamInfo] = &[
    BuiltinParamInfo { name: "x", param_type: TypeBytecode::Float, is_nullable: false, is_variadic: false, enum_name: None },
    BuiltinParamInfo { name: "y", param_type: TypeBytecode::Float, is_nullable: false, is_variadic: false, enum_name: None },
    BuiltinParamInfo { name: "radius", param_type: TypeBytecode::Float, is_nullable: false, is_variadic: false, enum_name: None },
    BuiltinParamInfo { name: "thickness", param_type: TypeBytecode::Float, is_nullable: false, is_variadic: false, enum_name: None },
    BuiltinParamInfo { name: "color", param_type: TypeBytecode::UnsignedInt, is_nullable: false, is_variadic: false, enum_name: None },
];
const P_DRAW_ELLIPSE: &[BuiltinParamInfo] = &[
    BuiltinParamInfo { name: "x", param_type: TypeBytecode::Float, is_nullable: false, is_variadic: false, enum_name: None },
    BuiltinParamInfo { name: "y", param_type: TypeBytecode::Float, is_nullable: false, is_variadic: false, enum_name: None },
    BuiltinParamInfo { name: "radius_x", param_type: TypeBytecode::Float, is_nullable: false, is_variadic: false, enum_name: None },
    BuiltinParamInfo { name: "radius_y", param_type: TypeBytecode::Float, is_nullable: false, is_variadic: false, enum_name: None },
    BuiltinParamInfo { name: "color", param_type: TypeBytecode::UnsignedInt, is_nullable: false, is_variadic: false, enum_name: None },
];
const P_DRAW_ELLIPSE_OUTLINE: &[BuiltinParamInfo] = &[
    BuiltinParamInfo { name: "x", param_type: TypeBytecode::Float, is_nullable: false, is_variadic: false, enum_name: None },
    BuiltinParamInfo { name: "y", param_type: TypeBytecode::Float, is_nullable: false, is_variadic: false, enum_name: None },
    BuiltinParamInfo { name: "radius_x", param_type: TypeBytecode::Float, is_nullable: false, is_variadic: false, enum_name: None },
    BuiltinParamInfo { name: "radius_y", param_type: TypeBytecode::Float, is_nullable: false, is_variadic: false, enum_name: None },
    BuiltinParamInfo { name: "thickness", param_type: TypeBytecode::Float, is_nullable: false, is_variadic: false, enum_name: None },
    BuiltinParamInfo { name: "color", param_type: TypeBytecode::UnsignedInt, is_nullable: false, is_variadic: false, enum_name: None },
];
const P_DRAW_LINE: &[BuiltinParamInfo] = &[
    BuiltinParamInfo { name: "x1", param_type: TypeBytecode::Float, is_nullable: false, is_variadic: false, enum_name: None },
    BuiltinParamInfo { name: "y1", param_type: TypeBytecode::Float, is_nullable: false, is_variadic: false, enum_name: None },
    BuiltinParamInfo { name: "x2", param_type: TypeBytecode::Float, is_nullable: false, is_variadic: false, enum_name: None },
    BuiltinParamInfo { name: "y2", param_type: TypeBytecode::Float, is_nullable: false, is_variadic: false, enum_name: None },
    BuiltinParamInfo { name: "thickness", param_type: TypeBytecode::Float, is_nullable: false, is_variadic: false, enum_name: None },
    BuiltinParamInfo { name: "color", param_type: TypeBytecode::UnsignedInt, is_nullable: false, is_variadic: false, enum_name: None },
];
const P_DRAW_SPRITE_SCALED: &[BuiltinParamInfo] = &[
    BuiltinParamInfo { name: "spritesheet", param_type: TypeBytecode::UnsignedInt, is_nullable: false, is_variadic: false, enum_name: None },
    BuiltinParamInfo { name: "frame", param_type: TypeBytecode::UnsignedInt, is_nullable: false, is_variadic: false, enum_name: None },
    BuiltinParamInfo { name: "x", param_type: TypeBytecode::Float, is_nullable: false, is_variadic: false, enum_name: None },
    BuiltinParamInfo { name: "y", param_type: TypeBytecode::Float, is_nullable: false, is_variadic: false, enum_name: None },
    BuiltinParamInfo { name: "width", param_type: TypeBytecode::Float, is_nullable: false, is_variadic: false, enum_name: None },
    BuiltinParamInfo { name: "height", param_type: TypeBytecode::Float, is_nullable: false, is_variadic: false, enum_name: None },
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

/// Non-null parameter `name` of type `param_type`.
const fn param(name: &'static str, param_type: TypeBytecode) -> BuiltinParamInfo {
    BuiltinParamInfo { name, param_type, is_nullable: false, is_variadic: false, enum_name: None }
}

/// Parameter of a numeric builtin (`ReturnDetail::Numeric`): any non-null number.
const fn number(name: &'static str) -> BuiltinParamInfo {
    param(name, TypeBytecode::Any)
}

const P_INT_RANGE: &[BuiltinParamInfo] = &[param("min", TypeBytecode::Int), param("max", TypeBytecode::Int)];
const P_UINT_RANGE: &[BuiltinParamInfo] =
    &[param("min", TypeBytecode::UnsignedInt), param("max", TypeBytecode::UnsignedInt)];
const P_FLOAT_RANGE: &[BuiltinParamInfo] = &[param("min", TypeBytecode::Float), param("max", TypeBytecode::Float)];
const P_PROBABILITY: &[BuiltinParamInfo] = &[param("probability", TypeBytecode::Float)];
const P_SEED: &[BuiltinParamInfo] = &[param("seed", TypeBytecode::UnsignedInt)];
const P_NUMBER: &[BuiltinParamInfo] = &[number("x")];
const P_NUMBERS: &[BuiltinParamInfo] = &[number("a"), number("b")];
const P_CLAMP: &[BuiltinParamInfo] = &[number("value"), number("min"), number("max")];
const P_FLOAT: &[BuiltinParamInfo] = &[param("x", TypeBytecode::Float)];
const P_ANGLE: &[BuiltinParamInfo] = &[param("angle", TypeBytecode::Float)];
const P_POW: &[BuiltinParamInfo] = &[param("base", TypeBytecode::Float), param("exponent", TypeBytecode::Float)];
const P_LERP: &[BuiltinParamInfo] =
    &[param("a", TypeBytecode::Float), param("b", TypeBytecode::Float), param("t", TypeBytecode::Float)];
const P_ATAN2: &[BuiltinParamInfo] = &[param("y", TypeBytecode::Float), param("x", TypeBytecode::Float)];
const P_POINTS: &[BuiltinParamInfo] = &[
    param("x1", TypeBytecode::Float),
    param("y1", TypeBytecode::Float),
    param("x2", TypeBytecode::Float),
    param("y2", TypeBytecode::Float),
];
const P_TEXT: &[BuiltinParamInfo] = &[param("text", TypeBytecode::String)];
const P_MEASURE_TEXT: &[BuiltinParamInfo] = &[
    param("font", TypeBytecode::UnsignedInt),
    param("text", TypeBytecode::String),
    param("size", TypeBytecode::Float),
];
const P_RECTS: &[BuiltinParamInfo] = &[
    param("x1", TypeBytecode::Float),
    param("y1", TypeBytecode::Float),
    param("width1", TypeBytecode::Float),
    param("height1", TypeBytecode::Float),
    param("x2", TypeBytecode::Float),
    param("y2", TypeBytecode::Float),
    param("width2", TypeBytecode::Float),
    param("height2", TypeBytecode::Float),
];
const P_CIRCLES: &[BuiltinParamInfo] = &[
    param("x1", TypeBytecode::Float),
    param("y1", TypeBytecode::Float),
    param("radius1", TypeBytecode::Float),
    param("x2", TypeBytecode::Float),
    param("y2", TypeBytecode::Float),
    param("radius2", TypeBytecode::Float),
];
const P_CIRCLE_RECT: &[BuiltinParamInfo] = &[
    param("cx", TypeBytecode::Float),
    param("cy", TypeBytecode::Float),
    param("radius", TypeBytecode::Float),
    param("x", TypeBytecode::Float),
    param("y", TypeBytecode::Float),
    param("width", TypeBytecode::Float),
    param("height", TypeBytecode::Float),
];
const P_POINT_RECT: &[BuiltinParamInfo] = &[
    param("px", TypeBytecode::Float),
    param("py", TypeBytecode::Float),
    param("x", TypeBytecode::Float),
    param("y", TypeBytecode::Float),
    param("width", TypeBytecode::Float),
    param("height", TypeBytecode::Float),
];
const P_POINT_CIRCLE: &[BuiltinParamInfo] = &[
    param("px", TypeBytecode::Float),
    param("py", TypeBytecode::Float),
    param("cx", TypeBytecode::Float),
    param("cy", TypeBytecode::Float),
    param("radius", TypeBytecode::Float),
];
const P_DRAW_SPRITE_EX: &[BuiltinParamInfo] = &[
    param("spritesheet", TypeBytecode::UnsignedInt),
    param("frame", TypeBytecode::UnsignedInt),
    param("x", TypeBytecode::Float),
    param("y", TypeBytecode::Float),
    param("width", TypeBytecode::Float),
    param("height", TypeBytecode::Float),
    param("rotation", TypeBytecode::Float),
    param("flip_x", TypeBytecode::Bool),
    param("flip_y", TypeBytecode::Bool),
    param("tint", TypeBytecode::UnsignedInt),
];
const P_DRAW_TRIANGLE: &[BuiltinParamInfo] = &[
    param("x1", TypeBytecode::Float),
    param("y1", TypeBytecode::Float),
    param("x2", TypeBytecode::Float),
    param("y2", TypeBytecode::Float),
    param("x3", TypeBytecode::Float),
    param("y3", TypeBytecode::Float),
    param("color", TypeBytecode::UnsignedInt),
];
const P_DRAW_TRIANGLE_OUTLINE: &[BuiltinParamInfo] = &[
    param("x1", TypeBytecode::Float),
    param("y1", TypeBytecode::Float),
    param("x2", TypeBytecode::Float),
    param("y2", TypeBytecode::Float),
    param("x3", TypeBytecode::Float),
    param("y3", TypeBytecode::Float),
    param("thickness", TypeBytecode::Float),
    param("color", TypeBytecode::UnsignedInt),
];
const P_CAMERA: &[BuiltinParamInfo] =
    &[param("x", TypeBytecode::Float), param("y", TypeBytecode::Float), param("zoom", TypeBytecode::Float)];
const P_RGB_COLOR: &[BuiltinParamInfo] = &[
    param("red", TypeBytecode::UnsignedInt),
    param("green", TypeBytecode::UnsignedInt),
    param("blue", TypeBytecode::UnsignedInt),
];
const P_RGBA: &[BuiltinParamInfo] = &[
    param("red", TypeBytecode::UnsignedInt),
    param("green", TypeBytecode::UnsignedInt),
    param("blue", TypeBytecode::UnsignedInt),
    param("alpha", TypeBytecode::UnsignedInt),
];
const P_SOUND: &[BuiltinParamInfo] = &[param("sound", TypeBytecode::UnsignedInt)];
const P_PLAY_SOUND: &[BuiltinParamInfo] =
    &[param("sound", TypeBytecode::UnsignedInt), param("volume", TypeBytecode::Float)];
const P_PLAY_MUSIC: &[BuiltinParamInfo] = &[
    param("sound", TypeBytecode::UnsignedInt),
    param("looping", TypeBytecode::Bool),
    param("volume", TypeBytecode::Float),
];
const P_VOLUME: &[BuiltinParamInfo] = &[param("volume", TypeBytecode::Float)];
const P_HSV: &[BuiltinParamInfo] = &[
    param("hue", TypeBytecode::Float),
    param("saturation", TypeBytecode::Float),
    param("value", TypeBytecode::Float),
];
const P_LERP_COLOR: &[BuiltinParamInfo] = &[
    param("from", TypeBytecode::UnsignedInt),
    param("to", TypeBytecode::UnsignedInt),
    param("t", TypeBytecode::Float),
];
const P_COLOR_ALPHA: &[BuiltinParamInfo] =
    &[param("color", TypeBytecode::UnsignedInt), param("alpha", TypeBytecode::UnsignedInt)];
const P_EASE: &[BuiltinParamInfo] = &[param("t", TypeBytecode::Float)];
const P_MOVE_TOWARDS: &[BuiltinParamInfo] = &[
    param("current", TypeBytecode::Float),
    param("target", TypeBytecode::Float),
    param("max_step", TypeBytecode::Float),
];
const P_NOISE: &[BuiltinParamInfo] = &[
    param("x", TypeBytecode::Float),
    param("y", TypeBytecode::Float),
    param("seed", TypeBytecode::UnsignedInt),
];
const P_SHAKE: &[BuiltinParamInfo] =
    &[param("intensity", TypeBytecode::Float), param("duration", TypeBytecode::Float)];
const P_DISPLAY_TEXT_COLORED: &[BuiltinParamInfo] = &[
    param("font", TypeBytecode::UnsignedInt),
    param("text", TypeBytecode::String),
    param("x", TypeBytecode::Float),
    param("y", TypeBytecode::Float),
    param("size", TypeBytecode::Float),
    param("color", TypeBytecode::UnsignedInt),
];
const P_DRAW_ROUNDED: &[BuiltinParamInfo] = &[
    param("x", TypeBytecode::Float),
    param("y", TypeBytecode::Float),
    param("width", TypeBytecode::Float),
    param("height", TypeBytecode::Float),
    param("radius", TypeBytecode::Float),
    param("color", TypeBytecode::UnsignedInt),
];
const P_DRAW_ROUNDED_OUTLINE: &[BuiltinParamInfo] = &[
    param("x", TypeBytecode::Float),
    param("y", TypeBytecode::Float),
    param("width", TypeBytecode::Float),
    param("height", TypeBytecode::Float),
    param("radius", TypeBytecode::Float),
    param("thickness", TypeBytecode::Float),
    param("color", TypeBytecode::UnsignedInt),
];
const P_MOUSE_BUTTON: &[BuiltinParamInfo] = &[BuiltinParamInfo {
    name: "button",
    param_type: TypeBytecode::UnsignedInt,
    is_nullable: false,
    is_variadic: false,
    enum_name: Some(crate::core::analyzer::MOUSE_BUTTON_ENUM_NAME),
}];

pub fn lookup_builtin_function(name: &str) -> Option<BuiltinFunctionInfo> {
    use BuiltinFunctionBytecode as B;
    use TypeBytecode as T;
    use ReturnDetail as R;
    let info = match name {
        "QuitApp" => BuiltinFunctionInfo { bytecode: B::QuitApplication, return_type: T::Null, is_nullable: true, params: &[], return_detail: R::Plain },
        "LoadApp" => BuiltinFunctionInfo { bytecode: B::LoadApplication, return_type: T::Null, is_nullable: true, params: P_PATH, return_detail: R::Plain },
        "LoadNewApicaDistribuable" => BuiltinFunctionInfo { bytecode: B::LoadNewApicaDistribuable, return_type: T::String, is_nullable: true, params: &[], return_detail: R::Plain },
        "GetInstalledApps" => BuiltinFunctionInfo { bytecode: B::GetInstalledApps, return_type: T::List, is_nullable: false, params: &[], return_detail: R::StructList(APP_INFO_STRUCT_NAME) },
        "LoadAppIcon" => BuiltinFunctionInfo { bytecode: B::LoadAppIcon, return_type: T::UnsignedInt, is_nullable: true, params: P_APP_NAME, return_detail: R::Plain },
        "GetAppVersion" => BuiltinFunctionInfo { bytecode: B::GetAppVersion, return_type: T::String, is_nullable: true, params: P_APP_NAME, return_detail: R::Plain },

        "LogInfo" => BuiltinFunctionInfo { bytecode: B::LogInfo, return_type: T::Null, is_nullable: true, params: P_VAR_ANY, return_detail: R::Plain },
        "LognInfo" => BuiltinFunctionInfo { bytecode: B::LogInfoNewLine, return_type: T::Null, is_nullable: true, params: P_VAR_ANY, return_detail: R::Plain },
        "LogSuccess" => BuiltinFunctionInfo { bytecode: B::LogSuccess, return_type: T::Null, is_nullable: true, params: P_VAR_ANY, return_detail: R::Plain },
        "LognSuccess" => BuiltinFunctionInfo { bytecode: B::LogSuccessNewLine, return_type: T::Null, is_nullable: true, params: P_VAR_ANY, return_detail: R::Plain },
        "LogWarning" => BuiltinFunctionInfo { bytecode: B::LogWarning, return_type: T::Null, is_nullable: true, params: P_VAR_ANY, return_detail: R::Plain },
        "LognWarning" => BuiltinFunctionInfo { bytecode: B::LogWarningNewLine, return_type: T::Null, is_nullable: true, params: P_VAR_ANY, return_detail: R::Plain },
        "LogError" => BuiltinFunctionInfo { bytecode: B::LogError, return_type: T::Null, is_nullable: true, params: P_VAR_ANY, return_detail: R::Plain },
        "LognError" => BuiltinFunctionInfo { bytecode: B::LogErrorNewLine, return_type: T::Null, is_nullable: true, params: P_VAR_ANY, return_detail: R::Plain },

        "SetWindowTitle" => BuiltinFunctionInfo { bytecode: B::SetWindowTitle, return_type: T::Null, is_nullable: true, params: P_TITLE, return_detail: R::Plain },
        "SetWindowResizable" => BuiltinFunctionInfo { bytecode: B::SetWindowResizable, return_type: T::Null, is_nullable: true, params: P_RESIZABLE, return_detail: R::Plain },
        "SetWindowClearColor" => BuiltinFunctionInfo { bytecode: B::SetWindowClearColor, return_type: T::Null, is_nullable: true, params: P_RGB, return_detail: R::Plain },
        "SetWindowSize" => BuiltinFunctionInfo { bytecode: B::SetWindowSize, return_type: T::Null, is_nullable: true, params: P_SIZE, return_detail: R::Plain },

        "IsKeyJustReleased" => BuiltinFunctionInfo { bytecode: B::IsKeyJustReleased, return_type: T::Bool, is_nullable: false, params: P_KEY, return_detail: R::Plain },
        "IsKeyReleased" => BuiltinFunctionInfo { bytecode: B::IsKeyReleased, return_type: T::Bool, is_nullable: false, params: P_KEY, return_detail: R::Plain },
        "IsKeyJustPressed" => BuiltinFunctionInfo { bytecode: B::IsKeyJustPressed, return_type: T::Bool, is_nullable: false, params: P_KEY, return_detail: R::Plain },
        "IsKeyPressed" => BuiltinFunctionInfo { bytecode: B::IsKeyPressed, return_type: T::Bool, is_nullable: false, params: P_KEY, return_detail: R::Plain },

        "LoadSpritesheet2D" => BuiltinFunctionInfo { bytecode: B::LoadSpritesheet2D, return_type: T::UnsignedInt, is_nullable: false, params: P_LOAD_SHEET, return_detail: R::Plain },
        "UnloadSpritesheet2D" => BuiltinFunctionInfo { bytecode: B::UnloadSpritesheet2D, return_type: T::Null, is_nullable: true, params: P_SHEET, return_detail: R::Plain },
        "DrawSprite2DAt" => BuiltinFunctionInfo { bytecode: B::DrawSprite2DAt, return_type: T::Null, is_nullable: true, params: P_DRAW_SPRITE, return_detail: R::Plain },
        "DrawRectangleAt" => BuiltinFunctionInfo { bytecode: B::DrawRectangleAt, return_type: T::Null, is_nullable: true, params: P_DRAW_RECT, return_detail: R::Plain },
        "DrawRectangleOutlineAt" => BuiltinFunctionInfo { bytecode: B::DrawRectangleOutlineAt, return_type: T::Null, is_nullable: true, params: P_DRAW_RECT_OUTLINE, return_detail: R::Plain },
        "DrawCircleAt" => BuiltinFunctionInfo { bytecode: B::DrawCircleAt, return_type: T::Null, is_nullable: true, params: P_DRAW_CIRCLE, return_detail: R::Plain },
        "DrawCircleOutlineAt" => BuiltinFunctionInfo { bytecode: B::DrawCircleOutlineAt, return_type: T::Null, is_nullable: true, params: P_DRAW_CIRCLE_OUTLINE, return_detail: R::Plain },
        "DrawEllipseAt" => BuiltinFunctionInfo { bytecode: B::DrawEllipseAt, return_type: T::Null, is_nullable: true, params: P_DRAW_ELLIPSE, return_detail: R::Plain },
        "DrawEllipseOutlineAt" => BuiltinFunctionInfo { bytecode: B::DrawEllipseOutlineAt, return_type: T::Null, is_nullable: true, params: P_DRAW_ELLIPSE_OUTLINE, return_detail: R::Plain },
        "DrawLineAt" => BuiltinFunctionInfo { bytecode: B::DrawLineAt, return_type: T::Null, is_nullable: true, params: P_DRAW_LINE, return_detail: R::Plain },
        "DrawSprite2DScaledAt" => BuiltinFunctionInfo { bytecode: B::DrawSprite2DScaledAt, return_type: T::Null, is_nullable: true, params: P_DRAW_SPRITE_SCALED, return_detail: R::Plain },
        "GetSpritesheet2DColumns" => BuiltinFunctionInfo { bytecode: B::GetSpritesheet2DColumns, return_type: T::UnsignedInt, is_nullable: false, params: P_SHEET, return_detail: R::Plain },
        "GetSpritesheet2DRows" => BuiltinFunctionInfo { bytecode: B::GetSpritesheet2DRows, return_type: T::UnsignedInt, is_nullable: false, params: P_SHEET, return_detail: R::Plain },
        "GetSpritesheet2DFrames" => BuiltinFunctionInfo { bytecode: B::GetSpritesheet2DFrames, return_type: T::UnsignedInt, is_nullable: false, params: P_SHEET, return_detail: R::Plain },

        "SetSystemLanguage" => BuiltinFunctionInfo { bytecode: B::SetSystemLanguage, return_type: T::Null, is_nullable: true, params: P_LANG, return_detail: R::Plain },
        "GetSystemLanguage" => BuiltinFunctionInfo { bytecode: B::GetSystemLanguage, return_type: T::String, is_nullable: false, params: &[], return_detail: R::Plain },
        "SetSystemBirthday" => BuiltinFunctionInfo { bytecode: B::SetSystemBirthday, return_type: T::Null, is_nullable: true, params: P_BIRTHDAY, return_detail: R::Plain },
        "GetSystemBirthday" => BuiltinFunctionInfo { bytecode: B::GetSystemBirthday, return_type: T::String, is_nullable: true, params: &[], return_detail: R::Plain },
        "SetSystemHourFormat" => BuiltinFunctionInfo { bytecode: B::SetSystemHourFormat, return_type: T::Null, is_nullable: true, params: P_HOUR_FORMAT, return_detail: R::Plain },
        "GetSystemHourFormat" => BuiltinFunctionInfo { bytecode: B::GetSystemHourFormat, return_type: T::UnsignedInt, is_nullable: false, params: &[], return_detail: R::Enumeration(crate::core::analyzer::HOUR_FORMAT_ENUM_NAME) },
        "SetSystemFavoriteColor" => BuiltinFunctionInfo { bytecode: B::SetSystemFavoriteColor, return_type: T::Null, is_nullable: true, params: P_COLOR, return_detail: R::Plain },
        "GetSystemFavoriteColor" => BuiltinFunctionInfo { bytecode: B::GetSystemFavoriteColor, return_type: T::UnsignedInt, is_nullable: false, params: &[], return_detail: R::Plain },

        "GetDeltaTime" => BuiltinFunctionInfo { bytecode: B::GetDeltaTime, return_type: T::Float, is_nullable: false, params: &[], return_detail: R::Plain },
        "GetFormattedDateTime" => BuiltinFunctionInfo { bytecode: B::GetFormattedDateTime, return_type: T::String, is_nullable: false, params: P_FMT_DT, return_detail: R::Plain },
        "GetActualFormattedDateTime" => BuiltinFunctionInfo { bytecode: B::GetActualFormattedDateTime, return_type: T::String, is_nullable: false, params: P_FMT, return_detail: R::Plain },
        "GetActualMilliTimestamp" => BuiltinFunctionInfo { bytecode: B::GetActualMilliTimestamp, return_type: T::UnsignedInt, is_nullable: false, params: &[], return_detail: R::Plain },

        "LoadFont" => BuiltinFunctionInfo { bytecode: B::LoadFont, return_type: T::UnsignedInt, is_nullable: false, params: P_PATH, return_detail: R::Plain },
        "UnloadFont" => BuiltinFunctionInfo { bytecode: B::UnloadFont, return_type: T::Null, is_nullable: true, params: P_FONT, return_detail: R::Plain },
        "DisplayTextAt" => BuiltinFunctionInfo { bytecode: B::DisplayTextAt, return_type: T::Null, is_nullable: true, params: P_DISPLAY_TEXT, return_detail: R::Plain },

        "LoadShader" => BuiltinFunctionInfo { bytecode: B::LoadShader, return_type: T::UnsignedInt, is_nullable: false, params: P_LOAD_SHADER, return_detail: R::Plain },
        "UnloadShader" => BuiltinFunctionInfo { bytecode: B::UnloadShader, return_type: T::Null, is_nullable: true, params: P_SHADER, return_detail: R::Plain },
        "UseShader" => BuiltinFunctionInfo { bytecode: B::UseShader, return_type: T::Null, is_nullable: true, params: P_SHADER, return_detail: R::Plain },

        "RandomInt" => plain(B::RandomInt, T::Int, false, P_INT_RANGE),
        "RandomUint" => plain(B::RandomUint, T::UnsignedInt, false, P_UINT_RANGE),
        "RandomFloat" => plain(B::RandomFloat, T::Float, false, &[]),
        "RandomFloatRange" => plain(B::RandomFloatRange, T::Float, false, P_FLOAT_RANGE),
        "RandomBool" => plain(B::RandomBool, T::Bool, false, &[]),
        "Chance" => plain(B::Chance, T::Bool, false, P_PROBABILITY),
        "SetRandomSeed" => plain(B::SetRandomSeed, T::Null, true, P_SEED),

        "Abs" => numeric(B::Abs, P_NUMBER),
        "Sign" => numeric(B::Sign, P_NUMBER),
        "Min" => numeric(B::Min, P_NUMBERS),
        "Max" => numeric(B::Max, P_NUMBERS),
        "Clamp" => numeric(B::Clamp, P_CLAMP),
        "Sqrt" => plain(B::Sqrt, T::Float, false, P_FLOAT),
        "Pow" => plain(B::Pow, T::Float, false, P_POW),
        "Floor" => plain(B::Floor, T::Float, false, P_FLOAT),
        "Ceil" => plain(B::Ceil, T::Float, false, P_FLOAT),
        "Round" => plain(B::Round, T::Float, false, P_FLOAT),
        "Lerp" => plain(B::Lerp, T::Float, false, P_LERP),
        "Sin" => plain(B::Sin, T::Float, false, P_ANGLE),
        "Cos" => plain(B::Cos, T::Float, false, P_ANGLE),
        "Tan" => plain(B::Tan, T::Float, false, P_ANGLE),
        "Atan2" => plain(B::Atan2, T::Float, false, P_ATAN2),
        "ToRadians" => plain(B::ToRadians, T::Float, false, P_ANGLE),
        "ToDegrees" => plain(B::ToDegrees, T::Float, false, P_ANGLE),
        "Distance" => plain(B::Distance, T::Float, false, P_POINTS),
        "Angle" => plain(B::Angle, T::Float, false, P_POINTS),

        "ParseInt" => plain(B::ParseInt, T::Int, true, P_TEXT),
        "ParseUint" => plain(B::ParseUint, T::UnsignedInt, true, P_TEXT),
        "ParseFloat" => plain(B::ParseFloat, T::Float, true, P_TEXT),

        "GetMouseX" => plain(B::GetMouseX, T::Float, false, &[]),
        "GetMouseY" => plain(B::GetMouseY, T::Float, false, &[]),
        "GetMouseWheel" => plain(B::GetMouseWheel, T::Float, false, &[]),
        "IsMouseButtonJustReleased" => plain(B::IsMouseButtonJustReleased, T::Bool, false, P_MOUSE_BUTTON),
        "IsMouseButtonReleased" => plain(B::IsMouseButtonReleased, T::Bool, false, P_MOUSE_BUTTON),
        "IsMouseButtonJustPressed" => plain(B::IsMouseButtonJustPressed, T::Bool, false, P_MOUSE_BUTTON),
        "IsMouseButtonPressed" => plain(B::IsMouseButtonPressed, T::Bool, false, P_MOUSE_BUTTON),

        "GetWindowWidth" => plain(B::GetWindowWidth, T::UnsignedInt, false, &[]),
        "GetWindowHeight" => plain(B::GetWindowHeight, T::UnsignedInt, false, &[]),
        "GetRendererWidth" => plain(B::GetRendererWidth, T::UnsignedInt, false, &[]),
        "GetRendererHeight" => plain(B::GetRendererHeight, T::UnsignedInt, false, &[]),
        "GetFPS" => plain(B::GetFPS, T::UnsignedInt, false, &[]),
        "GetElapsedTime" => plain(B::GetElapsedTime, T::Float, false, &[]),
        "MeasureTextWidth" => plain(B::MeasureTextWidth, T::Float, false, P_MEASURE_TEXT),
        "MeasureTextHeight" => plain(B::MeasureTextHeight, T::Float, false, P_MEASURE_TEXT),

        "CheckRectsCollision" => plain(B::CheckRectsCollision, T::Bool, false, P_RECTS),
        "CheckCirclesCollision" => plain(B::CheckCirclesCollision, T::Bool, false, P_CIRCLES),
        "CheckCircleRectCollision" => plain(B::CheckCircleRectCollision, T::Bool, false, P_CIRCLE_RECT),
        "IsPointInRect" => plain(B::IsPointInRect, T::Bool, false, P_POINT_RECT),
        "IsPointInCircle" => plain(B::IsPointInCircle, T::Bool, false, P_POINT_CIRCLE),

        "DrawSprite2DExAt" => plain(B::DrawSprite2DExAt, T::Null, true, P_DRAW_SPRITE_EX),
        "DrawTriangleAt" => plain(B::DrawTriangleAt, T::Null, true, P_DRAW_TRIANGLE),
        "DrawTriangleOutlineAt" => plain(B::DrawTriangleOutlineAt, T::Null, true, P_DRAW_TRIANGLE_OUTLINE),
        "SetCamera" => plain(B::SetCamera, T::Null, true, P_CAMERA),
        "ResetCamera" => plain(B::ResetCamera, T::Null, true, &[]),
        "GetMouseWorldX" => plain(B::GetMouseWorldX, T::Float, false, &[]),
        "GetMouseWorldY" => plain(B::GetMouseWorldY, T::Float, false, &[]),
        "RGBColor" => plain(B::RGBColor, T::UnsignedInt, false, P_RGB_COLOR),
        "RGBAColor" => plain(B::RGBAColor, T::UnsignedInt, false, P_RGBA),

        "LoadSound" => plain(B::LoadSound, T::UnsignedInt, false, P_PATH),
        "UnloadSound" => plain(B::UnloadSound, T::Null, true, P_SOUND),
        "PlaySound" => plain(B::PlaySound, T::Null, true, P_PLAY_SOUND),
        "PlayMusic" => plain(B::PlayMusic, T::Null, true, P_PLAY_MUSIC),
        "StopMusic" => plain(B::StopMusic, T::Null, true, &[]),
        "PauseMusic" => plain(B::PauseMusic, T::Null, true, &[]),
        "ResumeMusic" => plain(B::ResumeMusic, T::Null, true, &[]),
        "SetMusicVolume" => plain(B::SetMusicVolume, T::Null, true, P_VOLUME),
        "SetMasterVolume" => plain(B::SetMasterVolume, T::Null, true, P_VOLUME),
        "GetMasterVolume" => plain(B::GetMasterVolume, T::Float, false, &[]),

        "HSVColor" => plain(B::HSVColor, T::UnsignedInt, false, P_HSV),
        "LerpColor" => plain(B::LerpColor, T::UnsignedInt, false, P_LERP_COLOR),
        "ColorWithAlpha" => plain(B::ColorWithAlpha, T::UnsignedInt, false, P_COLOR_ALPHA),
        "EaseIn" => plain(B::EaseIn, T::Float, false, P_EASE),
        "EaseOut" => plain(B::EaseOut, T::Float, false, P_EASE),
        "EaseInOut" => plain(B::EaseInOut, T::Float, false, P_EASE),
        "Wrap" => numeric(B::Wrap, P_CLAMP),
        "MoveTowards" => plain(B::MoveTowards, T::Float, false, P_MOVE_TOWARDS),
        "Asin" => plain(B::Asin, T::Float, false, P_FLOAT),
        "Acos" => plain(B::Acos, T::Float, false, P_FLOAT),
        "Log" => plain(B::Log, T::Float, false, P_FLOAT),
        "Exp" => plain(B::Exp, T::Float, false, P_FLOAT),
        "Noise2D" => plain(B::Noise2D, T::Float, false, P_NOISE),

        "ShakeCamera" => plain(B::ShakeCamera, T::Null, true, P_SHAKE),
        "DisplayTextColoredAt" => plain(B::DisplayTextColoredAt, T::Null, true, P_DISPLAY_TEXT_COLORED),
        "DrawRoundedRectangleAt" => plain(B::DrawRoundedRectangleAt, T::Null, true, P_DRAW_ROUNDED),
        "DrawRoundedRectangleOutlineAt" => {
            plain(B::DrawRoundedRectangleOutlineAt, T::Null, true, P_DRAW_ROUNDED_OUTLINE)
        }
        _ => return None,
    };
    Some(info)
}

const fn plain(
    bytecode: BuiltinFunctionBytecode,
    return_type: TypeBytecode,
    is_nullable: bool,
    params: &'static [BuiltinParamInfo],
) -> BuiltinFunctionInfo {
    BuiltinFunctionInfo { bytecode, return_type, is_nullable, params, return_detail: ReturnDetail::Plain }
}

const fn numeric(bytecode: BuiltinFunctionBytecode, params: &'static [BuiltinParamInfo]) -> BuiltinFunctionInfo {
    BuiltinFunctionInfo {
        bytecode,
        return_type: TypeBytecode::Any,
        is_nullable: false,
        params,
        return_detail: ReturnDetail::Numeric,
    }
}

/// Builtin constants, `APICA::PI`: replaced by their value at compile time.
pub const BUILTIN_CONSTANTS: &[(&str, f64)] = &[
    ("PI", std::f64::consts::PI),
    ("TAU", std::f64::consts::TAU),
];

pub fn lookup_builtin_constant(name: &str) -> Option<f64> {
    BUILTIN_CONSTANTS.iter().find(|(n, _)| *n == name).map(|&(_, v)| v)
}

pub const ALL_BUILTIN_NAMES: &[&str] = &[
    "QuitApp",
    "LoadApp",
    "LoadNewApicaDistribuable",
    "GetInstalledApps",
    "GetAppVersion",
    "LoadAppIcon",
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
    "DrawSprite2DScaledAt",
    "DrawRectangleAt",
    "DrawRectangleOutlineAt",
    "DrawCircleAt",
    "DrawCircleOutlineAt",
    "DrawEllipseAt",
    "DrawEllipseOutlineAt",
    "DrawLineAt",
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
    "RandomInt",
    "RandomUint",
    "RandomFloat",
    "RandomFloatRange",
    "RandomBool",
    "Chance",
    "SetRandomSeed",
    "Abs",
    "Sign",
    "Min",
    "Max",
    "Clamp",
    "Sqrt",
    "Pow",
    "Floor",
    "Ceil",
    "Round",
    "Lerp",
    "Sin",
    "Cos",
    "Tan",
    "Atan2",
    "ToRadians",
    "ToDegrees",
    "Distance",
    "Angle",
    "ParseInt",
    "ParseUint",
    "ParseFloat",
    "GetMouseX",
    "GetMouseY",
    "GetMouseWheel",
    "IsMouseButtonJustReleased",
    "IsMouseButtonReleased",
    "IsMouseButtonJustPressed",
    "IsMouseButtonPressed",
    "GetWindowWidth",
    "GetWindowHeight",
    "GetRendererWidth",
    "GetRendererHeight",
    "GetFPS",
    "GetElapsedTime",
    "MeasureTextWidth",
    "MeasureTextHeight",
    "CheckRectsCollision",
    "CheckCirclesCollision",
    "CheckCircleRectCollision",
    "IsPointInRect",
    "IsPointInCircle",
    "DrawSprite2DExAt",
    "DrawTriangleAt",
    "DrawTriangleOutlineAt",
    "SetCamera",
    "ResetCamera",
    "GetMouseWorldX",
    "GetMouseWorldY",
    "RGBColor",
    "RGBAColor",
    "LoadSound",
    "UnloadSound",
    "PlaySound",
    "PlayMusic",
    "StopMusic",
    "PauseMusic",
    "ResumeMusic",
    "SetMusicVolume",
    "SetMasterVolume",
    "GetMasterVolume",
    "HSVColor",
    "LerpColor",
    "ColorWithAlpha",
    "EaseIn",
    "EaseOut",
    "EaseInOut",
    "Wrap",
    "MoveTowards",
    "Asin",
    "Acos",
    "Log",
    "Exp",
    "Noise2D",
    "ShakeCamera",
    "DisplayTextColoredAt",
    "DrawRoundedRectangleAt",
    "DrawRoundedRectangleOutlineAt",
];

/// Name of the builtin error constructor: `error(name: string!, details: string = null): error!`.
pub const ERROR_CONSTRUCTOR_NAME: &str = "error";
