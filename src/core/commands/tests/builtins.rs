//! Builtin functions, methods and structures.

use super::{analyzer_errors, assert_diagnostics, compile, diagnostics, errors_with_specs};

#[test]
fn icon_specification() {
    for good in ["\"assets/icon.png\"", "\"icon.png\""] {
        assert!(errors_with_specs(&format!("icon: {good}")).is_empty(), "{good}");
    }
    for bad in ["\"/etc/icon.png\"", "\"../other/icon.png\"", "\"\"", "\"C:/icon.png\""] {
        let errors = errors_with_specs(&format!("icon: {bad}"));
        assert!(errors.iter().any(|e| e.contains("Invalid icon path")), "{bad}: {errors:?}");
    }
    let errors = errors_with_specs("icon: 3");
    assert!(errors.iter().any(|e| e.contains("icon")), "{errors:?}");
}

#[test]
fn installed_apps_are_app_info_structures() {
    let ok = |body: &str| {
        let errors = analyzer_errors(&format!("entry init {{\n{body}\n}}"));
        assert!(errors.is_empty(), "{body}: {errors:?}");
    };
    ok("const apps: list<struct<APICA::AppInfo>!>! = APICA::GetInstalledApps()\nAPICA::LognInfo(apps.length())");
    ok("const apps = APICA::GetInstalledApps()\nfor (var i: uint! = 0; i < apps.length(); i++) {\n\
            const app = apps[i]\nconst name: string! = app.name\nconst title: string = app.title\n\
            const w: uint = app.width\nconst logger: bool = app.logger\n\
            APICA::LognInfo(name, title, app.id, app.version, app.icon, w, app.height, app.renderer_width, app.renderer_height, logger)\n}");
    let errors = analyzer_errors("func show(app: struct<APICA::AppInfo>!) { APICA::LognInfo(app.name) }\nentry init { show(APICA::GetInstalledApps()[0]) }");
    assert!(errors.is_empty(), "{errors:?}");
    ok("const icon: builtin<spritesheet> = APICA::LoadAppIcon(\"PONG\")\nif (icon != null) APICA::DrawSprite2DScaledAt(icon, 0, 1.0, 2.0, 32, 32)");

    let err = |body: &str, expected: &str| {
        let errors = analyzer_errors(&format!("entry init {{\n{body}\n}}"));
        assert!(errors.iter().any(|e| e.contains(expected)), "{body}: {errors:?}");
    };
    err("const apps: list<string!>! = APICA::GetInstalledApps()", "Cannot assign");
    err("var app = APICA::GetInstalledApps()[0]\napp.title = \"x\"", "constant");
    err("APICA::LognInfo(APICA::GetInstalledApps()[0].size)", "has no attribute `size`");
}

#[test]
fn modifying_methods_are_checked() {
    let decls = "struct Bag {\n    public var items: list<int!>! = []\n    public const fixed: list<int!>! = []\n    constructor() {}\n    public func add(v: int!) { this.items.push(v) }\n}\nfunc make(): list<int!>! { return [] }\n";
    let ok = |body: &str| {
        let errors = analyzer_errors(&format!("{decls}entry init {{\n{body}\n}}"));
        assert!(errors.is_empty(), "{body}: {errors:?}");
    };
    ok("var l: list<int!>! = []\nl.push(1)\nl.insert(0, 2)\nl.insert(-1, 3)\nconst a: int! = l.pop()\nconst b: int! = l.removeAt(0)\nl.clear()\nAPICA::LognInfo(a, b)");
    ok("var f: list<float!>! = []\nf.push(1)");
    ok("var s: string! = \"\"\ns.push(\"a\")\ns.push('b')\nconst c: char! = s.pop()\ns.clear()\nAPICA::LognInfo(c)");
    ok("var d: dict<string!, int!>! = [:]\nconst v: int = d.remove(\"a\")\nd.clear()\nAPICA::LognInfo(v)");
    ok("var l: list<int!>! = []\nconst r = &l\nr.push(1)\n(*r).push(2)");
    ok("var b = Bag()\nb.add(1)\nb.items.push(2)");
    ok("var grid: list<list<int!>!>! = []\ngrid.push([1])");

    let err = |body: &str, expected: &str| {
        let errors = analyzer_errors(&format!("{decls}entry init {{\n{body}\n}}"));
        assert!(errors.iter().any(|e| e.contains(expected)), "{body}: {errors:?}");
    };
    err("const l: list<int!>! = []\nl.push(1)", "Cannot modify the constant `l` with `push`");
    err("var l: list<int!>! = []\nl.push(\"a\")", "Argument 1 of `push` expects <int!>, got <string!>");
    err("var l: list<int!>! = []\nl.push()", "Method `push` takes 1 argument(s), got 0");
    err("var l: list<int!>! = []\nl.insert(\"a\", 1)", "Argument 1 of `insert` expects <int> or <uint>");
    err("var l: list<int!>! = []\nl.remove(1)", "Method `remove` is only available on dict or set, not on <list<int!>!>");
    err("var l: list<int!>! = []\nl?.push(1)", "`?.push` cannot be used");
    err("var l: list<int!>! = []\nconst s: string! = l.pop()", "Cannot assign");
    err("var l: list<int!>! = []\nAPICA::LognInfo(l.push)", "Unknown member property `push`");
    err("var s: string! = \"\"\ns.push(1)", "Argument 1 of `push` expects <string> or <char>");
    err("var d: dict<string!, int!>! = [:]\nd.insert(0, \"a\")", "Method `insert` is only available on string or list");
    err("var n: int! = 1\nn.push(1)", "Method `push` is only available on list, string or dict");
    err("make().push(1)", "call it on a variable, not on a temporary value");
    err("var b = Bag()\nb.fixed.push(1)", "Cannot modify the constant attribute `fixed` with `push`");
    err("const b = Bag()\nb.add(1)", "the constant `b`");
}

