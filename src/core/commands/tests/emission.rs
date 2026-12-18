//! The bytecode written, and what the compiler simplifies.

use crate::core::analyzer::Analyzer;
use crate::core::emitter::Emitter;
use crate::core::syntax::parser::Parser;
use crate::utils::context::Context;
use super::{assert_diagnostics, compile, compile_with, program};

#[test]
fn function_values_emit_load_lambda_and_call_value() {
    use apica_common::bytecodes::ApicaBytecode as A;
    let code = "specs { id: \"a\", title: \"a\", version: \"1\" }\nfunc unused(): int! { return 1 }\nfunc square(x: int!): int! { return x * x }\nentry init {\nconst f = square\nconst g = lambda(x: int!) { APICA::LognInfo(x) }\ng(f(2))\n}\nentry update {}\nentry quit {}\n";
    let bytecode = compile(code);

    // `unused` is not emitted, so `square` is function 0.
    let load = bytecode.iter().position(|&b| b == A::LoadFunction as u8).expect("LoadFunction");
    assert_eq!(&bytecode[load + 1..load + 3], &[0, 0]);
    assert!(bytecode.contains(&(A::Lambda as u8)));
    // `g` returns nothing: its call leaves no value; `f(2)` is used as a value.
    assert!(bytecode.windows(3).any(|w| w == [A::CallValue as u8, 1, 1]));
    assert!(bytecode.windows(3).any(|w| w == [A::CallValue as u8, 1, 0]));
}

#[test]
fn code_that_never_runs_is_not_emitted() {
    let emit = |body: &str| {
        compile(&format!(
            "specs {{ id: \"a\", title: \"a\", version: \"1\" }}\nentry init {{\n{body}\nAPICA::QuitApp()\n}}\nentry update {{}}\nentry quit {{}}\n"
        ))
    };
    let kept = "APICA::LognInfo(\"kept\")";
    let dead = "APICA::LognInfo(\"dead\")";
    for (written, expected) in [
        (format!("if (false) {dead}"), String::new()),
        (format!("if (true) {kept} else {dead}"), kept.to_string()),
        (format!("if (false) {dead} else if (true) {{ {kept} }} else {dead}"), format!("{{ {kept} }}")),
        (format!("while (1 > 2) {{ {dead} }}"), String::new()),
        (format!("for (var i = 5; i < 5; i++) {{ {dead}; break }}"), String::new()),
        (format!("foreach (const i in 5..5) {dead}"), String::new()),
        (format!("foreach (const i in []) {dead}"), String::new()),
        (format!("switch (2) {{ case 1: {dead} case 2: {kept} default: {dead} }}"), format!("{{ {kept} }}")),
        ("APICA::LognInfo(false && APICA::FileExists(\"dead\"))".to_string(), "APICA::LognInfo(false)".to_string()),
        ("APICA::LognInfo(true && APICA::FileExists(\"kept\"))".to_string(), "APICA::LognInfo(APICA::FileExists(\"kept\"))".to_string()),
    ] {
        assert_eq!(emit(&written), emit(&expected), "{written}");
    }
    // An endless loop tests nothing.
    let jump_if_false = apica_common::bytecodes::ApicaBytecode::JumpIfFalse as u8;
    assert!(!emit("while (true) APICA::QuitApp()").contains(&jump_if_false));
}

#[test]
fn builtins_with_constants_are_computed() {
    for (written, value) in [
        ("APICA::Sqrt(16)", "4.0"), ("APICA::Max(2, 3)", "3"), ("\"a\".toUpper()", "\"A\""), ("\"été\".length", "3 as uint!"),
        ("\"a-b\".replace(\"-\", \"+\")", "\"a+b\""), ("LIST.length()", "2 as uint!"), ("LIST.isEmpty", "false"),
    ] {
        let emit = |expression: &str| program("const LIST: list<int!>! = [1, 2]", &format!("APICA::LognInfo({expression}, LIST)"));
        assert_eq!(emit(written), emit(value), "{written}");
    }
    // What fails is left to the program, and a variable list is not known.
    let length = program("var l: list<int!>! = [1]", "l.push(2); APICA::LognInfo(l.length)");
    assert_ne!(length, program("var l: list<int!>! = [1]", "l.push(2); APICA::LognInfo(1 as uint!)"));
    program("", "APICA::LognInfo(APICA::Sqrt(-1))");
}

