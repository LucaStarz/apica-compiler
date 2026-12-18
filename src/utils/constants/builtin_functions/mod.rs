mod names;
mod parameters;

use apica_common::bytecodes::{BuiltinFunctionBytecode, TypeBytecode};
use apica_common::constants::system::app_info::APP_INFO_STRUCT_NAME;
use apica_common::constants::geometry::move_result::MOVE_RESULT_STRUCT_NAME;
use apica_common::constants::graphics::particles::PARTICLE_CONFIG_STRUCT_NAME;
use apica_common::values::{HandleType, TypeValue};
use parameters::{
    P_ACTION, P_AFTER, P_ANGLE, P_ANIMATION_FRAME, P_APPEND_TEXT, P_APP_NAME, P_ARGB, P_ATAN2,
    P_BEGIN_SCROLL_AREA, P_BIND_ACTION, P_BIRTHDAY, P_BLEND_MODE, P_BOUNCE_VECTOR, P_BUTTON,
    P_CAMERA, P_CAMERA_BOUNDS, P_CAMERA_ROTATION, P_CANVAS, P_CENTER_WINDOW, P_CHECKBOX,
    P_CHECK_CIRCLE_POLYGON_COLLISION, P_CIRCLES, P_CIRCLE_RECT, P_CLAMP, P_CLEAR_CANVAS, P_COLOR,
    P_COLOR_ALPHA, P_COLOR_AMOUNT, P_COLOR_TO_HEX, P_COMPRESS, P_CREATE_EMITTER, P_CREATE_IMAGE,
    P_CREATE_SPATIAL_GRID, P_CROSSFADE_MUSIC, P_DECODE_BASE64, P_DECOMPRESS, P_DELETE_DATA,
    P_DELETE_DIRECTORY, P_DIRECTORY, P_DISPLAY_OUTLINED_TEXT_AT, P_DISPLAY_TEXT,
    P_DISPLAY_TEXT_COLORED, P_DISPLAY_TEXT_EX_AT, P_DISTANCE_TO_LINE, P_DISTANCE_TO_RECT,
    P_DO_POLYGONS_COLLIDE, P_DO_SPRITES_COLLIDE, P_DRAW_ARC, P_DRAW_ARROW_AT, P_DRAW_BEZIER_AT,
    P_DRAW_CANVAS, P_DRAW_CANVAS_EX, P_DRAW_CIRCLE, P_DRAW_CIRCLE_OUTLINE, P_DRAW_DASHED_LINE_AT,
    P_DRAW_ELLIPSE, P_DRAW_ELLIPSE_OUTLINE, P_DRAW_GRADIENT, P_DRAW_GRADIENT_CIRCLE_AT, P_DRAW_GRID,
    P_DRAW_LIGHT, P_DRAW_LINE, P_DRAW_NINE_SLICE_AT, P_DRAW_PIXEL, P_DRAW_POLYGON,
    P_DRAW_POLYGON_OUTLINE, P_DRAW_POLYLINE_AT, P_DRAW_RECT, P_DRAW_RECT_OUTLINE, P_DRAW_RING_AT,
    P_DRAW_ROUNDED, P_DRAW_ROUNDED_OUTLINE, P_DRAW_SECTOR, P_DRAW_SPLINE_AT, P_DRAW_SPRITE,
    P_DRAW_SPRITE_BATCH, P_DRAW_SPRITE_EX, P_DRAW_SPRITE_REGION, P_DRAW_SPRITE_SCALED,
    P_DRAW_TEXTURED_POLYGON_AT, P_DRAW_TILED_BACKGROUND, P_DRAW_TRIANGLE, P_DRAW_TRIANGLE_OUTLINE,
    P_DROPDOWN, P_EASE, P_EMIT_PARTICLES, P_ENCODE_BASE64, P_END_SCROLL_AREA, P_EVERY, P_FADE,
    P_FADE_SCREEN, P_FILE, P_FIND_PATH, P_FLASH_SCREEN, P_FLOAT, P_FLOAT_RANGE, P_FMT, P_FMT_DT,
    P_FONT, P_FORMAT_FLOAT, P_FORMAT_NUMBER, P_FROM_CODE_POINT, P_FROM_TO, P_FULLSCREEN, P_GAMEPAD,
    P_GAMEPAD_AXIS, P_GAMEPAD_BUTTON, P_GET_CANVAS_PIXEL_COLOR, P_GET_CLOSEST_POINT_ON_LINE,
    P_GET_DRAG_START_X, P_GET_DRAG_START_Y, P_GET_D_P_I_SCALE, P_GET_FILE_EXTENSION,
    P_GET_FILE_MODIFIED_TIME, P_GET_FILE_NAME, P_GET_GAMEPAD_COUNT, P_GET_GAMEPAD_NAME,
    P_GET_GROUP_VOLUME, P_GET_KEY_HOLD_TIME, P_GET_LAST_GAMEPAD_BUTTON, P_GET_LAST_INPUT_DEVICE,
    P_GET_MONITOR_COUNT, P_GET_MONITOR_HEIGHT, P_GET_MONITOR_REFRESH_RATE, P_GET_MONITOR_WIDTH,
    P_GET_MOUSE_WHEEL_X, P_GET_MUSIC_SPECTRUM, P_GET_MUSIC_VOLUME, P_GET_PARENT_PATH,
    P_GET_PIXEL_COLOR, P_GET_PRESSED_KEYS, P_GET_RECT_OVERLAP, P_GET_SOUND_VOLUME,
    P_GET_TIMER_REMAINING, P_GET_TYPED_TEXT, P_GET_WINDOW_X, P_GET_WINDOW_Y, P_GRID_CLEAR,
    P_GRID_INSERT, P_GRID_REMOVE, P_HASH_TEXT, P_HAS_DATA, P_HAS_LINE_OF_SIGHT, P_HOUR_FORMAT,
    P_HSV, P_HYPOT, P_INT_RANGE, P_IS_ANY_KEY_PRESSED, P_IS_DOUBLE_CLICKED, P_IS_KEY_REPEATED,
    P_IS_MOUSE_DRAGGING, P_IS_MOUSE_IN_WINDOW, P_IS_WINDOW_MAXIMIZED, P_IS_WINDOW_MINIMIZED,
    P_JOIN_PATH, P_KEY, P_KEY_NAME, P_LANG, P_LERP, P_LERP_COLOR, P_LINES, P_LINE_RECT, P_LIST_DATA,
    P_LOAD_DATA, P_LOAD_SHADER, P_LOAD_SHEET, P_MAXIMIZE_WINDOW, P_MEASURE_TEXT, P_MEASURE_WRAPPED,
    P_MESSAGE_BOX, P_MINIMIZE_WINDOW, P_MOUSE_BUTTON, P_MOVE_CIRCLE, P_MOVE_EMITTER, P_MOVE_RECT,
    P_MOVE_RECT_IN_TILEMAP, P_MOVE_TOWARDS, P_NOISE, P_NUMBER, P_NUMBERS, P_OPEN_FILE,
    P_PARSE_COLOR, P_PARSE_C_S_V, P_PARSE_J_S_O_N, P_PATH, P_PAUSE_TIMER, P_PLAY_MUSIC,
    P_PLAY_SOUND, P_PLAY_SOUND_AT, P_PLAY_SOUND_RANDOM_PITCH, P_PLAY_TONE, P_POINTS, P_POINT_CIRCLE,
    P_POINT_POLYGON, P_POINT_RECT, P_POW, P_PROBABILITY, P_PROGRESS_BAR, P_QUERY_GRID, P_RAYCAST,
    P_RAYCAST_TILEMAP, P_READ_ALL_TEXT, P_READ_BYTES, P_READ_LINES, P_RECT, P_RECTS, P_REMAP,
    P_REQUEST_WINDOW_ATTENTION, P_RESIZABLE, P_RESTORE_WINDOW, P_RESUME_TIMER, P_RGBA, P_RGB_COLOR,
    P_SAVE_CANVAS, P_SAVE_DATA, P_SECONDS, P_SEED, P_SET_AMBIENT_LIGHT, P_SET_AUDIO_EFFECT,
    P_SET_CURSOR, P_SET_CURSOR_IMAGE, P_SET_GAMEPAD_DEADZONE, P_SET_GLOBAL_TINT, P_SET_GROUP_VOLUME,
    P_SET_IMAGE_PIXEL, P_SET_KEEP_SCREEN_ON, P_SET_MOUSE_LOCKED, P_SET_MOUSE_POSITION,
    P_SET_MUSIC_LOOP, P_SET_RENDERER_SIZE, P_SET_SCALING_MODE, P_SET_SOUND_GROUP,
    P_SET_SOUND_VOLUME, P_SET_TARGET_F_P_S, P_SET_TEXTURE_FILTER, P_SET_TIME_SCALE, P_SET_V_SYNC,
    P_SET_WINDOW_ICON, P_SET_WINDOW_POSITION, P_SHADER, P_SHADER_COLOR, P_SHADER_FLOAT, P_SHAKE,
    P_SHEET, P_SHOW_NOTIFICATION, P_SIZE, P_SLIDER, P_SMOOTH_STEP, P_SOUND, P_SOUND_PAN,
    P_SOUND_PITCH, P_STOP_EMITTER, P_TAB_BAR, P_TEXT, P_TEXT_ALIGNED, P_TEXT_INPUT, P_TEXT_WRAPPED,
    P_TILEMAP, P_TIMER, P_TITLE, P_TOOLTIP, P_TO_J_S_O_N, P_TRUNCATE_TEXT, P_TWEEN, P_UINT_RANGE,
    P_UPDATE_IMAGE, P_VAR_ANY, P_VIBRATE, P_VISIBLE, P_VOLUME, P_WORLD_POINT, P_WRITE_ALL_TEXT,
    P_WRITE_BYTES, P_WRITE_FILE,
};