#[test]
fn utility_builtins_are_type_checked() {
    let ok = |body: &str| {
        let errors = analyzer_errors(&format!("entry init {{\n{body}\n}}"));
        assert!(errors.is_empty(), "{body}: {errors:?}");
    };
    // Random.
    ok("APICA::SetRandomSeed(42)\nconst i: int! = APICA::RandomInt(-5, 5)\nconst u: uint! = APICA::RandomUint(0, 9)\nAPICA::LognInfo(i, u)");
    ok("const f: float! = APICA::RandomFloat() + APICA::RandomFloatRange(1, 2.5)\nconst b: bool! = APICA::RandomBool() || APICA::Chance(0.25)\nAPICA::LognInfo(f, b)");
    // Numeric builtins keep the type of their arguments.
    ok("const a: uint! = APICA::Abs(3)\nconst b: int! = APICA::Abs(-3)\nconst c: float! = APICA::Abs(-1.5)\nAPICA::LognInfo(a, b, c)");
    ok("const m: uint! = APICA::Min(1, 2)\nconst n: int! = APICA::Max(-1, 2)\nconst o: float! = APICA::Clamp(5, 0, 1.0)\nAPICA::LognInfo(m, n, o)");
    ok("var x: int! = 3\nx = APICA::Clamp(x, 0, 10)\nconst s: int! = APICA::Sign(x)\nAPICA::LognInfo(s, APICA::Min(b: 1, a: 2))");
    // Float maths take any number.
    ok("const r: float! = APICA::Sqrt(16) + APICA::Pow(2, 8) + APICA::Floor(1.5) + APICA::Ceil(1) + APICA::Round(2.5)\nAPICA::LognInfo(r)");
    ok("const t: float! = APICA::Lerp(0, 10, 0.5) + APICA::Sin(APICA::PI) + APICA::Cos(APICA::TAU) + APICA::Tan(0) + APICA::Atan2(1, 1)\nAPICA::LognInfo(t)");
    ok("const d: float! = APICA::ToRadians(90) + APICA::ToDegrees(1) + APICA::Distance(0, 0, 3, 4) + APICA::Angle(0, 0, 1, 1)\nAPICA::LognInfo(d)");
    ok("const pi: float! = APICA::PI\nAPICA::LognInfo(pi * 2)");
    // Conversions.
    ok("const i: int = APICA::ParseInt(\"42\")\nconst u: uint = APICA::ParseUint(\"0xFF\")\nconst f: float = APICA::ParseFloat(\"1.5\")\nAPICA::LognInfo(i, u, f)");
    ok("const s: string! = [1, 2] as string\nAPICA::LognInfo(s)");
    // Mouse.
    ok("const x: float! = APICA::GetMouseX() + APICA::GetMouseY() + APICA::GetMouseWheel()\nAPICA::LognInfo(x)");
    ok("const b: enum<APICA::MouseButton>! = APICA::MouseButton.Left\nAPICA::LognInfo(APICA::IsMouseButtonPressed(b), APICA::IsMouseButtonJustPressed(APICA::MouseButton.Right))");
    ok("APICA::LognInfo(APICA::IsMouseButtonReleased(APICA::MouseButton.Middle), APICA::IsMouseButtonJustReleased(APICA::MouseButton.Forward))");

    let err = |body: &str, expected: &str| {
        let errors = analyzer_errors(&format!("entry init {{\n{body}\n}}"));
        assert!(errors.iter().any(|e| e.contains(expected)), "{body}: {errors:?}");
    };
    // `x as string` replaces the former `APICA::ToString`.
    err("APICA::LognInfo(APICA::ToString(1))", "Unknown builtin function `APICA::ToString`");
    err("const s: string! = APICA::Abs(-3)", "Cannot assign expression of type <int!> to <string!>");
    err("const i: int! = APICA::Max(1, 2.0)", "Cannot assign expression of type <float!> to <int!>");
    err("APICA::LognInfo(APICA::Abs(\"3\"))", "Parameter `x` of `APICA::Abs` expects a non-null number (int!, uint! or float!), got <string!>");
    err("const n: int = 1\nAPICA::LognInfo(APICA::Min(n, 2))", "Parameter `a` of `APICA::Min` expects a non-null number");
    err("APICA::LognInfo(APICA::Max(APICA::Key.A, 2))", "expects a non-null number");
    err("APICA::LognInfo(APICA::Clamp(1, 2))", "expects 3 argument(s), got 2");
    err("const s: string! = APICA::ParseInt(\"1\")", "Cannot assign expression of type <int> to <string!>");
    err("APICA::LognInfo(APICA::RandomInt(1.5, 2))", "Parameter `min` of `APICA::RandomInt` expects <int!>, got <float!>");
    err("APICA::LognInfo(APICA::IsMouseButtonPressed(1))", "expects <enum<APICA::MouseButton>!>, got <uint!>");
    err("APICA::LognInfo(APICA::MouseButton.Side)", "has no member `Side`");
    err("APICA::LognInfo(APICA::F)", "Unknown builtin constant `APICA::F`");
    err("APICA::PI = 3", "Cannot modify the builtin constant `APICA::PI`");
    err("APICA::TAU += 1", "Cannot modify the builtin constant `APICA::TAU`");
    err("APICA::PI++", "Cannot modify the builtin constant `APICA::PI`");
    err("const r = &APICA::PI", "Cannot modify or reference the builtin constant `APICA::PI`");
}

#[test]
fn window_and_collision_builtins_are_type_checked() {
    let ok = |body: &str| {
        let errors = analyzer_errors(&format!("entry init {{\n{body}\n}}"));
        assert!(errors.is_empty(), "{body}: {errors:?}");
    };
    ok("const w: uint! = APICA::GetWindowWidth() + APICA::GetWindowHeight() + APICA::GetRendererWidth() + APICA::GetRendererHeight() + APICA::GetFPS()\nAPICA::LognInfo(w, APICA::GetElapsedTime())");
    ok("const font = APICA::LoadFont(\"f.png\")\nconst w: float! = APICA::MeasureTextWidth(font, \"Hi\", 8)\nconst h: float! = APICA::MeasureTextHeight(font, \"Hi\", 8)\nAPICA::LognInfo(w, h)");
    ok("const a: bool! = APICA::CheckRectsCollision(0, 0, 10, 10, 5, 5, 10, 10) || APICA::CheckCirclesCollision(0, 0, 1, 2, 2, 1.5)\nAPICA::LognInfo(a)");
    ok("const b: bool! = APICA::CheckCircleRectCollision(0, 0, 1, 0, 0, 4, 4) && APICA::IsPointInRect(APICA::GetMouseX(), APICA::GetMouseY(), 0, 0, 10, 10) && APICA::IsPointInCircle(1, 1, 0, 0, 2)\nAPICA::LognInfo(b)");

    let err = |body: &str, expected: &str| {
        let errors = analyzer_errors(&format!("entry init {{\n{body}\n}}"));
        assert!(errors.iter().any(|e| e.contains(expected)), "{body}: {errors:?}");
    };
    err("APICA::LognInfo(APICA::IsPointInRect(0, 0, 1, 1))", "expects 6 argument(s), got 4");
    err("APICA::LognInfo(APICA::MeasureTextWidth(0, 3, 8))", "Parameter `text` of `APICA::MeasureTextWidth` expects <string!>, got <uint!>");
    err("const s: string! = APICA::GetFPS()", "Cannot assign expression of type <uint!> to <string!>");
}

