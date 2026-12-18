//! Types, literals and casts.

use crate::core::analyzer::Analyzer;
use crate::core::syntax::parser::Parser;
use crate::utils::context::Context;
use super::{analyzer_errors, assert_diagnostics, compile, program};

#[test]
fn throw_accepts_only_errors() {
    assert!(analyzer_errors("entry init { throw error(\"MyError\", \"details\") }").is_empty());
    assert!(analyzer_errors("entry init { throw error(\"MyError\") }").is_empty());

    for bad in ["\"text\"", "42", "null", "[1]"] {
        let errors = analyzer_errors(&format!("entry init {{ throw {bad} }}"));
        assert!(
            errors.iter().any(|e| e.starts_with("`throw` expects an <error>")),
            "throw {bad}: {errors:?}"
        );
    }
}

#[test]
fn error_constructor_checks_arguments() {
    let check = |args: &str| analyzer_errors(&format!("entry init {{ const e = error({args})\nthrow e }}"));
    assert!(check("\"A\", null").is_empty());
    assert!(check("name: \"A\", details: \"d\"").is_empty());
    assert!(!check("").is_empty(), "missing name");
    assert!(!check("1").is_empty(), "name must be a string");
    assert!(!check("null").is_empty(), "name must not be null");
    assert!(!check("\"A\", \"b\", \"c\"").is_empty(), "too many arguments");

    let reserved = analyzer_errors("func error(): int! { return 1 }\nentry init {}");
    assert!(reserved.iter().any(|e| e.contains("builtin type name")), "{reserved:?}");
}

#[test]
fn literal_casts_are_checked_at_compile_time() {
    assert!(analyzer_errors("entry init { APICA::LognInfo(3.9 as int, 'A' as uint!, 1 as string) }").is_empty());
    let errors = analyzer_errors("entry init { APICA::LognInfo(\"12\" as int) }");
    assert!(errors.iter().any(|e| e == "Cannot convert `12` to <int!>"), "{errors:?}");
}

#[test]
fn function_values_are_type_checked() {
    let funcs = "func square(x: int!): int! { return x * x }\n";
    let ok = |body: &str| {
        let errors = analyzer_errors(&format!("{funcs}entry init {{\n{body}\n}}"));
        assert!(errors.is_empty(), "{body}: {errors:?}");
    };
    ok("const l: function<null, uint> = lambda(a: uint) { APICA::LognInfo(a) }\nl(1)");
    ok("const f2 = square\nAPICA::LognInfo(f2(2))");
    ok("const f5: function<any, any> = lambda(args<bool>): bool { return args.length() > 0 }\nAPICA::LognInfo(f5([true]))");
    ok("const ignore: function<null, int!>! = square\nignore(1)");
    ok("const ops: list<function<int!, int!>!>! = [square]\nAPICA::LognInfo(ops[0](3))");
    ok("APICA::LognInfo(lambda(): int! { return 1 }())");

    let err = |body: &str, expected: &str| {
        let errors = analyzer_errors(&format!("{funcs}entry init {{\n{body}\n}}"));
        assert!(errors.iter().any(|e| e.contains(expected)), "{body}: {errors:?}");
    };
    err("const c: function<int!, string!>! = square\nc(\"a\")", "Cannot assign expression of type <function<int!, int!>!>");
    err("const local: int! = 1\nconst f = lambda(): int! { return local }\nf()", "A lambda cannot use the local `local`");
    err("const n: int! = 1\nn(2)", "Cannot call `n` of type <int!>");
    err("const k: any = square\nk(1)", "cast it to a `function<…>` type first");
    err("const h = square\nh(x: 1)", "arguments of a function value are positional");
    err("const h = square\nh()", "Missing arguments in call to `h`");
    err("const h = square\nh(1, 2)", "Too many arguments in call to `h`");
    err("const h = square\nh(\"a\")", "Argument 1 of `h` expects <int!>");
    err("const f = lambda(x: int! = 1) {}\nf(1)", "cannot have a default value");
    err("square = square", "`square` is a function, not a variable");
    err("const d: function = square\nd(1)", "Invalid or unknown type <function>");
    err("var e: null = null\ne = null", "Invalid or unknown type <null>");
}

