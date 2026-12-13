use apica_common::bytecodes::{BuiltinFunctionBytecode, TypeBytecode};
use apica_common::constants::app_info::APP_INFO_STRUCT_NAME;
use apica_common::constants::move_result::MOVE_RESULT_STRUCT_NAME;
use apica_common::constants::particles::PARTICLE_CONFIG_STRUCT_NAME;
use apica_common::values::{HandleType, TypeValue};

#[derive(Debug, Clone, Copy)]
pub struct BuiltinParamInfo {
    pub name: &'static str,
    pub param_type: TypeBytecode,
    pub is_nullable: bool,
    pub is_variadic: bool,
    /// Enumeration whose values the parameter takes (`APICA::Key` for the keys); for a list, the
    /// one of its elements, and for a `struct`, its structure.
    pub enum_name: Option<&'static str>,
    /// Resource the parameter designates (`font`, `file`…), a `uint` at runtime.
    pub handle: Option<HandleType>,
    /// Type of the elements of a non-null list parameter (`param_type` is `list`).
    pub element: Option<TypeBytecode>,
}

impl BuiltinParamInfo {
    /// Type of the arguments the parameter accepts.
    pub fn type_value(&self) -> TypeValue {
        match (self.enum_name, self.handle, self.element) {
            (Some(name), _, _) if self.param_type == TypeBytecode::List => {
                let element = TypeValue::enumeration(name, false);
                TypeValue::with_contained(TypeBytecode::List, self.is_nullable, vec![element])
            }
            (Some(name), _, _) if self.param_type == TypeBytecode::Struct => {
                TypeValue::structure(name.to_string(), self.is_nullable)
            }
            (Some(name), _, _) => TypeValue::enumeration(name, self.is_nullable),
            (None, Some(handle), _) => TypeValue::handle(handle, self.is_nullable),
            (None, None, Some(element)) => TypeValue::with_contained(
                self.param_type,
                self.is_nullable,
                vec![TypeValue::new(element, false)],
            ),
            // A function that takes nothing, whatever it returns.
            (None, None, None) if self.param_type == TypeBytecode::Function => TypeValue::with_contained(
                TypeBytecode::Function,
                self.is_nullable,
                vec![TypeValue::new(TypeBytecode::Null, true)],
            ),
            // What `APICA::Tween` changes: any number, see `package_call`.
            (None, None, None) if self.param_type == TypeBytecode::Reference => TypeValue::with_contained(
                TypeBytecode::Reference,
                self.is_nullable,
                vec![TypeValue::new(TypeBytecode::Float, false)],
            ),
            (None, None, None) => TypeValue::new(self.param_type, self.is_nullable),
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
    /// An instance of this structure: `return_type` is `struct`.
    Structure(&'static str),
    /// A resource (`font`, `file`…): the type is the handle, `return_type` (`uint`)
    /// its runtime value.
    Handle(HandleType),
    /// A list of non-null strings: `return_type` is `list`.
    StringList,
    /// A list of non-null `uint`s: `return_type` is `list`.
    UintList,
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
            ReturnDetail::Handle(handle) => TypeValue::handle(handle, self.is_nullable),
            ReturnDetail::StringList => TypeValue::with_contained(
                self.return_type,
                self.is_nullable,
                vec![TypeValue::new(TypeBytecode::String, false)],
            ),
            ReturnDetail::UintList => TypeValue::with_contained(
                self.return_type,
                self.is_nullable,
                vec![TypeValue::new(TypeBytecode::UnsignedInt, false)],
            ),
            ReturnDetail::Structure(name) => TypeValue::structure(name.to_string(), self.is_nullable),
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
    handle: None,
    element: None,
}];
const P_APP_NAME: &[BuiltinParamInfo] = &[BuiltinParamInfo {
    name: "app_name",
    param_type: TypeBytecode::String,
    is_nullable: false,
    is_variadic: false,
    enum_name: None,
    handle: None,
    element: None,
}];
const P_VAR_ANY: &[BuiltinParamInfo] = &[BuiltinParamInfo {
    name: "args",
    param_type: TypeBytecode::Any,
    is_nullable: true,
    is_variadic: true,
    enum_name: None,
    handle: None,
    element: None,
}];
const P_TITLE: &[BuiltinParamInfo] = &[BuiltinParamInfo {
    name: "title",
    param_type: TypeBytecode::String,
    is_nullable: false,
    is_variadic: false,
    enum_name: None,
    handle: None,
    element: None,
}];
const P_RESIZABLE: &[BuiltinParamInfo] = &[BuiltinParamInfo {
    name: "resizable",
    param_type: TypeBytecode::Bool,
    is_nullable: false,
    is_variadic: false,
    enum_name: None,
    handle: None,
    element: None,
}];
const P_SIZE: &[BuiltinParamInfo] = &[
    BuiltinParamInfo { name: "width", param_type: TypeBytecode::UnsignedInt, is_nullable: false, is_variadic: false, enum_name: None, handle: None, element: None },
    BuiltinParamInfo { name: "height", param_type: TypeBytecode::UnsignedInt, is_nullable: false, is_variadic: false, enum_name: None, handle: None, element: None },
];
const P_KEY: &[BuiltinParamInfo] = &[BuiltinParamInfo {
    name: "key",
    param_type: TypeBytecode::UnsignedInt,
    is_nullable: false,
    is_variadic: false,
    enum_name: Some(crate::core::analyzer::KEY_ENUM_NAME),
    handle: None,
    element: None,
}];
const P_LOAD_SHEET: &[BuiltinParamInfo] = &[
    BuiltinParamInfo { name: "path", param_type: TypeBytecode::String, is_nullable: false, is_variadic: false, enum_name: None, handle: None, element: None },
    BuiltinParamInfo { name: "columns", param_type: TypeBytecode::UnsignedInt, is_nullable: false, is_variadic: false, enum_name: None, handle: None, element: None },
    BuiltinParamInfo { name: "rows", param_type: TypeBytecode::UnsignedInt, is_nullable: false, is_variadic: false, enum_name: None, handle: None, element: None },
];
const P_SHEET: &[BuiltinParamInfo] = &[BuiltinParamInfo {
    name: "spritesheet",
    param_type: TypeBytecode::UnsignedInt,
    is_nullable: false,
    is_variadic: false,
    enum_name: None,
    handle: Some(HandleType::Spritesheet),
    element: None,
}];
const P_DRAW_SPRITE: &[BuiltinParamInfo] = &[
    BuiltinParamInfo { name: "spritesheet", param_type: TypeBytecode::UnsignedInt, is_nullable: false, is_variadic: false, enum_name: None, handle: Some(HandleType::Spritesheet), element: None },
    BuiltinParamInfo { name: "frame", param_type: TypeBytecode::UnsignedInt, is_nullable: false, is_variadic: false, enum_name: None, handle: None, element: None },
    BuiltinParamInfo { name: "x", param_type: TypeBytecode::Float, is_nullable: false, is_variadic: false, enum_name: None, handle: None, element: None },
    BuiltinParamInfo { name: "y", param_type: TypeBytecode::Float, is_nullable: false, is_variadic: false, enum_name: None, handle: None, element: None },
];
const P_DRAW_RECT: &[BuiltinParamInfo] = &[
    BuiltinParamInfo { name: "x", param_type: TypeBytecode::Float, is_nullable: false, is_variadic: false, enum_name: None, handle: None, element: None },
    BuiltinParamInfo { name: "y", param_type: TypeBytecode::Float, is_nullable: false, is_variadic: false, enum_name: None, handle: None, element: None },
    BuiltinParamInfo { name: "width", param_type: TypeBytecode::Float, is_nullable: false, is_variadic: false, enum_name: None, handle: None, element: None },
    BuiltinParamInfo { name: "height", param_type: TypeBytecode::Float, is_nullable: false, is_variadic: false, enum_name: None, handle: None, element: None },
    BuiltinParamInfo { name: "color", param_type: TypeBytecode::UnsignedInt, is_nullable: false, is_variadic: false, enum_name: None, handle: Some(HandleType::Color), element: None },
];
const P_DRAW_RECT_OUTLINE: &[BuiltinParamInfo] = &[
    BuiltinParamInfo { name: "x", param_type: TypeBytecode::Float, is_nullable: false, is_variadic: false, enum_name: None, handle: None, element: None },
    BuiltinParamInfo { name: "y", param_type: TypeBytecode::Float, is_nullable: false, is_variadic: false, enum_name: None, handle: None, element: None },
    BuiltinParamInfo { name: "width", param_type: TypeBytecode::Float, is_nullable: false, is_variadic: false, enum_name: None, handle: None, element: None },
    BuiltinParamInfo { name: "height", param_type: TypeBytecode::Float, is_nullable: false, is_variadic: false, enum_name: None, handle: None, element: None },
    BuiltinParamInfo { name: "thickness", param_type: TypeBytecode::Float, is_nullable: false, is_variadic: false, enum_name: None, handle: None, element: None },
    BuiltinParamInfo { name: "color", param_type: TypeBytecode::UnsignedInt, is_nullable: false, is_variadic: false, enum_name: None, handle: Some(HandleType::Color), element: None },
];
const P_DRAW_CIRCLE: &[BuiltinParamInfo] = &[
    BuiltinParamInfo { name: "x", param_type: TypeBytecode::Float, is_nullable: false, is_variadic: false, enum_name: None, handle: None, element: None },
    BuiltinParamInfo { name: "y", param_type: TypeBytecode::Float, is_nullable: false, is_variadic: false, enum_name: None, handle: None, element: None },
    BuiltinParamInfo { name: "radius", param_type: TypeBytecode::Float, is_nullable: false, is_variadic: false, enum_name: None, handle: None, element: None },
    BuiltinParamInfo { name: "color", param_type: TypeBytecode::UnsignedInt, is_nullable: false, is_variadic: false, enum_name: None, handle: Some(HandleType::Color), element: None },
];
const P_DRAW_CIRCLE_OUTLINE: &[BuiltinParamInfo] = &[
    BuiltinParamInfo { name: "x", param_type: TypeBytecode::Float, is_nullable: false, is_variadic: false, enum_name: None, handle: None, element: None },
    BuiltinParamInfo { name: "y", param_type: TypeBytecode::Float, is_nullable: false, is_variadic: false, enum_name: None, handle: None, element: None },
    BuiltinParamInfo { name: "radius", param_type: TypeBytecode::Float, is_nullable: false, is_variadic: false, enum_name: None, handle: None, element: None },
    BuiltinParamInfo { name: "thickness", param_type: TypeBytecode::Float, is_nullable: false, is_variadic: false, enum_name: None, handle: None, element: None },
    BuiltinParamInfo { name: "color", param_type: TypeBytecode::UnsignedInt, is_nullable: false, is_variadic: false, enum_name: None, handle: Some(HandleType::Color), element: None },
];
const P_DRAW_ELLIPSE: &[BuiltinParamInfo] = &[
    BuiltinParamInfo { name: "x", param_type: TypeBytecode::Float, is_nullable: false, is_variadic: false, enum_name: None, handle: None, element: None },
    BuiltinParamInfo { name: "y", param_type: TypeBytecode::Float, is_nullable: false, is_variadic: false, enum_name: None, handle: None, element: None },
    BuiltinParamInfo { name: "radius_x", param_type: TypeBytecode::Float, is_nullable: false, is_variadic: false, enum_name: None, handle: None, element: None },
    BuiltinParamInfo { name: "radius_y", param_type: TypeBytecode::Float, is_nullable: false, is_variadic: false, enum_name: None, handle: None, element: None },
    BuiltinParamInfo { name: "color", param_type: TypeBytecode::UnsignedInt, is_nullable: false, is_variadic: false, enum_name: None, handle: Some(HandleType::Color), element: None },
];
const P_DRAW_ELLIPSE_OUTLINE: &[BuiltinParamInfo] = &[
    BuiltinParamInfo { name: "x", param_type: TypeBytecode::Float, is_nullable: false, is_variadic: false, enum_name: None, handle: None, element: None },
    BuiltinParamInfo { name: "y", param_type: TypeBytecode::Float, is_nullable: false, is_variadic: false, enum_name: None, handle: None, element: None },
    BuiltinParamInfo { name: "radius_x", param_type: TypeBytecode::Float, is_nullable: false, is_variadic: false, enum_name: None, handle: None, element: None },
    BuiltinParamInfo { name: "radius_y", param_type: TypeBytecode::Float, is_nullable: false, is_variadic: false, enum_name: None, handle: None, element: None },
    BuiltinParamInfo { name: "thickness", param_type: TypeBytecode::Float, is_nullable: false, is_variadic: false, enum_name: None, handle: None, element: None },
    BuiltinParamInfo { name: "color", param_type: TypeBytecode::UnsignedInt, is_nullable: false, is_variadic: false, enum_name: None, handle: Some(HandleType::Color), element: None },
];
const P_DRAW_LINE: &[BuiltinParamInfo] = &[
    BuiltinParamInfo { name: "x1", param_type: TypeBytecode::Float, is_nullable: false, is_variadic: false, enum_name: None, handle: None, element: None },
    BuiltinParamInfo { name: "y1", param_type: TypeBytecode::Float, is_nullable: false, is_variadic: false, enum_name: None, handle: None, element: None },
    BuiltinParamInfo { name: "x2", param_type: TypeBytecode::Float, is_nullable: false, is_variadic: false, enum_name: None, handle: None, element: None },
    BuiltinParamInfo { name: "y2", param_type: TypeBytecode::Float, is_nullable: false, is_variadic: false, enum_name: None, handle: None, element: None },
    BuiltinParamInfo { name: "thickness", param_type: TypeBytecode::Float, is_nullable: false, is_variadic: false, enum_name: None, handle: None, element: None },
    BuiltinParamInfo { name: "color", param_type: TypeBytecode::UnsignedInt, is_nullable: false, is_variadic: false, enum_name: None, handle: Some(HandleType::Color), element: None },
];
const P_DRAW_SPRITE_SCALED: &[BuiltinParamInfo] = &[
    BuiltinParamInfo { name: "spritesheet", param_type: TypeBytecode::UnsignedInt, is_nullable: false, is_variadic: false, enum_name: None, handle: Some(HandleType::Spritesheet), element: None },
    BuiltinParamInfo { name: "frame", param_type: TypeBytecode::UnsignedInt, is_nullable: false, is_variadic: false, enum_name: None, handle: None, element: None },
    BuiltinParamInfo { name: "x", param_type: TypeBytecode::Float, is_nullable: false, is_variadic: false, enum_name: None, handle: None, element: None },
    BuiltinParamInfo { name: "y", param_type: TypeBytecode::Float, is_nullable: false, is_variadic: false, enum_name: None, handle: None, element: None },
    BuiltinParamInfo { name: "width", param_type: TypeBytecode::Float, is_nullable: false, is_variadic: false, enum_name: None, handle: None, element: None },
    BuiltinParamInfo { name: "height", param_type: TypeBytecode::Float, is_nullable: false, is_variadic: false, enum_name: None, handle: None, element: None },
];
const P_LANG: &[BuiltinParamInfo] = &[BuiltinParamInfo {
    name: "language",
    param_type: TypeBytecode::String,
    is_nullable: false,
    is_variadic: false,
    enum_name: None,
    handle: None,
    element: None,
}];
const P_BIRTHDAY: &[BuiltinParamInfo] = &[BuiltinParamInfo {
    name: "birthday",
    param_type: TypeBytecode::String,
    is_nullable: false,
    is_variadic: false,
    enum_name: None,
    handle: None,
    element: None,
}];
const P_HOUR_FORMAT: &[BuiltinParamInfo] = &[BuiltinParamInfo {
    name: "hour_format",
    param_type: TypeBytecode::UnsignedInt,
    is_nullable: false,
    is_variadic: false,
    enum_name: Some(crate::core::analyzer::HOUR_FORMAT_ENUM_NAME),
    handle: None,
    element: None,
}];
const P_COLOR: &[BuiltinParamInfo] = &[BuiltinParamInfo {
    name: "color",
    param_type: TypeBytecode::UnsignedInt,
    is_nullable: false,
    is_variadic: false,
    enum_name: None,
    handle: Some(HandleType::Color),
    element: None,
}];
const P_FMT_DT: &[BuiltinParamInfo] = &[
    BuiltinParamInfo { name: "timestamp", param_type: TypeBytecode::UnsignedInt, is_nullable: false, is_variadic: false, enum_name: None, handle: None, element: None },
    BuiltinParamInfo { name: "format", param_type: TypeBytecode::String, is_nullable: false, is_variadic: false, enum_name: None, handle: None, element: None },
];
const P_FMT: &[BuiltinParamInfo] = &[BuiltinParamInfo {
    name: "format",
    param_type: TypeBytecode::String,
    is_nullable: false,
    is_variadic: false,
    enum_name: None,
    handle: None,
    element: None,
}];
const P_FONT: &[BuiltinParamInfo] = &[BuiltinParamInfo {
    name: "font",
    param_type: TypeBytecode::UnsignedInt,
    is_nullable: false,
    is_variadic: false,
    enum_name: None,
    handle: Some(HandleType::Font),
    element: None,
}];
const P_DISPLAY_TEXT: &[BuiltinParamInfo] = &[
    BuiltinParamInfo { name: "font", param_type: TypeBytecode::UnsignedInt, is_nullable: false, is_variadic: false, enum_name: None, handle: Some(HandleType::Font), element: None },
    BuiltinParamInfo { name: "text", param_type: TypeBytecode::String, is_nullable: false, is_variadic: false, enum_name: None, handle: None, element: None },
    BuiltinParamInfo { name: "x", param_type: TypeBytecode::Float, is_nullable: false, is_variadic: false, enum_name: None, handle: None, element: None },
    BuiltinParamInfo { name: "y", param_type: TypeBytecode::Float, is_nullable: false, is_variadic: false, enum_name: None, handle: None, element: None },
    BuiltinParamInfo { name: "size", param_type: TypeBytecode::Float, is_nullable: false, is_variadic: false, enum_name: None, handle: None, element: None },
];
const P_LOAD_SHADER: &[BuiltinParamInfo] = &[
    BuiltinParamInfo { name: "vertex_path", param_type: TypeBytecode::String, is_nullable: true, is_variadic: false, enum_name: None, handle: None, element: None },
    BuiltinParamInfo { name: "fragment_path", param_type: TypeBytecode::String, is_nullable: true, is_variadic: false, enum_name: None, handle: None, element: None },
];
const P_SHADER: &[BuiltinParamInfo] = &[BuiltinParamInfo {
    name: "shader",
    param_type: TypeBytecode::UnsignedInt,
    is_nullable: false,
    is_variadic: false,
    enum_name: None,
    handle: Some(HandleType::Shader),
    element: None,
}];

/// Non-null parameter `name` of type `param_type`.
const fn param(name: &'static str, param_type: TypeBytecode) -> BuiltinParamInfo {
    BuiltinParamInfo { name, param_type, is_nullable: false, is_variadic: false, enum_name: None, handle: None, element: None }
}

/// Non-null parameter `name` designating a resource of type `handle`.
const fn handle(name: &'static str, handle: HandleType) -> BuiltinParamInfo {
    BuiltinParamInfo {
        name,
        param_type: TypeBytecode::UnsignedInt,
        is_nullable: false,
        is_variadic: false,
        enum_name: None,
        handle: Some(handle),
        element: None,
    }
}

/// Non-null parameter `name` taking a value of the builtin enumeration `enum_name`.
const fn member(name: &'static str, enum_name: &'static str) -> BuiltinParamInfo {
    BuiltinParamInfo { enum_name: Some(enum_name), ..param(name, TypeBytecode::UnsignedInt) }
}

/// Non-null parameter `name` taking a non-null list of non-null `element`s.
const fn list_of(name: &'static str, element: TypeBytecode) -> BuiltinParamInfo {
    BuiltinParamInfo { element: Some(element), ..param(name, TypeBytecode::List) }
}

/// Non-null parameter `name` taking a non-null list of values of the enumeration `enum_name`.
const fn members(name: &'static str, enum_name: &'static str) -> BuiltinParamInfo {
    BuiltinParamInfo { enum_name: Some(enum_name), ..param(name, TypeBytecode::List) }
}

/// Non-null parameter `name` taking an instance of the builtin structure `struct_name`.
const fn instance(name: &'static str, struct_name: &'static str) -> BuiltinParamInfo {
    BuiltinParamInfo { enum_name: Some(struct_name), ..param(name, TypeBytecode::Struct) }
}

const P_AFTER: &[BuiltinParamInfo] = &[param("delay", TypeBytecode::Float), param("action", TypeBytecode::Function)];
const P_EVERY: &[BuiltinParamInfo] = &[param("interval", TypeBytecode::Float), param("action", TypeBytecode::Function)];
const P_TWEEN: &[BuiltinParamInfo] = &[
    param("target", TypeBytecode::Reference),
    param("end", TypeBytecode::Float),
    param("duration", TypeBytecode::Float),
    member("easing", crate::core::analyzer::EASING_ENUM_NAME),
];
const P_TIMER: &[BuiltinParamInfo] = &[handle("timer", HandleType::Timer)];
const P_EMIT_PARTICLES: &[BuiltinParamInfo] = &[
    param("x", TypeBytecode::Float),
    param("y", TypeBytecode::Float),
    instance("config", PARTICLE_CONFIG_STRUCT_NAME),
];
const P_FIND_PATH: &[BuiltinParamInfo] = &[
    list_of("tiles", TypeBytecode::UnsignedInt),
    param("columns", TypeBytecode::UnsignedInt),
    param("start", TypeBytecode::UnsignedInt),
    param("end", TypeBytecode::UnsignedInt),
    list_of("solids", TypeBytecode::UnsignedInt),
];
const P_BIND_ACTION: &[BuiltinParamInfo] = &[
    param("name", TypeBytecode::String),
    members("keys", crate::core::analyzer::KEY_ENUM_NAME),
    members("buttons", crate::core::analyzer::GAMEPAD_BUTTON_ENUM_NAME),
];
const P_ACTION: &[BuiltinParamInfo] = &[param("name", TypeBytecode::String)];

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
    handle("font", HandleType::Font),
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
    handle("spritesheet", HandleType::Spritesheet),
    param("frame", TypeBytecode::UnsignedInt),
    param("x", TypeBytecode::Float),
    param("y", TypeBytecode::Float),
    param("width", TypeBytecode::Float),
    param("height", TypeBytecode::Float),
    param("rotation", TypeBytecode::Float),
    param("flip_x", TypeBytecode::Bool),
    param("flip_y", TypeBytecode::Bool),
    handle("tint", HandleType::Color),
];
const P_DRAW_TRIANGLE: &[BuiltinParamInfo] = &[
    param("x1", TypeBytecode::Float),
    param("y1", TypeBytecode::Float),
    param("x2", TypeBytecode::Float),
    param("y2", TypeBytecode::Float),
    param("x3", TypeBytecode::Float),
    param("y3", TypeBytecode::Float),
    handle("color", HandleType::Color),
];
const P_DRAW_TRIANGLE_OUTLINE: &[BuiltinParamInfo] = &[
    param("x1", TypeBytecode::Float),
    param("y1", TypeBytecode::Float),
    param("x2", TypeBytecode::Float),
    param("y2", TypeBytecode::Float),
    param("x3", TypeBytecode::Float),
    param("y3", TypeBytecode::Float),
    param("thickness", TypeBytecode::Float),
    handle("color", HandleType::Color),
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
const P_SOUND: &[BuiltinParamInfo] = &[handle("sound", HandleType::Sound)];
const P_PLAY_SOUND: &[BuiltinParamInfo] =
    &[handle("sound", HandleType::Sound), param("volume", TypeBytecode::Float)];
const P_PLAY_MUSIC: &[BuiltinParamInfo] = &[
    handle("sound", HandleType::Sound),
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
    handle("from", HandleType::Color),
    handle("to", HandleType::Color),
    param("t", TypeBytecode::Float),
];
const P_COLOR_ALPHA: &[BuiltinParamInfo] =
    &[handle("color", HandleType::Color), param("alpha", TypeBytecode::UnsignedInt)];
const P_ARGB: &[BuiltinParamInfo] = &[param("argb", TypeBytecode::UnsignedInt)];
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
    handle("font", HandleType::Font),
    param("text", TypeBytecode::String),
    param("x", TypeBytecode::Float),
    param("y", TypeBytecode::Float),
    param("size", TypeBytecode::Float),
    handle("color", HandleType::Color),
];
const P_DRAW_ROUNDED: &[BuiltinParamInfo] = &[
    param("x", TypeBytecode::Float),
    param("y", TypeBytecode::Float),
    param("width", TypeBytecode::Float),
    param("height", TypeBytecode::Float),
    param("radius", TypeBytecode::Float),
    handle("color", HandleType::Color),
];
const P_DRAW_ROUNDED_OUTLINE: &[BuiltinParamInfo] = &[
    param("x", TypeBytecode::Float),
    param("y", TypeBytecode::Float),
    param("width", TypeBytecode::Float),
    param("height", TypeBytecode::Float),
    param("radius", TypeBytecode::Float),
    param("thickness", TypeBytecode::Float),
    handle("color", HandleType::Color),
];
const P_OPEN_FILE: &[BuiltinParamInfo] = &[
    param("path", TypeBytecode::String),
    BuiltinParamInfo {
        name: "mode",
        param_type: TypeBytecode::UnsignedInt,
        is_nullable: false,
        is_variadic: false,
        enum_name: Some(crate::core::analyzer::FILE_MODE_ENUM_NAME),
        handle: None,
        element: None,
    },
];
const P_FILE: &[BuiltinParamInfo] = &[handle("file", HandleType::File)];
const P_WRITE_FILE: &[BuiltinParamInfo] = &[handle("file", HandleType::File), param("text", TypeBytecode::String)];
const P_DIRECTORY: &[BuiltinParamInfo] = &[param("directory", TypeBytecode::String)];
const P_MOUSE_BUTTON: &[BuiltinParamInfo] = &[BuiltinParamInfo {
    name: "button",
    param_type: TypeBytecode::UnsignedInt,
    is_nullable: false,
    is_variadic: false,
    enum_name: Some(crate::core::analyzer::MOUSE_BUTTON_ENUM_NAME),
    handle: None,
    element: None,
}];

const P_TEXT_ALIGNED: &[BuiltinParamInfo] = &[
    handle("font", HandleType::Font),
    param("text", TypeBytecode::String),
    param("x", TypeBytecode::Float),
    param("y", TypeBytecode::Float),
    param("size", TypeBytecode::Float),
    member("align", crate::core::analyzer::TEXT_ALIGN_ENUM_NAME),
    handle("color", HandleType::Color),
];
const P_TEXT_WRAPPED: &[BuiltinParamInfo] = &[
    handle("font", HandleType::Font),
    param("text", TypeBytecode::String),
    param("x", TypeBytecode::Float),
    param("y", TypeBytecode::Float),
    param("max_width", TypeBytecode::Float),
    param("size", TypeBytecode::Float),
    handle("color", HandleType::Color),
];
const P_MEASURE_WRAPPED: &[BuiltinParamInfo] = &[
    handle("font", HandleType::Font),
    param("text", TypeBytecode::String),
    param("max_width", TypeBytecode::Float),
    param("size", TypeBytecode::Float),
];
const P_RECT: &[BuiltinParamInfo] = &[
    param("x", TypeBytecode::Float),
    param("y", TypeBytecode::Float),
    param("width", TypeBytecode::Float),
    param("height", TypeBytecode::Float),
];
const P_LINES: &[BuiltinParamInfo] = &[
    param("ax1", TypeBytecode::Float),
    param("ay1", TypeBytecode::Float),
    param("ax2", TypeBytecode::Float),
    param("ay2", TypeBytecode::Float),
    param("bx1", TypeBytecode::Float),
    param("by1", TypeBytecode::Float),
    param("bx2", TypeBytecode::Float),
    param("by2", TypeBytecode::Float),
];
const P_LINE_RECT: &[BuiltinParamInfo] = &[
    param("x1", TypeBytecode::Float),
    param("y1", TypeBytecode::Float),
    param("x2", TypeBytecode::Float),
    param("y2", TypeBytecode::Float),
    param("x", TypeBytecode::Float),
    param("y", TypeBytecode::Float),
    param("width", TypeBytecode::Float),
    param("height", TypeBytecode::Float),
];
const P_POINT_POLYGON: &[BuiltinParamInfo] = &[
    param("px", TypeBytecode::Float),
    param("py", TypeBytecode::Float),
    list_of("points", TypeBytecode::Float),
];
const P_VIBRATE: &[BuiltinParamInfo] = &[
    param("gamepad", TypeBytecode::UnsignedInt),
    param("strength", TypeBytecode::Float),
    param("seconds", TypeBytecode::Float),
];
const P_BLEND_MODE: &[BuiltinParamInfo] = &[member("mode", crate::core::analyzer::BLEND_MODE_ENUM_NAME)];
const P_FROM_TO: &[BuiltinParamInfo] = &[param("from", TypeBytecode::String), param("to", TypeBytecode::String)];

const P_SHADER_FLOAT: &[BuiltinParamInfo] = &[
    handle("shader", HandleType::Shader),
    param("index", TypeBytecode::UnsignedInt),
    param("value", TypeBytecode::Float),
];
const P_SHADER_COLOR: &[BuiltinParamInfo] = &[
    handle("shader", HandleType::Shader),
    param("index", TypeBytecode::UnsignedInt),
    handle("color", HandleType::Color),
];
const P_TILEMAP: &[BuiltinParamInfo] = &[
    handle("spritesheet", HandleType::Spritesheet),
    list_of("tiles", TypeBytecode::Int),
    param("columns", TypeBytecode::UnsignedInt),
    param("x", TypeBytecode::Float),
    param("y", TypeBytecode::Float),
    param("tile_width", TypeBytecode::Float),
    param("tile_height", TypeBytecode::Float),
];
const P_DRAW_SPRITE_REGION: &[BuiltinParamInfo] = &[
    handle("spritesheet", HandleType::Spritesheet),
    param("source_x", TypeBytecode::Float),
    param("source_y", TypeBytecode::Float),
    param("source_width", TypeBytecode::Float),
    param("source_height", TypeBytecode::Float),
    param("x", TypeBytecode::Float),
    param("y", TypeBytecode::Float),
    param("width", TypeBytecode::Float),
    param("height", TypeBytecode::Float),
];
const P_DRAW_GRADIENT: &[BuiltinParamInfo] = &[
    param("x", TypeBytecode::Float),
    param("y", TypeBytecode::Float),
    param("width", TypeBytecode::Float),
    param("height", TypeBytecode::Float),
    handle("from", HandleType::Color),
    handle("to", HandleType::Color),
    param("vertical", TypeBytecode::Bool),
];
const P_KEY_NAME: &[BuiltinParamInfo] = &[member("key", crate::core::analyzer::KEY_ENUM_NAME)];
const P_MOVE_RECT: &[BuiltinParamInfo] = &[
    param("x", TypeBytecode::Float),
    param("y", TypeBytecode::Float),
    param("width", TypeBytecode::Float),
    param("height", TypeBytecode::Float),
    param("dx", TypeBytecode::Float),
    param("dy", TypeBytecode::Float),
    list_of("obstacles", TypeBytecode::Float),
];
const P_MOVE_RECT_IN_TILEMAP: &[BuiltinParamInfo] = &[
    param("x", TypeBytecode::Float),
    param("y", TypeBytecode::Float),
    param("width", TypeBytecode::Float),
    param("height", TypeBytecode::Float),
    param("dx", TypeBytecode::Float),
    param("dy", TypeBytecode::Float),
    list_of("tiles", TypeBytecode::Int),
    param("columns", TypeBytecode::UnsignedInt),
    param("tile_width", TypeBytecode::Float),
    param("tile_height", TypeBytecode::Float),
    list_of("solid_tiles", TypeBytecode::Int),
];
const P_ANIMATION_FRAME: &[BuiltinParamInfo] = &[
    param("first", TypeBytecode::UnsignedInt),
    param("count", TypeBytecode::UnsignedInt),
    param("fps", TypeBytecode::Float),
    param("time", TypeBytecode::Float),
    param("looping", TypeBytecode::Bool),
];
const P_WORLD_POINT: &[BuiltinParamInfo] = &[param("x", TypeBytecode::Float), param("y", TypeBytecode::Float)];
const P_CAMERA_BOUNDS: &[BuiltinParamInfo] = &[
    param("x", TypeBytecode::Float),
    param("y", TypeBytecode::Float),
    param("width", TypeBytecode::Float),
    param("height", TypeBytecode::Float),
];
const P_CAMERA_ROTATION: &[BuiltinParamInfo] = &[param("angle", TypeBytecode::Float)];
const P_SOUND_PAN: &[BuiltinParamInfo] = &[handle("sound", HandleType::Sound), param("pan", TypeBytecode::Float)];
const P_FADE: &[BuiltinParamInfo] = &[param("volume", TypeBytecode::Float), param("seconds", TypeBytecode::Float)];

const P_GAMEPAD: &[BuiltinParamInfo] = &[param("gamepad", TypeBytecode::UnsignedInt)];
const P_GAMEPAD_BUTTON: &[BuiltinParamInfo] = &[
    param("gamepad", TypeBytecode::UnsignedInt),
    member("button", crate::core::analyzer::GAMEPAD_BUTTON_ENUM_NAME),
];
const P_GAMEPAD_AXIS: &[BuiltinParamInfo] = &[
    param("gamepad", TypeBytecode::UnsignedInt),
    member("axis", crate::core::analyzer::GAMEPAD_AXIS_ENUM_NAME),
];
const P_FULLSCREEN: &[BuiltinParamInfo] = &[param("fullscreen", TypeBytecode::Bool)];
const P_VISIBLE: &[BuiltinParamInfo] = &[param("visible", TypeBytecode::Bool)];
const P_SOUND_PITCH: &[BuiltinParamInfo] = &[handle("sound", HandleType::Sound), param("pitch", TypeBytecode::Float)];
const P_SECONDS: &[BuiltinParamInfo] = &[param("seconds", TypeBytecode::Float)];
const P_COLOR_AMOUNT: &[BuiltinParamInfo] = &[handle("color", HandleType::Color), param("amount", TypeBytecode::Float)];
const P_DRAW_PIXEL: &[BuiltinParamInfo] =
    &[param("x", TypeBytecode::Float), param("y", TypeBytecode::Float), handle("color", HandleType::Color)];
const P_DRAW_POLYGON: &[BuiltinParamInfo] = &[list_of("points", TypeBytecode::Float), handle("color", HandleType::Color)];
const P_DRAW_POLYGON_OUTLINE: &[BuiltinParamInfo] = &[
    list_of("points", TypeBytecode::Float),
    param("thickness", TypeBytecode::Float),
    handle("color", HandleType::Color),
];
const P_DRAW_ARC: &[BuiltinParamInfo] = &[
    param("x", TypeBytecode::Float),
    param("y", TypeBytecode::Float),
    param("radius", TypeBytecode::Float),
    param("start_angle", TypeBytecode::Float),
    param("end_angle", TypeBytecode::Float),
    param("thickness", TypeBytecode::Float),
    handle("color", HandleType::Color),
];
const P_DRAW_SECTOR: &[BuiltinParamInfo] = &[
    param("x", TypeBytecode::Float),
    param("y", TypeBytecode::Float),
    param("radius", TypeBytecode::Float),
    param("start_angle", TypeBytecode::Float),
    param("end_angle", TypeBytecode::Float),
    handle("color", HandleType::Color),
];
const P_CANVAS: &[BuiltinParamInfo] = &[handle("canvas", HandleType::Canvas)];
const P_CLEAR_CANVAS: &[BuiltinParamInfo] = &[handle("canvas", HandleType::Canvas), handle("color", HandleType::Color)];
const P_DRAW_CANVAS: &[BuiltinParamInfo] =
    &[handle("canvas", HandleType::Canvas), param("x", TypeBytecode::Float), param("y", TypeBytecode::Float)];
const P_DRAW_CANVAS_EX: &[BuiltinParamInfo] = &[
    handle("canvas", HandleType::Canvas),
    param("x", TypeBytecode::Float),
    param("y", TypeBytecode::Float),
    param("width", TypeBytecode::Float),
    param("height", TypeBytecode::Float),
    param("rotation", TypeBytecode::Float),
    param("flip_x", TypeBytecode::Bool),
    param("flip_y", TypeBytecode::Bool),
    handle("tint", HandleType::Color),
];
const P_SMOOTH_STEP: &[BuiltinParamInfo] =
    &[param("edge0", TypeBytecode::Float), param("edge1", TypeBytecode::Float), param("x", TypeBytecode::Float)];
const P_HYPOT: &[BuiltinParamInfo] = &[param("x", TypeBytecode::Float), param("y", TypeBytecode::Float)];
const P_REMAP: &[BuiltinParamInfo] = &[
    param("value", TypeBytecode::Float),
    param("from_min", TypeBytecode::Float),
    param("from_max", TypeBytecode::Float),
    param("to_min", TypeBytecode::Float),
    param("to_max", TypeBytecode::Float),
];
const P_FORMAT_FLOAT: &[BuiltinParamInfo] = &[param("x", TypeBytecode::Float), param("decimals", TypeBytecode::UnsignedInt)];

pub fn lookup_builtin_function(name: &str) -> Option<BuiltinFunctionInfo> {
    use BuiltinFunctionBytecode as B;
    use TypeBytecode as T;
    use ReturnDetail as R;
    let info = match name {
        "QuitApp" => BuiltinFunctionInfo { bytecode: B::QuitApplication, return_type: T::Null, is_nullable: true, params: &[], return_detail: R::Plain },
        "LoadApp" => BuiltinFunctionInfo { bytecode: B::LoadApplication, return_type: T::Null, is_nullable: true, params: P_PATH, return_detail: R::Plain },
        "LoadNewApicaDistribuable" => BuiltinFunctionInfo { bytecode: B::LoadNewApicaDistribuable, return_type: T::String, is_nullable: true, params: &[], return_detail: R::Plain },
        "GetInstalledApps" => BuiltinFunctionInfo { bytecode: B::GetInstalledApps, return_type: T::List, is_nullable: false, params: &[], return_detail: R::StructList(APP_INFO_STRUCT_NAME) },
        "LoadAppIcon" => BuiltinFunctionInfo { bytecode: B::LoadAppIcon, return_type: T::UnsignedInt, is_nullable: true, params: P_APP_NAME, return_detail: R::Handle(HandleType::Spritesheet) },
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
        "SetWindowClearColor" => BuiltinFunctionInfo { bytecode: B::SetWindowClearColor, return_type: T::Null, is_nullable: true, params: P_COLOR, return_detail: R::Plain },
        "SetWindowSize" => BuiltinFunctionInfo { bytecode: B::SetWindowSize, return_type: T::Null, is_nullable: true, params: P_SIZE, return_detail: R::Plain },

        "IsKeyJustReleased" => BuiltinFunctionInfo { bytecode: B::IsKeyJustReleased, return_type: T::Bool, is_nullable: false, params: P_KEY, return_detail: R::Plain },
        "IsKeyReleased" => BuiltinFunctionInfo { bytecode: B::IsKeyReleased, return_type: T::Bool, is_nullable: false, params: P_KEY, return_detail: R::Plain },
        "IsKeyJustPressed" => BuiltinFunctionInfo { bytecode: B::IsKeyJustPressed, return_type: T::Bool, is_nullable: false, params: P_KEY, return_detail: R::Plain },
        "IsKeyPressed" => BuiltinFunctionInfo { bytecode: B::IsKeyPressed, return_type: T::Bool, is_nullable: false, params: P_KEY, return_detail: R::Plain },

        "LoadSpritesheet2D" => BuiltinFunctionInfo { bytecode: B::LoadSpritesheet2D, return_type: T::UnsignedInt, is_nullable: false, params: P_LOAD_SHEET, return_detail: R::Handle(HandleType::Spritesheet) },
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
        "GetSystemFavoriteColor" => resource(B::GetSystemFavoriteColor, HandleType::Color, &[]),

        "GetDeltaTime" => BuiltinFunctionInfo { bytecode: B::GetDeltaTime, return_type: T::Float, is_nullable: false, params: &[], return_detail: R::Plain },
        "GetFormattedDateTime" => BuiltinFunctionInfo { bytecode: B::GetFormattedDateTime, return_type: T::String, is_nullable: false, params: P_FMT_DT, return_detail: R::Plain },
        "GetActualFormattedDateTime" => BuiltinFunctionInfo { bytecode: B::GetActualFormattedDateTime, return_type: T::String, is_nullable: false, params: P_FMT, return_detail: R::Plain },
        "GetActualMilliTimestamp" => BuiltinFunctionInfo { bytecode: B::GetActualMilliTimestamp, return_type: T::UnsignedInt, is_nullable: false, params: &[], return_detail: R::Plain },

        "LoadFont" => BuiltinFunctionInfo { bytecode: B::LoadFont, return_type: T::UnsignedInt, is_nullable: false, params: P_PATH, return_detail: R::Handle(HandleType::Font) },
        "UnloadFont" => BuiltinFunctionInfo { bytecode: B::UnloadFont, return_type: T::Null, is_nullable: true, params: P_FONT, return_detail: R::Plain },
        "DisplayTextAt" => BuiltinFunctionInfo { bytecode: B::DisplayTextAt, return_type: T::Null, is_nullable: true, params: P_DISPLAY_TEXT, return_detail: R::Plain },

        "LoadShader" => BuiltinFunctionInfo { bytecode: B::LoadShader, return_type: T::UnsignedInt, is_nullable: false, params: P_LOAD_SHADER, return_detail: R::Handle(HandleType::Shader) },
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
        "RGBColor" => resource(B::RGBColor, HandleType::Color, P_RGB_COLOR),
        "RGBAColor" => resource(B::RGBAColor, HandleType::Color, P_RGBA),

        "LoadSound" => resource(B::LoadSound, HandleType::Sound, P_PATH),
        "UnloadSound" => plain(B::UnloadSound, T::Null, true, P_SOUND),
        "PlaySound" => plain(B::PlaySound, T::Null, true, P_PLAY_SOUND),
        "PlayMusic" => plain(B::PlayMusic, T::Null, true, P_PLAY_MUSIC),
        "StopMusic" => plain(B::StopMusic, T::Null, true, &[]),
        "PauseMusic" => plain(B::PauseMusic, T::Null, true, &[]),
        "ResumeMusic" => plain(B::ResumeMusic, T::Null, true, &[]),
        "SetMusicVolume" => plain(B::SetMusicVolume, T::Null, true, P_VOLUME),
        "SetMasterVolume" => plain(B::SetMasterVolume, T::Null, true, P_VOLUME),
        "GetMasterVolume" => plain(B::GetMasterVolume, T::Float, false, &[]),

        "HSVColor" => resource(B::HSVColor, HandleType::Color, P_HSV),
        "LerpColor" => resource(B::LerpColor, HandleType::Color, P_LERP_COLOR),
        "ColorWithAlpha" => resource(B::ColorWithAlpha, HandleType::Color, P_COLOR_ALPHA),
        "HexColor" => resource(B::HexColor, HandleType::Color, P_ARGB),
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

        "OpenFile" => resource(B::OpenFile, HandleType::File, P_OPEN_FILE),
        "CloseFile" => plain(B::CloseFile, T::Null, true, P_FILE),
        "ReadFile" => plain(B::ReadFile, T::String, false, P_FILE),
        "ReadLine" => plain(B::ReadLine, T::String, true, P_FILE),
        "WriteFile" => plain(B::WriteFile, T::Null, true, P_WRITE_FILE),
        "WriteLine" => plain(B::WriteLine, T::Null, true, P_WRITE_FILE),
        "FileExists" => plain(B::FileExists, T::Bool, false, P_PATH),
        "DeleteFile" => plain(B::DeleteFile, T::Null, true, P_PATH),
        "ListFiles" => BuiltinFunctionInfo {
            bytecode: B::ListFiles,
            return_type: T::List,
            is_nullable: false,
            params: P_DIRECTORY,
            return_detail: R::StringList,
        },
        "CreateDirectory" => plain(B::CreateDirectory, T::Null, true, P_PATH),

        "GetCharPressed" => plain(B::GetCharPressed, T::Char, true, &[]),
        "IsGamepadConnected" => plain(B::IsGamepadConnected, T::Bool, false, P_GAMEPAD),
        "IsGamepadButtonPressed" => plain(B::IsGamepadButtonPressed, T::Bool, false, P_GAMEPAD_BUTTON),
        "IsGamepadButtonJustPressed" => plain(B::IsGamepadButtonJustPressed, T::Bool, false, P_GAMEPAD_BUTTON),
        "IsGamepadButtonJustReleased" => plain(B::IsGamepadButtonJustReleased, T::Bool, false, P_GAMEPAD_BUTTON),
        "IsGamepadButtonReleased" => plain(B::IsGamepadButtonReleased, T::Bool, false, P_GAMEPAD_BUTTON),
        "GetGamepadAxis" => plain(B::GetGamepadAxis, T::Float, false, P_GAMEPAD_AXIS),
        "SetFullscreen" => plain(B::SetFullscreen, T::Null, true, P_FULLSCREEN),
        "IsFullscreen" => plain(B::IsFullscreen, T::Bool, false, &[]),
        "SetCursorVisible" => plain(B::SetCursorVisible, T::Null, true, P_VISIBLE),
        "GetClipboardText" => plain(B::GetClipboardText, T::String, true, &[]),
        "SetClipboardText" => plain(B::SetClipboardText, T::Null, true, P_TEXT),

        "StopSound" => plain(B::StopSound, T::Null, true, P_SOUND),
        "SetSoundPitch" => plain(B::SetSoundPitch, T::Null, true, P_SOUND_PITCH),
        "IsSoundPlaying" => plain(B::IsSoundPlaying, T::Bool, false, P_SOUND),
        "IsMusicPlaying" => plain(B::IsMusicPlaying, T::Bool, false, &[]),
        "GetMusicPosition" => plain(B::GetMusicPosition, T::Float, false, &[]),
        "SeekMusic" => plain(B::SeekMusic, T::Null, true, P_SECONDS),

        "GetColorRed" => plain(B::GetColorRed, T::UnsignedInt, false, P_COLOR),
        "GetColorGreen" => plain(B::GetColorGreen, T::UnsignedInt, false, P_COLOR),
        "GetColorBlue" => plain(B::GetColorBlue, T::UnsignedInt, false, P_COLOR),
        "GetColorAlpha" => plain(B::GetColorAlpha, T::UnsignedInt, false, P_COLOR),
        "LightenColor" => resource(B::LightenColor, HandleType::Color, P_COLOR_AMOUNT),
        "DarkenColor" => resource(B::DarkenColor, HandleType::Color, P_COLOR_AMOUNT),
        "InvertColor" => resource(B::InvertColor, HandleType::Color, P_COLOR),

        "DrawPixelAt" => plain(B::DrawPixelAt, T::Null, true, P_DRAW_PIXEL),
        "DrawPolygonAt" => plain(B::DrawPolygonAt, T::Null, true, P_DRAW_POLYGON),
        "DrawPolygonOutlineAt" => plain(B::DrawPolygonOutlineAt, T::Null, true, P_DRAW_POLYGON_OUTLINE),
        "DrawArcAt" => plain(B::DrawArcAt, T::Null, true, P_DRAW_ARC),
        "DrawSectorAt" => plain(B::DrawSectorAt, T::Null, true, P_DRAW_SECTOR),
        "CreateCanvas" => resource(B::CreateCanvas, HandleType::Canvas, P_SIZE),
        "UnloadCanvas" => plain(B::UnloadCanvas, T::Null, true, P_CANVAS),
        "BeginCanvas" => plain(B::BeginCanvas, T::Null, true, P_CANVAS),
        "EndCanvas" => plain(B::EndCanvas, T::Null, true, &[]),
        "ClearCanvas" => plain(B::ClearCanvas, T::Null, true, P_CLEAR_CANVAS),
        "DrawCanvasAt" => plain(B::DrawCanvasAt, T::Null, true, P_DRAW_CANVAS),
        "DrawCanvasExAt" => plain(B::DrawCanvasExAt, T::Null, true, P_DRAW_CANVAS_EX),

        "SmoothStep" => plain(B::SmoothStep, T::Float, false, P_SMOOTH_STEP),
        "Fract" => plain(B::Fract, T::Float, false, P_FLOAT),
        "Hypot" => plain(B::Hypot, T::Float, false, P_HYPOT),
        "Remap" => plain(B::Remap, T::Float, false, P_REMAP),
        "FormatFloat" => plain(B::FormatFloat, T::String, false, P_FORMAT_FLOAT),
        "GetActualTimestamp" => plain(B::GetActualTimestamp, T::UnsignedInt, false, &[]),

        "DisplayTextAlignedAt" => plain(B::DisplayTextAlignedAt, T::Null, true, P_TEXT_ALIGNED),
        "DisplayTextWrappedAt" => plain(B::DisplayTextWrappedAt, T::Null, true, P_TEXT_WRAPPED),
        "MeasureWrappedTextHeight" => plain(B::MeasureWrappedTextHeight, T::Float, false, P_MEASURE_WRAPPED),
        "BeginClip" => plain(B::BeginClip, T::Null, true, P_RECT),
        "EndClip" => plain(B::EndClip, T::Null, true, &[]),

        "UninstallApp" => plain(B::UninstallApp, T::Null, true, P_APP_NAME),
        "IsWindowFocused" => plain(B::IsWindowFocused, T::Bool, false, &[]),
        "GetAppName" => plain(B::GetAppName, T::String, false, &[]),
        "GetOwnVersion" => plain(B::GetOwnVersion, T::String, false, &[]),

        "CheckLinesCollision" => plain(B::CheckLinesCollision, T::Bool, false, P_LINES),
        "CheckLineRectCollision" => plain(B::CheckLineRectCollision, T::Bool, false, P_LINE_RECT),
        "IsPointInPolygon" => plain(B::IsPointInPolygon, T::Bool, false, P_POINT_POLYGON),
        "GetMouseDeltaX" => plain(B::GetMouseDeltaX, T::Float, false, &[]),
        "GetMouseDeltaY" => plain(B::GetMouseDeltaY, T::Float, false, &[]),
        "VibrateGamepad" => plain(B::VibrateGamepad, T::Null, true, P_VIBRATE),
        "SetBlendMode" => plain(B::SetBlendMode, T::Null, true, P_BLEND_MODE),

        "RenameFile" => plain(B::RenameFile, T::Null, true, P_FROM_TO),
        "CopyFile" => plain(B::CopyFile, T::Null, true, P_FROM_TO),
        "DirectoryExists" => plain(B::DirectoryExists, T::Bool, false, P_PATH),
        "GetFileSize" => plain(B::GetFileSize, T::UnsignedInt, false, P_PATH),

        "SetShaderFloat" => plain(B::SetShaderFloat, T::Null, true, P_SHADER_FLOAT),
        "SetShaderColor" => plain(B::SetShaderColor, T::Null, true, P_SHADER_COLOR),
        "DrawTilemapAt" => plain(B::DrawTilemapAt, T::Null, true, P_TILEMAP),
        "DrawSprite2DRegionAt" => plain(B::DrawSprite2DRegionAt, T::Null, true, P_DRAW_SPRITE_REGION),
        "DrawGradientRectangleAt" => plain(B::DrawGradientRectangleAt, T::Null, true, P_DRAW_GRADIENT),
        "SaveScreenshot" => plain(B::SaveScreenshot, T::Null, true, P_PATH),
        "GetLastKeyPressed" => BuiltinFunctionInfo {
            bytecode: B::GetLastKeyPressed,
            return_type: T::UnsignedInt,
            is_nullable: true,
            params: &[],
            return_detail: R::Enumeration(crate::core::analyzer::KEY_ENUM_NAME),
        },
        "GetKeyName" => plain(B::GetKeyName, T::String, false, P_KEY_NAME),
        "MoveRect" => BuiltinFunctionInfo {
            bytecode: B::MoveRect,
            return_type: T::Struct,
            is_nullable: false,
            params: P_MOVE_RECT,
            return_detail: R::Structure(MOVE_RESULT_STRUCT_NAME),
        },
        "SetSoundPan" => plain(B::SetSoundPan, T::Null, true, P_SOUND_PAN),
        "FadeMusic" => plain(B::FadeMusic, T::Null, true, P_FADE),
        "GetMusicLength" => plain(B::GetMusicLength, T::Float, true, &[]),

        "MoveRectInTilemap" => BuiltinFunctionInfo {
            bytecode: B::MoveRectInTilemap,
            return_type: T::Struct,
            is_nullable: false,
            params: P_MOVE_RECT_IN_TILEMAP,
            return_detail: R::Structure(MOVE_RESULT_STRUCT_NAME),
        },
        "GetAnimationFrame" => plain(B::GetAnimationFrame, T::UnsignedInt, false, P_ANIMATION_FRAME),
        "WorldToScreenX" => plain(B::WorldToScreenX, T::Float, false, P_WORLD_POINT),
        "WorldToScreenY" => plain(B::WorldToScreenY, T::Float, false, P_WORLD_POINT),
        "SetCameraBounds" => plain(B::SetCameraBounds, T::Null, true, P_CAMERA_BOUNDS),
        "SetCameraRotation" => plain(B::SetCameraRotation, T::Null, true, P_CAMERA_ROTATION),

        "After" => resource(B::After, HandleType::Timer, P_AFTER),
        "Every" => resource(B::Every, HandleType::Timer, P_EVERY),
        "Tween" => resource(B::Tween, HandleType::Timer, P_TWEEN),
        "CancelTimer" => plain(B::CancelTimer, T::Null, true, P_TIMER),
        "IsTimerActive" => plain(B::IsTimerActive, T::Bool, false, P_TIMER),
        "ParticleConfig" => BuiltinFunctionInfo {
            bytecode: B::ParticleConfig,
            return_type: T::Struct,
            is_nullable: false,
            params: &[],
            return_detail: R::Structure(PARTICLE_CONFIG_STRUCT_NAME),
        },
        "EmitParticles" => plain(B::EmitParticles, T::Null, true, P_EMIT_PARTICLES),
        "DrawParticles" => plain(B::DrawParticles, T::Null, true, &[]),
        "ClearParticles" => plain(B::ClearParticles, T::Null, true, &[]),
        "GetParticleCount" => plain(B::GetParticleCount, T::UnsignedInt, false, &[]),
        "FindPath" => BuiltinFunctionInfo {
            bytecode: B::FindPath,
            return_type: T::List,
            is_nullable: false,
            params: P_FIND_PATH,
            return_detail: R::UintList,
        },
        "BindAction" => plain(B::BindAction, T::Null, true, P_BIND_ACTION),
        "IsActionPressed" => plain(B::IsActionPressed, T::Bool, false, P_ACTION),
        "IsActionJustPressed" => plain(B::IsActionJustPressed, T::Bool, false, P_ACTION),
        "IsActionJustReleased" => plain(B::IsActionJustReleased, T::Bool, false, P_ACTION),
        "IsActionReleased" => plain(B::IsActionReleased, T::Bool, false, P_ACTION),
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

/// A function giving a non-null value of the builtin type `handle`.
const fn resource(
    bytecode: BuiltinFunctionBytecode,
    handle: HandleType,
    params: &'static [BuiltinParamInfo],
) -> BuiltinFunctionInfo {
    BuiltinFunctionInfo {
        bytecode,
        return_type: TypeBytecode::UnsignedInt,
        is_nullable: false,
        params,
        return_detail: ReturnDetail::Handle(handle),
    }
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

/// Value of a builtin constant.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum BuiltinConstant {
    Float(f64),
    /// A resource given by the system (`APICA::DEFAULT_FONT`).
    Handle(HandleType, u64),
}

impl BuiltinConstant {
    pub fn value(self) -> apica_common::values::Value {
        use apica_common::values::Value;
        match self {
            Self::Float(f) => Value::Float(Some(f)),
            Self::Handle(_, id) => Value::UnsignedInteger(Some(id)),
        }
    }

    pub fn type_value(self) -> TypeValue {
        match self {
            Self::Float(_) => TypeValue::new(TypeBytecode::Float, false),
            Self::Handle(handle, _) => TypeValue::handle(handle, false),
        }
    }

    /// The value as written in source code.
    pub fn repr(self) -> String {
        match self {
            Self::Float(f) => f.to_string(),
            Self::Handle(HandleType::Color, argb) => format!("0x{argb:08X}"),
            Self::Handle(_, id) => id.to_string(),
        }
    }
}

/// Builtin constants, `APICA::PI`: replaced by their value at compile time.
pub const BUILTIN_CONSTANTS: &[(&str, BuiltinConstant)] = &[
    ("PI", BuiltinConstant::Float(std::f64::consts::PI)),
    ("TAU", BuiltinConstant::Float(std::f64::consts::TAU)),
    // The built-in 8×8 font: the renderer draws any unknown font with it.
    ("DEFAULT_FONT", BuiltinConstant::Handle(HandleType::Font, 0)),
    // Colours, `0xAARRGGBB`.
    ("WHITE", BuiltinConstant::Handle(HandleType::Color, 0xFFFF_FFFF)),
    ("BLACK", BuiltinConstant::Handle(HandleType::Color, 0xFF00_0000)),
    ("TRANSPARENT", BuiltinConstant::Handle(HandleType::Color, 0x0000_0000)),
    ("GRAY", BuiltinConstant::Handle(HandleType::Color, 0xFF80_8080)),
    ("LIGHT_GRAY", BuiltinConstant::Handle(HandleType::Color, 0xFFC0_C0C0)),
    ("DARK_GRAY", BuiltinConstant::Handle(HandleType::Color, 0xFF40_4040)),
    ("RED", BuiltinConstant::Handle(HandleType::Color, 0xFFFF_0000)),
    ("GREEN", BuiltinConstant::Handle(HandleType::Color, 0xFF00_FF00)),
    ("BLUE", BuiltinConstant::Handle(HandleType::Color, 0xFF00_00FF)),
    ("YELLOW", BuiltinConstant::Handle(HandleType::Color, 0xFFFF_FF00)),
    ("CYAN", BuiltinConstant::Handle(HandleType::Color, 0xFF00_FFFF)),
    ("MAGENTA", BuiltinConstant::Handle(HandleType::Color, 0xFFFF_00FF)),
    ("ORANGE", BuiltinConstant::Handle(HandleType::Color, 0xFFFF_A500)),
    ("PURPLE", BuiltinConstant::Handle(HandleType::Color, 0xFF80_0080)),
    ("PINK", BuiltinConstant::Handle(HandleType::Color, 0xFFFF_C0CB)),
    ("BROWN", BuiltinConstant::Handle(HandleType::Color, 0xFF8B_4513)),
];

pub fn lookup_builtin_constant(name: &str) -> Option<BuiltinConstant> {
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
    "OpenFile",
    "CloseFile",
    "ReadFile",
    "ReadLine",
    "WriteFile",
    "WriteLine",
    "FileExists",
    "DeleteFile",
    "ListFiles",
    "CreateDirectory",
    "HexColor",
    "GetCharPressed",
    "IsGamepadConnected",
    "IsGamepadButtonPressed",
    "IsGamepadButtonJustPressed",
    "IsGamepadButtonJustReleased",
    "IsGamepadButtonReleased",
    "GetGamepadAxis",
    "SetFullscreen",
    "IsFullscreen",
    "SetCursorVisible",
    "GetClipboardText",
    "SetClipboardText",
    "StopSound",
    "SetSoundPitch",
    "IsSoundPlaying",
    "IsMusicPlaying",
    "GetMusicPosition",
    "SeekMusic",
    "GetColorRed",
    "GetColorGreen",
    "GetColorBlue",
    "GetColorAlpha",
    "LightenColor",
    "DarkenColor",
    "InvertColor",
    "DrawPixelAt",
    "DrawPolygonAt",
    "DrawPolygonOutlineAt",
    "DrawArcAt",
    "DrawSectorAt",
    "CreateCanvas",
    "UnloadCanvas",
    "BeginCanvas",
    "EndCanvas",
    "ClearCanvas",
    "DrawCanvasAt",
    "DrawCanvasExAt",
    "SmoothStep",
    "Fract",
    "Hypot",
    "Remap",
    "FormatFloat",
    "GetActualTimestamp",
    "DisplayTextAlignedAt",
    "DisplayTextWrappedAt",
    "MeasureWrappedTextHeight",
    "BeginClip",
    "EndClip",
    "UninstallApp",
    "IsWindowFocused",
    "GetAppName",
    "GetOwnVersion",
    "CheckLinesCollision",
    "CheckLineRectCollision",
    "IsPointInPolygon",
    "GetMouseDeltaX",
    "GetMouseDeltaY",
    "VibrateGamepad",
    "SetBlendMode",
    "RenameFile",
    "CopyFile",
    "DirectoryExists",
    "GetFileSize",
    "SetShaderFloat",
    "SetShaderColor",
    "DrawTilemapAt",
    "DrawSprite2DRegionAt",
    "DrawGradientRectangleAt",
    "SaveScreenshot",
    "GetLastKeyPressed",
    "GetKeyName",
    "MoveRect",
    "SetSoundPan",
    "FadeMusic",
    "GetMusicLength",
    "MoveRectInTilemap",
    "GetAnimationFrame",
    "WorldToScreenX",
    "WorldToScreenY",
    "SetCameraBounds",
    "SetCameraRotation",
    "After",
    "Every",
    "Tween",
    "CancelTimer",
    "IsTimerActive",
    "ParticleConfig",
    "EmitParticles",
    "DrawParticles",
    "ClearParticles",
    "GetParticleCount",
    "FindPath",
    "BindAction",
    "IsActionPressed",
    "IsActionJustPressed",
    "IsActionJustReleased",
    "IsActionReleased",
];

/// Name of the builtin error constructor: `error(name: string!, details: string = null): error!`.
pub const ERROR_CONSTRUCTOR_NAME: &str = "error";