#[test]
fn rendering_builtins_are_type_checked() {
    let ok = |body: &str| {
        let errors = analyzer_errors(&format!("entry init {{\n{body}\n}}"));
        assert!(errors.is_empty(), "{body}: {errors:?}");
    };
    ok("APICA::DrawSprite2DExAt(0 as builtin<spritesheet>, 1, 10, 20.5, 32, 32, APICA::PI / 4, true, false, APICA::HexColor(0xFFFFFFFF))");
    ok("APICA::DrawTriangleAt(0, 0, 10, 0, 5, 8.5, APICA::RGBColor(255, 0, 0))\nAPICA::DrawTriangleOutlineAt(0, 0, 10, 0, 5, 8, 1.5, APICA::HexColor(0x80FF0000))");
    ok("APICA::SetCamera(100, 50.5, 2)\nconst x: float! = APICA::GetMouseWorldX() + APICA::GetMouseWorldY()\nAPICA::ResetCamera()\nAPICA::LognInfo(x)");
    ok("const c: builtin<color>! = APICA::RGBColor(12, 34, 56)\nconst t: builtin<color>! = APICA::RGBAColor(0, 0, 0, 128)\nconst raw: uint! = c\nAPICA::LognInfo(c, t, raw)");
    ok("APICA::SetWindowClearColor(APICA::HexColor(0xFF10121C))\nAPICA::SetWindowClearColor(APICA::GetSystemFavoriteColor())\nAPICA::SetSystemFavoriteColor(0xFF0088FF as builtin<color>)");
    // Channels known only when the program runs are checked then.
    ok("var v: uint! = 300\nAPICA::LognInfo(APICA::RGBColor(v, 0, 0))");

    let err = |body: &str, expected: &str| {
        let errors = analyzer_errors(&format!("entry init {{\n{body}\n}}"));
        assert!(errors.iter().any(|e| e.contains(expected)), "{body}: {errors:?}");
    };
    err("APICA::LognInfo(APICA::RGBColor(256, 0, 0))", "Colour channel `256` of `APICA::RGBColor` is out of range: expected 0 to 255");
    err("APICA::LognInfo(APICA::RGBAColor(0, 0, 0, 1000))", "Colour channel `1000` of `APICA::RGBAColor`");
    err("APICA::LognInfo(APICA::RGBAColor(0, 0, 0))", "expects 4 argument(s), got 3");
    err("APICA::DrawSprite2DExAt(0 as builtin<spritesheet>, 1, 10, 20, 32, 32, 0, \"yes\", false, 0)", "Parameter `flip_x` of `APICA::DrawSprite2DExAt` expects <bool!>");
    err("APICA::SetCamera(0, 0)", "expects 3 argument(s), got 2");
    err("const s: string! = APICA::RGBColor(1, 2, 3)", "Cannot assign expression of type <builtin<color>!> to <string!>");
}

#[test]
fn audio_utility_and_effect_builtins_are_type_checked() {
    let ok = |body: &str| {
        let errors = analyzer_errors(&format!("entry init {{\n{body}\n}}"));
        assert!(errors.is_empty(), "{body}: {errors:?}");
    };
    ok("const jump: builtin<sound>! = APICA::LoadSound(\"jump.wav\")\nAPICA::PlaySound(jump, 0.5)\nAPICA::PlayMusic(jump, true, 1)\nAPICA::PauseMusic()\nAPICA::ResumeMusic()\nAPICA::SetMusicVolume(0.2)\nAPICA::StopMusic()\nAPICA::UnloadSound(jump)");
    ok("APICA::SetMasterVolume(0.5)\nconst v: float! = APICA::GetMasterVolume()\nAPICA::LognInfo(v)");
    ok("const c: builtin<color>! = APICA::LerpColor(APICA::HSVColor(200, 0.5, 1), APICA::HexColor(0xFFFFFFFF), 0.5)\nconst d: builtin<color>! = APICA::ColorWithAlpha(c, 128)\nconst sum: uint! = c + d\nAPICA::LognInfo(sum)");
    ok("const e: float! = APICA::EaseIn(0.5) + APICA::EaseOut(0.5) + APICA::EaseInOut(0.5) + APICA::MoveTowards(0, 10, 1)\nAPICA::LognInfo(e)");
    ok("const m: float! = APICA::Asin(0.5) + APICA::Acos(0.5) + APICA::Log(2) + APICA::Exp(1) + APICA::Noise2D(0.5, 1.5, 42)\nAPICA::LognInfo(m)");
    // Wrap keeps the type of its arguments, like Clamp.
    ok("const i: int! = APICA::Wrap(-1, 0, 5)\nconst u: uint! = APICA::Wrap(7, 0, 5)\nconst f: float! = APICA::Wrap(370, 0, 360.0)\nAPICA::LognInfo(i, u, f)");
    ok("APICA::ShakeCamera(4, 0.3)\nAPICA::DisplayTextColoredAt(APICA::LoadFont(\"f.png\"), \"Hi\", 4, 8, 16, APICA::HexColor(0xFFFF0000))\nAPICA::DrawRoundedRectangleAt(0, 0, 40, 20, 6, APICA::RGBColor(32, 32, 32))\nAPICA::DrawRoundedRectangleOutlineAt(0, 0, 40, 20, 6, 1.5, APICA::HexColor(0xFFFFFFFF))");

    let err = |body: &str, expected: &str| {
        let errors = analyzer_errors(&format!("entry init {{\n{body}\n}}"));
        assert!(errors.iter().any(|e| e.contains(expected)), "{body}: {errors:?}");
    };
    err("APICA::PlaySound(\"jump.wav\", 1)", "Parameter `sound` of `APICA::PlaySound` expects <builtin<sound>!>");
    err("APICA::PlayMusic(1 as builtin<sound>, \"yes\", 1)", "Parameter `looping` of `APICA::PlayMusic` expects <bool!>");
    err("APICA::PlayMusic(1, true)", "expects 3 argument(s), got 2");
    err("const s: string! = APICA::GetMasterVolume()", "Cannot assign expression of type <float!> to <string!>");
    err("APICA::LognInfo(APICA::Wrap(\"a\", 0, 1))", "Parameter `value` of `APICA::Wrap` expects a non-null number");
    err("APICA::LognInfo(APICA::ColorWithAlpha(APICA::HexColor(0xFF000000), 300))", "Colour channel `300` of `APICA::ColorWithAlpha` is out of range");
    err("APICA::LognInfo(APICA::HexColor(0x1_0000_0000))", "Colour `0x100000000` of `APICA::HexColor` is out of range");
    err("APICA::DrawRoundedRectangleAt(0, 0, 40, 20, 6, 0xFF202020)", "Parameter `color` of `APICA::DrawRoundedRectangleAt` expects <builtin<color>!>, got <uint!>");
    err("APICA::SetWindowClearColor(0, 0, 0)", "expects 1 argument(s), got 3");
    err("const c: builtin<color>! = APICA::RGBColor(1, 2, 3) + 1", "Cannot assign expression of type <uint!> to <builtin<color>!>");
    err("APICA::DisplayTextColoredAt(0, \"Hi\", 4, 8, 16)", "expects 6 argument(s), got 5");
    err("APICA::DrawRoundedRectangleAt(0, 0, 40, 20, 0xFF202020)", "expects 6 argument(s), got 5");
}