#[test]
fn unchanged_expressions_leave_the_loops() {
    let emit = |body: &str| program("var total: int! = 0\nfunc touch() { total += APICA::RandomInt(0, 2) }", &format!("var a: int! = APICA::RandomInt(0, 9)\na++\nvar i: int! = 0\n{body}\nAPICA::LognInfo(a)")).len();
    let by_hand = emit("const k: int! = a * 3 + 1\nwhile (i < 9) { i++; APICA::LognInfo(k, i, k) }");
    assert_eq!(emit("while (i < 9) { i++; APICA::LognInfo(a * 3 + 1, i, a * 3 + 1) }"), by_hand);
    // Changed by the loop, by a function it calls, or able to fail.
    for kept in ["a++; APICA::LognInfo(a * 3 + 1, i)", "touch(); APICA::LognInfo(total * 3 + 1, i)", "APICA::LognInfo(1 / a, i)"] {
        let expression = kept.split("LognInfo(").nth(1).unwrap().split(',').next().unwrap();
        let moved = emit(&format!("const k = {expression}\nwhile (i < 9) {{ i++; {} }}", kept.replace(expression, "k")));
        assert_ne!(emit(&format!("while (i < 9) {{ i++; {kept} }}")), moved, "{kept}");
    }
}

#[test]
fn repeated_texts_are_shared() {
    let code = |texts: &str| program("", &format!("APICA::LognInfo({texts})"));
    let count = |bytecode: &[u8], text: &str| bytecode.windows(text.len()).filter(|w| *w == text.as_bytes()).count();
    assert_eq!(count(&code("\"something\", \"something\", \"something\""), "something"), 1);
    assert_eq!(count(&code("\"something\", \"other\""), "other"), 1);
}

#[test]
fn instructions_are_fused() {
    use apica_common::bytecodes::ApicaBytecode as A;
    let has = |body: &str, operator: A| {
        program("", &format!("var x: int! = APICA::RandomInt(0, 9)\nvar l: list<int!>! = [x]\nl.push(1)\nx++\n{body}\nAPICA::LognInfo(x, l)")).contains(&(operator as u8))
    };
    assert!(has("x = x * 2 + 7", A::Operation));
    assert!(has("if (x < 120) x++", A::JumpOnOperation));
    assert!(has("x += 120", A::UpdateVariable));
    assert!(has("APICA::LognInfo(l[x])", A::ElementGet));
    assert!(has("APICA::LognInfo(l.length)", A::BuiltinMethodCallThrough));
}

#[test]
fn places_and_numbers_have_their_instructions() {
    use apica_common::bytecodes::ApicaBytecode as A;
    use apica_common::operations::numbers::{NumberKind, TypedOperator};
    let structures = "struct P {\npublic var x: int! = 0\npublic var next: list<int!>! = [1]\nconstructor() {}\npublic func move(by: int!) { this.x += by; this.next[0] = by }\n}";
    let emit = |body: &str| program(structures, &format!("var p = P()\np.move(2)\nvar l: list<struct<P>!>! = [p]\nvar i: int! = APICA::RandomInt(0, 1)\nvar f: float! = 0.5\nl.push(p)\ni += 0\nf += 1\n{body}\nAPICA::LognInfo(i, f, l)"));
    let typed = |operator, kind| TypedOperator::find(operator, kind, kind).unwrap().to_u8();
    let contains = |code: &[u8], bytes: &[u8]| code.windows(bytes.len()).any(|window| window == bytes);

    // `l[i].x`: 7 bytes of place, 2 steps from the local variable 1.
    let place = |op: A| [op as u8, 9, 0x02, 1, 0, 1, 2, 0, 0x10, 0, 0];
    assert!(contains(&emit("APICA::LognInfo(l[i].x)"), &place(A::LoadPlace)));
    assert!(contains(&emit("l[i].x = 4"), &place(A::StorePlace)));
    assert!(contains(&emit("l[i].x += 4"), &[A::UpdatePlace as u8, A::Add as u8, 9, 0x02, 1, 0, 1, 2, 0, 0x10, 0, 0]));
    // An index to evaluate is on the stack.
    assert!(contains(&emit("l[i * 2 + 1].x = 4"), &[A::StorePlace as u8, 7, 0x12, 1, 0, 0, 0x10, 0, 0]));
    // The index is read before the value can change it.
    assert!(contains(&emit("l[i].x = i++"), &[A::StorePlace as u8, 7, 0x12, 1, 0, 0, 0x10, 0, 0]));

    let add = typed(A::Add, NumberKind::Int);
    let less = typed(A::LessThan, NumberKind::Int);
    assert!(contains(&emit("const d = i + i\nAPICA::LognInfo(d, d)"), &[A::Compute as u8, add]));
    assert!(contains(&emit("f = f * f"), &[A::UpdateVariable as u8, typed(A::Multiply, NumberKind::Float)]));
    // The end of a loop, where nothing else lands.
    let step = [A::StepLoop as u8, add, 2, 0, less];
    assert!(contains(&emit("while (i < 9) { APICA::LognInfo(i); i++ }"), &step));
    assert!(contains(&emit("for (var k: int! = 0; k < i; k++) { if (k == 2) continue; APICA::LognInfo(k) }"), &[A::StepLoop as u8, add]));
    assert!(!contains(&emit("while (i < 9) { APICA::LognInfo(i); if (f > 2) i++ }"), &step));
}

