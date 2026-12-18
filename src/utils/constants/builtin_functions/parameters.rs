//! The parameters of the builtin functions.

use apica_common::bytecodes::TypeBytecode;
use apica_common::constants::graphics::particles::PARTICLE_CONFIG_STRUCT_NAME;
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

pub(super) const P_PATH: &[BuiltinParamInfo] = &[BuiltinParamInfo {
    name: "path",
    param_type: TypeBytecode::String,
    is_nullable: false,
    is_variadic: false,
    enum_name: None,
    handle: None,
    element: None,
}];
pub(super) const P_APP_NAME: &[BuiltinParamInfo] = &[BuiltinParamInfo {
    name: "app_name",
    param_type: TypeBytecode::String,
    is_nullable: false,
    is_variadic: false,
    enum_name: None,
    handle: None,
    element: None,
}];
pub(super) const P_VAR_ANY: &[BuiltinParamInfo] = &[BuiltinParamInfo {
    name: "args",
    param_type: TypeBytecode::Any,
    is_nullable: true,
    is_variadic: true,
    enum_name: None,
    handle: None,
    element: None,
}];
pub(super) const P_TITLE: &[BuiltinParamInfo] = &[BuiltinParamInfo {
    name: "title",
    param_type: TypeBytecode::String,
    is_nullable: false,
    is_variadic: false,
    enum_name: None,
    handle: None,
    element: None,
}];
pub(super) const P_RESIZABLE: &[BuiltinParamInfo] = &[BuiltinParamInfo {
    name: "resizable",
    param_type: TypeBytecode::Bool,
    is_nullable: false,
    is_variadic: false,
    enum_name: None,
    handle: None,
    element: None,
}];
pub(super) const P_SIZE: &[BuiltinParamInfo] = &[
    BuiltinParamInfo { name: "width", param_type: TypeBytecode::UnsignedInt, is_nullable: false, is_variadic: false, enum_name: None, handle: None, element: None },
    BuiltinParamInfo { name: "height", param_type: TypeBytecode::UnsignedInt, is_nullable: false, is_variadic: false, enum_name: None, handle: None, element: None },
];
pub(super) const P_KEY: &[BuiltinParamInfo] = &[BuiltinParamInfo {
    name: "key",
    param_type: TypeBytecode::UnsignedInt,
    is_nullable: false,
    is_variadic: false,
    enum_name: Some(crate::core::analyzer::KEY_ENUM_NAME),
    handle: None,
    element: None,
}];
pub(super) const P_LOAD_SHEET: &[BuiltinParamInfo] = &[
    BuiltinParamInfo { name: "path", param_type: TypeBytecode::String, is_nullable: false, is_variadic: false, enum_name: None, handle: None, element: None },
    BuiltinParamInfo { name: "columns", param_type: TypeBytecode::UnsignedInt, is_nullable: false, is_variadic: false, enum_name: None, handle: None, element: None },
    BuiltinParamInfo { name: "rows", param_type: TypeBytecode::UnsignedInt, is_nullable: false, is_variadic: false, enum_name: None, handle: None, element: None },
];
pub(super) const P_SHEET: &[BuiltinParamInfo] = &[BuiltinParamInfo {
    name: "spritesheet",
    param_type: TypeBytecode::UnsignedInt,
    is_nullable: false,
    is_variadic: false,
    enum_name: None,
    handle: Some(HandleType::Spritesheet),
    element: None,
}];
pub(super) const P_DRAW_SPRITE: &[BuiltinParamInfo] = &[
    BuiltinParamInfo { name: "spritesheet", param_type: TypeBytecode::UnsignedInt, is_nullable: false, is_variadic: false, enum_name: None, handle: Some(HandleType::Spritesheet), element: None },
    BuiltinParamInfo { name: "frame", param_type: TypeBytecode::UnsignedInt, is_nullable: false, is_variadic: false, enum_name: None, handle: None, element: None },
    BuiltinParamInfo { name: "x", param_type: TypeBytecode::Float, is_nullable: false, is_variadic: false, enum_name: None, handle: None, element: None },
    BuiltinParamInfo { name: "y", param_type: TypeBytecode::Float, is_nullable: false, is_variadic: false, enum_name: None, handle: None, element: None },
];
pub(super) const P_DRAW_RECT: &[BuiltinParamInfo] = &[
    BuiltinParamInfo { name: "x", param_type: TypeBytecode::Float, is_nullable: false, is_variadic: false, enum_name: None, handle: None, element: None },
    BuiltinParamInfo { name: "y", param_type: TypeBytecode::Float, is_nullable: false, is_variadic: false, enum_name: None, handle: None, element: None },
    BuiltinParamInfo { name: "width", param_type: TypeBytecode::Float, is_nullable: false, is_variadic: false, enum_name: None, handle: None, element: None },
    BuiltinParamInfo { name: "height", param_type: TypeBytecode::Float, is_nullable: false, is_variadic: false, enum_name: None, handle: None, element: None },
    BuiltinParamInfo { name: "color", param_type: TypeBytecode::UnsignedInt, is_nullable: false, is_variadic: false, enum_name: None, handle: Some(HandleType::Color), element: None },
];
pub(super) const P_DRAW_RECT_OUTLINE: &[BuiltinParamInfo] = &[
    BuiltinParamInfo { name: "x", param_type: TypeBytecode::Float, is_nullable: false, is_variadic: false, enum_name: None, handle: None, element: None },
    BuiltinParamInfo { name: "y", param_type: TypeBytecode::Float, is_nullable: false, is_variadic: false, enum_name: None, handle: None, element: None },
    BuiltinParamInfo { name: "width", param_type: TypeBytecode::Float, is_nullable: false, is_variadic: false, enum_name: None, handle: None, element: None },
    BuiltinParamInfo { name: "height", param_type: TypeBytecode::Float, is_nullable: false, is_variadic: false, enum_name: None, handle: None, element: None },
    BuiltinParamInfo { name: "thickness", param_type: TypeBytecode::Float, is_nullable: false, is_variadic: false, enum_name: None, handle: None, element: None },
    BuiltinParamInfo { name: "color", param_type: TypeBytecode::UnsignedInt, is_nullable: false, is_variadic: false, enum_name: None, handle: Some(HandleType::Color), element: None },
];
pub(super) const P_DRAW_CIRCLE: &[BuiltinParamInfo] = &[
    BuiltinParamInfo { name: "x", param_type: TypeBytecode::Float, is_nullable: false, is_variadic: false, enum_name: None, handle: None, element: None },
    BuiltinParamInfo { name: "y", param_type: TypeBytecode::Float, is_nullable: false, is_variadic: false, enum_name: None, handle: None, element: None },
    BuiltinParamInfo { name: "radius", param_type: TypeBytecode::Float, is_nullable: false, is_variadic: false, enum_name: None, handle: None, element: None },
    BuiltinParamInfo { name: "color", param_type: TypeBytecode::UnsignedInt, is_nullable: false, is_variadic: false, enum_name: None, handle: Some(HandleType::Color), element: None },
];
pub(super) const P_DRAW_CIRCLE_OUTLINE: &[BuiltinParamInfo] = &[
    BuiltinParamInfo { name: "x", param_type: TypeBytecode::Float, is_nullable: false, is_variadic: false, enum_name: None, handle: None, element: None },
    BuiltinParamInfo { name: "y", param_type: TypeBytecode::Float, is_nullable: false, is_variadic: false, enum_name: None, handle: None, element: None },
    BuiltinParamInfo { name: "radius", param_type: TypeBytecode::Float, is_nullable: false, is_variadic: false, enum_name: None, handle: None, element: None },
    BuiltinParamInfo { name: "thickness", param_type: TypeBytecode::Float, is_nullable: false, is_variadic: false, enum_name: None, handle: None, element: None },
    BuiltinParamInfo { name: "color", param_type: TypeBytecode::UnsignedInt, is_nullable: false, is_variadic: false, enum_name: None, handle: Some(HandleType::Color), element: None },
];
pub(super) const P_DRAW_ELLIPSE: &[BuiltinParamInfo] = &[
    BuiltinParamInfo { name: "x", param_type: TypeBytecode::Float, is_nullable: false, is_variadic: false, enum_name: None, handle: None, element: None },
    BuiltinParamInfo { name: "y", param_type: TypeBytecode::Float, is_nullable: false, is_variadic: false, enum_name: None, handle: None, element: None },
    BuiltinParamInfo { name: "radius_x", param_type: TypeBytecode::Float, is_nullable: false, is_variadic: false, enum_name: None, handle: None, element: None },
    BuiltinParamInfo { name: "radius_y", param_type: TypeBytecode::Float, is_nullable: false, is_variadic: false, enum_name: None, handle: None, element: None },
    BuiltinParamInfo { name: "color", param_type: TypeBytecode::UnsignedInt, is_nullable: false, is_variadic: false, enum_name: None, handle: Some(HandleType::Color), element: None },
];
pub(super) const P_DRAW_ELLIPSE_OUTLINE: &[BuiltinParamInfo] = &[
    BuiltinParamInfo { name: "x", param_type: TypeBytecode::Float, is_nullable: false, is_variadic: false, enum_name: None, handle: None, element: None },
    BuiltinParamInfo { name: "y", param_type: TypeBytecode::Float, is_nullable: false, is_variadic: false, enum_name: None, handle: None, element: None },
    BuiltinParamInfo { name: "radius_x", param_type: TypeBytecode::Float, is_nullable: false, is_variadic: false, enum_name: None, handle: None, element: None },
    BuiltinParamInfo { name: "radius_y", param_type: TypeBytecode::Float, is_nullable: false, is_variadic: false, enum_name: None, handle: None, element: None },
    BuiltinParamInfo { name: "thickness", param_type: TypeBytecode::Float, is_nullable: false, is_variadic: false, enum_name: None, handle: None, element: None },
    BuiltinParamInfo { name: "color", param_type: TypeBytecode::UnsignedInt, is_nullable: false, is_variadic: false, enum_name: None, handle: Some(HandleType::Color), element: None },
];
pub(super) const P_DRAW_LINE: &[BuiltinParamInfo] = &[
    BuiltinParamInfo { name: "x1", param_type: TypeBytecode::Float, is_nullable: false, is_variadic: false, enum_name: None, handle: None, element: None },
    BuiltinParamInfo { name: "y1", param_type: TypeBytecode::Float, is_nullable: false, is_variadic: false, enum_name: None, handle: None, element: None },
    BuiltinParamInfo { name: "x2", param_type: TypeBytecode::Float, is_nullable: false, is_variadic: false, enum_name: None, handle: None, element: None },
    BuiltinParamInfo { name: "y2", param_type: TypeBytecode::Float, is_nullable: false, is_variadic: false, enum_name: None, handle: None, element: None },
    BuiltinParamInfo { name: "thickness", param_type: TypeBytecode::Float, is_nullable: false, is_variadic: false, enum_name: None, handle: None, element: None },
    BuiltinParamInfo { name: "color", param_type: TypeBytecode::UnsignedInt, is_nullable: false, is_variadic: false, enum_name: None, handle: Some(HandleType::Color), element: None },
];
pub(super) const P_DRAW_SPRITE_SCALED: &[BuiltinParamInfo] = &[
    BuiltinParamInfo { name: "spritesheet", param_type: TypeBytecode::UnsignedInt, is_nullable: false, is_variadic: false, enum_name: None, handle: Some(HandleType::Spritesheet), element: None },
    BuiltinParamInfo { name: "frame", param_type: TypeBytecode::UnsignedInt, is_nullable: false, is_variadic: false, enum_name: None, handle: None, element: None },
    BuiltinParamInfo { name: "x", param_type: TypeBytecode::Float, is_nullable: false, is_variadic: false, enum_name: None, handle: None, element: None },
    BuiltinParamInfo { name: "y", param_type: TypeBytecode::Float, is_nullable: false, is_variadic: false, enum_name: None, handle: None, element: None },
    BuiltinParamInfo { name: "width", param_type: TypeBytecode::Float, is_nullable: false, is_variadic: false, enum_name: None, handle: None, element: None },
    BuiltinParamInfo { name: "height", param_type: TypeBytecode::Float, is_nullable: false, is_variadic: false, enum_name: None, handle: None, element: None },
];
pub(super) const P_LANG: &[BuiltinParamInfo] = &[BuiltinParamInfo {
    name: "language",
    param_type: TypeBytecode::String,
    is_nullable: false,
    is_variadic: false,
    enum_name: None,
    handle: None,
    element: None,
}];
pub(super) const P_BIRTHDAY: &[BuiltinParamInfo] = &[BuiltinParamInfo {
    name: "birthday",
    param_type: TypeBytecode::String,
    is_nullable: false,
    is_variadic: false,
    enum_name: None,
    handle: None,
    element: None,
}];
pub(super) const P_HOUR_FORMAT: &[BuiltinParamInfo] = &[BuiltinParamInfo {
    name: "hour_format",
    param_type: TypeBytecode::UnsignedInt,
    is_nullable: false,
    is_variadic: false,
    enum_name: Some(crate::core::analyzer::HOUR_FORMAT_ENUM_NAME),
    handle: None,
    element: None,
}];
pub(super) const P_COLOR: &[BuiltinParamInfo] = &[BuiltinParamInfo {
    name: "color",
    param_type: TypeBytecode::UnsignedInt,
    is_nullable: false,
    is_variadic: false,
    enum_name: None,
    handle: Some(HandleType::Color),
    element: None,
}];
pub(super) const P_FMT_DT: &[BuiltinParamInfo] = &[
    BuiltinParamInfo { name: "timestamp", param_type: TypeBytecode::UnsignedInt, is_nullable: false, is_variadic: false, enum_name: None, handle: None, element: None },
    BuiltinParamInfo { name: "format", param_type: TypeBytecode::String, is_nullable: false, is_variadic: false, enum_name: None, handle: None, element: None },
];
pub(super) const P_FMT: &[BuiltinParamInfo] = &[BuiltinParamInfo {
    name: "format",
    param_type: TypeBytecode::String,
    is_nullable: false,
    is_variadic: false,
    enum_name: None,
    handle: None,
    element: None,
}];
pub(super) const P_FONT: &[BuiltinParamInfo] = &[BuiltinParamInfo {
    name: "font",
    param_type: TypeBytecode::UnsignedInt,
    is_nullable: false,
    is_variadic: false,
    enum_name: None,
    handle: Some(HandleType::Font),
    element: None,
}];
pub(super) const P_DISPLAY_TEXT: &[BuiltinParamInfo] = &[
    BuiltinParamInfo { name: "font", param_type: TypeBytecode::UnsignedInt, is_nullable: false, is_variadic: false, enum_name: None, handle: Some(HandleType::Font), element: None },
    BuiltinParamInfo { name: "text", param_type: TypeBytecode::String, is_nullable: false, is_variadic: false, enum_name: None, handle: None, element: None },
    BuiltinParamInfo { name: "x", param_type: TypeBytecode::Float, is_nullable: false, is_variadic: false, enum_name: None, handle: None, element: None },
    BuiltinParamInfo { name: "y", param_type: TypeBytecode::Float, is_nullable: false, is_variadic: false, enum_name: None, handle: None, element: None },
    BuiltinParamInfo { name: "size", param_type: TypeBytecode::Float, is_nullable: false, is_variadic: false, enum_name: None, handle: None, element: None },
];
pub(super) const P_LOAD_SHADER: &[BuiltinParamInfo] = &[
    BuiltinParamInfo { name: "vertex_path", param_type: TypeBytecode::String, is_nullable: true, is_variadic: false, enum_name: None, handle: None, element: None },
    BuiltinParamInfo { name: "fragment_path", param_type: TypeBytecode::String, is_nullable: true, is_variadic: false, enum_name: None, handle: None, element: None },
];
pub(super) const P_SHADER: &[BuiltinParamInfo] = &[BuiltinParamInfo {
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
pub(super) const fn handle(name: &'static str, handle: HandleType) -> BuiltinParamInfo {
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

// Since 0.14.0.
pub(super) const P_GET_MONITOR_COUNT: &[BuiltinParamInfo] = &[];
pub(super) const P_GET_MONITOR_WIDTH: &[BuiltinParamInfo] = &[param("monitor", TypeBytecode::UnsignedInt)];
pub(super) const P_GET_MONITOR_HEIGHT: &[BuiltinParamInfo] = &[param("monitor", TypeBytecode::UnsignedInt)];
pub(super) const P_GET_MONITOR_REFRESH_RATE: &[BuiltinParamInfo] = &[param("monitor", TypeBytecode::UnsignedInt)];
pub(super) const P_SET_WINDOW_POSITION: &[BuiltinParamInfo] = &[param("x", TypeBytecode::Int), param("y", TypeBytecode::Int)];
pub(super) const P_GET_WINDOW_X: &[BuiltinParamInfo] = &[];
pub(super) const P_GET_WINDOW_Y: &[BuiltinParamInfo] = &[];
pub(super) const P_CENTER_WINDOW: &[BuiltinParamInfo] = &[];
pub(super) const P_SET_TARGET_F_P_S: &[BuiltinParamInfo] = &[param("fps", TypeBytecode::UnsignedInt)];
pub(super) const P_SET_V_SYNC: &[BuiltinParamInfo] = &[param("enabled", TypeBytecode::Bool)];
pub(super) const P_SET_WINDOW_ICON: &[BuiltinParamInfo] = &[param("path", TypeBytecode::String)];
pub(super) const P_MINIMIZE_WINDOW: &[BuiltinParamInfo] = &[];
pub(super) const P_MAXIMIZE_WINDOW: &[BuiltinParamInfo] = &[];
pub(super) const P_RESTORE_WINDOW: &[BuiltinParamInfo] = &[];
pub(super) const P_IS_WINDOW_MINIMIZED: &[BuiltinParamInfo] = &[];
pub(super) const P_IS_WINDOW_MAXIMIZED: &[BuiltinParamInfo] = &[];
pub(super) const P_REQUEST_WINDOW_ATTENTION: &[BuiltinParamInfo] = &[];
pub(super) const P_SET_RENDERER_SIZE: &[BuiltinParamInfo] = &[param("width", TypeBytecode::UnsignedInt), param("height", TypeBytecode::UnsignedInt)];
pub(super) const P_SET_SCALING_MODE: &[BuiltinParamInfo] = &[member("mode", "APICA::ScalingMode")];
pub(super) const P_SET_KEEP_SCREEN_ON: &[BuiltinParamInfo] = &[param("enabled", TypeBytecode::Bool)];
pub(super) const P_GET_D_P_I_SCALE: &[BuiltinParamInfo] = &[];
pub(super) const P_FLASH_SCREEN: &[BuiltinParamInfo] = &[handle("color", HandleType::Color), param("duration", TypeBytecode::Float)];
pub(super) const P_FADE_SCREEN: &[BuiltinParamInfo] = &[handle("color", HandleType::Color), param("duration", TypeBytecode::Float)];
pub(super) const P_CREATE_EMITTER: &[BuiltinParamInfo] = &[instance("config", "APICA::ParticleConfig"), param("x", TypeBytecode::Float), param("y", TypeBytecode::Float), param("rate", TypeBytecode::Float)];
pub(super) const P_MOVE_EMITTER: &[BuiltinParamInfo] = &[handle("emitter", HandleType::Emitter), param("x", TypeBytecode::Float), param("y", TypeBytecode::Float)];
pub(super) const P_STOP_EMITTER: &[BuiltinParamInfo] = &[handle("emitter", HandleType::Emitter)];
pub(super) const P_IS_KEY_REPEATED: &[BuiltinParamInfo] = &[member("key", "APICA::Key")];
pub(super) const P_GET_TYPED_TEXT: &[BuiltinParamInfo] = &[];
pub(super) const P_GET_PRESSED_KEYS: &[BuiltinParamInfo] = &[];
pub(super) const P_GET_KEY_HOLD_TIME: &[BuiltinParamInfo] = &[member("key", "APICA::Key")];
pub(super) const P_IS_ANY_KEY_PRESSED: &[BuiltinParamInfo] = &[];
pub(super) const P_SET_MOUSE_POSITION: &[BuiltinParamInfo] = &[param("x", TypeBytecode::Float), param("y", TypeBytecode::Float)];
pub(super) const P_SET_MOUSE_LOCKED: &[BuiltinParamInfo] = &[param("locked", TypeBytecode::Bool)];
pub(super) const P_SET_CURSOR: &[BuiltinParamInfo] = &[member("shape", "APICA::CursorShape")];
pub(super) const P_SET_CURSOR_IMAGE: &[BuiltinParamInfo] = &[BuiltinParamInfo { is_nullable: true, ..handle("spritesheet", HandleType::Spritesheet) }, param("frame", TypeBytecode::UnsignedInt)];
pub(super) const P_IS_MOUSE_IN_WINDOW: &[BuiltinParamInfo] = &[];
pub(super) const P_IS_DOUBLE_CLICKED: &[BuiltinParamInfo] = &[member("button", "APICA::MouseButton")];
pub(super) const P_IS_MOUSE_DRAGGING: &[BuiltinParamInfo] = &[member("button", "APICA::MouseButton")];
pub(super) const P_GET_DRAG_START_X: &[BuiltinParamInfo] = &[];
pub(super) const P_GET_DRAG_START_Y: &[BuiltinParamInfo] = &[];
pub(super) const P_GET_MOUSE_WHEEL_X: &[BuiltinParamInfo] = &[];
pub(super) const P_GET_GAMEPAD_NAME: &[BuiltinParamInfo] = &[param("pad", TypeBytecode::UnsignedInt)];
pub(super) const P_GET_GAMEPAD_COUNT: &[BuiltinParamInfo] = &[];
pub(super) const P_SET_GAMEPAD_DEADZONE: &[BuiltinParamInfo] = &[param("deadzone", TypeBytecode::Float)];
pub(super) const P_GET_LAST_GAMEPAD_BUTTON: &[BuiltinParamInfo] = &[param("pad", TypeBytecode::UnsignedInt)];
pub(super) const P_GET_LAST_INPUT_DEVICE: &[BuiltinParamInfo] = &[];
pub(super) const P_PARSE_COLOR: &[BuiltinParamInfo] = &[param("text", TypeBytecode::String)];
pub(super) const P_COLOR_TO_HEX: &[BuiltinParamInfo] = &[handle("color", HandleType::Color)];
pub(super) const P_DRAW_POLYLINE_AT: &[BuiltinParamInfo] = &[list_of("points", TypeBytecode::Float), param("thickness", TypeBytecode::Float), handle("color", HandleType::Color), param("closed", TypeBytecode::Bool)];
pub(super) const P_DRAW_DASHED_LINE_AT: &[BuiltinParamInfo] = &[param("x1", TypeBytecode::Float), param("y1", TypeBytecode::Float), param("x2", TypeBytecode::Float), param("y2", TypeBytecode::Float), param("thickness", TypeBytecode::Float), param("dash", TypeBytecode::Float), param("gap", TypeBytecode::Float), handle("color", HandleType::Color)];
pub(super) const P_DRAW_BEZIER_AT: &[BuiltinParamInfo] = &[param("x1", TypeBytecode::Float), param("y1", TypeBytecode::Float), param("control_x", TypeBytecode::Float), param("control_y", TypeBytecode::Float), param("x2", TypeBytecode::Float), param("y2", TypeBytecode::Float), param("thickness", TypeBytecode::Float), handle("color", HandleType::Color)];
pub(super) const P_DRAW_SPLINE_AT: &[BuiltinParamInfo] = &[list_of("points", TypeBytecode::Float), param("thickness", TypeBytecode::Float), handle("color", HandleType::Color)];
pub(super) const P_DRAW_RING_AT: &[BuiltinParamInfo] = &[param("x", TypeBytecode::Float), param("y", TypeBytecode::Float), param("inner_radius", TypeBytecode::Float), param("outer_radius", TypeBytecode::Float), param("start_angle", TypeBytecode::Float), param("end_angle", TypeBytecode::Float), handle("color", HandleType::Color)];
pub(super) const P_DRAW_ARROW_AT: &[BuiltinParamInfo] = &[param("x1", TypeBytecode::Float), param("y1", TypeBytecode::Float), param("x2", TypeBytecode::Float), param("y2", TypeBytecode::Float), param("thickness", TypeBytecode::Float), param("head_size", TypeBytecode::Float), handle("color", HandleType::Color)];
pub(super) const P_DRAW_GRID: &[BuiltinParamInfo] = &[param("cell", TypeBytecode::Float), handle("color", HandleType::Color)];
pub(super) const P_DRAW_GRADIENT_CIRCLE_AT: &[BuiltinParamInfo] = &[param("x", TypeBytecode::Float), param("y", TypeBytecode::Float), param("radius", TypeBytecode::Float), handle("inner_color", HandleType::Color), handle("outer_color", HandleType::Color)];
pub(super) const P_DRAW_NINE_SLICE_AT: &[BuiltinParamInfo] = &[handle("spritesheet", HandleType::Spritesheet), param("frame", TypeBytecode::UnsignedInt), param("x", TypeBytecode::Float), param("y", TypeBytecode::Float), param("width", TypeBytecode::Float), param("height", TypeBytecode::Float), param("border", TypeBytecode::Float)];
pub(super) const P_DRAW_TEXTURED_POLYGON_AT: &[BuiltinParamInfo] = &[handle("spritesheet", HandleType::Spritesheet), param("frame", TypeBytecode::UnsignedInt), list_of("points", TypeBytecode::Float), handle("tint", HandleType::Color)];
pub(super) const P_DRAW_SPRITE_BATCH: &[BuiltinParamInfo] = &[handle("spritesheet", HandleType::Spritesheet), list_of("sprites", TypeBytecode::Float)];
pub(super) const P_SET_GLOBAL_TINT: &[BuiltinParamInfo] = &[handle("color", HandleType::Color)];
pub(super) const P_DRAW_TILED_BACKGROUND: &[BuiltinParamInfo] = &[handle("spritesheet", HandleType::Spritesheet), param("frame", TypeBytecode::UnsignedInt), param("offset_x", TypeBytecode::Float), param("offset_y", TypeBytecode::Float)];
pub(super) const P_SET_AMBIENT_LIGHT: &[BuiltinParamInfo] = &[handle("color", HandleType::Color)];
pub(super) const P_DRAW_LIGHT: &[BuiltinParamInfo] = &[param("x", TypeBytecode::Float), param("y", TypeBytecode::Float), param("radius", TypeBytecode::Float), handle("color", HandleType::Color)];
pub(super) const P_GET_PIXEL_COLOR: &[BuiltinParamInfo] = &[handle("spritesheet", HandleType::Spritesheet), param("x", TypeBytecode::UnsignedInt), param("y", TypeBytecode::UnsignedInt)];
pub(super) const P_GET_CANVAS_PIXEL_COLOR: &[BuiltinParamInfo] = &[handle("canvas", HandleType::Canvas), param("x", TypeBytecode::UnsignedInt), param("y", TypeBytecode::UnsignedInt)];
pub(super) const P_SAVE_CANVAS: &[BuiltinParamInfo] = &[handle("canvas", HandleType::Canvas), param("path", TypeBytecode::String)];
pub(super) const P_CREATE_IMAGE: &[BuiltinParamInfo] = &[param("width", TypeBytecode::UnsignedInt), param("height", TypeBytecode::UnsignedInt)];
pub(super) const P_SET_IMAGE_PIXEL: &[BuiltinParamInfo] = &[handle("image", HandleType::Spritesheet), param("x", TypeBytecode::UnsignedInt), param("y", TypeBytecode::UnsignedInt), handle("color", HandleType::Color)];
pub(super) const P_UPDATE_IMAGE: &[BuiltinParamInfo] = &[handle("image", HandleType::Spritesheet)];
pub(super) const P_SET_TEXTURE_FILTER: &[BuiltinParamInfo] = &[handle("spritesheet", HandleType::Spritesheet), param("smooth", TypeBytecode::Bool)];
pub(super) const P_PAUSE_TIMER: &[BuiltinParamInfo] = &[handle("timer", HandleType::Timer)];
pub(super) const P_RESUME_TIMER: &[BuiltinParamInfo] = &[handle("timer", HandleType::Timer)];
pub(super) const P_GET_TIMER_REMAINING: &[BuiltinParamInfo] = &[handle("timer", HandleType::Timer)];
pub(super) const P_SET_TIME_SCALE: &[BuiltinParamInfo] = &[param("scale", TypeBytecode::Float)];
pub(super) const P_DISPLAY_OUTLINED_TEXT_AT: &[BuiltinParamInfo] = &[handle("font", HandleType::Font), param("text", TypeBytecode::String), param("x", TypeBytecode::Float), param("y", TypeBytecode::Float), param("size", TypeBytecode::Float), handle("color", HandleType::Color), handle("outline_color", HandleType::Color), param("thickness", TypeBytecode::Float)];
pub(super) const P_DISPLAY_TEXT_EX_AT: &[BuiltinParamInfo] = &[handle("font", HandleType::Font), param("text", TypeBytecode::String), param("x", TypeBytecode::Float), param("y", TypeBytecode::Float), param("size", TypeBytecode::Float), param("angle", TypeBytecode::Float), param("scale", TypeBytecode::Float), handle("color", HandleType::Color)];
pub(super) const P_TRUNCATE_TEXT: &[BuiltinParamInfo] = &[param("text", TypeBytecode::String), handle("font", HandleType::Font), param("size", TypeBytecode::Float), param("width", TypeBytecode::Float)];
pub(super) const P_BUTTON: &[BuiltinParamInfo] = &[param("x", TypeBytecode::Float), param("y", TypeBytecode::Float), param("width", TypeBytecode::Float), param("height", TypeBytecode::Float), param("text", TypeBytecode::String)];
pub(super) const P_CHECKBOX: &[BuiltinParamInfo] = &[param("x", TypeBytecode::Float), param("y", TypeBytecode::Float), param("text", TypeBytecode::String), param("checked", TypeBytecode::Bool)];
pub(super) const P_SLIDER: &[BuiltinParamInfo] = &[param("x", TypeBytecode::Float), param("y", TypeBytecode::Float), param("width", TypeBytecode::Float), param("value", TypeBytecode::Float), param("min", TypeBytecode::Float), param("max", TypeBytecode::Float)];
pub(super) const P_PROGRESS_BAR: &[BuiltinParamInfo] = &[param("x", TypeBytecode::Float), param("y", TypeBytecode::Float), param("width", TypeBytecode::Float), param("height", TypeBytecode::Float), param("value", TypeBytecode::Float)];
pub(super) const P_TEXT_INPUT: &[BuiltinParamInfo] = &[param("id", TypeBytecode::String), param("x", TypeBytecode::Float), param("y", TypeBytecode::Float), param("width", TypeBytecode::Float), BuiltinParamInfo { element: Some(TypeBytecode::String), ..param("text", TypeBytecode::Reference) }];
pub(super) const P_DROPDOWN: &[BuiltinParamInfo] = &[param("id", TypeBytecode::String), param("x", TypeBytecode::Float), param("y", TypeBytecode::Float), param("width", TypeBytecode::Float), list_of("options", TypeBytecode::String), param("selected", TypeBytecode::UnsignedInt)];
pub(super) const P_TAB_BAR: &[BuiltinParamInfo] = &[param("x", TypeBytecode::Float), param("y", TypeBytecode::Float), param("width", TypeBytecode::Float), list_of("tabs", TypeBytecode::String), param("selected", TypeBytecode::UnsignedInt)];
pub(super) const P_BEGIN_SCROLL_AREA: &[BuiltinParamInfo] = &[param("id", TypeBytecode::String), param("x", TypeBytecode::Float), param("y", TypeBytecode::Float), param("width", TypeBytecode::Float), param("height", TypeBytecode::Float), param("content_height", TypeBytecode::Float)];
pub(super) const P_END_SCROLL_AREA: &[BuiltinParamInfo] = &[];
pub(super) const P_TOOLTIP: &[BuiltinParamInfo] = &[param("x", TypeBytecode::Float), param("y", TypeBytecode::Float), param("width", TypeBytecode::Float), param("height", TypeBytecode::Float), param("text", TypeBytecode::String)];
pub(super) const P_MESSAGE_BOX: &[BuiltinParamInfo] = &[member("kind", "APICA::MessageBoxKind"), param("title", TypeBytecode::String), param("text", TypeBytecode::String)];
pub(super) const P_GET_MUSIC_VOLUME: &[BuiltinParamInfo] = &[];
pub(super) const P_GET_SOUND_VOLUME: &[BuiltinParamInfo] = &[handle("sound", HandleType::Sound)];
pub(super) const P_SET_SOUND_VOLUME: &[BuiltinParamInfo] = &[handle("sound", HandleType::Sound), param("volume", TypeBytecode::Float)];
pub(super) const P_SET_SOUND_GROUP: &[BuiltinParamInfo] = &[handle("sound", HandleType::Sound), member("group", "APICA::SoundGroup")];
pub(super) const P_SET_GROUP_VOLUME: &[BuiltinParamInfo] = &[member("group", "APICA::SoundGroup"), param("volume", TypeBytecode::Float)];
pub(super) const P_GET_GROUP_VOLUME: &[BuiltinParamInfo] = &[member("group", "APICA::SoundGroup")];
pub(super) const P_CROSSFADE_MUSIC: &[BuiltinParamInfo] = &[handle("sound", HandleType::Sound), param("seconds", TypeBytecode::Float), param("looping", TypeBytecode::Bool)];
pub(super) const P_PLAY_SOUND_AT: &[BuiltinParamInfo] = &[handle("sound", HandleType::Sound), param("x", TypeBytecode::Float), param("y", TypeBytecode::Float), param("range", TypeBytecode::Float)];
pub(super) const P_PLAY_SOUND_RANDOM_PITCH: &[BuiltinParamInfo] = &[handle("sound", HandleType::Sound), param("min_pitch", TypeBytecode::Float), param("max_pitch", TypeBytecode::Float)];
pub(super) const P_SET_MUSIC_LOOP: &[BuiltinParamInfo] = &[param("start", TypeBytecode::Float), param("end", TypeBytecode::Float)];
pub(super) const P_PLAY_TONE: &[BuiltinParamInfo] = &[param("frequency", TypeBytecode::Float), param("seconds", TypeBytecode::Float), member("wave", "APICA::Wave"), param("volume", TypeBytecode::Float)];
pub(super) const P_SET_AUDIO_EFFECT: &[BuiltinParamInfo] = &[member("effect", "APICA::AudioEffect"), param("amount", TypeBytecode::Float)];
pub(super) const P_GET_MUSIC_SPECTRUM: &[BuiltinParamInfo] = &[param("bands", TypeBytecode::UnsignedInt)];
pub(super) const P_RAYCAST: &[BuiltinParamInfo] = &[param("x", TypeBytecode::Float), param("y", TypeBytecode::Float), param("direction_x", TypeBytecode::Float), param("direction_y", TypeBytecode::Float), list_of("rects", TypeBytecode::Float)];
pub(super) const P_RAYCAST_TILEMAP: &[BuiltinParamInfo] = &[param("x", TypeBytecode::Float), param("y", TypeBytecode::Float), param("direction_x", TypeBytecode::Float), param("direction_y", TypeBytecode::Float), list_of("tiles", TypeBytecode::Int), param("columns", TypeBytecode::UnsignedInt), param("tile_width", TypeBytecode::Float), param("tile_height", TypeBytecode::Float), list_of("solid", TypeBytecode::Int)];
pub(super) const P_HAS_LINE_OF_SIGHT: &[BuiltinParamInfo] = &[param("x1", TypeBytecode::Float), param("y1", TypeBytecode::Float), param("x2", TypeBytecode::Float), param("y2", TypeBytecode::Float), list_of("tiles", TypeBytecode::Int), param("columns", TypeBytecode::UnsignedInt), param("tile_width", TypeBytecode::Float), param("tile_height", TypeBytecode::Float), list_of("solid", TypeBytecode::Int)];
pub(super) const P_DO_POLYGONS_COLLIDE: &[BuiltinParamInfo] = &[list_of("first", TypeBytecode::Float), list_of("second", TypeBytecode::Float)];
pub(super) const P_CHECK_CIRCLE_POLYGON_COLLISION: &[BuiltinParamInfo] = &[param("x", TypeBytecode::Float), param("y", TypeBytecode::Float), param("radius", TypeBytecode::Float), list_of("points", TypeBytecode::Float)];
pub(super) const P_GET_RECT_OVERLAP: &[BuiltinParamInfo] = &[param("x1", TypeBytecode::Float), param("y1", TypeBytecode::Float), param("width1", TypeBytecode::Float), param("height1", TypeBytecode::Float), param("x2", TypeBytecode::Float), param("y2", TypeBytecode::Float), param("width2", TypeBytecode::Float), param("height2", TypeBytecode::Float)];
pub(super) const P_GET_CLOSEST_POINT_ON_LINE: &[BuiltinParamInfo] = &[param("x", TypeBytecode::Float), param("y", TypeBytecode::Float), param("x1", TypeBytecode::Float), param("y1", TypeBytecode::Float), param("x2", TypeBytecode::Float), param("y2", TypeBytecode::Float)];
pub(super) const P_DISTANCE_TO_LINE: &[BuiltinParamInfo] = &[param("x", TypeBytecode::Float), param("y", TypeBytecode::Float), param("x1", TypeBytecode::Float), param("y1", TypeBytecode::Float), param("x2", TypeBytecode::Float), param("y2", TypeBytecode::Float)];
pub(super) const P_DISTANCE_TO_RECT: &[BuiltinParamInfo] = &[param("x", TypeBytecode::Float), param("y", TypeBytecode::Float), param("rect_x", TypeBytecode::Float), param("rect_y", TypeBytecode::Float), param("width", TypeBytecode::Float), param("height", TypeBytecode::Float)];
pub(super) const P_DO_SPRITES_COLLIDE: &[BuiltinParamInfo] = &[handle("first", HandleType::Spritesheet), param("first_frame", TypeBytecode::UnsignedInt), param("x1", TypeBytecode::Float), param("y1", TypeBytecode::Float), handle("second", HandleType::Spritesheet), param("second_frame", TypeBytecode::UnsignedInt), param("x2", TypeBytecode::Float), param("y2", TypeBytecode::Float)];
pub(super) const P_CREATE_SPATIAL_GRID: &[BuiltinParamInfo] = &[param("cell", TypeBytecode::Float)];
pub(super) const P_GRID_INSERT: &[BuiltinParamInfo] = &[handle("grid", HandleType::Grid), param("id", TypeBytecode::UnsignedInt), param("x", TypeBytecode::Float), param("y", TypeBytecode::Float), param("width", TypeBytecode::Float), param("height", TypeBytecode::Float)];
pub(super) const P_GRID_REMOVE: &[BuiltinParamInfo] = &[handle("grid", HandleType::Grid), param("id", TypeBytecode::UnsignedInt)];
pub(super) const P_GRID_CLEAR: &[BuiltinParamInfo] = &[handle("grid", HandleType::Grid)];
pub(super) const P_QUERY_GRID: &[BuiltinParamInfo] = &[handle("grid", HandleType::Grid), param("x", TypeBytecode::Float), param("y", TypeBytecode::Float), param("width", TypeBytecode::Float), param("height", TypeBytecode::Float)];
pub(super) const P_MOVE_CIRCLE: &[BuiltinParamInfo] = &[param("x", TypeBytecode::Float), param("y", TypeBytecode::Float), param("radius", TypeBytecode::Float), param("dx", TypeBytecode::Float), param("dy", TypeBytecode::Float), list_of("rects", TypeBytecode::Float)];
pub(super) const P_BOUNCE_VECTOR: &[BuiltinParamInfo] = &[param("vx", TypeBytecode::Float), param("vy", TypeBytecode::Float), param("normal_x", TypeBytecode::Float), param("normal_y", TypeBytecode::Float), param("bounciness", TypeBytecode::Float)];
pub(super) const P_SAVE_DATA: &[BuiltinParamInfo] = &[param("key", TypeBytecode::String), BuiltinParamInfo { is_nullable: true, ..param("value", TypeBytecode::Any) }];
pub(super) const P_LOAD_DATA: &[BuiltinParamInfo] = &[param("key", TypeBytecode::String), BuiltinParamInfo { is_nullable: true, ..param("default", TypeBytecode::Any) }];
pub(super) const P_DELETE_DATA: &[BuiltinParamInfo] = &[param("key", TypeBytecode::String)];
pub(super) const P_HAS_DATA: &[BuiltinParamInfo] = &[param("key", TypeBytecode::String)];
pub(super) const P_LIST_DATA: &[BuiltinParamInfo] = &[];
pub(super) const P_READ_ALL_TEXT: &[BuiltinParamInfo] = &[param("path", TypeBytecode::String)];
pub(super) const P_WRITE_ALL_TEXT: &[BuiltinParamInfo] = &[param("path", TypeBytecode::String), param("text", TypeBytecode::String)];
pub(super) const P_APPEND_TEXT: &[BuiltinParamInfo] = &[param("path", TypeBytecode::String), param("text", TypeBytecode::String)];
pub(super) const P_READ_LINES: &[BuiltinParamInfo] = &[param("path", TypeBytecode::String)];
pub(super) const P_READ_BYTES: &[BuiltinParamInfo] = &[param("path", TypeBytecode::String)];
pub(super) const P_WRITE_BYTES: &[BuiltinParamInfo] = &[param("path", TypeBytecode::String), list_of("bytes", TypeBytecode::UnsignedInt)];
pub(super) const P_DELETE_DIRECTORY: &[BuiltinParamInfo] = &[param("path", TypeBytecode::String), param("recursive", TypeBytecode::Bool)];
pub(super) const P_GET_FILE_MODIFIED_TIME: &[BuiltinParamInfo] = &[param("path", TypeBytecode::String)];
pub(super) const P_JOIN_PATH: &[BuiltinParamInfo] = &[BuiltinParamInfo { is_variadic: true, ..param("parts", TypeBytecode::String) }];
pub(super) const P_GET_FILE_NAME: &[BuiltinParamInfo] = &[param("path", TypeBytecode::String)];
pub(super) const P_GET_FILE_EXTENSION: &[BuiltinParamInfo] = &[param("path", TypeBytecode::String)];
pub(super) const P_GET_PARENT_PATH: &[BuiltinParamInfo] = &[param("path", TypeBytecode::String)];
pub(super) const P_PARSE_J_S_O_N: &[BuiltinParamInfo] = &[param("text", TypeBytecode::String)];
pub(super) const P_TO_J_S_O_N: &[BuiltinParamInfo] = &[BuiltinParamInfo { is_nullable: true, ..param("value", TypeBytecode::Any) }];
pub(super) const P_PARSE_C_S_V: &[BuiltinParamInfo] = &[param("text", TypeBytecode::String), param("separator", TypeBytecode::String)];
pub(super) const P_COMPRESS: &[BuiltinParamInfo] = &[param("text", TypeBytecode::String)];
pub(super) const P_DECOMPRESS: &[BuiltinParamInfo] = &[param("text", TypeBytecode::String)];
pub(super) const P_ENCODE_BASE64: &[BuiltinParamInfo] = &[param("text", TypeBytecode::String)];
pub(super) const P_DECODE_BASE64: &[BuiltinParamInfo] = &[param("text", TypeBytecode::String)];
pub(super) const P_HASH_TEXT: &[BuiltinParamInfo] = &[param("text", TypeBytecode::String)];
pub(super) const P_FROM_CODE_POINT: &[BuiltinParamInfo] = &[param("code", TypeBytecode::UnsignedInt)];
pub(super) const P_SHOW_NOTIFICATION: &[BuiltinParamInfo] = &[param("title", TypeBytecode::String), param("text", TypeBytecode::String)];
pub(super) const P_FORMAT_NUMBER: &[BuiltinParamInfo] = &[param("value", TypeBytecode::Float), param("decimals", TypeBytecode::UnsignedInt)];

pub(super) const P_AFTER: &[BuiltinParamInfo] = &[param("delay", TypeBytecode::Float), param("action", TypeBytecode::Function)];
pub(super) const P_EVERY: &[BuiltinParamInfo] = &[param("interval", TypeBytecode::Float), param("action", TypeBytecode::Function)];
pub(super) const P_TWEEN: &[BuiltinParamInfo] = &[
    param("target", TypeBytecode::Reference),
    param("end", TypeBytecode::Float),
    param("duration", TypeBytecode::Float),
    member("easing", crate::core::analyzer::EASING_ENUM_NAME),
];
pub(super) const P_TIMER: &[BuiltinParamInfo] = &[handle("timer", HandleType::Timer)];
pub(super) const P_EMIT_PARTICLES: &[BuiltinParamInfo] = &[
    param("x", TypeBytecode::Float),
    param("y", TypeBytecode::Float),
    instance("config", PARTICLE_CONFIG_STRUCT_NAME),
];
pub(super) const P_FIND_PATH: &[BuiltinParamInfo] = &[
    list_of("tiles", TypeBytecode::UnsignedInt),
    param("columns", TypeBytecode::UnsignedInt),
    param("start", TypeBytecode::UnsignedInt),
    param("end", TypeBytecode::UnsignedInt),
    list_of("solids", TypeBytecode::UnsignedInt),
];
pub(super) const P_BIND_ACTION: &[BuiltinParamInfo] = &[
    param("name", TypeBytecode::String),
    members("keys", crate::core::analyzer::KEY_ENUM_NAME),
    members("buttons", crate::core::analyzer::GAMEPAD_BUTTON_ENUM_NAME),
];
pub(super) const P_ACTION: &[BuiltinParamInfo] = &[param("name", TypeBytecode::String)];

/// Parameter of a numeric builtin (`ReturnDetail::Numeric`): any non-null number.
const fn number(name: &'static str) -> BuiltinParamInfo {
    param(name, TypeBytecode::Any)
}

pub(super) const P_INT_RANGE: &[BuiltinParamInfo] = &[param("min", TypeBytecode::Int), param("max", TypeBytecode::Int)];
pub(super) const P_UINT_RANGE: &[BuiltinParamInfo] =
    &[param("min", TypeBytecode::UnsignedInt), param("max", TypeBytecode::UnsignedInt)];
pub(super) const P_FLOAT_RANGE: &[BuiltinParamInfo] = &[param("min", TypeBytecode::Float), param("max", TypeBytecode::Float)];
pub(super) const P_PROBABILITY: &[BuiltinParamInfo] = &[param("probability", TypeBytecode::Float)];
pub(super) const P_SEED: &[BuiltinParamInfo] = &[param("seed", TypeBytecode::UnsignedInt)];
pub(super) const P_NUMBER: &[BuiltinParamInfo] = &[number("x")];
pub(super) const P_NUMBERS: &[BuiltinParamInfo] = &[number("a"), number("b")];
pub(super) const P_CLAMP: &[BuiltinParamInfo] = &[number("value"), number("min"), number("max")];
pub(super) const P_FLOAT: &[BuiltinParamInfo] = &[param("x", TypeBytecode::Float)];
pub(super) const P_ANGLE: &[BuiltinParamInfo] = &[param("angle", TypeBytecode::Float)];
pub(super) const P_POW: &[BuiltinParamInfo] = &[param("base", TypeBytecode::Float), param("exponent", TypeBytecode::Float)];
pub(super) const P_LERP: &[BuiltinParamInfo] =
    &[param("a", TypeBytecode::Float), param("b", TypeBytecode::Float), param("t", TypeBytecode::Float)];
pub(super) const P_ATAN2: &[BuiltinParamInfo] = &[param("y", TypeBytecode::Float), param("x", TypeBytecode::Float)];
pub(super) const P_POINTS: &[BuiltinParamInfo] = &[
    param("x1", TypeBytecode::Float),
    param("y1", TypeBytecode::Float),
    param("x2", TypeBytecode::Float),
    param("y2", TypeBytecode::Float),
];
pub(super) const P_TEXT: &[BuiltinParamInfo] = &[param("text", TypeBytecode::String)];
pub(super) const P_MEASURE_TEXT: &[BuiltinParamInfo] = &[
    handle("font", HandleType::Font),
    param("text", TypeBytecode::String),
    param("size", TypeBytecode::Float),
];
pub(super) const P_RECTS: &[BuiltinParamInfo] = &[
    param("x1", TypeBytecode::Float),
    param("y1", TypeBytecode::Float),
    param("width1", TypeBytecode::Float),
    param("height1", TypeBytecode::Float),
    param("x2", TypeBytecode::Float),
    param("y2", TypeBytecode::Float),
    param("width2", TypeBytecode::Float),
    param("height2", TypeBytecode::Float),
];
pub(super) const P_CIRCLES: &[BuiltinParamInfo] = &[
    param("x1", TypeBytecode::Float),
    param("y1", TypeBytecode::Float),
    param("radius1", TypeBytecode::Float),
    param("x2", TypeBytecode::Float),
    param("y2", TypeBytecode::Float),
    param("radius2", TypeBytecode::Float),
];
pub(super) const P_CIRCLE_RECT: &[BuiltinParamInfo] = &[
    param("cx", TypeBytecode::Float),
    param("cy", TypeBytecode::Float),
    param("radius", TypeBytecode::Float),
    param("x", TypeBytecode::Float),
    param("y", TypeBytecode::Float),
    param("width", TypeBytecode::Float),
    param("height", TypeBytecode::Float),
];
pub(super) const P_POINT_RECT: &[BuiltinParamInfo] = &[
    param("px", TypeBytecode::Float),
    param("py", TypeBytecode::Float),
    param("x", TypeBytecode::Float),
    param("y", TypeBytecode::Float),
    param("width", TypeBytecode::Float),
    param("height", TypeBytecode::Float),
];
pub(super) const P_POINT_CIRCLE: &[BuiltinParamInfo] = &[
    param("px", TypeBytecode::Float),
    param("py", TypeBytecode::Float),
    param("cx", TypeBytecode::Float),
    param("cy", TypeBytecode::Float),
    param("radius", TypeBytecode::Float),
];
pub(super) const P_DRAW_SPRITE_EX: &[BuiltinParamInfo] = &[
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
pub(super) const P_DRAW_TRIANGLE: &[BuiltinParamInfo] = &[
    param("x1", TypeBytecode::Float),
    param("y1", TypeBytecode::Float),
    param("x2", TypeBytecode::Float),
    param("y2", TypeBytecode::Float),
    param("x3", TypeBytecode::Float),
    param("y3", TypeBytecode::Float),
    handle("color", HandleType::Color),
];
pub(super) const P_DRAW_TRIANGLE_OUTLINE: &[BuiltinParamInfo] = &[
    param("x1", TypeBytecode::Float),
    param("y1", TypeBytecode::Float),
    param("x2", TypeBytecode::Float),
    param("y2", TypeBytecode::Float),
    param("x3", TypeBytecode::Float),
    param("y3", TypeBytecode::Float),
    param("thickness", TypeBytecode::Float),
    handle("color", HandleType::Color),
];
pub(super) const P_CAMERA: &[BuiltinParamInfo] =
    &[param("x", TypeBytecode::Float), param("y", TypeBytecode::Float), param("zoom", TypeBytecode::Float)];
pub(super) const P_RGB_COLOR: &[BuiltinParamInfo] = &[
    param("red", TypeBytecode::UnsignedInt),
    param("green", TypeBytecode::UnsignedInt),
    param("blue", TypeBytecode::UnsignedInt),
];
pub(super) const P_RGBA: &[BuiltinParamInfo] = &[
    param("red", TypeBytecode::UnsignedInt),
    param("green", TypeBytecode::UnsignedInt),
    param("blue", TypeBytecode::UnsignedInt),
    param("alpha", TypeBytecode::UnsignedInt),
];
pub(super) const P_SOUND: &[BuiltinParamInfo] = &[handle("sound", HandleType::Sound)];
pub(super) const P_PLAY_SOUND: &[BuiltinParamInfo] =
    &[handle("sound", HandleType::Sound), param("volume", TypeBytecode::Float)];
pub(super) const P_PLAY_MUSIC: &[BuiltinParamInfo] = &[
    handle("sound", HandleType::Sound),
    param("looping", TypeBytecode::Bool),
    param("volume", TypeBytecode::Float),
];
pub(super) const P_VOLUME: &[BuiltinParamInfo] = &[param("volume", TypeBytecode::Float)];
pub(super) const P_HSV: &[BuiltinParamInfo] = &[
    param("hue", TypeBytecode::Float),
    param("saturation", TypeBytecode::Float),
    param("value", TypeBytecode::Float),
];
pub(super) const P_LERP_COLOR: &[BuiltinParamInfo] = &[
    handle("from", HandleType::Color),
    handle("to", HandleType::Color),
    param("t", TypeBytecode::Float),
];
pub(super) const P_COLOR_ALPHA: &[BuiltinParamInfo] =
    &[handle("color", HandleType::Color), param("alpha", TypeBytecode::UnsignedInt)];
pub(super) const P_ARGB: &[BuiltinParamInfo] = &[param("argb", TypeBytecode::UnsignedInt)];
pub(super) const P_EASE: &[BuiltinParamInfo] = &[param("t", TypeBytecode::Float)];
pub(super) const P_MOVE_TOWARDS: &[BuiltinParamInfo] = &[
    param("current", TypeBytecode::Float),
    param("target", TypeBytecode::Float),
    param("max_step", TypeBytecode::Float),
];
pub(super) const P_NOISE: &[BuiltinParamInfo] = &[
    param("x", TypeBytecode::Float),
    param("y", TypeBytecode::Float),
    param("seed", TypeBytecode::UnsignedInt),
];
pub(super) const P_SHAKE: &[BuiltinParamInfo] =
    &[param("intensity", TypeBytecode::Float), param("duration", TypeBytecode::Float)];
pub(super) const P_DISPLAY_TEXT_COLORED: &[BuiltinParamInfo] = &[
    handle("font", HandleType::Font),
    param("text", TypeBytecode::String),
    param("x", TypeBytecode::Float),
    param("y", TypeBytecode::Float),
    param("size", TypeBytecode::Float),
    handle("color", HandleType::Color),
];
pub(super) const P_DRAW_ROUNDED: &[BuiltinParamInfo] = &[
    param("x", TypeBytecode::Float),
    param("y", TypeBytecode::Float),
    param("width", TypeBytecode::Float),
    param("height", TypeBytecode::Float),
    param("radius", TypeBytecode::Float),
    handle("color", HandleType::Color),
];
pub(super) const P_DRAW_ROUNDED_OUTLINE: &[BuiltinParamInfo] = &[
    param("x", TypeBytecode::Float),
    param("y", TypeBytecode::Float),
    param("width", TypeBytecode::Float),
    param("height", TypeBytecode::Float),
    param("radius", TypeBytecode::Float),
    param("thickness", TypeBytecode::Float),
    handle("color", HandleType::Color),
];
pub(super) const P_OPEN_FILE: &[BuiltinParamInfo] = &[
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
pub(super) const P_FILE: &[BuiltinParamInfo] = &[handle("file", HandleType::File)];
pub(super) const P_WRITE_FILE: &[BuiltinParamInfo] = &[handle("file", HandleType::File), param("text", TypeBytecode::String)];
pub(super) const P_DIRECTORY: &[BuiltinParamInfo] = &[param("directory", TypeBytecode::String)];
pub(super) const P_MOUSE_BUTTON: &[BuiltinParamInfo] = &[BuiltinParamInfo {
    name: "button",
    param_type: TypeBytecode::UnsignedInt,
    is_nullable: false,
    is_variadic: false,
    enum_name: Some(crate::core::analyzer::MOUSE_BUTTON_ENUM_NAME),
    handle: None,
    element: None,
}];

pub(super) const P_TEXT_ALIGNED: &[BuiltinParamInfo] = &[
    handle("font", HandleType::Font),
    param("text", TypeBytecode::String),
    param("x", TypeBytecode::Float),
    param("y", TypeBytecode::Float),
    param("size", TypeBytecode::Float),
    member("align", crate::core::analyzer::TEXT_ALIGN_ENUM_NAME),
    handle("color", HandleType::Color),
];
pub(super) const P_TEXT_WRAPPED: &[BuiltinParamInfo] = &[
    handle("font", HandleType::Font),
    param("text", TypeBytecode::String),
    param("x", TypeBytecode::Float),
    param("y", TypeBytecode::Float),
    param("max_width", TypeBytecode::Float),
    param("size", TypeBytecode::Float),
    handle("color", HandleType::Color),
];
pub(super) const P_MEASURE_WRAPPED: &[BuiltinParamInfo] = &[
    handle("font", HandleType::Font),
    param("text", TypeBytecode::String),
    param("max_width", TypeBytecode::Float),
    param("size", TypeBytecode::Float),
];
pub(super) const P_RECT: &[BuiltinParamInfo] = &[
    param("x", TypeBytecode::Float),
    param("y", TypeBytecode::Float),
    param("width", TypeBytecode::Float),
    param("height", TypeBytecode::Float),
];
pub(super) const P_LINES: &[BuiltinParamInfo] = &[
    param("ax1", TypeBytecode::Float),
    param("ay1", TypeBytecode::Float),
    param("ax2", TypeBytecode::Float),
    param("ay2", TypeBytecode::Float),
    param("bx1", TypeBytecode::Float),
    param("by1", TypeBytecode::Float),
    param("bx2", TypeBytecode::Float),
    param("by2", TypeBytecode::Float),
];
pub(super) const P_LINE_RECT: &[BuiltinParamInfo] = &[
    param("x1", TypeBytecode::Float),
    param("y1", TypeBytecode::Float),
    param("x2", TypeBytecode::Float),
    param("y2", TypeBytecode::Float),
    param("x", TypeBytecode::Float),
    param("y", TypeBytecode::Float),
    param("width", TypeBytecode::Float),
    param("height", TypeBytecode::Float),
];
pub(super) const P_POINT_POLYGON: &[BuiltinParamInfo] = &[
    param("px", TypeBytecode::Float),
    param("py", TypeBytecode::Float),
    list_of("points", TypeBytecode::Float),
];
pub(super) const P_VIBRATE: &[BuiltinParamInfo] = &[
    param("gamepad", TypeBytecode::UnsignedInt),
    param("strength", TypeBytecode::Float),
    param("seconds", TypeBytecode::Float),
];
pub(super) const P_BLEND_MODE: &[BuiltinParamInfo] = &[member("mode", crate::core::analyzer::BLEND_MODE_ENUM_NAME)];
pub(super) const P_FROM_TO: &[BuiltinParamInfo] = &[param("from", TypeBytecode::String), param("to", TypeBytecode::String)];

pub(super) const P_SHADER_FLOAT: &[BuiltinParamInfo] = &[
    handle("shader", HandleType::Shader),
    param("index", TypeBytecode::UnsignedInt),
    param("value", TypeBytecode::Float),
];
pub(super) const P_SHADER_COLOR: &[BuiltinParamInfo] = &[
    handle("shader", HandleType::Shader),
    param("index", TypeBytecode::UnsignedInt),
    handle("color", HandleType::Color),
];
pub(super) const P_TILEMAP: &[BuiltinParamInfo] = &[
    handle("spritesheet", HandleType::Spritesheet),
    list_of("tiles", TypeBytecode::Int),
    param("columns", TypeBytecode::UnsignedInt),
    param("x", TypeBytecode::Float),
    param("y", TypeBytecode::Float),
    param("tile_width", TypeBytecode::Float),
    param("tile_height", TypeBytecode::Float),
];
pub(super) const P_DRAW_SPRITE_REGION: &[BuiltinParamInfo] = &[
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
pub(super) const P_DRAW_GRADIENT: &[BuiltinParamInfo] = &[
    param("x", TypeBytecode::Float),
    param("y", TypeBytecode::Float),
    param("width", TypeBytecode::Float),
    param("height", TypeBytecode::Float),
    handle("from", HandleType::Color),
    handle("to", HandleType::Color),
    param("vertical", TypeBytecode::Bool),
];
pub(super) const P_KEY_NAME: &[BuiltinParamInfo] = &[member("key", crate::core::analyzer::KEY_ENUM_NAME)];
pub(super) const P_MOVE_RECT: &[BuiltinParamInfo] = &[
    param("x", TypeBytecode::Float),
    param("y", TypeBytecode::Float),
    param("width", TypeBytecode::Float),
    param("height", TypeBytecode::Float),
    param("dx", TypeBytecode::Float),
    param("dy", TypeBytecode::Float),
    list_of("obstacles", TypeBytecode::Float),
];
pub(super) const P_MOVE_RECT_IN_TILEMAP: &[BuiltinParamInfo] = &[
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
pub(super) const P_ANIMATION_FRAME: &[BuiltinParamInfo] = &[
    param("first", TypeBytecode::UnsignedInt),
    param("count", TypeBytecode::UnsignedInt),
    param("fps", TypeBytecode::Float),
    param("time", TypeBytecode::Float),
    param("looping", TypeBytecode::Bool),
];
pub(super) const P_WORLD_POINT: &[BuiltinParamInfo] = &[param("x", TypeBytecode::Float), param("y", TypeBytecode::Float)];
pub(super) const P_CAMERA_BOUNDS: &[BuiltinParamInfo] = &[
    param("x", TypeBytecode::Float),
    param("y", TypeBytecode::Float),
    param("width", TypeBytecode::Float),
    param("height", TypeBytecode::Float),
];
pub(super) const P_CAMERA_ROTATION: &[BuiltinParamInfo] = &[param("angle", TypeBytecode::Float)];
pub(super) const P_SOUND_PAN: &[BuiltinParamInfo] = &[handle("sound", HandleType::Sound), param("pan", TypeBytecode::Float)];
pub(super) const P_FADE: &[BuiltinParamInfo] = &[param("volume", TypeBytecode::Float), param("seconds", TypeBytecode::Float)];

pub(super) const P_GAMEPAD: &[BuiltinParamInfo] = &[param("gamepad", TypeBytecode::UnsignedInt)];
pub(super) const P_GAMEPAD_BUTTON: &[BuiltinParamInfo] = &[
    param("gamepad", TypeBytecode::UnsignedInt),
    member("button", crate::core::analyzer::GAMEPAD_BUTTON_ENUM_NAME),
];
pub(super) const P_GAMEPAD_AXIS: &[BuiltinParamInfo] = &[
    param("gamepad", TypeBytecode::UnsignedInt),
    member("axis", crate::core::analyzer::GAMEPAD_AXIS_ENUM_NAME),
];
pub(super) const P_FULLSCREEN: &[BuiltinParamInfo] = &[param("fullscreen", TypeBytecode::Bool)];
pub(super) const P_VISIBLE: &[BuiltinParamInfo] = &[param("visible", TypeBytecode::Bool)];
pub(super) const P_SOUND_PITCH: &[BuiltinParamInfo] = &[handle("sound", HandleType::Sound), param("pitch", TypeBytecode::Float)];
pub(super) const P_SECONDS: &[BuiltinParamInfo] = &[param("seconds", TypeBytecode::Float)];
pub(super) const P_COLOR_AMOUNT: &[BuiltinParamInfo] = &[handle("color", HandleType::Color), param("amount", TypeBytecode::Float)];
pub(super) const P_DRAW_PIXEL: &[BuiltinParamInfo] =
    &[param("x", TypeBytecode::Float), param("y", TypeBytecode::Float), handle("color", HandleType::Color)];
pub(super) const P_DRAW_POLYGON: &[BuiltinParamInfo] = &[list_of("points", TypeBytecode::Float), handle("color", HandleType::Color)];
pub(super) const P_DRAW_POLYGON_OUTLINE: &[BuiltinParamInfo] = &[
    list_of("points", TypeBytecode::Float),
    param("thickness", TypeBytecode::Float),
    handle("color", HandleType::Color),
];
pub(super) const P_DRAW_ARC: &[BuiltinParamInfo] = &[
    param("x", TypeBytecode::Float),
    param("y", TypeBytecode::Float),
    param("radius", TypeBytecode::Float),
    param("start_angle", TypeBytecode::Float),
    param("end_angle", TypeBytecode::Float),
    param("thickness", TypeBytecode::Float),
    handle("color", HandleType::Color),
];
pub(super) const P_DRAW_SECTOR: &[BuiltinParamInfo] = &[
    param("x", TypeBytecode::Float),
    param("y", TypeBytecode::Float),
    param("radius", TypeBytecode::Float),
    param("start_angle", TypeBytecode::Float),
    param("end_angle", TypeBytecode::Float),
    handle("color", HandleType::Color),
];
pub(super) const P_CANVAS: &[BuiltinParamInfo] = &[handle("canvas", HandleType::Canvas)];
pub(super) const P_CLEAR_CANVAS: &[BuiltinParamInfo] = &[handle("canvas", HandleType::Canvas), handle("color", HandleType::Color)];
pub(super) const P_DRAW_CANVAS: &[BuiltinParamInfo] =
    &[handle("canvas", HandleType::Canvas), param("x", TypeBytecode::Float), param("y", TypeBytecode::Float)];
pub(super) const P_DRAW_CANVAS_EX: &[BuiltinParamInfo] = &[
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
pub(super) const P_SMOOTH_STEP: &[BuiltinParamInfo] =
    &[param("edge0", TypeBytecode::Float), param("edge1", TypeBytecode::Float), param("x", TypeBytecode::Float)];
pub(super) const P_HYPOT: &[BuiltinParamInfo] = &[param("x", TypeBytecode::Float), param("y", TypeBytecode::Float)];
pub(super) const P_REMAP: &[BuiltinParamInfo] = &[
    param("value", TypeBytecode::Float),
    param("from_min", TypeBytecode::Float),
    param("from_max", TypeBytecode::Float),
    param("to_min", TypeBytecode::Float),
    param("to_max", TypeBytecode::Float),
];
pub(super) const P_FORMAT_FLOAT: &[BuiltinParamInfo] = &[param("x", TypeBytecode::Float), param("decimals", TypeBytecode::UnsignedInt)];