#[test]
fn file_builtins_are_type_checked() {
    let ok = |body: &str| {
        let errors = analyzer_errors(&format!("entry init {{\n{body}\n}}"));
        assert!(errors.is_empty(), "{body}: {errors:?}");
    };
    ok("const f: builtin<file>! = APICA::OpenFile(\"save/data.txt\", APICA::FileMode.Overwrite)\nAPICA::WriteFile(f, \"a\")\nAPICA::WriteLine(f, \"b\")\nAPICA::CloseFile(f)");
    ok("const f = APICA::OpenFile(\"data.txt\", APICA::FileMode.Read)\nconst all: string! = APICA::ReadFile(f)\nconst line: string = APICA::ReadLine(f)\nAPICA::CloseFile(f)\nAPICA::LognInfo(all, line)");
    ok("const mode: enum<APICA::FileMode>! = APICA::FileMode.ReadWrite\nAPICA::CloseFile(APICA::OpenFile(\"a\", mode))\nAPICA::LognInfo(APICA::FileMode.Append, APICA::FileMode.CreateNew)");
    ok("const there: bool! = APICA::FileExists(\"a.txt\")\nAPICA::CreateDirectory(\"saves\")\nconst names: list<string!>! = APICA::ListFiles(\"saves\")\nAPICA::DeleteFile(\"a.txt\")\nAPICA::LognInfo(there, names)");

    let err = |body: &str, expected: &str| {
        let errors = analyzer_errors(&format!("entry init {{\n{body}\n}}"));
        assert!(errors.iter().any(|e| e.contains(expected)), "{body}: {errors:?}");
    };
    err("APICA::OpenFile(\"a\", 1)", "Parameter `mode` of `APICA::OpenFile` expects <enum<APICA::FileMode>!>, got <uint!>");
    err("APICA::OpenFile(\"a\", APICA::FileMode.Delete)", "has no member `Delete`");
    err("APICA::WriteFile(APICA::LoadFont(\"f.png\"), \"x\")", "Parameter `file` of `APICA::WriteFile` expects <builtin<file>!>, got <builtin<font>!>");
    err("APICA::WriteFile(APICA::OpenFile(\"a\", APICA::FileMode.Append), 3)", "Parameter `text` of `APICA::WriteFile` expects <string!>");
    err("APICA::CloseFile(0)", "expects <builtin<file>!>, got <uint!>");
}

#[test]
fn serialize_and_deserialize_methods() {
    let ok = |body: &str| {
        let errors = analyzer_errors(&format!(
            "struct Save {{\npublic var score: uint! = 0\nconstructor() {{}}\n}}\nentry init {{\n{body}\n}}"
        ));
        assert!(errors.is_empty(), "{body}: {errors:?}");
    };
    ok("const text: string! = Save().serialize()\nconst back: struct<Save>! = text.deserialize() as struct<Save>!\nAPICA::LognInfo(back.score)");
    ok("const t: string! = [1, 2].serialize() + [\"a\": 1].serialize() + 3.serialize() + \"x\".serialize()\nconst v = t.deserialize()\nAPICA::LognInfo(v)");
    ok("const list: list<int!>! = \"list<int!>[1]\".deserialize() as list<int!>!\nAPICA::LognInfo(list)");

    let err = |body: &str, expected: &str| {
        let errors = analyzer_errors(&format!("entry init {{\n{body}\n}}"));
        assert!(errors.iter().any(|e| e.contains(expected)), "{body}: {errors:?}");
    };
    err("const f = lambda(a: int!) { APICA::LognInfo(a) }\nAPICA::LognInfo(f.serialize())", "Method `serialize` is only available on any value but a function");
    err("APICA::LognInfo(3.deserialize())", "Method `deserialize` is only available on string");
    err("APICA::LognInfo(\"x\".serialize(1))", "serialize");
}

#[test]
fn text_list_and_dict_methods() {
    let ok = |body: &str| {
        let errors = analyzer_errors(&format!("entry init {{\n{body}\n}}"));
        assert!(errors.is_empty(), "{body}: {errors:?}");
    };
    ok("const s: string! = \"ab\".repeat(2) + \"7\".padLeft(3, '0') + \"x\".padRight(2, \" \") + \" a \".trimStart() + \" a \".trimEnd()\nAPICA::LognInfo(s)");
    ok("const c: char! = \"abc\".charAt(-1)\nconst cs: list<char!>! = \"abc\".chars()\nconst n: uint! = \"abab\".count(\"ab\")\nconst i: uint = \"abab\".lastIndexOf('a')\nAPICA::LognInfo(c, cs, n, i)");
    ok("const d: bool! = \"12\".isDigit() && 'a'.isAlpha() && ' '.isWhitespace()\nAPICA::LognInfo(d)");
    ok("const l: list<int!>! = [3, 1, 2]\nconst j: string! = l.join(\", \")\nconst part: list<int!>! = l.slice(0, -1)\nconst f: int = l.first()\nconst z: int = l.last()\nconst lo: int = l.min()\nconst hi: int = l.max()\nconst total: int! = l.sum()\nconst n: uint! = l.count(1)\nconst at: uint = l.lastIndexOf(2)\nAPICA::LognInfo(j, part, f, z, lo, hi, total, n, at)");
    ok("const fl: list<float!>! = [0.5, 1.5]\nconst t: float! = fl.sum()\nAPICA::LognInfo(t)");
    ok("const d: dict<string!, int!>! = [\"a\": 1]\nconst v: int! = d.get(\"b\", 0)\nAPICA::LognInfo(v)");
    ok("var l: list<int!>! = [1]\nl.extend([2, 3])\nl.fill(0)\nvar d: dict<string!, int!>! = [\"a\": 1]\nd.merge([\"b\": 2])\nAPICA::LognInfo(l, d)");
    ok("const c: builtin<color>! = APICA::Color.ORANGE\nAPICA::SetWindowClearColor(APICA::Color.BLACK)\nAPICA::LognInfo(c, APICA::Color.TRANSPARENT)");

    let err = |body: &str, expected: &str| {
        let errors = analyzer_errors(&format!("entry init {{\n{body}\n}}"));
        assert!(errors.iter().any(|e| e.contains(expected)), "{body}: {errors:?}");
    };
    err("APICA::LognInfo([\"a\"].sum())", "Method `sum` is only available on list of numbers");
    err("APICA::LognInfo([[1]].max())", "Method `max` cannot order elements");
    err("APICA::LognInfo(\"a\".repeat(\"b\"))", "Argument 1 of `repeat`");
    err("APICA::LognInfo(\"a\".slice(0, 1))", "Method `slice` is only available on list");
    err("const d: dict<string!, int!>! = [\"a\": 1]\nAPICA::LognInfo(d.get(\"a\", \"x\"))", "Argument 2 of `get`");
    err("const l: list<int!>! = [1]\nl.extend([2])", "Cannot modify the constant `l` with `extend`");
    err("var l: list<int!>! = [1]\nl.extend([\"x\"])", "Argument 1 of `extend`");
    err("var l: list<int!>! = [1]\nl.merge([\"a\": 1])", "Method `merge` is only available on dict");
    err("const c: builtin<color>! = 0xFF000000\\nAPICA::LognInfo(c, APICA::Color.RED)", "builtin<color>");
}