#[test]
fn switches_on_many_literals_use_a_table() {
    use apica_common::bytecodes::ApicaBytecode as A;
    let uses_table = |switch: &str| {
        program("", &format!("const x: int! = APICA::RandomInt(0, 9)\nconst c = ?(x > 4) : 'a' : 'b'\nconst s = x as string!\n{switch}")).contains(&(A::SwitchTable as u8))
    };
    let cases = |value: &str, keys: [&str; 4]| {
        format!("switch ({value}) {{\n{}default: APICA::LognInfo(0)\n}}", keys.iter().map(|k| format!("case {k}: APICA::LognInfo({k})\n")).collect::<String>())
    };
    assert!(uses_table(&cases("x", ["1", "2", "3", "40"])));
    assert!(uses_table(&cases("c", ["'a'", "'b'", "'c'", "'d'"])));
    assert!(uses_table(&cases("s", ["\"1\"", "\"2\"", "\"3\"", "\"4\""])));
    // Too few tested values: the comparison chain is shorter.
    assert!(!uses_table("switch (x) {\ncase 1: APICA::LognInfo(1)\ncase 2: APICA::LognInfo(2)\ncase 3: APICA::LognInfo(3)\n}"));
    // A value that is not a literal must be compared.
    assert!(!uses_table(&cases("x", ["1", "2", "3", "APICA::RandomInt(5, 6)"])));
}

#[test]
fn functions_only_dead_code_uses_are_not_emitted() {
    let dead = "func dead() { APICA::LognInfo(1); deeper() }\nfunc deeper() { APICA::LognInfo(2) }\n";
    assert_eq!(program(dead, "if (false) dead()\nAPICA::QuitApp()"), program("", "APICA::QuitApp()"));
    assert_eq!(program(&format!("{dead}func f() {{ return; dead() }}"), "f()"), program("func f() { return }", "f()"));
    assert_ne!(program(dead, "dead()"), program("", ""));
}

#[test]
fn operations_that_change_nothing_are_not_emitted() {
    let emit = |expression: &str| {
        program("", &format!("const x: int! = APICA::RandomInt(0, 9)\nconst u = x as uint!\nconst f = x as float!\nconst n: int = ?(x > 4) : x : null\nconst b = x > 2\nconst m: bool = ?(x > 4) : b : null\nAPICA::LognInfo({expression})\nAPICA::LognInfo(u, f, n, b, m)"))
    };
    for (written, expected) in [
        ("x * 1", "x"), ("1 * x", "x"), ("x / 1", "x"), ("x + 0", "x"), ("0 + x", "x"), ("x - 0", "x"), ("u * 1", "u"),
        ("f * 1", "f"), ("f / 1.0", "f"), ("!!b", "b"), ("b == true", "b"), ("false != b", "b"), ("b == false", "!b"),
        ("b != true", "!b"),
    ] {
        assert_eq!(emit(written), emit(expected), "{written}");
    }
    // The result has another type, or another value.
    for (written, other) in [
        ("0 - x", "x"), ("1 / x", "x"), ("x * 1.0", "x"), ("u * -1", "u"), ("f + 0", "f"), ("n * 1", "n"), ("m == true", "m"), ("!!m", "m"),
    ] {
        assert_ne!(emit(written), emit(other), "{written}");
    }
}