#[test]
fn handle_types_are_distinct_uints() {
    let ok = |body: &str| {
        let errors = analyzer_errors(&format!("entry init {{\n{body}\n}}"));
        assert!(errors.is_empty(), "{body}: {errors:?}");
    };
    ok("const f: builtin<font>! = APICA::LoadFont(\"f.png\")\nAPICA::DisplayTextAt(f, \"Hi\", 0, 0, 8)\nAPICA::UnloadFont(f)");
    ok("const s: builtin<spritesheet>! = APICA::LoadSpritesheet2D(\"a.png\", 2, 2)\nconst icon: builtin<spritesheet> = APICA::LoadAppIcon(\"PONG\")\nAPICA::DrawSprite2DAt(s, 0, 0, 0)\nAPICA::LognInfo(icon)");
    ok("const sh: builtin<shader>! = APICA::LoadShader(null, \"a.wgsl\")\nAPICA::UseShader(sh)\nconst snd: builtin<sound>! = APICA::LoadSound(\"a.wav\")\nAPICA::PlaySound(snd, 1)");
    // A handle is a `uint`: it fits a `uint`, and `as` turns a number into one.
    ok("const id: uint! = APICA::LoadFont(\"f.png\")\nconst back: builtin<font>! = id as builtin<font>\nAPICA::DisplayTextAt(back, \"Hi\", 0, 0, 8)");
    ok("APICA::DisplayTextAt(APICA::DEFAULT_FONT, \"Hi\", 0, 0, 8)\nAPICA::DisplayTextAt(0 as builtin<font>, \"Hi\", 0, 0, 8)");
    ok("var fonts: list<builtin<font>!>! = [APICA::DEFAULT_FONT]\nfonts.push(APICA::LoadFont(\"f.png\"))\nconst next: uint! = fonts[0] + 1\nAPICA::LognInfo(next)");

    let err = |body: &str, expected: &str| {
        let errors = analyzer_errors(&format!("entry init {{\n{body}\n}}"));
        assert!(errors.iter().any(|e| e.contains(expected)), "{body}: {errors:?}");
    };
    err("APICA::DisplayTextAt(0, \"Hi\", 0, 0, 8)", "Parameter `font` of `APICA::DisplayTextAt` expects <builtin<font>!>, got <uint!>");
    err("APICA::PlaySound(APICA::LoadFont(\"f.png\"), 1)", "Parameter `sound` of `APICA::PlaySound` expects <builtin<sound>!>, got <builtin<font>!>");
    err("const f: builtin<font>! = APICA::LoadSound(\"a.wav\")", "Cannot assign expression of type <builtin<sound>!> to <builtin<font>!>");
    err("const f: builtin<font>! = 3", "Cannot assign expression of type <uint!> to <builtin<font>!>");
    err("const f: builtin<font>! = APICA::DEFAULT_FONT + 1", "Cannot assign expression of type <uint!> to <builtin<font>!>");
    // The resource only exists written `builtin<…>`.
    err("const f: font! = APICA::DEFAULT_FONT", "font!");
    err("const f: builtin<image>! = APICA::DEFAULT_FONT", "builtin<image>");
    err("const f: builtin<font!>! = APICA::DEFAULT_FONT", "builtin<font!>");
    err("const f: builtin! = APICA::DEFAULT_FONT", "builtin");
    err("APICA::DEFAULT_FONT = APICA::DEFAULT_FONT", "Cannot modify the builtin constant `APICA::DEFAULT_FONT`");

    let errors = analyzer_errors("func builtin() {}\nentry init {\nbuiltin()\n}");
    assert!(errors.iter().any(|e| e.contains("`builtin` is a builtin type name")), "{errors:?}");
    // Resource names are free: only `builtin` is reserved.
    let errors = analyzer_errors("func file(): uint! { return 1 }\nstruct font { constructor() {} }\nentry init {\nAPICA::LognInfo(file(), font())\n}");
    assert!(errors.is_empty(), "{errors:?}");
    let errors = analyzer_errors("func draw(f: builtin<font>!, sheet: builtin<spritesheet>) { APICA::DisplayTextAt(f, \"x\", 0, 0, 8) }\nentry init {\ndraw(APICA::DEFAULT_FONT, null)\n}");
    assert!(errors.is_empty(), "{errors:?}");
    // A variable can be named after a resource.
    let errors = analyzer_errors("entry init {\nconst font: builtin<font>! = APICA::DEFAULT_FONT\nAPICA::DisplayTextAt(font, \"x\", 0, 0, 8)\n}");
    assert!(errors.is_empty(), "{errors:?}");
}