#[test]
fn input_audio_drawing_and_utility_builtins() {
    let ok = |body: &str| {
        let errors = analyzer_errors(&format!("entry init {{\n{body}\n}}"));
        assert!(errors.is_empty(), "{body}: {errors:?}");
    };
    ok("const c: char = APICA::GetCharPressed()\nconst pad: bool! = APICA::IsGamepadConnected(0)\nconst a: bool! = APICA::IsGamepadButtonPressed(0, APICA::GamepadButton.South) || APICA::IsGamepadButtonJustPressed(1, APICA::GamepadButton.DpadUp)\nconst x: float! = APICA::GetGamepadAxis(0, APICA::GamepadAxis.LeftX)\nAPICA::LognInfo(c, pad, a, x)");
    ok("APICA::SetFullscreen(!APICA::IsFullscreen())\nAPICA::SetCursorVisible(false)\nAPICA::SetClipboardText(\"hi\")\nconst t: string = APICA::GetClipboardText()\nAPICA::LognInfo(t)");
    ok("const s: builtin<sound>! = APICA::LoadSound(\"a.wav\")\nAPICA::SetSoundPitch(s, 1.5)\nAPICA::PlaySound(s, 1)\nAPICA::StopSound(s)\nconst p: bool! = APICA::IsSoundPlaying(s) || APICA::IsMusicPlaying()\nAPICA::SeekMusic(APICA::GetMusicPosition() + 2)\nAPICA::LognInfo(p)");
    ok("const r: uint! = APICA::GetColorRed(APICA::Color.ORANGE) + APICA::GetColorGreen(APICA::Color.ORANGE) + APICA::GetColorBlue(APICA::Color.RED) + APICA::GetColorAlpha(APICA::Color.RED)\nconst c: builtin<color>! = APICA::InvertColor(APICA::DarkenColor(APICA::LightenColor(APICA::Color.BLUE, 0.2), 0.5))\nAPICA::LognInfo(r, c)");
    ok("APICA::DrawPixelAt(1, 2, APICA::Color.WHITE)\nAPICA::DrawPolygonAt([0.0, 0.0, 10.0, 0.0, 5.0, 8.0], APICA::Color.RED)\nAPICA::DrawPolygonOutlineAt([0.0, 0.0, 10.0, 0.0, 5.0, 8.0], 2, APICA::Color.RED)\nAPICA::DrawArcAt(50, 50, 20, 0, APICA::PI, 3, APICA::Color.GREEN)\nAPICA::DrawSectorAt(50, 50, 20, 0, APICA::PI / 2, APICA::Color.BLUE)");
    ok("const canvas: builtin<canvas>! = APICA::CreateCanvas(64, 64)\nAPICA::BeginCanvas(canvas)\nAPICA::ClearCanvas(canvas, APICA::Color.TRANSPARENT)\nAPICA::EndCanvas()\nAPICA::DrawCanvasAt(canvas, 0, 0)\nAPICA::DrawCanvasExAt(canvas, 0, 0, 128, 128, 0, false, true, APICA::Color.WHITE)\nAPICA::UnloadCanvas(canvas)");
    ok("const f: float! = APICA::SmoothStep(0, 1, 0.5) + APICA::Fract(1.25) + APICA::Hypot(3, 4) + APICA::Remap(5, 0, 10, 0, 100)\nconst s: string! = APICA::FormatFloat(f, 2)\nconst now: uint! = APICA::GetActualTimestamp()\nconst i: int = \"12\".toInt()\nconst u: uint = \"12\".toUint()\nconst fl: float = \"1.5\".toFloat()\nAPICA::LognInfo(s, now, i, u, fl)");

    let err = |body: &str, expected: &str| {
        let errors = analyzer_errors(&format!("entry init {{\n{body}\n}}"));
        assert!(errors.iter().any(|e| e.contains(expected)), "{body}: {errors:?}");
    };
    err("APICA::LognInfo(APICA::IsGamepadButtonPressed(0, APICA::MouseButton.Left))", "button");
    err("APICA::LognInfo(APICA::GetGamepadAxis(0, 1))", "axis");
    err("APICA::DrawPolygonAt([\"a\"], APICA::Color.RED)", "points");
    err("APICA::DrawCanvasAt(APICA::LoadFont(\"f.png\"), 0, 0)", "canvas");
    err("APICA::LognInfo(3.toInt())", "Method `toInt` is only available on string");
}

#[test]
fn literal_colours_are_computed_at_compile_time() {
    use apica_common::bytecodes::{ApicaBytecode as A, BuiltinFunctionBytecode as B};
    let program = |body: &str| {
        compile(&format!("specs {{ id: \"a\", title: \"a\", version: \"1\" }}\nentry init {{ {body} }}\nentry update {{}}\nentry quit {{}}\n"))
    };
    let calls = |bytecode: &[u8], id: B| {
        let mut call = vec![A::BuiltinFunctionCall as u8];
        call.extend_from_slice(&(id as u32).to_le_bytes());
        bytecode.windows(call.len()).filter(|w| *w == call.as_slice()).count()
    };
    let has = |bytecode: &[u8], value: u64| bytecode.windows(8).any(|w| w == value.to_le_bytes());

    let folded = program("APICA::LognInfo(APICA::RGBColor(0x12, 0x34, 0x56), APICA::RGBAColor(1, 2, 3, 4))");
    assert_eq!(calls(&folded, B::RGBColor) + calls(&folded, B::RGBAColor), 0);
    assert!(has(&folded, 0xFF12_3456) && has(&folded, 0x0401_0203));

    let kept = program("var g: uint! = 2\nAPICA::LognInfo(APICA::RGBColor(1, g, 3))");
    assert_eq!(calls(&kept, B::RGBColor), 1);

    let alpha = program("APICA::LognInfo(APICA::ColorWithAlpha(APICA::HexColor(0xFF123456), 0x40))");
    assert_eq!(calls(&alpha, B::ColorWithAlpha) + calls(&alpha, B::HexColor), 0);
    assert!(has(&alpha, 0x4012_3456));
}