#[test]
fn small_functions_are_inlined() {
    let call = apica_common::bytecodes::ApicaBytecode::Call as u8;
    let calls = |functions: &str, body: &str| program(functions, body).contains(&call);
    let body = "var y: int! = APICA::RandomInt(7, 9)\ny++\nAPICA::LognInfo(f(y))";
    for inlined in ["return x * 2", "return ? x > 2 : 1 : x", "const _unused = 1\nreturn x % 7"] {
        let has_call = calls(&format!("func f(x: int!): int! {{ {inlined} }}"), body);
        assert_eq!(has_call, inlined.starts_with("const"), "{inlined}");
    }
    // What can throw, does something, or is long stays a function.
    for kept in [
        "return [1, 2][x as uint!]", "return x / x", "x++; return x", "return f2(x)",
        "return x + x + x + x + x + x + x + x + x",
    ] {
        let functions = format!("func f2(x: int!): int! {{ APICA::QuitApp(); return x }}\nfunc f(x: int!): int! {{ {kept} }}");
        assert!(calls(&functions, body), "{kept}");
    }
}

#[test]
fn constant_collections_of_a_loop_are_built_once() {
    // The code is the one that declares the list by hand, up to the number of the variable.
    let length = |body: &str| program("", &format!("var x: int! = APICA::RandomInt(0, 9)\nx++\n{body}")).len();
    assert_eq!(length("while (x < 9) { x++; APICA::LognInfo([1, 2]) }"), length("const l = [1, 2]\nwhile (x < 9) { x++; APICA::LognInfo(l) }"));
    // Built once for both, and before the outer loop.
    assert_eq!(
        length("while (x < 9) { x++; foreach (const i in 0..x as uint!) APICA::LognInfo([1, 2], i, [1, 2]) }"),
        length("const l = [1, 2]\nwhile (x < 9) { x++; foreach (const i in 0..x as uint!) APICA::LognInfo(l, i, l) }")
    );
}

#[test]
fn enumeration_casts_call_a_checker_emitted_first() {
    use apica_common::bytecodes::ApicaBytecode as A;
    let code = "specs { id: \"a\", title: \"a\", version: \"1\" }\nenum Color { Blue, Red }\nfunc f(x: uint!): enum<Color>! { return x as enum<Color> }\nentry init { APICA::LognInfo(f(1)) }\nentry update {}\nentry quit {}\n";
    let bytecode = compile(code);
    // The checker is the first function: right after the version and the table of two
    // texts, a `Jump`.
    assert_eq!(&bytecode[8..11], &[A::TextTable as u8, 2, 0]);
    // `f` is function 1 and calls the checker (function 0) with one argument.
    assert!(bytecode.windows(4).any(|w| w == [A::Call as u8, 0, 0, 1]));
    assert!(bytecode.windows(4).any(|w| w == [A::Call as u8, 1, 0, 1]));
}

#[test]
fn calls_use_the_index_of_emitted_functions() {
    // `unused` is not emitted, so `used` is the first function the VM sees.
    let code = "specs { id: \"a\", title: \"a\", version: \"1\" }\nfunc unused(): int! { return 1 }\nfunc used(): int! { APICA::QuitApp(); return 2 }\nentry init { APICA::LognInfo(used()) }\nentry update {}\nentry quit {}\n";
    let bytecode = compile(code);
    let call = apica_common::bytecodes::ApicaBytecode::Call as u8;
    let pos = bytecode.iter().position(|&b| b == call).expect("a Call opcode");
    assert_eq!(&bytecode[pos + 1..pos + 4], &[0, 0, 0], "Call must target function 0 with 0 args");
}