#[test]
fn literals_are_64_bits() {
    let errors = analyzer_errors("entry init {\nconst big: uint! = 18_446_744_073_709_551_615\nconst mask: uint! = 0xFFFF_FFFF_FFFF_FFFF\nconst i: int! = 9_223_372_036_854_775_807\nAPICA::LognInfo(big, mask, i)\n}");
    assert!(errors.is_empty(), "{errors:?}");
    let errors = analyzer_errors("entry init {\nAPICA::LognInfo(18446744073709551616)\n}");
    assert!(errors.iter().any(|e| e.contains("Invalid literal value or overflow")), "{errors:?}");

    let bytecode = compile("specs { id: \"a\", title: \"a\", version: \"1\" }\nentry init { APICA::LognInfo(0x1234_5678_9ABC_DEF0, 0.1) }\nentry update {}\nentry quit {}\n");
    assert!(bytecode.windows(8).any(|w| w == 0x1234_5678_9ABC_DEF0u64.to_le_bytes()));
    assert!(bytecode.windows(8).any(|w| w == 0.1f64.to_le_bytes()), "floats are not rounded to 32 bits");
}

#[test]
fn null_coalescing_is_checked() {
    let diagnostics = |body: &str| {
        let code = format!("specs {{ id: \"a\", title: \"a\", version: \"1\" }}\nfunc get(): int {{ return null }}\nentry init {{\n{body}\nget()\n}}\nentry update {{}}\nentry quit {{}}\n");
        let mut context = Context::init(code);
        let mut root = Parser::init(&mut context).parse();
        Analyzer::init(&mut context).analyze_root(&mut root).unwrap();
        context.diagnostic_bag.diagnostics.iter().map(|d| d.message.clone()).collect::<Vec<_>>()
    };
    let ok = |body: &str| assert_eq!(diagnostics(body), Vec::<String>::new(), "{body}");
    ok("const a: int! = get() ?? 0\nAPICA::LognInfo(a)");
    ok("const a: int = get() ?? get()\nAPICA::LognInfo(a)");
    ok("const a: int! = get() ?? get() ?? 0\nAPICA::LognInfo(a)");
    ok("const a: string! = null ?? \"x\"\nAPICA::LognInfo(a)");
    let err = |body: &str, expected: &str| {
        let found = diagnostics(body);
        assert!(found.iter().any(|e| e.contains(expected)), "{body}: {found:?}");
    };
    err("APICA::LognInfo(get() ?? \"none\")", "The fallback of `??` must be <int>, got <string!>");
    err("APICA::LognInfo([1][0] ?? 2)", "The fallback of `??` is never used");
    err("APICA::LognInfo(APICA::LognInfo(1) ?? 2)", "Both operands of `??` must have a value");
}