#[test]
fn collection_methods_are_type_checked() {
    let decls = "func make(): list<int!>! { return [1] }\n";
    let ok = |body: &str| {
        let errors = analyzer_errors(&format!("{decls}entry init {{\n{body}\n}}"));
        assert!(errors.is_empty(), "{body}: {errors:?}");
    };
    // Strings.
    ok("const s: string! = \"  a,b \"\nconst b: bool! = s.contains(\"a\") || s.startsWith(' ') || s.endsWith(\"b \")\nAPICA::LognInfo(b)");
    ok("const s = \"Hi\"\nconst t: string! = s.toUpper() + s.toLower() + s.trim() + s.replace(\"H\", 'h') + s.substring(0, -1)\nAPICA::LognInfo(t)");
    ok("const parts: list<string!>! = \"a,b\".split(\",\")\nconst i: uint = \"abc\".indexOf('b')\nAPICA::LognInfo(parts, i)");
    // Lists.
    ok("var l: list<int!>! = [3, 1, 2]\nl.sort()\nl.reverse()\nl.shuffle()\nconst c: bool! = l.contains(2)\nconst i: uint = l.indexOf(3)\nconst r: int! = l.randomChoice()\nAPICA::LognInfo(c, i, r)");
    ok("var words: list<string>! = [\"b\", null]\nwords.sort()\nconst w: string = words.randomChoice()\nAPICA::LognInfo(w, make().contains(1))");
    // Dictionaries.
    ok("const d: dict<string!, int!>! = [\"a\": 1]\nconst k: list<string!>! = d.keys()\nconst v: list<int!>! = d.values()\nconst h: bool! = d.hasKey(\"a\")\nAPICA::LognInfo(k, v, h)");
    ok("const d: dict<string, float>! = [:]\nconst k: list<string!>! = d.keys()\nconst v: list<float>! = d.values()\nAPICA::LognInfo(k, v)");
    // An `any` receiver is checked when the program runs; `?.` is nullable.
    ok("const a: any = \"x\"\nAPICA::LognInfo(a.contains(1, 2))");
    ok("const s: string = null\nconst b: bool = s?.contains(\"a\")\nAPICA::LognInfo(b)");
    // Properties.
    ok("const s = \"abc\"\nAPICA::LognInfo(s.length, [1].isEmpty)");

    let err = |body: &str, expected: &str| {
        let errors = analyzer_errors(&format!("{decls}entry init {{\n{body}\n}}"));
        assert!(errors.iter().any(|e| e.contains(expected)), "{body}: {errors:?}");
    };
    err("APICA::LognInfo(\"a\".contains(1))", "Argument 1 of `contains` expects <string> or <char>, got <uint!>");
    err("APICA::LognInfo([1].contains(\"a\"))", "Argument 1 of `contains` expects <uint!>, got <string!>");
    err("APICA::LognInfo(\"a\".split())", "Method `split` takes 1 argument(s), got 0");
    err("APICA::LognInfo(\"abc\".substring(0, \"1\"))", "Argument 2 of `substring` expects <int> or <uint>");
    err("APICA::LognInfo([1].trim())", "Method `trim` is only available on string, not on <list<uint!>!>");
    err("APICA::LognInfo(\"a\".keys())", "Method `keys` is only available on dict");
    err("APICA::LognInfo([1].hasKey(0))", "Method `hasKey` is only available on dict");
    err("const d: dict<string!, int!>! = [:]\nAPICA::LognInfo(d.hasKey(1))", "Argument 1 of `hasKey` expects <string!>, got <uint!>");
    err("const r: string! = [1].randomChoice()", "Cannot assign expression of type <uint!> to <string!>");
    err("const l: list<int!>! = [1]\nl.sort()", "Cannot modify the constant `l` with `sort`");
    err("make().shuffle()", "call it on a variable, not on a temporary value");
    err("var l: list<list<int!>!>! = []\nl.sort()", "Method `sort` cannot order elements of type <list<int!>!>");
    err("var s: string! = \"ab\"\ns.reverse()", "Method `reverse` is only available on list, not on <string!>");
    err("var l: list<int!>! = []\nl.sort(1)", "Argument 1 of `sort` expects a function taking two <int!> and returning a number, got <uint!>");
    err("var l: list<int!>! = []\nl.sort(1, 2)", "Method `sort` takes 1 argument(s), got 2");
    err("APICA::LognInfo(\"a\".contains(text: \"a\"))", "Arguments of `contains` are positional");
    err("APICA::LognInfo(\"a\".toUpper)", "Unknown member property `toUpper`");
    err("APICA::LognInfo(1.binRepr)", "Unknown member property `binRepr`");
}

#[test]
fn list_methods_taking_functions_are_type_checked() {
    let decls = "func double(x: int!): int! { return x * 2 }\nfunc show(x: int!) { APICA::LognInfo(x) }\n\
            func is_big(x: int!): bool! { return x > 10 }\n\
            struct Enemy {\n    public var life: int!\n    constructor(life: int!) { this.life = life }\n}\n\
            func life(e: struct<Enemy>!): int! { return e.life }\n\
            func alive(e: struct<Enemy>!): bool! { return e.life > 0 }\n";
    let body_errors = |body: &str| analyzer_errors(&format!("{decls}entry init {{\n{body}\n}}"));
    let ok = |body: &str| {
        let errors = body_errors(body);
        assert!(errors.is_empty(), "{body}: {errors:?}");
    };
    ok("const l: list<int!>! = [1, 20]\nconst d: list<int!>! = l.map(double)\nconst b: list<int!>! = l.filter(is_big)\nconst f: int = l.find(is_big)\nconst a: bool! = l.any(is_big) && l.all(is_big)\nAPICA::LognInfo(d, b, f, a)");
    // The list `map` returns is typed after the function, and calls chain.
    ok("const l: list<int!>! = [1]\nconst t: list<string!>! = l.filter(lambda(x: int!): bool! { return x > 0 }).map(lambda(x: int!): string! { return x as string })\nAPICA::LognInfo(t)");
    ok("var enemies: list<struct<Enemy>!>! = [Enemy(3), Enemy(1)]\nenemies.sortBy(life)\nconst lives: list<int!>! = enemies.filter(alive).map(life)\nAPICA::LognInfo(lives)");
    // A function taking a wider type, and values only known when the program runs.
    ok("const l: list<int!>! = [1]\nAPICA::LognInfo(l.map(lambda(x: float!): float! { return x / 2 }))");
    ok("const f: any = double\nconst l: list<int!>! = [1]\nAPICA::LognInfo(l.map(f), l.any(f))");

    let err = |body: &str, expected: &str| {
        let errors = body_errors(body);
        assert!(errors.iter().any(|e| e.contains(expected)), "{body}: {errors:?}");
    };
    let l = "var l: list<int!>! = [1]\n";
    err(&format!("{l}APICA::LognInfo(l.filter(double))"), "Argument 1 of `filter` expects a function taking one <int!> and returning a <bool>, got <function<int!, int!>!>");
    err(&format!("{l}APICA::LognInfo(l.map(show))"), "returning a value");
    err(&format!("{l}APICA::LognInfo(l.map(3))"), "Argument 1 of `map` expects a function");
    err(&format!("{l}APICA::LognInfo(l.map())"), "Method `map` takes 1 argument(s), got 0");
    err(&format!("{l}APICA::LognInfo(l.any(lambda(a: int!, b: int!): bool! {{ return a > b }}))"), "a function taking one <int!>");
    err(&format!("{l}APICA::LognInfo(l.all(lambda(s: string!): bool! {{ return s == \"\" }}))"), "a function taking one <int!>");
    err(&format!("{l}l.sortBy(lambda(x: int!): list<int!>! {{ return [x] }})"), "returning a number");
    err(&format!("{l}const s: list<string!>! = l.map(double)"), "Cannot assign expression of type <list<int!>!>");
    err("const l: list<int!>! = [1]\nl.sortBy(double)", "Cannot modify the constant `l` with `sortBy`");
    err("APICA::LognInfo(\"abc\".map(double))", "Method `map` is only available on list, not on <string!>");
}