#[test]
fn error_constructor_emits_build_error() {
    let code = "specs { id: \"a\", title: \"a\", version: \"1\" }\nentry init { throw error(\"E\", \"d\") }\nentry update {}\nentry quit {}\n";
    let mut context = Context::init(code);
    let mut root = Parser::init(&mut context).parse();
    Analyzer::init(&mut context).analyze_root(&mut root).unwrap();
    let mut emitter = Emitter::init();
    emitter.emit_root(&root).unwrap();
    let build_error = apica_common::bytecodes::ApicaBytecode::BuildError as u8;
    let throw = apica_common::bytecodes::ApicaBytecode::Throw as u8;
    assert!(
        emitter.buffer.windows(2).any(|w| w == [build_error, throw]),
        "expected BuildError followed by Throw"
    );
}

#[test]
fn full_pipeline_compiles_valid_program_to_bytecode() {
    let code = r#"
specs {
    id: "com.apica.demo",
    title: "Demo",
    version: "0.1.0"
}

func add(a: int, b: int = 10): int {
    return a + b
}

entry init {
    const x = 2 + 3 * 4
    var y = add(x)
    APICA::LognInfo("Result:", y)
}

entry update {}
entry quit {}
"#;
    let mut context = Context::init(code);
    let mut root = {
        let mut parser = Parser::init(&mut context);
        parser.parse()
    };
    {
        let mut analyzer = Analyzer::init(&mut context);
        analyzer.analyze_root(&mut root).unwrap();
    }
    assert_eq!(context.diagnostic_bag.error_count, 0);

    let mut emitter = Emitter::init();
    emitter.emit_root(&root).unwrap();
    assert!(emitter.buffer.len() > 8);
    assert_eq!(*emitter.buffer.last().unwrap(), 0x00); // ApicaBytecode::Halt
}

#[test]
fn const_functions_are_computed_at_compile_time() {
    let functions = "const func square(x: int!): int! { return x * x }\nconst func divide(a: int!, b: int!): int! { return a / b }";
    // A call with known arguments is replaced with its result.
    let twice = "const func twice(x: uint!): uint! { return x * 2 }";
    assert_eq!(program(twice, "APICA::LognInfo(twice(21))"), program(twice, "APICA::LognInfo(42)"));
    assert_ne!(program(twice, "var n: uint! = 20\nn++\nAPICA::LognInfo(twice(n))"), program(twice, "var n: uint! = 20\nn++\nAPICA::LognInfo(42)"));

    assert_diagnostics(&format!("{functions}\nconst _A = divide(1, 0)"), &["E: This call of `divide` fails at compile time: ZeroDivisionError"]);
    assert_diagnostics("const func forever(): int! { while (true) { continue } }\nconst _A = forever()", &["E: does not end within"]);
    assert_diagnostics("const func deep(n: uint!): uint! { return ?(n > 1000) : n : deep(n + 1) }\nconst _A = deep(0)", &["E: nests more than"]);

    let body = |body: &str| format!("const LIMIT: int! = 3\nfunc helper(): int! {{ return LIMIT }}\nconst func _f(x: int!): int! {{\n{body}\n}}");
    assert_diagnostics(&body("return x + LIMIT"), &["E: A `const func` cannot use the global `LIMIT`"]);
    assert_diagnostics(&body("return helper() + x"), &["E: A `const func` can only call other `const func`s: `helper` is not one"]);
    assert_diagnostics(&body("const _l = [x]\nreturn x"), &["E: A `const func` cannot use lists"]);
    assert_diagnostics(&body("APICA::LognInfo(x)\nreturn x"), &["E: depends on more than its arguments"]);
    assert_diagnostics(&body("const g = lambda(): int! { return 1 }\nreturn g() + x"), &["E: cannot use lambdas", "E: cannot use function values"]);
    assert_diagnostics(&body("var y: int\ny = x\nreturn y ?? 0"), &["W: The fallback of `??` is never used", "E: `y` needs a value"]);
    assert_diagnostics(&body("return APICA::Abs(x) + \"ab\".length() as int!"), &[]);
    assert_diagnostics("const func _f(xs<int!>): int! { return 0 }", &["E: cannot take a variadic parameter"]);
}