#[test]
fn element_references_are_checked() {
    let errors = |body: &str| analyzer_errors(&format!("struct P {{\n public var x: int! = 1\n public const l: list<int!>! = [1]\n constructor() {{}}\n public func up() {{ this.x++ }}\n}}\nfunc make(): list<int!>! {{ return [1] }}\nentry init {{\n{body}\n}}"));
    let ok = |body: &str| assert_eq!(errors(body), Vec::<String>::new(), "{body}");
    ok("var l = [1]\nconst r: reference<uint!>! = &l[0]\n*r = 2");
    ok("var d = [\"a\": 1.5]\nconst r: reference<float!>! = &d[\"a\"]\n*r = 2.0");
    ok("var l = [P()]\nl[0].x = 2\nl[0].up()\nconst r = &l[0].x\n(*r)++");
    ok("const l = [P()]\nAPICA::LognInfo(l[0].x)");
    let err = |body: &str, expected: &str| {
        let errors = errors(body);
        assert!(errors.iter().any(|e| e.contains(expected)), "{body}: {errors:?}");
    };
    let refused = "Only a variable, an attribute, an element of a list or a value of a dict can be referenced";
    err("const r = &make()[0]\nAPICA::LognInfo(*r)", refused);
    err("const r = &make()\nAPICA::LognInfo(*r)", refused);
    err("var s = \"ab\"\nconst r = &s[0]\nAPICA::LognInfo(*r)", "A character of a string cannot be referenced");
    err("const l = [P()]\nl[0].x = 2", "Cannot modify an attribute of the constant `l`");
    err("const l = [P()]\nl[0].up()", "modifies its instance and cannot be called on the constant `l`");
    err("const l = [[1]]\nl[0].push(2)", "Cannot modify the constant `l` with `push`");
    err("const l = [[1]]\nl[0][0] = 2", "Cannot mutate constant l");
    err("const l = [[1]]\nforeach (const x in &l[0]) {}", "Cannot iterate over a reference to the constant `l`");
    err("var p = P()\nconst r = &p.l[0]\nAPICA::LognInfo(*r)", "constant attribute `l`");
}

#[test]
fn nullable_values_do_not_fit_non_null_types() {
    let err = |body: &str, expected: &str| {
        let errors = analyzer_errors(&format!("func f(a: int!): int! {{ return a }}\nfunc _g(n: int, l: list<int>!) {{\n{body}\n}}\nentry init {{}}"));
        assert!(errors.iter().any(|e| e.contains(expected)), "{body}: {errors:?}");
    };
    err("const _m: int! = n", "Cannot assign expression of type <int> to <int!>");
    err("f(n)", "expects <int!>, got <int>");
    err("const _l: list<int!>! = l", "Cannot assign expression of type <list<int>!> to <list<int!>!>");
    err("const _l: list<int!>! = [n]", "to <list<int!>!>");
    err("var x: int! = 1\nx = n", "Incompatible assignment of <int> to <int!>");
    let ret = analyzer_errors("func _h(n: int): int! { return n }\nentry init {}");
    assert!(ret.iter().any(|e| e.contains("Return type <int> is incompatible")), "{ret:?}");
    // Converting a value that is never null never gives null.
    assert!(analyzer_errors("entry init { const a: int! = 3\nconst _s: string! = a as string }").is_empty());
    // `?:` is null when either value can be.
    let ternary = analyzer_errors("func _h(a: int!): int! { return ?(a > 2) : a : null }\nentry init {}");
    assert!(ternary.iter().any(|e| e.contains("incompatible")), "{ternary:?}");
}