#[test]
fn text_game_and_file_builtins_are_type_checked() {
    let body_errors = |body: &str| analyzer_errors(&format!("entry init {{\n{body}\n}}"));
    let ok = |body: &str| {
        let errors = body_errors(body);
        assert!(errors.is_empty(), "{body}: {errors:?}");
    };
    ok("APICA::DisplayTextAlignedAt(APICA::DEFAULT_FONT, \"Hi\", 160, 8, 8, APICA::TextAlign.Center, APICA::Color.WHITE)\nAPICA::DisplayTextWrappedAt(APICA::DEFAULT_FONT, \"Hello world\", 0, 0, 64, 8, APICA::Color.WHITE)\nconst h: float! = APICA::MeasureWrappedTextHeight(APICA::DEFAULT_FONT, \"Hello world\", 64, 8)\nAPICA::BeginClip(0, 0, 10, h)\nAPICA::EndClip()");
    ok("APICA::UninstallApp(\"Game\")\nconst focused: bool! = APICA::IsWindowFocused()\nconst name: string! = APICA::GetAppName()\nconst version: string! = APICA::GetOwnVersion()\nAPICA::LognInfo(focused, name, version)");
    ok("const a: bool! = APICA::CheckLinesCollision(0, 0, 4, 4, 0, 4, 4, 0) || APICA::CheckLineRectCollision(0, 0, 4, 4, 1, 1, 2, 2) || APICA::IsPointInPolygon(1, 1, [0.0, 0.0, 4.0, 0.0, 0.0, 4.0])\nconst d: float! = APICA::GetMouseDeltaX() + APICA::GetMouseDeltaY()\nAPICA::LognInfo(a, d)");
    ok("APICA::VibrateGamepad(0, 0.5, 0.2)\nconst mode: enum<APICA::BlendMode>! = APICA::BlendMode.Additive\nAPICA::SetBlendMode(mode)\nAPICA::SetBlendMode(APICA::BlendMode.Alpha)");
    ok("APICA::CopyFile(\"a.txt\", \"b.txt\")\nAPICA::RenameFile(\"b.txt\", \"c.txt\")\nconst size: uint! = APICA::GetFileSize(\"c.txt\")\nconst there: bool! = APICA::DirectoryExists(\"saves\")\nAPICA::LognInfo(size, there)");

    let err = |body: &str, expected: &str| {
        let errors = body_errors(body);
        assert!(errors.iter().any(|e| e.contains(expected)), "{body}: {errors:?}");
    };
    err("APICA::SetBlendMode(2)", "Parameter `mode` of `APICA::SetBlendMode` expects <enum<APICA::BlendMode>!>, got <uint!>");
    err("APICA::SetBlendMode(APICA::BlendMode.Screen)", "has no member `Screen`");
    err("APICA::DisplayTextAlignedAt(APICA::DEFAULT_FONT, \"Hi\", 0, 0, 8, APICA::BlendMode.Alpha, APICA::Color.WHITE)", "align");
    err("APICA::CopyFile(\"a.txt\")", "CopyFile");
}

#[test]
fn shader_map_move_and_fade_builtins_are_type_checked() {
    let errors = |body: &str| analyzer_errors(&format!("entry init {{\n{body}\n}}"));
    let ok = |body: &str| assert_eq!(errors(body), Vec::<String>::new(), "{body}");
    ok("const s: builtin<shader>! = APICA::LoadShader(null, \"a.wgsl\")\nAPICA::SetShaderFloat(s, 0, 0.5)\nAPICA::SetShaderColor(s, 1, APICA::Color.RED)");
    ok("const t: builtin<spritesheet>! = APICA::LoadSpritesheet2D(\"t.png\", 4, 4)\nAPICA::DrawTilemapAt(t, [0, 1, -1, 3], 2, 0, 0, 16, 16)\nconst level: list<uint!>! = [0, 1]\nAPICA::DrawTilemapAt(t, level, 2, 0, 0, 16, 16)\nAPICA::DrawSprite2DRegionAt(t, 0, 0, 8, 8, 1, 2, 16, 16)");
    ok("APICA::DrawGradientRectangleAt(0, 0, 320, 180, APICA::Color.BLUE, APICA::Color.BLACK, true)\nAPICA::SaveScreenshot(\"shots/a.png\")");
    ok("const key: enum<APICA::Key> = APICA::GetLastKeyPressed()\nif (key != null) APICA::LognInfo(APICA::GetKeyName(key as enum<APICA::Key>!))\nAPICA::LognInfo(APICA::GetKeyName(APICA::Key.A))");
    ok("const m: struct<APICA::MoveResult>! = APICA::MoveRect(0, 0, 8, 8, 1, 2, [0.0, 16.0, 8.0, 8.0])\nconst x: float! = m.x\nconst ground: bool! = m.hit_bottom\nAPICA::LognInfo(x, ground)");
    ok("const s: builtin<sound>! = APICA::LoadSound(\"a.wav\")\nAPICA::SetSoundPan(s, -0.5)\nAPICA::FadeMusic(0, 2)\nconst l: float = APICA::GetMusicLength()\nAPICA::LognInfo(l)");

    let err = |body: &str, expected: &str| {
        let errors = errors(body);
        assert!(errors.iter().any(|e| e.contains(expected)), "{body}: {errors:?}");
    };
    err("APICA::SetShaderFloat(3, 0, 0.5)", "expects <builtin<shader>!>");
    err("APICA::DrawTilemapAt(APICA::LoadSpritesheet2D(\"t.png\", 4, 4), [0.5], 1, 0, 0, 16, 16)", "Parameter `tiles`");
    err("APICA::GetKeyName(3)", "expects <enum<APICA::Key>!>");
    err("const m = APICA::MoveRect(0, 0, 8, 8, 1, 2, [])\nAPICA::LognInfo(m.hit)", "hit");
}

