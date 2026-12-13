use crate::core::program::Program;
use crate::utils::constants::cmd;
use crate::utils::options::{ApicOptionKind, ApicOptions};
use apica_common::utils::InternalError;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::Path;
use crate::core::distribuable;
use apica_common::constants::files::{DEFAULT_MAIN_FILE_PATH, DEFAULT_OUTPUT_PATH, DISTRIBUABLE_EXTENSION};

fn create_directory(directory: &Path, stderr: &mut dyn Write) -> Result<bool, InternalError> {
    if let Err(err) = fs::create_dir_all(directory) {
        writeln!(
            stderr,
            "\x1b[31merror: Failed to create `{}` directory: {err}\x1b[0m",
            directory.display()
        )
            .map_err(|_| InternalError::WriteFailed)?;
        return Ok(false);
    }
    Ok(true)
}

fn write_file_if_missing(
    path: &Path,
    content: &str,
    stderr: &mut dyn Write,
) -> Result<bool, InternalError> {
    match OpenOptions::new().write(true).create_new(true).open(path) {
        Ok(mut file) => {
            if let Err(err) = file.write_all(content.as_bytes()) {
                writeln!(
                    stderr,
                    "\x1b[31merror: Failed to write into file `{}`: {err}\x1b[0m",
                    path.display()
                )
                    .map_err(|_| InternalError::WriteFailed)?;
                return Ok(false);
            }
            Ok(true)
        }
        Err(err) if err.kind() == std::io::ErrorKind::AlreadyExists => Ok(true),
        Err(err) => {
            writeln!(
                stderr,
                "\x1b[31merror: Failed to create file `{}`: {err}\x1b[0m",
                path.display()
            )
                .map_err(|_| InternalError::WriteFailed)?;
            Ok(false)
        }
    }
}

pub fn init_apica_workdir(
    stdout: &mut dyn Write,
    stderr: &mut dyn Write,
) -> Result<bool, InternalError> {
    if !create_directory(Path::new("src"), stderr)? {
        return Ok(false);
    }
    if !create_directory(Path::new("assets"), stderr)? {
        return Ok(false);
    }
    if !write_file_if_missing(
        Path::new("src/main.apc"),
        cmd::APIC_MAIN_SOURCE_FILE,
        stderr,
    )? {
        return Ok(false);
    }

    writeln!(stdout, "\x1b[32mapica workspace initialized successfully\x1b[0m")
        .map_err(|_| InternalError::WriteFailed)?;
    Ok(true)
}

pub fn build_bytecode_file(
    options: ApicOptions,
    stdout: &mut dyn Write,
    stderr: &mut dyn Write,
) -> Result<bool, InternalError> {
    let source_path = options
        .option(ApicOptionKind::SourcePath)
        .unwrap_or(DEFAULT_MAIN_FILE_PATH)
        .to_string();

    let code = match fs::read_to_string(&source_path) {
        Ok(c) => c,
        Err(err) => {
            writeln!(
                stderr,
                "\x1b[31merror: Failed to read file `{source_path}`: {err}\x1b[0m"
            )
                .map_err(|_| InternalError::WriteFailed)?;
            return Ok(false);
        }
    };

    // Import paths are relative to the project root: the directory the compiler runs from.
    let project_root = std::env::current_dir().unwrap_or_else(|_| Path::new(".").to_path_buf());
    let mut program = Program::load(
        Path::new(&source_path),
        code,
        &project_root,
        &|path| fs::read_to_string(path).ok(),
    );
    program.analyze(true)?;

    if options.has(ApicOptionKind::ShowNodes) {
        for module in &program.modules {
            if program.modules.len() > 1 {
                writeln!(stdout, "MODULE {}", module.display_path)
                    .map_err(|_| InternalError::WriteFailed)?;
            }
            module.root.show("", stdout)?;
            writeln!(stdout).map_err(|_| InternalError::WriteFailed)?;
        }
        stdout.flush().map_err(|_| InternalError::WriteFailed)?;
    }

    if options.has(ApicOptionKind::WarningsAsErrors) {
        for module in &mut program.modules {
            module.context.diagnostic_bag.promote_warnings();
        }
    }

    let has_errors = program.error_count() > 0;

    if !has_errors {
        let output_path_str = options
            .option(ApicOptionKind::OutputPath)
            .unwrap_or(DEFAULT_OUTPUT_PATH);
        let output_path = Path::new(output_path_str);

        if let Some(parent_dir) = output_path.parent()
            && !parent_dir.as_os_str().is_empty() && !create_directory(parent_dir, stderr)? {
                return Ok(false);
            }

        let bytecode = program.emit(!options.has(ApicOptionKind::NoDebugInfo))?;
        if let Err(err) = fs::write(output_path, &bytecode) {
            writeln!(
                stderr,
                "\x1b[31merror: Failed to write output file `{output_path_str}`: {err}\x1b[0m"
            )
                .map_err(|_| InternalError::WriteFailed)?;
            return Ok(false);
        }
    }

    let mut shown_any = false;
    for module in &program.modules {
        let bag = &module.context.diagnostic_bag;
        if bag.diagnostics.is_empty() {
            continue;
        }
        if shown_any {
            writeln!(stderr).map_err(|_| InternalError::WriteFailed)?;
        }
        if program.modules.len() > 1 {
            writeln!(stderr, "\x1b[1m--> {}\x1b[0m", module.display_path)
                .map_err(|_| InternalError::WriteFailed)?;
        }
        bag.show_diagnostics(&module.context.source, stderr)?;
        shown_any = true;
    }
    if shown_any {
        writeln!(
            stderr,
            "\n\x1b[4m{} errors, {} warnings\x1b[0m",
            program.error_count(),
            program.warning_count()
        )
            .map_err(|_| InternalError::WriteFailed)?;
    }

    Ok(!has_errors)
}