#[test]
fn null_checks_make_values_non_null() {
    let ok = |body: &str| {
        let errors = analyzer_errors(&format!("func f(a: int!): int! {{ return a }}\nfunc _g(n: int, m: int): int! {{\n{body}\n}}\nentry init {{}}"));
        assert!(errors.is_empty(), "{body}: {errors:?}");
    };
    ok("if (n != null) return f(n)\nreturn 0");
    ok("if (n == null) return 0\nreturn f(n)");
    ok("if (n == null) { return 0 } else { return f(n) }");
    ok("if (null != n && m != null) return n + m\nreturn 0");
    ok("if (n == null || m == null) return 0\nreturn f(n) + f(m)");
    ok("if (!(n == null)) return f(n)\nreturn 0");
    ok("return ?(n != null) : f(n) : 0");
    ok("if (n != null && f(n) > 2) return 1\nreturn 0");
    ok("if (n == null || f(n) > 2) return 1\nreturn 0");
    ok("var x: int = 5\nreturn f(x)");
    ok("var x: int = n\nx = 3\nreturn f(x)");
    ok("while (n != null) { return f(n) }\nreturn 0");
    let err = |body: &str| {
        let errors = analyzer_errors(&format!("func f(a: int!): int! {{ return a }}\nfunc _g(n: int, m: int): int! {{\n{body}\n}}\nentry init {{}}"));
        assert!(errors.iter().any(|e| e.contains("expects <int!>, got <int>")), "{body}: {errors:?}");
    };
    err("if (n == null) { APICA::LognInfo(1) }\nreturn f(n)");
    err("if (n != null || m != null) return f(n)\nreturn 0");
    err("var x: int = 5\nx = n\nreturn f(x)");
    err("var x: int = 5\nif (n == null) x = null\nreturn f(x)");
    err("var x: int = 5\nconst _r = &x\nreturn f(x)");
    err("var x: int = 5\nwhile (true) { f(x)\nx = n }");
    err("var x: int = n\nif (x == null) { x = n\nreturn 0 } else { x = null }\nreturn f(x)");
    // A global variable can change in any function call.
    let global = analyzer_errors("func f(a: int!): int! { return a }\nvar g: int = 3\nfunc _h(): int! { if (g != null) return f(g)\nreturn 0 }\nentry init { g = null }");
    assert!(global.iter().any(|e| e.contains("expects <int!>, got <int>")), "{global:?}");
}

#[test]
fn non_null_variables_need_a_value() {
    let errors = analyzer_errors("var g: int!\nentry init { var x: string!\nx = \"a\"\nAPICA::LognInfo(x, g) }");
    assert_eq!(errors.iter().filter(|e| e.contains("which excludes null, but no value")).count(), 2, "{errors:?}");
    assert!(analyzer_errors("var g: int\nentry init { APICA::LognInfo(g) }").is_empty());
}

#[test]
fn casts_that_always_fail_are_refused() {
    let err = |body: &str| {
        let errors = analyzer_errors(&format!("struct A {{ public constructor() {{}} }}\nstruct B {{ public constructor() {{}} }}\nfunc _g(l: list<int!>!, s: string!, a: struct<A>!, e: error!) {{\n{body}\n}}\nentry init {{}}"));
        assert!(errors.iter().any(|e| e.contains("this conversion always fails")), "{body}: {errors:?}");
    };
    err("APICA::LognInfo(l as int!)");
    err("APICA::LognInfo(s as int!)");
    err("APICA::LognInfo(a as struct<B>!)");
    err("APICA::LognInfo(e as list<int!>!)");
    err("APICA::LognInfo(l as dict<int!, int!>!)");
    let ok = analyzer_errors("func _g(l: list<int!>!, x: float!, a: any) {\nAPICA::LognInfo(l as string!, l as bool!, l as list<float!>!, x as char!, a as int!, x as type!)\n}\nentry init {}");
    assert!(ok.is_empty(), "{ok:?}");
}