#[test]
fn gameplay_builtins_are_checked() {
    let check = |body: &str, expected: &[&str]| {
        assert_diagnostics(
            &format!("var speed: float! = 0.0\nvar text: string! = \"\"\nfunc tick() {{}}\nfunc give(): int! {{ return 1 }}\nfunc _f() {{\n{body}\nspeed++; text += \"a\"\n}}"),
            expected,
        );
    };
    check("APICA::After(1, tick); const t = APICA::Every(0.5, lambda() { tick() }); APICA::CancelTimer(t)", &[]);
    check("APICA::Tween(&speed, 3, 1, APICA::Easing.Linear)", &[]);
    // A local is gone before the tween ends.
    check("var x: float! = 0.0\nAPICA::Tween(&x, 3, 1, APICA::Easing.Linear)", &["E: local"]);
    assert!(!diagnostics("var text: string! = \"\"\nfunc _f() { APICA::Tween(&text, 3, 1, APICA::Easing.Linear) }").is_empty());
    check("var config = APICA::ParticleConfig()\nconfig.count = 3\nAPICA::EmitParticles(1, 2, config)", &[]);
    check("APICA::EmitParticles(1, 2, 3)", &["E: expects"]);
    check("APICA::BindAction(\"a\", [APICA::Key.A], [APICA::GamepadButton.South])", &[]);
    check("APICA::BindAction(\"a\", [APICA::GamepadButton.South], [])", &["E: expects"]);
    check("const p: list<uint!>! = APICA::FindPath([0, 1], 2, 0, 1, [])\nAPICA::LognInfo(p)", &[]);
}

#[test]
fn paired_list_methods_are_typed() {
    let check = |body: &str, expected: &[&str]| {
        assert_diagnostics(&format!("func add(a: int!, b: int!): int! {{ return a + b }}\nfunc name(a: int!): string! {{ return $\"{{a}}\" }}\nfunc _f(l: list<int!>!, s: list<string!>!) {{\n{body}\n}}"), expected);
    };
    check("const a: int! = l.reduce(0, add)\nAPICA::LognInfo(a)", &[]);
    check("const d: list<int!>! = l.distinct()\nAPICA::LognInfo(d)", &[]);
    check("const g: dict<string!, list<int!>!>! = l.groupBy(name)\nAPICA::LognInfo(g)", &[]);
    check("const f: list<int!>! = l.zip(l, add)\nAPICA::LognInfo(f)", &[]);
    for wrong in ["l.reduce(0, name)", "s.reduce(0, add)", "l.groupBy(add)", "l.zip(3, add)", "l.zip(l, name)", "l.zip(s, add)", "l.distinct(1)"] {
        assert!(!diagnostics(&format!("func add(a: int!, b: int!): int! {{ return a + b }}\nfunc name(a: int!): string! {{ return $\"{{a}}\" }}\nfunc _f(l: list<int!>!, s: list<string!>!) {{ APICA::LognInfo({wrong}) }}")).is_empty(), "{wrong}");
    }
}

#[test]
fn builtin_methods_have_camel_case_names() {
    for name in crate::utils::constants::ALL_BUILTIN_METHOD_NAMES {
        assert!(name.chars().all(char::is_alphanumeric), "{name}");
        let method = crate::utils::constants::lookup_builtin_method(name).expect(name);
        assert_eq!(method.bytecode.source_name(), *name);
    }
    let check = |expression: &str, error: &str| {
        assert_diagnostics(&format!("func _f(s: string!) {{ APICA::LognInfo({expression}) }}"), &[error]);
    };
    check("s.to_upper()", "E: Unknown builtin method `to_upper`: it is now `toUpper`");
    check("s.is_empty", "E: Unknown member property `is_empty`: it is now `isEmpty`");
    check("s.last_index_of(\"a\")", "E: it is now `lastIndexOf`");
    check("s.to_nothing()", "E: Unknown builtin method `to_nothing`");
    assert!(!diagnostics("func _f(s: string!) { APICA::LognInfo(s.to_nothing()) }")[0].contains("it is now"));

    let emit = |value: &str| {
        compile(&format!(
            "specs {{ id: \"a\", title: \"a\", version: \"1\" }}\nentry init {{ const t: string = APICA::GetAppVersion(\"a\")\nAPICA::LognInfo({value}) }}\nentry update {{}}\nentry quit {{}}\n"
        ))
    };
    assert_eq!(emit("t.isEmpty"), emit("t.isEmpty()"));
    assert_eq!(emit("t?.length"), emit("t?.length()"));
}

#[test]
fn map_animation_and_camera_builtins_are_type_checked() {
    let errors = |body: &str| analyzer_errors(&format!("entry init {{\n{body}\n}}"));
    let ok = |body: &str| assert_eq!(errors(body), Vec::<String>::new(), "{body}");
    ok("const m: struct<APICA::MoveResult>! = APICA::MoveRectInTilemap(0, 0, 8, 8, 1.5, 2, [0, -1], 2, 16, 16, [0])\nAPICA::LognInfo(m.x, m.hit_bottom)");
    ok("const f: uint! = APICA::GetAnimationFrame(4, 6, 12, APICA::GetElapsedTime(), true)\nAPICA::LognInfo(f)");
    ok("APICA::SetCameraBounds(0, 0, 3200, 480)\nAPICA::SetCameraRotation(0.1)");
    ok("const x: float! = APICA::WorldToScreenX(10, 20)\nconst y: float! = APICA::WorldToScreenY(10, 20)\nAPICA::LognInfo(x, y)");

    let err = |body: &str, expected: &str| {
        let errors = errors(body);
        assert!(errors.iter().any(|e| e.contains(expected)), "{body}: {errors:?}");
    };
    err("APICA::MoveRectInTilemap(0, 0, 8, 8, 1, 2, [0.5], 1, 16, 16, [0])", "Parameter `tiles`");
    err("APICA::GetAnimationFrame(0, 4, 12, 0.5, \"a\")", "looping");
    err("APICA::WorldToScreenX(1)", "argument");
}