#[test]
fn known_values_are_computed_after_the_analysis() {
    let same = |functions: &str, optimized: &str, written: &str| {
        assert_eq!(program(functions, optimized), program(functions, written), "{optimized}");
    };
    // O1: a local that nothing changes is its value.
    same("", "var n: uint! = 3\nAPICA::LognInfo(n * 2)", "\nAPICA::LognInfo(6)");
    same("", "var n: uint! = 3\nif (n > 5) APICA::LognInfo(n)\nAPICA::LognInfo(0)", "\n\nAPICA::LognInfo(0)");
    // O3: what nothing reads is not written.
    same("", "var x = 0\nx = 5\nAPICA::LognInfo(1)", "\n\nAPICA::LognInfo(1)");
    let random = "func f(): int! { return APICA::RandomInt(1, 6) }";
    same(random, "var x = 0\nx = f()\nAPICA::LognInfo(1)", "\nf()\nAPICA::LognInfo(1)");
    // O18: a function that only computes is computed, and not compiled.
    let double = "func double(x: int!): int! {\nvar y = x * 2\nreturn y\n}";
    same(double, "APICA::LognInfo(double(-4))", "APICA::LognInfo(-8)");
    // O10: a short loop is written once per turn.
    same("", "foreach (const i in 0..3) APICA::LognInfo(i)", "APICA::LognInfo(0); APICA::LognInfo(1); APICA::LognInfo(2)");
    same("", "var t = APICA::RandomInt(1, 2)\nrepeat (2) { t++ }\nAPICA::LognInfo(t)", "var t = APICA::RandomInt(1, 2)\nt++; t++\nAPICA::LognInfo(t)");
    // O7: what both branches end with is written once, after them.
    same(
        random,
        "if (f() > 3) { APICA::LognInfo(1); APICA::LognInfo(f()) } else { APICA::LognInfo(2); APICA::LognInfo(f()) }",
        "if (f() > 3) { APICA::LognInfo(1) } else { APICA::LognInfo(2) }\nAPICA::LognInfo(f())",
    );
}

#[test]
fn operations_are_written_cheaper() {
    let same = |functions: &str, optimized: &str, written: &str| {
        assert_eq!(program(functions, optimized), program(functions, written), "{optimized}");
    };
    let random = "func u(): uint! { return APICA::RandomInt(1, 6) as uint! }\nfunc i(): int! { return APICA::RandomInt(1, 6) }";
    // O5
    same(random, "const a = i()\nconst b = i()\nconst c = !(a < b)\nconst d = !(a == b && a > 2)\nAPICA::LognInfo(c, d)", "const a = i()\nconst b = i()\nconst c = a >= b\nconst d = a != b || a <= 2\nAPICA::LognInfo(c, d)");
    // `!(a < b)` on floats is not `a >= b`: NaN.
    let floats = "func g(): float! { return APICA::RandomFloat() }";
    assert_ne!(program(floats, "const a = g()\nAPICA::LognInfo(!(a < 1.0))"), program(floats, "const a = g()\nAPICA::LognInfo(a >= 1.0)"));
    // O17
    same(random, "const a = i()\nAPICA::LognInfo(a as int!)", "const a = i()\nAPICA::LognInfo(a)");
}

#[test]
fn jumps_and_single_calls_are_shortened() {
    let head = "specs { id: \"a\", title: \"a\", version: \"1\" }\nfunc f(): int! { return APICA::RandomInt(1, 6) }\n";
    // O6: the jump over the `else` lands on the jump back to the loop test.
    let code = format!("{head}entry init {{\nvar n = 0\nwhile (n < 10) {{ if (f() > 3) {{ n++ }} else {{ n += 2 }} }}\n}}\nentry update {{}}\nentry quit {{}}\n");
    assert!(compile_with(&code, false).1 > 0);
    // O11: with `--release`, the only call of a function is replaced with its body.
    let code = format!("{head}func setup(count: int!) {{\nvar i = 0\nwhile (i < count) {{ APICA::LognInfo(i); i++ }}\n}}\nentry init {{ setup(f()) }}\nentry update {{}}\nentry quit {{}}\n");
    let (debug, _) = compile_with(&code, false);
    let (release, _) = compile_with(&code, true);
    assert!(release.len() < debug.len(), "{} {}", release.len(), debug.len());
}