#[test]
fn operators_need_types_that_support_them() {
    let err = |body: &str, expected: &str| {
        let errors = analyzer_errors(&format!("struct V {{ public constructor() {{}} }}\nenum A {{ X, Y }}\nenum B {{ X, Y }}\nfunc _g(v: struct<V>!, s: string!, l: list<int!>!, f: float!, a: enum<A>!, b: enum<B>!) {{\n{body}\n}}\nentry init {{}}"));
        assert!(errors.iter().any(|e| e.contains(expected)), "{body}: {errors:?}");
    };
    err("APICA::LognInfo(v + v)", "Operator `+` cannot be applied to <struct<V>!> and <struct<V>!>");
    err("APICA::LognInfo(s < s)", "Operator `<` cannot be applied");
    err("APICA::LognInfo(l - l)", "Operator `-` cannot be applied");
    err("APICA::LognInfo(f << 2)", "Operator `<<` cannot be applied");
    err("APICA::LognInfo(s == 3)", "Operator `==` cannot be applied");
    err("APICA::LognInfo(-s)", "Operator `-` cannot be applied to <string!>");
    err("APICA::LognInfo(~f)", "Operator `~` cannot be applied to <float!>");
    err("var w = v\nw++", "Operator `++` cannot be applied");
    err("APICA::LognInfo(a == b)", "two different enumerations");
    err("APICA::LognInfo(A.X == B.Y)", "two different enumerations");
    let ok = analyzer_errors("enum A { X, Y }\nfunc _g(s: string!, l: list<int!>!, f: float!, a: enum<A>!, c: char!) {\nAPICA::LognInfo(s + 1, s * 2, l * 2, f & 3, c + 1, a == A.X, a == 1, l == l, s != null, f < c)\n}\nentry init {}");
    assert!(ok.is_empty(), "{ok:?}");
}

#[test]
fn shifts_by_too_many_bits_are_refused() {
    let err = |body: &str| {
        let errors = analyzer_errors(&format!("func _g(n: int!, c: char!) {{\n{body}\n}}\nentry init {{}}"));
        assert!(errors.iter().any(|e| e.contains("leaves no bit")), "{body}: {errors:?}");
    };
    err("APICA::LognInfo(1 << 70)");
    err("APICA::LognInfo(n >> 64)");
    err("APICA::LognInfo(c << 32)");
    err("var m = n\nm <<= 100\nAPICA::LognInfo(m)");
    assert!(analyzer_errors("func _g(n: int!) { APICA::LognInfo(n << 63, 1 >> 3) }\nentry init {}").is_empty());
}

#[test]
fn values_of_unknown_type_are_checked_when_stored() {
    let cast = apica_common::bytecodes::ApicaBytecode::Cast as u8;
    let casts = |body: &str| program("", body).iter().filter(|&&b| b == cast).count();
    let plain = casts("const l = [1, \"a\"]\nAPICA::LognInfo(l[0])");
    assert_eq!(casts("const l = [1, \"a\"]\nconst x: int! = l[0]\nAPICA::LognInfo(x)"), plain + 1);
    assert_eq!(casts("const l = [1, \"a\"]\nvar x: int! = 0\nx = l[0]\nAPICA::LognInfo(x)"), plain + 1);
    assert_eq!(casts("const l = [1, \"a\"]\nconst x: any = l[0]\nAPICA::LognInfo(x)"), plain);
}

#[test]
fn type_aliases_and_flags_are_checked() {
    assert_diagnostics("typealias Grid = list<list<int!>!>!\nconst _G: typealias<Grid> = [[1]]", &[]);
    assert_diagnostics("typealias Loop = typealias<Loop>", &["E: The alias `Loop` stands for itself"]);
    assert_diagnostics("typealias Bad = list<nothing>", &["E: Invalid type"]);
    assert_diagnostics("typealias int = uint!", &["E: `int` is a builtin type name"]);

    let flag = "flag Right { Read, Write, Run }\n";
    assert_diagnostics(&format!("{flag}const _R: flag<Right> = Right.Read | Right.Write"), &[]);
    assert_diagnostics(&format!("{flag}const _R: enum<Right> = Right.Read"), &["E:"]);
    assert_diagnostics(&format!("{flag}const _R = 8 as flag<Right>"), &["E: `8` is not a combination of the members of the flag `Right`"]);
    assert_diagnostics(&format!("{flag}flag Other {{ A }}\nconst _R = Right.Read | Other.A"), &["E: Cannot combine values of two different flags"]);
    let wide = (0..65).map(|i| format!("M{i}")).collect::<Vec<_>>().join(", ");
    assert_diagnostics(&format!("flag Wide {{ {wide} }}"), &["E: needs a 65th bit"]);
}