pub use names::ALL_BUILTIN_NAMES;
pub use parameters::BuiltinParamInfo;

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
    /// A list of non-null `float`s: `return_type` is `list`.
    FloatList,
    /// A list of non-null members of this enumeration: `return_type` is `list`.
    EnumList(&'static str),
    /// A list of non-null lists of non-null strings (`APICA::ParseCSV`): `return_type` is `list`.
    StringTable,
    /// The type of the argument at this index (`APICA::LoadData` gives the type of its default).
    SameAsArgument(usize),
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
            ReturnDetail::FloatList => TypeValue::with_contained(
                self.return_type,
                self.is_nullable,
                vec![TypeValue::new(TypeBytecode::Float, false)],
            ),
            ReturnDetail::EnumList(name) => {
                TypeValue::with_contained(self.return_type, self.is_nullable, vec![TypeValue::enumeration(name, false)])
            }
            ReturnDetail::StringTable => {
                let row = TypeValue::with_contained(TypeBytecode::List, false, vec![TypeValue::new(TypeBytecode::String, false)]);
                TypeValue::with_contained(self.return_type, self.is_nullable, vec![row])
            }
            // Typed after the arguments by the analyzer, see `NodePackageCall`.
            ReturnDetail::SameAsArgument(_) => TypeValue::new(TypeBytecode::Any, true),
            ReturnDetail::Structure(name) => TypeValue::structure(name.to_string(), self.is_nullable),
            ReturnDetail::StructList(name) => TypeValue::with_contained(
                self.return_type,
                self.is_nullable,
                vec![TypeValue::structure(name.to_string(), false)],
            ),
        }
    }
}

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
        "GetMonitorCount" => BuiltinFunctionInfo { bytecode: B::GetMonitorCount, return_type: T::UnsignedInt, is_nullable: false, params: P_GET_MONITOR_COUNT, return_detail: R::Plain },
        "GetMonitorWidth" => BuiltinFunctionInfo { bytecode: B::GetMonitorWidth, return_type: T::UnsignedInt, is_nullable: false, params: P_GET_MONITOR_WIDTH, return_detail: R::Plain },
        "GetMonitorHeight" => BuiltinFunctionInfo { bytecode: B::GetMonitorHeight, return_type: T::UnsignedInt, is_nullable: false, params: P_GET_MONITOR_HEIGHT, return_detail: R::Plain },
        "GetMonitorRefreshRate" => BuiltinFunctionInfo { bytecode: B::GetMonitorRefreshRate, return_type: T::UnsignedInt, is_nullable: false, params: P_GET_MONITOR_REFRESH_RATE, return_detail: R::Plain },
        "SetWindowPosition" => BuiltinFunctionInfo { bytecode: B::SetWindowPosition, return_type: T::Null, is_nullable: true, params: P_SET_WINDOW_POSITION, return_detail: R::Plain },
        "GetWindowX" => BuiltinFunctionInfo { bytecode: B::GetWindowX, return_type: T::Int, is_nullable: false, params: P_GET_WINDOW_X, return_detail: R::Plain },
        "GetWindowY" => BuiltinFunctionInfo { bytecode: B::GetWindowY, return_type: T::Int, is_nullable: false, params: P_GET_WINDOW_Y, return_detail: R::Plain },
        "CenterWindow" => BuiltinFunctionInfo { bytecode: B::CenterWindow, return_type: T::Null, is_nullable: true, params: P_CENTER_WINDOW, return_detail: R::Plain },
        "SetTargetFPS" => BuiltinFunctionInfo { bytecode: B::SetTargetFPS, return_type: T::Null, is_nullable: true, params: P_SET_TARGET_F_P_S, return_detail: R::Plain },
        "SetVSync" => BuiltinFunctionInfo { bytecode: B::SetVSync, return_type: T::Null, is_nullable: true, params: P_SET_V_SYNC, return_detail: R::Plain },
        "SetWindowIcon" => BuiltinFunctionInfo { bytecode: B::SetWindowIcon, return_type: T::Null, is_nullable: true, params: P_SET_WINDOW_ICON, return_detail: R::Plain },
        "MinimizeWindow" => BuiltinFunctionInfo { bytecode: B::MinimizeWindow, return_type: T::Null, is_nullable: true, params: P_MINIMIZE_WINDOW, return_detail: R::Plain },
        "MaximizeWindow" => BuiltinFunctionInfo { bytecode: B::MaximizeWindow, return_type: T::Null, is_nullable: true, params: P_MAXIMIZE_WINDOW, return_detail: R::Plain },
        "RestoreWindow" => BuiltinFunctionInfo { bytecode: B::RestoreWindow, return_type: T::Null, is_nullable: true, params: P_RESTORE_WINDOW, return_detail: R::Plain },
        "IsWindowMinimized" => BuiltinFunctionInfo { bytecode: B::IsWindowMinimized, return_type: T::Bool, is_nullable: false, params: P_IS_WINDOW_MINIMIZED, return_detail: R::Plain },
        "IsWindowMaximized" => BuiltinFunctionInfo { bytecode: B::IsWindowMaximized, return_type: T::Bool, is_nullable: false, params: P_IS_WINDOW_MAXIMIZED, return_detail: R::Plain },
        "RequestWindowAttention" => BuiltinFunctionInfo { bytecode: B::RequestWindowAttention, return_type: T::Null, is_nullable: true, params: P_REQUEST_WINDOW_ATTENTION, return_detail: R::Plain },
        "SetRendererSize" => BuiltinFunctionInfo { bytecode: B::SetRendererSize, return_type: T::Null, is_nullable: true, params: P_SET_RENDERER_SIZE, return_detail: R::Plain },
        "SetScalingMode" => BuiltinFunctionInfo { bytecode: B::SetScalingMode, return_type: T::Null, is_nullable: true, params: P_SET_SCALING_MODE, return_detail: R::Plain },
        "SetKeepScreenOn" => BuiltinFunctionInfo { bytecode: B::SetKeepScreenOn, return_type: T::Null, is_nullable: true, params: P_SET_KEEP_SCREEN_ON, return_detail: R::Plain },
        "GetDPIScale" => BuiltinFunctionInfo { bytecode: B::GetDPIScale, return_type: T::Float, is_nullable: false, params: P_GET_D_P_I_SCALE, return_detail: R::Plain },
        "FlashScreen" => BuiltinFunctionInfo { bytecode: B::FlashScreen, return_type: T::Null, is_nullable: true, params: P_FLASH_SCREEN, return_detail: R::Plain },
        "FadeScreen" => BuiltinFunctionInfo { bytecode: B::FadeScreen, return_type: T::Null, is_nullable: true, params: P_FADE_SCREEN, return_detail: R::Plain },
        "CreateEmitter" => BuiltinFunctionInfo { bytecode: B::CreateEmitter, return_type: T::UnsignedInt, is_nullable: false, params: P_CREATE_EMITTER, return_detail: R::Handle(HandleType::Emitter) },
        "MoveEmitter" => BuiltinFunctionInfo { bytecode: B::MoveEmitter, return_type: T::Null, is_nullable: true, params: P_MOVE_EMITTER, return_detail: R::Plain },
        "StopEmitter" => BuiltinFunctionInfo { bytecode: B::StopEmitter, return_type: T::Null, is_nullable: true, params: P_STOP_EMITTER, return_detail: R::Plain },
        "IsKeyRepeated" => BuiltinFunctionInfo { bytecode: B::IsKeyRepeated, return_type: T::Bool, is_nullable: false, params: P_IS_KEY_REPEATED, return_detail: R::Plain },
        "GetTypedText" => BuiltinFunctionInfo { bytecode: B::GetTypedText, return_type: T::String, is_nullable: false, params: P_GET_TYPED_TEXT, return_detail: R::Plain },
        "GetPressedKeys" => BuiltinFunctionInfo { bytecode: B::GetPressedKeys, return_type: T::List, is_nullable: false, params: P_GET_PRESSED_KEYS, return_detail: R::EnumList("APICA::Key") },
        "GetKeyHoldTime" => BuiltinFunctionInfo { bytecode: B::GetKeyHoldTime, return_type: T::Float, is_nullable: false, params: P_GET_KEY_HOLD_TIME, return_detail: R::Plain },
        "IsAnyKeyPressed" => BuiltinFunctionInfo { bytecode: B::IsAnyKeyPressed, return_type: T::Bool, is_nullable: false, params: P_IS_ANY_KEY_PRESSED, return_detail: R::Plain },
        "SetMousePosition" => BuiltinFunctionInfo { bytecode: B::SetMousePosition, return_type: T::Null, is_nullable: true, params: P_SET_MOUSE_POSITION, return_detail: R::Plain },
        "SetMouseLocked" => BuiltinFunctionInfo { bytecode: B::SetMouseLocked, return_type: T::Null, is_nullable: true, params: P_SET_MOUSE_LOCKED, return_detail: R::Plain },
        "SetCursor" => BuiltinFunctionInfo { bytecode: B::SetCursor, return_type: T::Null, is_nullable: true, params: P_SET_CURSOR, return_detail: R::Plain },
        "SetCursorImage" => BuiltinFunctionInfo { bytecode: B::SetCursorImage, return_type: T::Null, is_nullable: true, params: P_SET_CURSOR_IMAGE, return_detail: R::Plain },
        "IsMouseInWindow" => BuiltinFunctionInfo { bytecode: B::IsMouseInWindow, return_type: T::Bool, is_nullable: false, params: P_IS_MOUSE_IN_WINDOW, return_detail: R::Plain },
        "IsDoubleClicked" => BuiltinFunctionInfo { bytecode: B::IsDoubleClicked, return_type: T::Bool, is_nullable: false, params: P_IS_DOUBLE_CLICKED, return_detail: R::Plain },
        "IsMouseDragging" => BuiltinFunctionInfo { bytecode: B::IsMouseDragging, return_type: T::Bool, is_nullable: false, params: P_IS_MOUSE_DRAGGING, return_detail: R::Plain },
        "GetDragStartX" => BuiltinFunctionInfo { bytecode: B::GetDragStartX, return_type: T::Float, is_nullable: false, params: P_GET_DRAG_START_X, return_detail: R::Plain },
        "GetDragStartY" => BuiltinFunctionInfo { bytecode: B::GetDragStartY, return_type: T::Float, is_nullable: false, params: P_GET_DRAG_START_Y, return_detail: R::Plain },
        "GetMouseWheelX" => BuiltinFunctionInfo { bytecode: B::GetMouseWheelX, return_type: T::Float, is_nullable: false, params: P_GET_MOUSE_WHEEL_X, return_detail: R::Plain },
        "GetGamepadName" => BuiltinFunctionInfo { bytecode: B::GetGamepadName, return_type: T::String, is_nullable: true, params: P_GET_GAMEPAD_NAME, return_detail: R::Plain },
        "GetGamepadCount" => BuiltinFunctionInfo { bytecode: B::GetGamepadCount, return_type: T::UnsignedInt, is_nullable: false, params: P_GET_GAMEPAD_COUNT, return_detail: R::Plain },
        "SetGamepadDeadzone" => BuiltinFunctionInfo { bytecode: B::SetGamepadDeadzone, return_type: T::Null, is_nullable: true, params: P_SET_GAMEPAD_DEADZONE, return_detail: R::Plain },
        "GetLastGamepadButton" => BuiltinFunctionInfo { bytecode: B::GetLastGamepadButton, return_type: T::UnsignedInt, is_nullable: true, params: P_GET_LAST_GAMEPAD_BUTTON, return_detail: R::Enumeration("APICA::GamepadButton") },
        "GetLastInputDevice" => BuiltinFunctionInfo { bytecode: B::GetLastInputDevice, return_type: T::UnsignedInt, is_nullable: false, params: P_GET_LAST_INPUT_DEVICE, return_detail: R::Enumeration("APICA::InputDevice") },
        "ParseColor" => BuiltinFunctionInfo { bytecode: B::ParseColor, return_type: T::UnsignedInt, is_nullable: true, params: P_PARSE_COLOR, return_detail: R::Handle(HandleType::Color) },
        "ColorToHex" => BuiltinFunctionInfo { bytecode: B::ColorToHex, return_type: T::String, is_nullable: false, params: P_COLOR_TO_HEX, return_detail: R::Plain },
        "DrawPolylineAt" => BuiltinFunctionInfo { bytecode: B::DrawPolylineAt, return_type: T::Null, is_nullable: true, params: P_DRAW_POLYLINE_AT, return_detail: R::Plain },
        "DrawDashedLineAt" => BuiltinFunctionInfo { bytecode: B::DrawDashedLineAt, return_type: T::Null, is_nullable: true, params: P_DRAW_DASHED_LINE_AT, return_detail: R::Plain },
        "DrawBezierAt" => BuiltinFunctionInfo { bytecode: B::DrawBezierAt, return_type: T::Null, is_nullable: true, params: P_DRAW_BEZIER_AT, return_detail: R::Plain },
        "DrawSplineAt" => BuiltinFunctionInfo { bytecode: B::DrawSplineAt, return_type: T::Null, is_nullable: true, params: P_DRAW_SPLINE_AT, return_detail: R::Plain },
        "DrawRingAt" => BuiltinFunctionInfo { bytecode: B::DrawRingAt, return_type: T::Null, is_nullable: true, params: P_DRAW_RING_AT, return_detail: R::Plain },
        "DrawArrowAt" => BuiltinFunctionInfo { bytecode: B::DrawArrowAt, return_type: T::Null, is_nullable: true, params: P_DRAW_ARROW_AT, return_detail: R::Plain },
        "DrawGrid" => BuiltinFunctionInfo { bytecode: B::DrawGrid, return_type: T::Null, is_nullable: true, params: P_DRAW_GRID, return_detail: R::Plain },
        "DrawGradientCircleAt" => BuiltinFunctionInfo { bytecode: B::DrawGradientCircleAt, return_type: T::Null, is_nullable: true, params: P_DRAW_GRADIENT_CIRCLE_AT, return_detail: R::Plain },
        "DrawNineSliceAt" => BuiltinFunctionInfo { bytecode: B::DrawNineSliceAt, return_type: T::Null, is_nullable: true, params: P_DRAW_NINE_SLICE_AT, return_detail: R::Plain },
        "DrawTexturedPolygonAt" => BuiltinFunctionInfo { bytecode: B::DrawTexturedPolygonAt, return_type: T::Null, is_nullable: true, params: P_DRAW_TEXTURED_POLYGON_AT, return_detail: R::Plain },
        "DrawSpriteBatch" => BuiltinFunctionInfo { bytecode: B::DrawSpriteBatch, return_type: T::Null, is_nullable: true, params: P_DRAW_SPRITE_BATCH, return_detail: R::Plain },
        "SetGlobalTint" => BuiltinFunctionInfo { bytecode: B::SetGlobalTint, return_type: T::Null, is_nullable: true, params: P_SET_GLOBAL_TINT, return_detail: R::Plain },
        "DrawTiledBackground" => BuiltinFunctionInfo { bytecode: B::DrawTiledBackground, return_type: T::Null, is_nullable: true, params: P_DRAW_TILED_BACKGROUND, return_detail: R::Plain },
        "SetAmbientLight" => BuiltinFunctionInfo { bytecode: B::SetAmbientLight, return_type: T::Null, is_nullable: true, params: P_SET_AMBIENT_LIGHT, return_detail: R::Plain },
        "DrawLight" => BuiltinFunctionInfo { bytecode: B::DrawLight, return_type: T::Null, is_nullable: true, params: P_DRAW_LIGHT, return_detail: R::Plain },
        "GetPixelColor" => BuiltinFunctionInfo { bytecode: B::GetPixelColor, return_type: T::UnsignedInt, is_nullable: true, params: P_GET_PIXEL_COLOR, return_detail: R::Handle(HandleType::Color) },
        "GetCanvasPixelColor" => BuiltinFunctionInfo { bytecode: B::GetCanvasPixelColor, return_type: T::UnsignedInt, is_nullable: true, params: P_GET_CANVAS_PIXEL_COLOR, return_detail: R::Handle(HandleType::Color) },
        "SaveCanvas" => BuiltinFunctionInfo { bytecode: B::SaveCanvas, return_type: T::Null, is_nullable: true, params: P_SAVE_CANVAS, return_detail: R::Plain },
        "CreateImage" => BuiltinFunctionInfo { bytecode: B::CreateImage, return_type: T::UnsignedInt, is_nullable: false, params: P_CREATE_IMAGE, return_detail: R::Handle(HandleType::Spritesheet) },
        "SetImagePixel" => BuiltinFunctionInfo { bytecode: B::SetImagePixel, return_type: T::Null, is_nullable: true, params: P_SET_IMAGE_PIXEL, return_detail: R::Plain },
        "UpdateImage" => BuiltinFunctionInfo { bytecode: B::UpdateImage, return_type: T::Null, is_nullable: true, params: P_UPDATE_IMAGE, return_detail: R::Plain },
        "SetTextureFilter" => BuiltinFunctionInfo { bytecode: B::SetTextureFilter, return_type: T::Null, is_nullable: true, params: P_SET_TEXTURE_FILTER, return_detail: R::Plain },
        "PauseTimer" => BuiltinFunctionInfo { bytecode: B::PauseTimer, return_type: T::Null, is_nullable: true, params: P_PAUSE_TIMER, return_detail: R::Plain },
        "ResumeTimer" => BuiltinFunctionInfo { bytecode: B::ResumeTimer, return_type: T::Null, is_nullable: true, params: P_RESUME_TIMER, return_detail: R::Plain },
        "GetTimerRemaining" => BuiltinFunctionInfo { bytecode: B::GetTimerRemaining, return_type: T::Float, is_nullable: true, params: P_GET_TIMER_REMAINING, return_detail: R::Plain },
        "SetTimeScale" => BuiltinFunctionInfo { bytecode: B::SetTimeScale, return_type: T::Null, is_nullable: true, params: P_SET_TIME_SCALE, return_detail: R::Plain },
        "MeasureText" => BuiltinFunctionInfo { bytecode: B::MeasureText, return_type: T::Struct, is_nullable: false, params: P_MEASURE_TEXT, return_detail: R::Structure("APICA::Size") },
        "DisplayOutlinedTextAt" => BuiltinFunctionInfo { bytecode: B::DisplayOutlinedTextAt, return_type: T::Null, is_nullable: true, params: P_DISPLAY_OUTLINED_TEXT_AT, return_detail: R::Plain },
        "DisplayTextExAt" => BuiltinFunctionInfo { bytecode: B::DisplayTextExAt, return_type: T::Null, is_nullable: true, params: P_DISPLAY_TEXT_EX_AT, return_detail: R::Plain },
        "TruncateText" => BuiltinFunctionInfo { bytecode: B::TruncateText, return_type: T::String, is_nullable: false, params: P_TRUNCATE_TEXT, return_detail: R::Plain },
        "Button" => BuiltinFunctionInfo { bytecode: B::Button, return_type: T::Bool, is_nullable: false, params: P_BUTTON, return_detail: R::Plain },
        "Checkbox" => BuiltinFunctionInfo { bytecode: B::Checkbox, return_type: T::Bool, is_nullable: false, params: P_CHECKBOX, return_detail: R::Plain },
        "Slider" => BuiltinFunctionInfo { bytecode: B::Slider, return_type: T::Float, is_nullable: false, params: P_SLIDER, return_detail: R::Plain },
        "ProgressBar" => BuiltinFunctionInfo { bytecode: B::ProgressBar, return_type: T::Null, is_nullable: true, params: P_PROGRESS_BAR, return_detail: R::Plain },
        "TextInput" => BuiltinFunctionInfo { bytecode: B::TextInput, return_type: T::Bool, is_nullable: false, params: P_TEXT_INPUT, return_detail: R::Plain },
        "Dropdown" => BuiltinFunctionInfo { bytecode: B::Dropdown, return_type: T::UnsignedInt, is_nullable: false, params: P_DROPDOWN, return_detail: R::Plain },
        "TabBar" => BuiltinFunctionInfo { bytecode: B::TabBar, return_type: T::UnsignedInt, is_nullable: false, params: P_TAB_BAR, return_detail: R::Plain },
        "BeginScrollArea" => BuiltinFunctionInfo { bytecode: B::BeginScrollArea, return_type: T::Float, is_nullable: false, params: P_BEGIN_SCROLL_AREA, return_detail: R::Plain },
        "EndScrollArea" => BuiltinFunctionInfo { bytecode: B::EndScrollArea, return_type: T::Null, is_nullable: true, params: P_END_SCROLL_AREA, return_detail: R::Plain },
        "Tooltip" => BuiltinFunctionInfo { bytecode: B::Tooltip, return_type: T::Null, is_nullable: true, params: P_TOOLTIP, return_detail: R::Plain },
        "MessageBox" => BuiltinFunctionInfo { bytecode: B::MessageBox, return_type: T::Bool, is_nullable: false, params: P_MESSAGE_BOX, return_detail: R::Plain },
        "GetMusicVolume" => BuiltinFunctionInfo { bytecode: B::GetMusicVolume, return_type: T::Float, is_nullable: false, params: P_GET_MUSIC_VOLUME, return_detail: R::Plain },
        "GetSoundVolume" => BuiltinFunctionInfo { bytecode: B::GetSoundVolume, return_type: T::Float, is_nullable: false, params: P_GET_SOUND_VOLUME, return_detail: R::Plain },
        "SetSoundVolume" => BuiltinFunctionInfo { bytecode: B::SetSoundVolume, return_type: T::Null, is_nullable: true, params: P_SET_SOUND_VOLUME, return_detail: R::Plain },
        "SetSoundGroup" => BuiltinFunctionInfo { bytecode: B::SetSoundGroup, return_type: T::Null, is_nullable: true, params: P_SET_SOUND_GROUP, return_detail: R::Plain },
        "SetGroupVolume" => BuiltinFunctionInfo { bytecode: B::SetGroupVolume, return_type: T::Null, is_nullable: true, params: P_SET_GROUP_VOLUME, return_detail: R::Plain },
        "GetGroupVolume" => BuiltinFunctionInfo { bytecode: B::GetGroupVolume, return_type: T::Float, is_nullable: false, params: P_GET_GROUP_VOLUME, return_detail: R::Plain },
        "CrossfadeMusic" => BuiltinFunctionInfo { bytecode: B::CrossfadeMusic, return_type: T::Null, is_nullable: true, params: P_CROSSFADE_MUSIC, return_detail: R::Plain },
        "PlaySoundAt" => BuiltinFunctionInfo { bytecode: B::PlaySoundAt, return_type: T::Null, is_nullable: true, params: P_PLAY_SOUND_AT, return_detail: R::Plain },
        "PlaySoundRandomPitch" => BuiltinFunctionInfo { bytecode: B::PlaySoundRandomPitch, return_type: T::Null, is_nullable: true, params: P_PLAY_SOUND_RANDOM_PITCH, return_detail: R::Plain },
        "SetMusicLoop" => BuiltinFunctionInfo { bytecode: B::SetMusicLoop, return_type: T::Null, is_nullable: true, params: P_SET_MUSIC_LOOP, return_detail: R::Plain },
        "PlayTone" => BuiltinFunctionInfo { bytecode: B::PlayTone, return_type: T::Null, is_nullable: true, params: P_PLAY_TONE, return_detail: R::Plain },
        "SetAudioEffect" => BuiltinFunctionInfo { bytecode: B::SetAudioEffect, return_type: T::Null, is_nullable: true, params: P_SET_AUDIO_EFFECT, return_detail: R::Plain },
        "GetMusicSpectrum" => BuiltinFunctionInfo { bytecode: B::GetMusicSpectrum, return_type: T::List, is_nullable: false, params: P_GET_MUSIC_SPECTRUM, return_detail: R::FloatList },
        "Raycast" => BuiltinFunctionInfo { bytecode: B::Raycast, return_type: T::Struct, is_nullable: true, params: P_RAYCAST, return_detail: R::Structure("APICA::RayHit") },
        "RaycastTilemap" => BuiltinFunctionInfo { bytecode: B::RaycastTilemap, return_type: T::Struct, is_nullable: true, params: P_RAYCAST_TILEMAP, return_detail: R::Structure("APICA::RayHit") },
        "HasLineOfSight" => BuiltinFunctionInfo { bytecode: B::HasLineOfSight, return_type: T::Bool, is_nullable: false, params: P_HAS_LINE_OF_SIGHT, return_detail: R::Plain },
        "DoPolygonsCollide" => BuiltinFunctionInfo { bytecode: B::DoPolygonsCollide, return_type: T::Bool, is_nullable: false, params: P_DO_POLYGONS_COLLIDE, return_detail: R::Plain },
        "CheckCirclePolygonCollision" => BuiltinFunctionInfo { bytecode: B::CheckCirclePolygonCollision, return_type: T::Bool, is_nullable: false, params: P_CHECK_CIRCLE_POLYGON_COLLISION, return_detail: R::Plain },
        "GetRectOverlap" => BuiltinFunctionInfo { bytecode: B::GetRectOverlap, return_type: T::Struct, is_nullable: true, params: P_GET_RECT_OVERLAP, return_detail: R::Structure("APICA::Rect") },
        "GetClosestPointOnLine" => BuiltinFunctionInfo { bytecode: B::GetClosestPointOnLine, return_type: T::Struct, is_nullable: false, params: P_GET_CLOSEST_POINT_ON_LINE, return_detail: R::Structure("APICA::Point") },
        "DistanceToLine" => BuiltinFunctionInfo { bytecode: B::DistanceToLine, return_type: T::Float, is_nullable: false, params: P_DISTANCE_TO_LINE, return_detail: R::Plain },
        "DistanceToRect" => BuiltinFunctionInfo { bytecode: B::DistanceToRect, return_type: T::Float, is_nullable: false, params: P_DISTANCE_TO_RECT, return_detail: R::Plain },
        "DoSpritesCollide" => BuiltinFunctionInfo { bytecode: B::DoSpritesCollide, return_type: T::Bool, is_nullable: false, params: P_DO_SPRITES_COLLIDE, return_detail: R::Plain },
        "CreateSpatialGrid" => BuiltinFunctionInfo { bytecode: B::CreateSpatialGrid, return_type: T::UnsignedInt, is_nullable: false, params: P_CREATE_SPATIAL_GRID, return_detail: R::Handle(HandleType::Grid) },
        "GridInsert" => BuiltinFunctionInfo { bytecode: B::GridInsert, return_type: T::Null, is_nullable: true, params: P_GRID_INSERT, return_detail: R::Plain },
        "GridRemove" => BuiltinFunctionInfo { bytecode: B::GridRemove, return_type: T::Null, is_nullable: true, params: P_GRID_REMOVE, return_detail: R::Plain },
        "GridClear" => BuiltinFunctionInfo { bytecode: B::GridClear, return_type: T::Null, is_nullable: true, params: P_GRID_CLEAR, return_detail: R::Plain },
        "QueryGrid" => BuiltinFunctionInfo { bytecode: B::QueryGrid, return_type: T::List, is_nullable: false, params: P_QUERY_GRID, return_detail: R::UintList },
        "MoveCircle" => BuiltinFunctionInfo { bytecode: B::MoveCircle, return_type: T::Struct, is_nullable: false, params: P_MOVE_CIRCLE, return_detail: R::Structure("APICA::MoveResult") },
        "BounceVector" => BuiltinFunctionInfo { bytecode: B::BounceVector, return_type: T::Struct, is_nullable: false, params: P_BOUNCE_VECTOR, return_detail: R::Structure("APICA::Point") },
        "SaveData" => BuiltinFunctionInfo { bytecode: B::SaveData, return_type: T::Null, is_nullable: true, params: P_SAVE_DATA, return_detail: R::Plain },
        "LoadData" => BuiltinFunctionInfo { bytecode: B::LoadData, return_type: T::Any, is_nullable: true, params: P_LOAD_DATA, return_detail: R::SameAsArgument(1) },
        "DeleteData" => BuiltinFunctionInfo { bytecode: B::DeleteData, return_type: T::Null, is_nullable: true, params: P_DELETE_DATA, return_detail: R::Plain },
        "HasData" => BuiltinFunctionInfo { bytecode: B::HasData, return_type: T::Bool, is_nullable: false, params: P_HAS_DATA, return_detail: R::Plain },
        "ListData" => BuiltinFunctionInfo { bytecode: B::ListData, return_type: T::List, is_nullable: false, params: P_LIST_DATA, return_detail: R::StringList },
        "ReadAllText" => BuiltinFunctionInfo { bytecode: B::ReadAllText, return_type: T::String, is_nullable: false, params: P_READ_ALL_TEXT, return_detail: R::Plain },
        "WriteAllText" => BuiltinFunctionInfo { bytecode: B::WriteAllText, return_type: T::Null, is_nullable: true, params: P_WRITE_ALL_TEXT, return_detail: R::Plain },
        "AppendText" => BuiltinFunctionInfo { bytecode: B::AppendText, return_type: T::Null, is_nullable: true, params: P_APPEND_TEXT, return_detail: R::Plain },
        "ReadLines" => BuiltinFunctionInfo { bytecode: B::ReadLines, return_type: T::List, is_nullable: false, params: P_READ_LINES, return_detail: R::StringList },
        "ReadBytes" => BuiltinFunctionInfo { bytecode: B::ReadBytes, return_type: T::List, is_nullable: false, params: P_READ_BYTES, return_detail: R::UintList },
        "WriteBytes" => BuiltinFunctionInfo { bytecode: B::WriteBytes, return_type: T::Null, is_nullable: true, params: P_WRITE_BYTES, return_detail: R::Plain },
        "DeleteDirectory" => BuiltinFunctionInfo { bytecode: B::DeleteDirectory, return_type: T::Null, is_nullable: true, params: P_DELETE_DIRECTORY, return_detail: R::Plain },
        "GetFileModifiedTime" => BuiltinFunctionInfo { bytecode: B::GetFileModifiedTime, return_type: T::UnsignedInt, is_nullable: false, params: P_GET_FILE_MODIFIED_TIME, return_detail: R::Plain },
        "JoinPath" => BuiltinFunctionInfo { bytecode: B::JoinPath, return_type: T::String, is_nullable: false, params: P_JOIN_PATH, return_detail: R::Plain },
        "GetFileName" => BuiltinFunctionInfo { bytecode: B::GetFileName, return_type: T::String, is_nullable: false, params: P_GET_FILE_NAME, return_detail: R::Plain },
        "GetFileExtension" => BuiltinFunctionInfo { bytecode: B::GetFileExtension, return_type: T::String, is_nullable: false, params: P_GET_FILE_EXTENSION, return_detail: R::Plain },
        "GetParentPath" => BuiltinFunctionInfo { bytecode: B::GetParentPath, return_type: T::String, is_nullable: false, params: P_GET_PARENT_PATH, return_detail: R::Plain },
        "ParseJSON" => BuiltinFunctionInfo { bytecode: B::ParseJSON, return_type: T::Any, is_nullable: true, params: P_PARSE_J_S_O_N, return_detail: R::Plain },
        "ToJSON" => BuiltinFunctionInfo { bytecode: B::ToJSON, return_type: T::String, is_nullable: false, params: P_TO_J_S_O_N, return_detail: R::Plain },
        "ParseCSV" => BuiltinFunctionInfo { bytecode: B::ParseCSV, return_type: T::List, is_nullable: false, params: P_PARSE_C_S_V, return_detail: R::StringTable },
        "Compress" => BuiltinFunctionInfo { bytecode: B::Compress, return_type: T::String, is_nullable: false, params: P_COMPRESS, return_detail: R::Plain },
        "Decompress" => BuiltinFunctionInfo { bytecode: B::Decompress, return_type: T::String, is_nullable: true, params: P_DECOMPRESS, return_detail: R::Plain },
        "EncodeBase64" => BuiltinFunctionInfo { bytecode: B::EncodeBase64, return_type: T::String, is_nullable: false, params: P_ENCODE_BASE64, return_detail: R::Plain },
        "DecodeBase64" => BuiltinFunctionInfo { bytecode: B::DecodeBase64, return_type: T::String, is_nullable: true, params: P_DECODE_BASE64, return_detail: R::Plain },
        "HashText" => BuiltinFunctionInfo { bytecode: B::HashText, return_type: T::String, is_nullable: false, params: P_HASH_TEXT, return_detail: R::Plain },
        "FromCodePoint" => BuiltinFunctionInfo { bytecode: B::FromCodePoint, return_type: T::Char, is_nullable: true, params: P_FROM_CODE_POINT, return_detail: R::Plain },
        "ShowNotification" => BuiltinFunctionInfo { bytecode: B::ShowNotification, return_type: T::Null, is_nullable: true, params: P_SHOW_NOTIFICATION, return_detail: R::Plain },
        "FormatNumber" => BuiltinFunctionInfo { bytecode: B::FormatNumber, return_type: T::String, is_nullable: false, params: P_FORMAT_NUMBER, return_detail: R::Plain },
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
    Int(i64),
    Uint(u64),
    /// A resource given by the system (`APICA::DEFAULT_FONT`).
    Handle(HandleType, u64),
}