pub fn lsp_entrypoint() -> Result<(), InternalError> {
    let mut server = crate::core::lsp::LspServer::new();
    server.run()
}

/// `apic pack -i <file.apb> [-a "dir1;dir2"] [-o <path/NAME.apd>]`: packages a bytecode
/// file and its asset directories into an Apica Distribuable. The output defaults to the
/// input with the `.apd` extension.
pub fn pack_distribuable(
    options: ApicOptions,
    stdout: &mut dyn Write,
    stderr: &mut dyn Write,
) -> Result<bool, InternalError> {
    let Some(input) = options.option(ApicOptionKind::SourcePath) else {
        writeln!(stderr, "\x1b[31merror: `apic pack` requires an input bytecode file: `-i <file.apb>`\x1b[0m")
            .map_err(|_| InternalError::WriteFailed)?;
        return Ok(false);
    };
    let input = Path::new(input);
    let output = match options.option(ApicOptionKind::OutputPath) {
        Some(path) => Path::new(path).to_path_buf(),
        None => input.with_extension(DISTRIBUABLE_EXTENSION),
    };

    match distribuable::pack(input, &options.asset_directories(), &output) {
        Ok(summary) => {
            writeln!(
                stdout,
                "\x1b[32mpacked `{}`: application `{}`, {} asset file(s){}\x1b[0m",
                output.display(),
                summary.app_name,
                summary.asset_files,
                if summary.asset_directories.is_empty() {
                    String::new()
                } else {
                    format!(" in {}", summary.asset_directories.join(", "))
                }
            )
            .map_err(|_| InternalError::WriteFailed)?;
            Ok(true)
        }
        Err(err) => {
            writeln!(stderr, "\x1b[31merror: {err}\x1b[0m").map_err(|_| InternalError::WriteFailed)?;
            Ok(false)
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::core::analyzer::Analyzer;
    use crate::core::emitter::Emitter;
    use crate::core::parser::Parser;
    use crate::utils::context::Context;
    use crate::utils::diagnostic::Severity;

    fn analyzer_errors(body: &str) -> Vec<String> {
        let code = format!(
            "specs {{ id: \"a\", title: \"a\", version: \"1\" }}\n{body}\nentry update {{}}\nentry quit {{}}\n"
        );
        let mut context = Context::init(code);
        let mut root = {
            let mut parser = Parser::init(&mut context);
            parser.parse()
        };
        Analyzer::init(&mut context).analyze_root(&mut root).unwrap();
        context
            .diagnostic_bag
            .diagnostics
            .iter()
            .filter(|d| d.severity == Severity::Error)
            .map(|d| d.message.clone())
            .collect()
    }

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
        assert!(errors.iter().any(|e| e == "Cannot convert `12` to <int>"), "{errors:?}");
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

    /// Errors of a program whose `specs` block holds `specs` besides the required ones.
    fn errors_with_specs(specs: &str) -> Vec<String> {
        let code = format!(
            "specs {{ id: \"a\", title: \"a\", version: \"1\", {specs} }}\nentry init {{}}\nentry update {{}}\nentry quit {{}}\n"
        );
        let mut context = Context::init(code);
        let mut root = {
            let mut parser = Parser::init(&mut context);
            parser.parse()
        };
        Analyzer::init(&mut context).analyze_root(&mut root).unwrap();
        context
            .diagnostic_bag
            .diagnostics
            .iter()
            .filter(|d| d.severity == Severity::Error)
            .map(|d| d.message.clone())
            .collect()
    }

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
        ok("var l: list<int!>! = []\nl.push(1)\nl.insert(0, 2)\nl.insert(-1, 3)\nconst a: int! = l.pop()\nconst b: int! = l.remove_at(0)\nl.clear()\nAPICA::LognInfo(a, b)");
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
        err("var l: list<int!>! = []\nl.remove(1)", "Method `remove` is only available on dict, not on <list<int!>!>");
        err("var l: list<int!>! = []\nl?.push(1)", "`?.push` cannot be used");
        err("var l: list<int!>! = []\nconst s: string! = l.pop()", "Cannot assign");
        err("var l: list<int!>! = []\nAPICA::LognInfo(l.push)", "Unknown member property `push`");
        err("var s: string! = \"\"\ns.push(1)", "Argument 1 of `push` expects <string> or <char>");
        err("var s: string! = \"\"\ns.insert(0, \"a\")", "Method `insert` is only available on list");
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
        err("APICA::LognInfo(APICA::E)", "Unknown builtin constant `APICA::E`");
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
        ok("const s: string! = \"ab\".repeat(2) + \"7\".pad_left(3, '0') + \"x\".pad_right(2, \" \") + \" a \".trim_start() + \" a \".trim_end()\nAPICA::LognInfo(s)");
        ok("const c: char! = \"abc\".char_at(-1)\nconst cs: list<char!>! = \"abc\".chars()\nconst n: uint! = \"abab\".count(\"ab\")\nconst i: uint = \"abab\".last_index_of('a')\nAPICA::LognInfo(c, cs, n, i)");
        ok("const d: bool! = \"12\".is_digit() && 'a'.is_alpha() && ' '.is_whitespace()\nAPICA::LognInfo(d)");
        ok("const l: list<int!>! = [3, 1, 2]\nconst j: string! = l.join(\", \")\nconst part: list<int!>! = l.slice(0, -1)\nconst f: int = l.first()\nconst z: int = l.last()\nconst lo: int = l.min()\nconst hi: int = l.max()\nconst total: int! = l.sum()\nconst n: uint! = l.count(1)\nconst at: uint = l.last_index_of(2)\nAPICA::LognInfo(j, part, f, z, lo, hi, total, n, at)");
        ok("const fl: list<float!>! = [0.5, 1.5]\nconst t: float! = fl.sum()\nAPICA::LognInfo(t)");
        ok("const d: dict<string!, int!>! = [\"a\": 1]\nconst v: int! = d.get(\"b\", 0)\nAPICA::LognInfo(v)");
        ok("var l: list<int!>! = [1]\nl.extend([2, 3])\nl.fill(0)\nvar d: dict<string!, int!>! = [\"a\": 1]\nd.merge([\"b\": 2])\nAPICA::LognInfo(l, d)");
        ok("const c: builtin<color>! = APICA::ORANGE\nAPICA::SetWindowClearColor(APICA::BLACK)\nAPICA::LognInfo(c, APICA::TRANSPARENT)");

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
        err("const c: builtin<color>! = 0xFF000000\\nAPICA::LognInfo(c, APICA::RED)", "builtin<color>");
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
        ok("const r: uint! = APICA::GetColorRed(APICA::ORANGE) + APICA::GetColorGreen(APICA::ORANGE) + APICA::GetColorBlue(APICA::RED) + APICA::GetColorAlpha(APICA::RED)\nconst c: builtin<color>! = APICA::InvertColor(APICA::DarkenColor(APICA::LightenColor(APICA::BLUE, 0.2), 0.5))\nAPICA::LognInfo(r, c)");
        ok("APICA::DrawPixelAt(1, 2, APICA::WHITE)\nAPICA::DrawPolygonAt([0.0, 0.0, 10.0, 0.0, 5.0, 8.0], APICA::RED)\nAPICA::DrawPolygonOutlineAt([0.0, 0.0, 10.0, 0.0, 5.0, 8.0], 2, APICA::RED)\nAPICA::DrawArcAt(50, 50, 20, 0, APICA::PI, 3, APICA::GREEN)\nAPICA::DrawSectorAt(50, 50, 20, 0, APICA::PI / 2, APICA::BLUE)");
        ok("const canvas: builtin<canvas>! = APICA::CreateCanvas(64, 64)\nAPICA::BeginCanvas(canvas)\nAPICA::ClearCanvas(canvas, APICA::TRANSPARENT)\nAPICA::EndCanvas()\nAPICA::DrawCanvasAt(canvas, 0, 0)\nAPICA::DrawCanvasExAt(canvas, 0, 0, 128, 128, 0, false, true, APICA::WHITE)\nAPICA::UnloadCanvas(canvas)");
        ok("const f: float! = APICA::SmoothStep(0, 1, 0.5) + APICA::Fract(1.25) + APICA::Hypot(3, 4) + APICA::Remap(5, 0, 10, 0, 100)\nconst s: string! = APICA::FormatFloat(f, 2)\nconst now: uint! = APICA::GetActualTimestamp()\nconst i: int = \"12\".to_int()\nconst u: uint = \"12\".to_uint()\nconst fl: float = \"1.5\".to_float()\nAPICA::LognInfo(s, now, i, u, fl)");

        let err = |body: &str, expected: &str| {
            let errors = analyzer_errors(&format!("entry init {{\n{body}\n}}"));
            assert!(errors.iter().any(|e| e.contains(expected)), "{body}: {errors:?}");
        };
        err("APICA::LognInfo(APICA::IsGamepadButtonPressed(0, APICA::MouseButton.Left))", "button");
        err("APICA::LognInfo(APICA::GetGamepadAxis(0, 1))", "axis");
        err("APICA::DrawPolygonAt([\"a\"], APICA::RED)", "points");
        err("APICA::DrawCanvasAt(APICA::LoadFont(\"f.png\"), 0, 0)", "canvas");
        err("APICA::LognInfo(3.to_int())", "Method `to_int` is only available on string");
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
        ok("const s: string! = \"  a,b \"\nconst b: bool! = s.contains(\"a\") || s.starts_with(' ') || s.ends_with(\"b \")\nAPICA::LognInfo(b)");
        ok("const s = \"Hi\"\nconst t: string! = s.to_upper() + s.to_lower() + s.trim() + s.replace(\"H\", 'h') + s.substring(0, -1)\nAPICA::LognInfo(t)");
        ok("const parts: list<string!>! = \"a,b\".split(\",\")\nconst i: uint = \"abc\".index_of('b')\nAPICA::LognInfo(parts, i)");
        // Lists.
        ok("var l: list<int!>! = [3, 1, 2]\nl.sort()\nl.reverse()\nl.shuffle()\nconst c: bool! = l.contains(2)\nconst i: uint = l.index_of(3)\nconst r: int! = l.random_choice()\nAPICA::LognInfo(c, i, r)");
        ok("var words: list<string>! = [\"b\", null]\nwords.sort()\nconst w: string = words.random_choice()\nAPICA::LognInfo(w, make().contains(1))");
        // Dictionaries.
        ok("const d: dict<string!, int!>! = [\"a\": 1]\nconst k: list<string!>! = d.keys()\nconst v: list<int!>! = d.values()\nconst h: bool! = d.has_key(\"a\")\nAPICA::LognInfo(k, v, h)");
        ok("const d: dict<string, float>! = [:]\nconst k: list<string!>! = d.keys()\nconst v: list<float>! = d.values()\nAPICA::LognInfo(k, v)");
        // An `any` receiver is checked when the program runs; `?.` is nullable.
        ok("const a: any = \"x\"\nAPICA::LognInfo(a.contains(1, 2))");
        ok("const s: string = null\nconst b: bool = s?.contains(\"a\")\nAPICA::LognInfo(b)");
        // Properties.
        ok("const s = \"abc\"\nAPICA::LognInfo(s.length, [1].is_empty)");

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
        err("APICA::LognInfo([1].has_key(0))", "Method `has_key` is only available on dict");
        err("const d: dict<string!, int!>! = [:]\nAPICA::LognInfo(d.has_key(1))", "Argument 1 of `has_key` expects <string!>, got <uint!>");
        err("const r: string! = [1].random_choice()", "Cannot assign expression of type <uint!> to <string!>");
        err("const l: list<int!>! = [1]\nl.sort()", "Cannot modify the constant `l` with `sort`");
        err("make().shuffle()", "call it on a variable, not on a temporary value");
        err("var l: list<list<int!>!>! = []\nl.sort()", "Method `sort` cannot order elements of type <list<int!>!>");
        err("var s: string! = \"ab\"\ns.reverse()", "Method `reverse` is only available on list, not on <string!>");
        err("var l: list<int!>! = []\nl.sort(1)", "Method `sort` takes 0 argument(s), got 1");
        err("APICA::LognInfo(\"a\".contains(text: \"a\"))", "Arguments of `contains` are positional");
        err("APICA::LognInfo(\"a\".to_upper)", "Unknown member property `to_upper`");
        err("APICA::LognInfo(1.bin_repr)", "Unknown member property `bin_repr`");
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
        ok("var enemies: list<struct<Enemy>!>! = [Enemy(3), Enemy(1)]\nenemies.sort_by(life)\nconst lives: list<int!>! = enemies.filter(alive).map(life)\nAPICA::LognInfo(lives)");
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
        err(&format!("{l}l.sort_by(lambda(x: int!): list<int!>! {{ return [x] }})"), "returning a number");
        err(&format!("{l}const s: list<string!>! = l.map(double)"), "Cannot assign expression of type <list<int!>!>");
        err("const l: list<int!>! = [1]\nl.sort_by(double)", "Cannot modify the constant `l` with `sort_by`");
        err("APICA::LognInfo(\"abc\".map(double))", "Method `map` is only available on list, not on <string!>");
    }

    #[test]
    fn text_game_and_file_builtins_are_type_checked() {
        let body_errors = |body: &str| analyzer_errors(&format!("entry init {{\n{body}\n}}"));
        let ok = |body: &str| {
            let errors = body_errors(body);
            assert!(errors.is_empty(), "{body}: {errors:?}");
        };
        ok("APICA::DisplayTextAlignedAt(APICA::DEFAULT_FONT, \"Hi\", 160, 8, 8, APICA::TextAlign.Center, APICA::WHITE)\nAPICA::DisplayTextWrappedAt(APICA::DEFAULT_FONT, \"Hello world\", 0, 0, 64, 8, APICA::WHITE)\nconst h: float! = APICA::MeasureWrappedTextHeight(APICA::DEFAULT_FONT, \"Hello world\", 64, 8)\nAPICA::BeginClip(0, 0, 10, h)\nAPICA::EndClip()");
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
        err("APICA::DisplayTextAlignedAt(APICA::DEFAULT_FONT, \"Hi\", 0, 0, 8, APICA::BlendMode.Alpha, APICA::WHITE)", "align");
        err("APICA::CopyFile(\"a.txt\")", "CopyFile");
    }

    #[test]
    fn enumerations_are_type_checked() {
        let decls = "enum Color { Blue, Red = 0x23, Green }\nenum Other { A }\n";
        let ok = |body: &str| {
            let errors = analyzer_errors(&format!("{decls}entry init {{\n{body}\n}}"));
            assert!(errors.is_empty(), "{body}: {errors:?}");
        };
        ok("const c: enum<Color> = Color.Red\nAPICA::LognInfo(c)");
        ok("const c2 = 0x24 as enum<Color>\nconst u: uint! = c2\nAPICA::LognInfo(u)");
        ok("const k: enum<APICA::Key>! = APICA::Key.Space\nAPICA::LognInfo(APICA::IsKeyPressed(k))");
        ok("var raw: uint! = 1\nraw = 2\nAPICA::LognInfo(raw as enum<Color>)");
        ok("APICA::SetSystemHourFormat(APICA::HourFormat.H12)");
        ok("const f: enum<APICA::HourFormat>! = APICA::GetSystemHourFormat()\nAPICA::SetSystemHourFormat(f)");
        ok("const h: uint! = APICA::GetSystemHourFormat()\nAPICA::LognInfo(h)");
        ok("const v: string = APICA::GetAppVersion(\"Game\")\nAPICA::LognInfo(v)");

        let err = |body: &str, expected: &str| {
            let errors = analyzer_errors(&format!("{decls}entry init {{\n{body}\n}}"));
            assert!(errors.iter().any(|e| e.contains(expected)), "{body}: {errors:?}");
        };
        err("const c: enum<Color> = 3\nAPICA::LognInfo(c)", "Cannot assign expression of type <uint!> to <enum<Color>>");
        err("const c: enum<Color> = Other.A\nAPICA::LognInfo(c)", "Cannot assign expression of type <enum<Other>!>");
        err("APICA::LognInfo(APICA::IsKeyPressed(3))", "expects <enum<APICA::Key>!>, got <uint!>");
        err("APICA::LognInfo(5 as enum<Color>)", "No member of <enum<Color>> has the value `5`");
        err("APICA::LognInfo(Color.Purple)", "Enumeration `Color` has no member `Purple`");
        err("APICA::LognInfo(\"a\" as enum<Color>)", "only integers convert to an enumeration");
        err("const l: list<uint!>! = [1]\nAPICA::LognInfo(l as list<enum<Color>!>)", "only a direct `as enum<…>`");
        err("const c: enum<Unknown> = null\nAPICA::LognInfo(c)", "Invalid or unknown type <enum<Unknown>>");
        err("APICA::LognInfo(APICA::Key)", "Enumeration `APICA::Key` is not a value");
        err("APICA::SetSystemHourFormat(12)", "expects <enum<APICA::HourFormat>!>, got <uint!>");
        err("APICA::SetSystemHourFormat(APICA::Key.A)", "expects <enum<APICA::HourFormat>!>");
        err("APICA::LognInfo(APICA::HourFormat.H6)", "has no member `H6`");
        err("APICA::LognInfo(APICA::HourFormat)", "such as `APICA::HourFormat.H12`");

        let declaration_errors = |decl: &str, expected: &str| {
            let errors = analyzer_errors(&format!("{decl}\nentry init {{}}"));
            assert!(errors.iter().any(|e| e.contains(expected)), "{decl}: {errors:?}");
        };
        declaration_errors("enum E { A, A }", "Member `A` is already declared in `E`");
        declaration_errors("enum E { A }\nenum E { B }", "Enumeration `E` is already declared");
        declaration_errors("enum E { A = \"x\" }", "must be a constant unsigned integer");
        declaration_errors("enum E { A = -1 }", "must be a constant unsigned integer");
        declaration_errors("enum list { A }", "builtin type name");
    }

    #[test]
    fn shader_map_move_and_fade_builtins_are_type_checked() {
        let errors = |body: &str| analyzer_errors(&format!("entry init {{\n{body}\n}}"));
        let ok = |body: &str| assert_eq!(errors(body), Vec::<String>::new(), "{body}");
        ok("const s: builtin<shader>! = APICA::LoadShader(null, \"a.wgsl\")\nAPICA::SetShaderFloat(s, 0, 0.5)\nAPICA::SetShaderColor(s, 1, APICA::RED)");
        ok("const t: builtin<spritesheet>! = APICA::LoadSpritesheet2D(\"t.png\", 4, 4)\nAPICA::DrawTilemapAt(t, [0, 1, -1, 3], 2, 0, 0, 16, 16)\nconst level: list<uint!>! = [0, 1]\nAPICA::DrawTilemapAt(t, level, 2, 0, 0, 16, 16)\nAPICA::DrawSprite2DRegionAt(t, 0, 0, 8, 8, 1, 2, 16, 16)");
        ok("APICA::DrawGradientRectangleAt(0, 0, 320, 180, APICA::BLUE, APICA::BLACK, true)\nAPICA::SaveScreenshot(\"shots/a.png\")");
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
    fn switch_is_checked() {
        let decls = "enum Color { Blue, Red }\nenum Other { A }\n";
        let errors = |body: &str| analyzer_errors(&format!("{decls}entry init {{\n{body}\n}}"));
        let ok = |body: &str| assert_eq!(errors(body), Vec::<String>::new(), "{body}");
        ok("switch (APICA::RandomInt(0, 3)) {\n  case 0: APICA::LognInfo(0)\n  case 1, 2:\n    const a = 1\n    APICA::LognInfo(a)\n  default:\n    const a = 2\n    APICA::LognInfo(a)\n}");
        ok("const c: enum<Color>! = Color.Red\nswitch (c) { case Color.Blue: APICA::LognInfo(1); case Color.Red: APICA::LognInfo(2) }");
        ok("const t: string = APICA::GetAppVersion(\"A\")\nswitch (t)\n{\n  case null: {}\n  case \"1\",\n    \"2\": { APICA::LognInfo(t) }\n}");
        ok("for (var i: int! = 0; i < 3; i++) { switch (i) { case 1: continue; case 2: break; default: APICA::LognInfo(i) } }");
        ok("const x = APICA::RandomInt(0, 3)\nswitch (true) { case x > 2: APICA::LognInfo(x) }");
        ok("switch (1) { default: }");

        let err = |body: &str, expected: &str| {
            let errors = errors(body);
            assert!(errors.iter().any(|e| e.contains(expected)), "{body}: {errors:?}");
        };
        err("switch (1) { case \"a\": }", "Case value of type <string!> cannot match a `switch` on <uint!>");
        err("switch (Color.Red) { case 1: }", "cannot match a `switch` on <enum<Color>!>");
        err("switch (Color.Red) { case Other.A: }", "cannot match a `switch` on <enum<Color>!>");
        err("switch (1) { case null: }", "cannot match a `switch`");
        err("switch (1) { case 1: case 2, 1: }", "Duplicate case value `1`");
        err("switch (Color.Red) { case Color.Red: case Color.Red: }", "Duplicate case value");
        err("switch (1) { default: default: }", "`switch` already has a `default`");
        err("switch (APICA::LognInfo(1)) { default: }", "The expression of `switch` has no value");
        err("switch (1) { }", "`switch` has no `case` nor `default`");
        err("switch (1) { APICA::LognInfo(1) }", "Expected `case` or `default`");
        err("switch (1) { case: }", "Expected a value after `case`");
        err("switch (1) { case 1 }", "Expected ':'");
        err("switch (1) { case 1: break }", "can only be used in a loop");
        err("case 1: APICA::LognInfo(1)", "can only be used directly in a `switch`");
        err("switch (1) { case 1: const a = 1; case 2: APICA::LognInfo(a) }", "Undefined identifier `a`");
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

    #[test]
    fn foreach_is_checked() {
        let errors = |body: &str| analyzer_errors(&format!("entry init {{\n{body}\n}}"));
        let ok = |body: &str| assert_eq!(errors(body), Vec::<String>::new(), "{body}");
        ok("foreach (const x in [1, 2]) { const y: uint! = x\n APICA::LognInfo(y) }");
        ok("foreach (const i, x in [1.5]) { const a: uint! = i\n const b: float! = x\n APICA::LognInfo(a, b) }");
        ok("const d = [\"a\": 1]\nforeach (const k in d) { const a: string! = k\n APICA::LognInfo(a) }");
        ok("const d = [\"a\": 1]\nforeach (const k, v in d) { const a: string! = k\n const b: uint! = v\n APICA::LognInfo(a, b) }");
        ok("foreach (const c in \"été\") { const a: char! = c\n APICA::LognInfo(a) }");
        ok("const x: any = [1]\nforeach (const v in x) { APICA::LognInfo(v as uint) }");
        ok("foreach (const row in [[1], [2]]) foreach (const x in row) { if (x == 1) continue; break }");
        ok("const x = [1]\nforeach (const x in x) APICA::LognInfo(x)");
        ok("foreach (const i, x in [1]) {}");
        ok("foreach (const w in \"a b\".split(\" \")) { APICA::LognInfo(w.length) }");

        let err = |body: &str, expected: &str| {
            let errors = errors(body);
            assert!(errors.iter().any(|e| e.contains(expected)), "{body}: {errors:?}");
        };
        // Over a reference, the items are references.
        ok("var l = [1, 2]\nforeach (const x in &l) { *x += 1\n const r: reference<uint!>! = x\n APICA::LognInfo(*r) }");
        ok("var d = [\"a\": 1.5]\nforeach (const k, v in &d) { const key: string! = k\n *v = 2.0\n APICA::LognInfo(key) }");
        ok("var grid = [[1], [2]]\nforeach (const row in &grid) { row.push(3)\n foreach (const c in row) (*c)++ }");
        err("const l = [1]\nforeach (const x in &l) {}", "Cannot iterate over a reference to the constant `l`");
        err("var s = \"a\"\nforeach (const c in &s) {}", "its characters cannot be referenced");
        err("var d = [\"a\": 1]\nforeach (const k in &d) {}", "its keys cannot be referenced");
        err("var n = 1\nforeach (const k in &n) {}", "Cannot iterate over <reference<uint!>!>");
        err("foreach (const x in &[1, 2]) {}", "Only a variable, an attribute, an element of a list or a value of a dict can be referenced");
        err("foreach (const x in null) {}", "Cannot iterate over <null>");
        err("foreach (const x in 12) {}", "Cannot iterate over <uint!>: expected a list, a dict or a string");
        err("foreach (const x in APICA::LognInfo(1)) {}", "The collection of `foreach` has no value");
        err("foreach (const x in [1]) { x = 2 }", "const");
        err("foreach (x in [1]) {}", "Expected 'const'");
        err("foreach (var x in [1]) {}", "Expected 'const'");
        err("foreach (const x, x in [1]) {}", "already declared");
        err("foreach (const x in [1]) {}\nAPICA::LognInfo(x)", "Undefined identifier `x`");
        err("foreach (const c in \"a\") { const s: list<int>! = c\n APICA::LognInfo(s) }", "Cannot assign expression");
    }

    #[test]
    fn ranges_are_checked() {
        let errors = |body: &str| analyzer_errors(&format!("entry init {{\n{body}\n}}"));
        let ok = |body: &str| assert_eq!(errors(body), Vec::<String>::new(), "{body}");
        ok("foreach (const i in 0..3) { const a: uint! = i\n APICA::LognInfo(a) }");
        ok("foreach (const i in -1..3) { const a: int! = i\n APICA::LognInfo(a) }");
        ok("const n: int! = 3\nforeach (const i in 0..n) { const a: list<int!>! = [i]\n APICA::LognInfo(a) }");
        ok("const l = [1]\nforeach (const i in 0..l.length) { if (i == 1) continue; break }");
        let err = |body: &str, expected: &str| {
            let errors = errors(body);
            assert!(errors.iter().any(|e| e.contains(expected)), "{body}: {errors:?}");
        };
        err("foreach (const i in 0..2.5) {}", "The bounds of a range must be <int!> or <uint!>, got <float!>");
        err("foreach (const i in [1]..2) {}", "The bounds of a range must be");
        err("var n: int = 3\nforeach (const i in 0..n) {}", "The bounds of a range must be <int!> or <uint!>, got <int>");
        err("foreach (const i, x in 0..2) {}", "`foreach` over a range takes a single variable");
        err("foreach (const i in 0..2) { i = 3 }", "const");
        err("const r = 0..2", "");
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
    fn switch_assigns_attributes_when_every_branch_does() {
        let program = |branches: &str| {
            analyzer_errors(&format!(
                "struct P {{\n  public var x: int!\n  constructor(a: int!) {{ switch (a) {{ {branches} }} }}\n}}\nentry init {{ const p = P(1)\nAPICA::LognInfo(p.x) }}"
            ))
        };
        assert_eq!(program("case 1: this.x = 1; default: this.x = 2"), Vec::<String>::new());
        assert!(!program("case 1: this.x = 1").is_empty());
        assert!(!program("case 1: this.x = 1; default:").is_empty());
    }

    #[test]
    fn enumeration_casts_call_a_checker_emitted_first() {
        use apica_common::bytecodes::ApicaBytecode as A;
        let code = "specs { id: \"a\", title: \"a\", version: \"1\" }\nenum Color { Blue, Red }\nfunc f(x: uint!): enum<Color>! { return x as enum<Color> }\nentry init { APICA::LognInfo(f(1)) }\nentry update {}\nentry quit {}\n";
        let bytecode = compile(code);
        // The checker is the first function: right after the version, a `Jump`.
        assert_eq!(bytecode[8], A::Jump as u8);
        // `f` is function 1 and calls the checker (function 0) with one argument.
        assert!(bytecode.windows(4).any(|w| w == [A::Call as u8, 0, 0, 1]));
        assert!(bytecode.windows(4).any(|w| w == [A::Call as u8, 1, 0, 1]));
    }

    fn compile(code: &str) -> Vec<u8> {
        let mut context = Context::init(code);
        let mut root = Parser::init(&mut context).parse();
        Analyzer::init(&mut context).analyze_root(&mut root).unwrap();
        let mut emitter = Emitter::init();
        emitter.emit_root(&root).unwrap();
        emitter.buffer
    }

    #[test]
    fn calls_use_the_index_of_emitted_functions() {
        // `unused` is not emitted, so `used` is the first function the VM sees.
        let code = "specs { id: \"a\", title: \"a\", version: \"1\" }\nfunc unused(): int! { return 1 }\nfunc used(): int! { return 2 }\nentry init { APICA::LognInfo(used()) }\nentry update {}\nentry quit {}\n";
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
}