impl BuiltinConstant {
    pub fn value(self) -> apica_common::values::Value {
        use apica_common::values::Value;
        match self {
            Self::Float(f) => Value::Float(Some(f)),
            Self::Int(i) => Value::Integer(Some(i)),
            Self::Uint(u) => Value::UnsignedInteger(Some(u)),
            Self::Handle(_, id) => Value::UnsignedInteger(Some(id)),
        }
    }

    pub fn type_value(self) -> TypeValue {
        match self {
            Self::Float(_) => TypeValue::new(TypeBytecode::Float, false),
            Self::Int(_) => TypeValue::new(TypeBytecode::Int, false),
            Self::Uint(_) => TypeValue::new(TypeBytecode::UnsignedInt, false),
            Self::Handle(handle, _) => TypeValue::handle(handle, false),
        }
    }

    /// The value as written in source code.
    pub fn repr(self) -> String {
        match self {
            Self::Float(f) => f.to_string(),
            Self::Int(i) => i.to_string(),
            Self::Uint(u) => u.to_string(),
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
    // Since 0.14.0: limits of the numbers, and mathematical constants.
    ("INT_MIN", BuiltinConstant::Int(i64::MIN)),
    ("INT_MAX", BuiltinConstant::Int(i64::MAX)),
    ("UINT_MAX", BuiltinConstant::Uint(u64::MAX)),
    ("FLOAT_MAX", BuiltinConstant::Float(f64::MAX)),
    ("EPSILON", BuiltinConstant::Float(f64::EPSILON)),
    ("INFINITY", BuiltinConstant::Float(f64::INFINITY)),
    ("NAN", BuiltinConstant::Float(f64::NAN)),
    ("E", BuiltinConstant::Float(std::f64::consts::E)),
    ("SQRT2", BuiltinConstant::Float(std::f64::consts::SQRT_2)),
];

pub fn lookup_builtin_constant(name: &str) -> Option<BuiltinConstant> {
    BUILTIN_CONSTANTS.iter().find(|(n, _)| *n == name).map(|&(_, v)| v)
}

/// Name of the builtin error constructor: `error(name: string!, details: string = null): error!`.
pub const ERROR_CONSTRUCTOR_NAME: &str = "error";
