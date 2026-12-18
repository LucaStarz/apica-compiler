use crate::core::docs::html;
use crate::core::docs::model::{Documentation, check_documentation};
use crate::core::program::Program;
use crate::utils::constants::cmd;
use crate::utils::options::{ApicOptionKind, ApicOptions};
use apica_common::bytecodes::format::compress;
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

/// Loads the file given by `-i` and those it imports. `None` when it cannot be read.
fn load_program(options: &ApicOptions, stderr: &mut dyn Write) -> Result<Option<Program>, InternalError> {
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
            return Ok(None);
        }
    };

    // Import paths are relative to the project root: the directory the compiler runs from.
    let project_root = std::env::current_dir().unwrap_or_else(|_| Path::new(".").to_path_buf());
    Ok(Some(Program::load_with(
        Path::new(&source_path),
        code,
        &project_root,
        &|path| fs::read_to_string(path).ok(),
        options.has(ApicOptionKind::Release),
    )))
}

/// Shows the problems of every file, then their count.
fn show_diagnostics(program: &Program, stderr: &mut dyn Write) -> Result<(), InternalError> {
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
    Ok(())
}

/// Writes a file made by a command, and creates its directory.
fn write_output(path: &Path, content: &[u8], stderr: &mut dyn Write) -> Result<bool, InternalError> {
    if let Some(parent_dir) = path.parent()
        && !parent_dir.as_os_str().is_empty()
        && !create_directory(parent_dir, stderr)?
    {
        return Ok(false);
    }
    if let Err(err) = fs::write(path, content) {
        writeln!(stderr, "\x1b[31merror: Failed to write output file `{}`: {err}\x1b[0m", path.display())
            .map_err(|_| InternalError::WriteFailed)?;
        return Ok(false);
    }
    Ok(true)
}

pub fn build_bytecode_file(
    options: ApicOptions,
    stdout: &mut dyn Write,
    stderr: &mut dyn Write,
) -> Result<bool, InternalError> {
    let Some(mut program) = load_program(&options, stderr)? else {
        return Ok(false);
    };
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
        let output_path = Path::new(options.option(ApicOptionKind::OutputPath).unwrap_or(DEFAULT_OUTPUT_PATH));
        // A release build leaves out the debug information too.
        let with_debug_info = !options.has(ApicOptionKind::NoDebugInfo) && !options.has(ApicOptionKind::Release);
        let bytecode = compress(program.emit(with_debug_info)?);
        if !write_output(output_path, &bytecode, stderr)? {
            return Ok(false);
        }
    }

    show_diagnostics(&program, stderr)?;
    Ok(!has_errors)
}

/// `apic doc [-i <main.apc>] [-o <path.html>]`: writes the documentation of a program, all
/// its files included, into one HTML page. The main file can also be a library, without
/// `specs` nor entrypoints. Code that does not compile is refused; the only warnings are those
/// about the documentation.
pub fn write_documentation(
    options: ApicOptions,
    stdout: &mut dyn Write,
    stderr: &mut dyn Write,
) -> Result<bool, InternalError> {
    let Some(mut program) = load_program(&options, stderr)? else {
        return Ok(false);
    };
    let analysis = program.analyze(false)?;
    if program.error_count() == 0 {
        for module in &mut program.modules {
            module.context.diagnostic_bag.clear();
            check_documentation(module);
            if options.has(ApicOptionKind::WarningsAsErrors) {
                module.context.diagnostic_bag.promote_warnings();
            }
        }
    }
    show_diagnostics(&program, stderr)?;
    if program.error_count() > 0 {
        return Ok(false);
    }

    let documentation = Documentation::of_program(&program, &analysis);
    let path = Path::new(options.option(ApicOptionKind::OutputPath).unwrap_or(cmd::DEFAULT_DOCUMENTATION_PATH));
    if !write_output(path, html::render(&documentation).as_bytes(), stderr)? {
        return Ok(false);
    }
    writeln!(stdout, "\x1b[32mdocumentation of {} file(s) written to `{}`\x1b[0m", documentation.files.len(), path.display())
        .map_err(|_| InternalError::WriteFailed)?;
    Ok(true)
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
    fn code_that_never_runs_is_reported() {
        let warnings = |body: &str| -> Vec<String> {
            let code = format!("const OFF = false\nconst TWO = 2\nentry init {{\n{body}\n}}\nconst _UNUSED = OFF || TWO == 2\n");
            let mut context = Context::init(code);
            let mut root = Parser::init(&mut context).parse();
            let mut analyzer = Analyzer::init(&mut context);
            analyzer.require_program_structure = false;
            analyzer.analyze_root(&mut root).unwrap();
            context.diagnostic_bag.diagnostics.iter().map(|d| d.message.clone()).collect()
        };
        let reported = |body: &str, expected: &[&str]| {
            let found = warnings(body);
            assert!(
                found.len() == expected.len() && found.iter().zip(expected).all(|(f, e)| f.contains(e)),
                "{body}: {found:?}"
            );
        };
        let log = "APICA::LognInfo(1)";
        let random = "const r = APICA::RandomInt(0, 9)";

        for condition in ["false", "OFF", "!true", "TWO > 2", "null", "0", "\"\"", "OFF && APICA::FileExists(\"a\")"] {
            reported(&format!("if ({condition}) {log}"), &["always false: the `if` branch"]);
            reported(&format!("while ({condition}) {log}"), &["always false: the loop"]);
            reported(&format!("for (;{condition};) {log}"), &["always false: the loop"]);
        }
        for condition in ["true", "!OFF", "TWO", "!OFF || APICA::FileExists(\"a\")"] {
            reported(&format!("if ({condition}) {log}"), &[]);
            reported(&format!("if ({condition}) {log}\nelse {log}"), &["always true: the `else` branch"]);
            reported(&format!("while ({condition}) {{ {log}; break }}"), &[]);
        }
        reported(&format!("{random}\nif (r > 2) {log}\nwhile (r > 20) {{ {log}; break }}\nif (r > 2 && OFF) {log}"), &[]);

        // The variable of a `for` is known the first time.
        reported(&format!("for (var i = 3; i < 3; i++) {log}"), &["false from the start"]);
        reported(&format!("for (var i: int! = 0; i > TWO && i < 9; i++) {log}"), &["false from the start"]);
        reported(&format!("for (var i = 0; i < 3; i++) {log}"), &[]);
        reported(&format!("{random}\nfor (var i = r; i < 0; i++) {log}\nfor (var i = 3; i < r; i++) {log}"), &[]);

        reported(&format!("foreach (const i in 3..TWO) {log}"), &["This range is always empty"]);
        reported(&format!("foreach (const i in -2..0) {log}"), &[]);
        for empty in ["[]", "[:]", "\"\""] {
            reported(&format!("foreach (const i in {empty}) {log}"), &["This collection is always empty"]);
        }

        reported("APICA::LognInfo(? OFF : 1 : 2)", &["the first value is never used"]);
        reported("APICA::LognInfo(? TWO : 1 : 2)", &["the second value is never used"]);

        reported(&format!("switch (TWO) {{ case 1: {log}; case 2: {log}; default: {log} }}"), &["always `2`: the other branches"]);
        reported(&format!("switch (TWO) {{ case 1: {log}; default: {log} }}"), &["always `2`: only `default` runs"]);
        reported(&format!("switch (TWO) {{ case 1: {log} }}"), &["always `2`: no branch ever runs"]);
        reported(&format!("switch (TWO) {{ case 1, 2: {log} }}"), &[]);
        reported(&format!("{random}\nswitch (true) {{ case r > 2: {log}; default: {log} }}"), &[]);
        reported(
            &format!("{random}\nswitch (true) {{ case OFF: {log}; case r > 2: {log}; case true: {log}; default: {log} }}"),
            &["This `case` never runs", "`default` never runs"],
        );
        reported(&format!("{random}\nswitch (r) {{ case 1: {log}; default: {log} }}"), &[]);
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

    /// Errors and warnings of a program, `E:` and `W:` before their messages. Those about unused
    /// names are left out.
    fn diagnostics(code: &str) -> Vec<String> {
        let mut context = Context::init(code.to_string());
        let mut root = Parser::init(&mut context).parse();
        let mut analyzer = Analyzer::init(&mut context);
        analyzer.require_program_structure = false;
        analyzer.analyze_root(&mut root).unwrap();
        let name = |severity| if severity == Severity::Error { "E" } else { "W" };
        let messages = context.diagnostic_bag.diagnostics.iter().filter(|d| !d.message.starts_with("Unused"));
        messages.map(|d| format!("{}: {}", name(d.severity), d.message)).collect()
    }

    fn assert_diagnostics(code: &str, expected: &[&str]) {
        let found = diagnostics(code);
        assert!(
            found.len() == expected.len()
                && found.iter().zip(expected).all(|(f, e)| f[..2] == e[..2] && f.contains(e[2..].trim())),
            "{code}\n{found:#?}"
        );
    }

    #[test]
    fn a_function_must_return_on_every_path() {
        let check = |body: &str, expected: &[&str]| {
            assert_diagnostics(&format!("func _f(a: int!): int! {{ {body} }}"), expected);
            assert_diagnostics(&format!("const _f = lambda(a: int!): int! {{ {body} }}"), expected);
        };
        let missing = "E: must return a value of type <int!> but can end without `return`";
        for complete in [
            "return a",
            "if (a > 1) { return 1 } else return 2",
            "if (a > 1) { return 1 }\nreturn 2",
            "while (true) { if (a > 2) return 1\na++ }",
            "for (;true;) { while (a < 3) { a++; break }\n if (a > 5) return 1 }",
            "switch (a) { case 1: return 1\ndefault: throw error(\"A\") }",
            "try { return a } catch (e: error) { throw e }",
            "try { a++ } catch (e: error) { a-- } finally { return a }",
            "{ return a }",
            "if (true) return 1",
        ] {
            check(complete, &[]);
        }
        for incomplete in [
            "a++",
            "if (a > 1) return 1",
            "if (a > 1) { a++ } else return 1",
            "while (a > 1) return 1",
            "while (true) { if (a > 2) break; a++ }",
            "switch (a) { case 1: return 1 }",
            "switch (a) { case 1: return 1\ndefault: a++ }",
            "try { return a } catch (e: error) { a++ }",
            "foreach (const i in 0..a) return 1",
        ] {
            check(incomplete, &[missing]);
        }
        assert_diagnostics("func _f(a: int!): int { if (a > 1) return 1 }\nfunc _g(a: int!) { a++ }", &[]);
        // The body is not complete: the syntax error is enough.
        let broken = diagnostics("func _f(a: int!): int! { + }");
        assert!(!broken.iter().any(|d| d.contains("must return") || d.contains("never runs")), "{broken:?}");
    }

    #[test]
    fn code_after_a_jump_is_reported_and_not_emitted() {
        let dead = "W: This code never runs and is not compiled";
        let log = "APICA::LognInfo(1)";
        let check = |body: &str, expected: &[&str]| {
            assert_diagnostics(&format!("func _f() {{ {body} }}"), expected);
        };
        check(&format!("return; {log}; {log}"), &[dead]);
        check(&format!("throw error(\"A\")\n{log}"), &[dead]);
        check(&format!("while (true) {{ break; {log} }}"), &[dead]);
        check(&format!("while (true) {{ continue; {log} }}"), &[dead]);
        check(&format!("while (true) {{ {log} }}\n{log}"), &[dead]);
        check(&format!("while (true) {{ {log}; break }}\n{log}"), &[]);
        check(&format!("{{ return }}\n{log}"), &[dead]);
        check(&format!("foreach (const i in 0..3) {{ if (i == 1) {{ return }} else continue\n{log} }}\n{log}"), &[dead]);

        let emit = |body: &str| {
            compile(&format!(
                "specs {{ id: \"a\", title: \"a\", version: \"1\" }}\nfunc f() {{\n{body}\n}}\nentry init {{ f() }}\nentry update {{}}\nentry quit {{}}\n"
            ))
        };
        assert_eq!(emit(&format!("{log}; return; {log}; {log}")), emit(&format!("{log}; return")));
        assert_eq!(emit(&format!("while (true) {{ {log}; break; {log} }}")), emit(&format!("while (true) {{ {log}; break }}")));
    }

    #[test]
    fn an_assignment_in_a_condition_is_reported() {
        let found = "W: This condition assigns a value";
        let check = |body: &str, expected: &[&str]| {
            assert_diagnostics(&format!("func next(): int! {{ return 1 }}\nfunc _f(x: int!) {{ {body} }}"), expected);
        };
        check("if (x = 3) next()", &[found]);
        check("while (x = next()) next()", &[found]);
        check("for (;x = next();) next()", &[found]);
        check("if (next() == 1 && !(x = 3)) next()", &[found]);
        check("const _y = ? x = 3 : 1 : 2", &[found]);
        check("if (x == 3) x = 3", &[]);
        check("while ((x = next()) != 2) next()", &[]);
    }

    #[test]
    fn an_expression_whose_value_is_lost_is_reported() {
        let inert = "W: This expression has no effect and is not compiled";
        let unused = "W: The result of this expression is not used";
        let check = |statement: &str, expected: &[&str]| {
            assert_diagnostics(
                &format!("func f(): int! {{ return 1 }}\nfunc _f(x: int!, s: string!, m: int, l: list<int!>!) {{ {statement} }}"),
                expected,
            );
        };
        for statement in ["x == 3", "x", "x + 1", "x < 3", "3", "s.toUpper()", "s.length", "f", "[1, x]", "!x", "APICA::PI", "x == 3 && x > 1", "x / 2"] {
            check(statement, &[inert]);
            check(&format!("if (x > 1) {statement}"), &[inert]);
        }
        // Computing them can throw, or calls a function.
        for statement in ["x / x", "m + 1", "l[0]", "f() + 1", "[f()]", "x as string!", "l.contains(f())"] {
            check(statement, &[unused]);
        }
        for statement in [
            "f()", "x++", "--x", "x = 3", "x += 1", "l[0] = 3", "l.push(1)", "l.pop()", "APICA::LognInfo(1)",
            "x > 1 && f() == 2", "x > 1 && l.isEmpty() || f()", "? x > 1 : f() : 0", "m ?? f()", "l.map(lambda(v: int!): int! { return v })",
        ] {
            let found = diagnostics(&format!("func f(): int! {{ return 1 }}\nfunc _f(x: int!, m: int, l: list<int!>!) {{ {statement} }}"));
            let is_comparison_lost = statement == "x > 1 && f() == 2";
            assert_eq!(found.iter().any(|d| d.contains("not used")), is_comparison_lost, "{statement}: {found:?}");
        }
        // Only the error is reported.
        check("unknown", &["E: Undefined identifier `unknown`"]);

        let emit = |body: &str| {
            compile(&format!(
                "specs {{ id: \"a\", title: \"a\", version: \"1\" }}\nentry init {{\nvar x: int! = APICA::RandomInt(0, 9)\nx++\n{body}\n}}\nentry update {{}}\nentry quit {{}}\n"
            ))
        };
        assert_eq!(emit("x == 3; x + 1; [x, 2]; \"a\".toUpper()"), emit(""));
        assert_ne!(emit("x / x"), emit(""));
    }

    #[test]
    fn an_operation_that_always_fails_is_an_error() {
        let check = |body: &str, expected: &[&str]| {
            assert_diagnostics(
                &format!("const ZERO: int! = 0\nconst LIST = [1, 2]\nconst DICT = [\"a\": 1]\nfunc change(l: reference<list<uint!>!>!) {{ (*l).push(1) }}\nfunc _f(x: int!, s: string!) {{ {body} }}\nconst _USED = ZERO + LIST[0] + DICT[\"a\"]\nfunc _g() {{ var l = [1]; change(&l) }}"),
                expected,
            );
        };
        for body in ["const _y = x / 0", "const _y = x % ZERO", "x /= 0", "x %= ZERO", "const _y = 1.5 * x / 0.0"] {
            check(body, &["E: always fails: division by zero"]);
        }
        check("const _y = x << -1", &["E: the right operand of a shift cannot be negative"]);
        check("x >>= -2", &["E: the right operand of a shift cannot be negative"]);
        check("const _y = x + null", &["E: one of its operands is null"]);
        check("const _y = LIST[2]", &["E: Index 2 is always out of bounds: the collection has 2 elements"]);
        check("const _y = LIST[-3]", &["E: Index -3 is always out of bounds"]);
        check("const _y = [x][1]", &["E: the collection has 1 element"]);
        check("const _y = \"été\"[3]", &["E: the collection has 3 characters"]);
        check("const _y = DICT[\"b\"]", &["E: The key `b` is never in this dict"]);

        check("const _y = x / 2 + x % -1 + LIST[1] + LIST[-2] + DICT[\"a\"] + x << 0", &[]);
        check("const _y = \"été\"[2]", &[]);
        check("var l = [1]\nl.push(2)\nconst _y = l[1]", &[]);
        check("const list = [1, 2, 3]\nconst _y = list[2]", &[]);
        check("const l = [1]\nchange(&l)\nconst _y = l[1]", &["E: Index 1 is always out of bounds", "E: `change` can modify its parameter `l`"]);
        // Code that never runs does not fail.
        check("if (ZERO != 0) x = x / ZERO", &["W: always false"]);
        check("if (ZERO == 0) { x = 1 } else x = 5 / ZERO", &["W: always true"]);
        check("const _y = ZERO != 0 && x / ZERO > 1", &[]);
        check("x = ? ZERO != 0 : x / ZERO : 0", &["W: always false"]);
    }

    #[test]
    fn a_constant_cannot_be_modified_through_a_reference() {
        let check = |body: &str, expected: &[&str]| {
            let decls = "const LIST = [1, 2]\n\
                func read(l: reference<list<uint!>!>!): uint! { return (*l).length }\n\
                func grow(l: reference<list<uint!>!>!) { (*l).push(1) }\n\
                func give(_a: int!, l: reference<list<uint!>!>!) { grow(l) }\n\
                func keep(l: reference<list<uint!>!>!): reference<list<uint!>!>! { return l }\n\
                func each(l: reference<list<uint!>!>!) { foreach (const v in l) *v = 1 }\n\
                func element(v: reference<uint!>!) { (*v)++ }\n\
                struct Box { public var x: int!\npublic constructor() { this.x = 1 }\npublic func set(b: reference<struct<Box>!>!) { b.move() }\nprivate func move() { this.x = 2 } }\n";
            assert_diagnostics(&format!("{decls}func _f() {{ {body} }}"), expected);
        };
        check("read(&LIST)", &[]);
        check("APICA::LognInfo(read(&LIST), *&LIST)", &[]);
        check("var l = [1]\ngrow(&l); give(1, &l); each(&l); element(&l[0])", &[]);
        check("grow(&LIST)", &["E: `grow` can modify its parameter `l`: it cannot be given a reference to the constant `LIST`"]);
        check("give(1, &LIST)", &["E: `give` can modify its parameter `l`"]);
        check("keep(&LIST)", &["E: `keep` can modify its parameter `l`"]);
        check("each(&LIST)", &["E: `each` can modify its parameter `l`"]);
        check("element(&LIST[0])", &["E: `element` can modify its parameter `v`"]);
        check("const b = Box()\nvar c = Box()\nc.set(&b)", &["E: can modify its parameter `b`"]);
        check("const r = &LIST\nAPICA::LognInfo(*r)", &["E: The reference to the constant `LIST` could be used to modify it"]);
        check("const f = grow\nf(&LIST)", &["E: The reference to the constant `LIST` could be used to modify it"]);
    }

    #[test]
    fn an_endless_recursion_is_an_error() {
        let check = |body: &str, is_endless: bool| {
            let code = format!("func next(): int! {{ return 1 }}\nfunc f(a: int!): int! {{ {body} }}\nfunc _g() {{ f(1) }}");
            let expected: &[&str] = if is_endless { &["E: `f` calls itself whatever happens: it never ends"] } else { &[] };
            assert_diagnostics(&code, expected);
        };
        for endless in [
            "return f(a - 1)",
            "if (a > 1) { return f(1) }\nreturn f(2)",
            "const x = f(a)\nreturn x",
            "while (f(a) > 1) { return 1 }\nreturn 2",
            "switch (a) { case 1: return f(1); default: return f(2) }",
            "return a + f(a) * 2",
        ] {
            check(endless, true);
        }
        for finite in [
            "if (a > 1) { return f(a - 1) }\nreturn 2",
            "return ? a > 1 : f(a - 1) : 0",
            "if (a > 1 && f(a - 1) > 2) { return 1 }\nreturn 2",
            "if (a < 0) { throw error(\"A\") }\nreturn f(a - 1)",
            "foreach (const i in 0..a) { f(i) }\nreturn 1",
            "while (a > 1) { a = f(a - 1) }\nreturn 1",
            "try { return f(a) } catch (_e: error) { return 1 }",
            "const g = lambda(x: int!): int! { return f(x) }\nreturn g(a) - 1",
        ] {
            check(finite, false);
        }
    }

    #[test]
    fn unused_parameters_and_private_members_are_reported() {
        let unused = |code: &str| -> Vec<String> {
            let mut context = Context::init(code.to_string());
            let mut root = Parser::init(&mut context).parse();
            let mut analyzer = Analyzer::init(&mut context);
            analyzer.require_program_structure = false;
            analyzer.analyze_root(&mut root).unwrap();
            assert!(context.diagnostic_bag.diagnostics.iter().all(|d| d.severity != Severity::Error), "{code}");
            context.diagnostic_bag.diagnostics.iter().map(|d| d.message.clone()).collect()
        };
        assert_eq!(unused("func _f(a: int!, _b: int!, c: int! = 2): int! { return c }"), ["Unused parameter `a`"]);
        // Something else decides the parameters of a function used as a value.
        assert_eq!(unused("func f(a: int!): int! { return 1 }\nconst _g = f"), Vec::<String>::new());
        // A lambda says with `_` that its signature imposes a parameter it does not need.
        assert_eq!(
            unused("const _g = lambda(a: int!): int! { return 1 }"),
            ["Unused parameter `a` of this lambda: start its name with `_` if the signature requires it"]
        );
        assert_eq!(unused("const _g = lambda(_a: int!): int! { return 1 }"), Vec::<String>::new());
        let structure = |members: &str| {
            unused(&format!("struct S {{\n{members}\npublic constructor(a: int!) {{ this.x = a }}\n}}\nconst _S = S(1)"))
        };
        assert_eq!(
            structure("private var x: int!\nprivate var y: int! = 2\nprivate var _z: int! = 2\nprivate func m() {}\npublic func n() {}"),
            ["Unused private attribute `y` of `S`", "Unused private method `m` of `S`"]
        );
        assert_eq!(
            structure("private var x: int!\nprivate var y: int! = 2\nprivate func m(): int! { return this.y }\npublic func n(): int! { return this.m() }"),
            Vec::<String>::new()
        );
    }

    #[test]
    fn suspicious_comparisons_are_reported() {
        let check = |condition: &str, expected: &[&str]| {
            assert_diagnostics(
                &format!("func f(): int! {{ return 1 }}\nfunc _f(x: int!, u: uint!, n: int, d: float!, s: string!, a: any) {{ const _c = {condition}\nconst _v = f() + x + u + d + (n ?? 0)\nAPICA::LognInfo(s, a) }}"),
                expected,
            );
        };
        let compares = |condition: &str, result: &str| check(condition, &[&format!("W: This comparison is always {result}")]);
        compares("x == x", "true: it compares a value with itself");
        compares("s.length < s.length", "false: it compares a value with itself");
        compares("u >= 0", "true: a `uint` is never negative");
        compares("0 > u", "false: a `uint` is never negative");
        compares("x == null", "false: a value of type <int!> is never null");
        compares("null != s", "true: a value of type <string!> is never null");
        check("x > 1 && x > 1", &["W: Both operands are the same"]);
        check("x > 5 && x < 2", &["W: This condition is always false: its comparisons exclude each other"]);
        check("x == 1 && x == 2", &["W: This condition is always false"]);
        check("x != 1 || x != 2", &["W: This condition is always true: its comparisons cover every value"]);
        check("x > 2 || 5 > x", &["W: This condition is always true"]);
        check("d * 3 == 0.3", &["W: `==` is not reliable on a computed float"]);
        check("0.3 != d + x", &["W: `!=` is not reliable on a computed float"]);
        for fine in [
            "n == null", "a == null", "u > 0", "u == 0", "x >= 0", "d == d", "f() == f()", "x > 2 && x < 5", "x < 2 || x > 5",
            "x >= 2 && x <= 2", "x != 1 && x != 2", "x == 1 || x == 2", "d == 0.5", "d * 2 == 5.0", "d / 8 == 5.0",
            "d % 1.0 == 0.0", "x > 1 && u < 1", "d > 1.0 && d < 1.5", "x > 4 && x < 6",
        ] {
            check(fine, &[]);
        }
    }

    #[test]
    fn suspicious_branches_and_assignments_are_reported() {
        let check = |body: &str, expected: &[&str]| {
            assert_diagnostics(&format!("func f(): int! {{ return 1 }}\nfunc _f(x: int!, y: int!) {{ var l = [x, y]\n{body}\nl.clear() }}"), expected);
        };
        check("if (x > 1) { f() } else { f() }", &["W: Both branches of this `if` do the same thing"]);
        check("if (x > 1) { x = 1 } else { x = 2 }", &[]);
        check("if (x > 1) { f() } else if (y > 1) { x++ } else if (x > 1) { y++ }", &["W: already tested by a previous `if`"]);
        check("if (f() > 1) { f() } else if (f() > 1) { x++ }", &[]);
        check("if (x > 1) { f() } else if ((x = f()) > 2) { x++ } else if (x > 1) { y++ }", &[]);
        check("if (x > 1) {}", &["W: This `if` has an empty body and is not compiled"]);
        check("if (f() > 1) {}", &["W: This `if` has an empty body"]);
        check("if (x > 1) {} else f()", &[]);
        check("x = x", &["W: This assignment gives a variable its own value and is not compiled"]);
        check("l[0] = l[0]", &["W: This assignment gives a variable its own value"]);
        check("x = y; l[0] = l[1]", &[]);
        check("try { f() } catch (e: error) {}", &["W: This `catch` hides the error"]);
        check("try { f() } catch (_e: error) {}", &[]);

        let emit = |body: &str| {
            compile(&format!(
                "specs {{ id: \"a\", title: \"a\", version: \"1\" }}\nentry init {{\nvar x: int! = APICA::RandomInt(0, 9)\nx++\n{body}\n}}\nentry update {{}}\nentry quit {{}}\n"
            ))
        };
        assert_eq!(emit("x = x; if (x > 2) {}"), emit(""));
        assert_ne!(emit("if (x++ > 2) {}"), emit(""));
    }

    #[test]
    fn a_loop_whose_condition_cannot_change_is_reported() {
        let check = |body: &str, expected: &[&str]| {
            assert_diagnostics(
                &format!("var count: int! = 0\nfunc f(): int! {{ count++; return 1 }}\nfunc add(r: reference<int!>!) {{ (*r)++ }}\nfunc _f(x: int!, y: int!, l: list<int!>!) {{ {body}\nl.clear(); x = y }}"),
                expected,
            );
        };
        let frozen = |names: &str| format!("W: This loop never ends once it starts: nothing in it changes {names}");
        check("while (x > 100) { f() }", &[&frozen("`x`")]);
        check("while (x > y) { f() }", &[&frozen("`x` or `y`")]);
        check("for (var i = 0; i < 3; x++) f()", &[&frozen("`i`"), "W: is never mutated"]);
        check("while (l.isEmpty()) f()", &[&frozen("`l`")]);
        for fine in [
            "while (x > 100) x--",
            "while (x > 100) { if (f() > 2) break }",
            "while (x > 100) { throw error(\"A\") }",
            "while (x > 100) { if (f() > 2) return }",
            "while (x > y) y++",
            "while (count < 3) f()",
            "while (f() > 2) f()",
            "while (l.length() < 3) l.push(1)",
            "while (l[0] < 3) l[0]++",
            "while (x < 100) add(&x)",
            "const r = &x\nwhile (x < 100) (*r)++",
            "while (!APICA::IsKeyPressed(APICA::Key.A)) f()",
            "while (x++ < 100) f()",
        ] {
            check(fine, &[]);
        }
    }

    #[test]
    fn integer_overflows_between_constants_are_reported() {
        let overflow = "W: This operation overflows its integer type";
        assert_diagnostics("const _A = 2 - 3", &[overflow]);
        assert_diagnostics("const _A = 18446744073709551615 * 2", &[overflow]);
        assert_diagnostics("const _A = -9223372036854775807 - 5", &[overflow]);
        assert_diagnostics("const _A = 3 - 2 + 4 * 5", &[]);
        assert_diagnostics("const _A = -2 - 3", &[]);
    }

    fn program(functions: &str, body: &str) -> Vec<u8> {
        compile(&format!(
            "specs {{ id: \"a\", title: \"a\", version: \"1\" }}\n{functions}\nentry init {{\n{body}\n}}\nentry update {{}}\nentry quit {{}}\n"
        ))
    }

    #[test]
    fn static_members_are_checked() {
        let check = |members: &str, body: &str, expected: &[&str]| {
            assert_diagnostics(
                &format!(
                    "struct S {{\n{members}\npublic static const MAX: int! = 3\npublic static var _count: int! = 0\nprivate static func secret(): int! {{ return 1 }}\npublic static func twice(x: int!): int! {{ return x * S.secret() }}\npublic var life: int! = S.MAX\npublic constructor() {{}}\npublic func go() {{ this.life++ }}\n}}\nfunc _f(s: struct<S>!) {{\n{body}\n}}"
                ),
                expected,
            );
        };
        check("", "S._count++; S._count = S.MAX + S.twice(2); const f = S.twice; APICA::LognInfo(f(1), &S._count)", &[]);
        check("public static func make(): struct<S>! { return S() }", "S.make().go()", &["E: modifies its instance"]);
        check("", "S.MAX = 4", &["E: Cannot assign to constant `S.MAX`"]);
        check("", "S.twice = 4", &["E: `S.twice` is a function"]);
        check("", "S.twice(\"a\")", &["E: Argument for `x` in `S.twice` expects <int!>"]);
        check("", "APICA::LognInfo(S.secret())", &["E: The static method `secret` of `S` is private"]);
        check("", "APICA::LognInfo(S.MIX)", &["E: `S` has no static member `MIX`, did you mean `MAX`?"]);
        check("", "APICA::LognInfo(S.life)", &["E: `life` belongs to the instances of `S`"]);
        check("", "S.go()", &["E: `go` belongs to the instances of `S`"]);
        check("", "APICA::LognInfo(S?.MAX)", &["E: write `S.MAX`"]);
        check("", "APICA::LognInfo(s.MAX)", &["E: `MAX` is static: write `S.MAX`"]);
        check("", "s.twice(1)", &["E: `twice` is static: call it with `S.twice(…)`"]);
        check("public static func bad(): int! { return this.life }", "", &["E: `this` does not exist here", "E: Unknown member property `life`"]);
        check("public static func _count() {}", "", &["E: `S` already has a member named `_count`"]);
        check("public static var life: int! = 0", "", &["E: `S` already has a member named `life`"]);
        check("public static constructor(_x: int!) {}", "", &["E: it cannot be `static`"]);
        check("static const X: int! = 0", "", &["E: must be declared `public` or `private`"]);
        check("public static var total: int! = 0", "APICA::LognInfo(S.total)", &["W: Static attribute `S.total` is never mutated"]);
        check("", "while (S._count < 3) { APICA::LognInfo(1) }", &["W: nothing in it changes `S._count`"]);
        let members = "struct S { private static const A: int! = 0; private static func b() {}; private static const _C: int! = 0; public static const D: int! = 0; public constructor() {} }";
        let unused: Vec<_> = analyzer_warnings(members);
        assert_eq!(unused, ["Unused private static attribute `A` of `S`", "Unused private static method `b` of `S`"]);
    }

    fn analyzer_warnings(code: &str) -> Vec<String> {
        let mut context = Context::init(code.to_string());
        let mut root = Parser::init(&mut context).parse();
        let mut analyzer = Analyzer::init(&mut context);
        analyzer.require_program_structure = false;
        analyzer.analyze_root(&mut root).unwrap();
        context.diagnostic_bag.diagnostics.iter().map(|d| d.message.clone()).collect()
    }

    #[test]
    fn do_while_is_checked() {
        let check = |body: &str, expected: &[&str]| {
            assert_diagnostics(&format!("func _f(x: int!): int! {{\n{body}\n}}"), expected);
        };
        check("do { x++ } while (x < 3)\nreturn x", &[]);
        // The body always runs.
        check("do { return x } while (x++ < 3)", &["W: never"]);
        check("do { x++ } while (false)\nreturn x", &["W: runs only once"]);
        check("do { x++ }\nreturn x", &["E: Expected 'while' after the body of 'do'", "E: Statements must be separated"]);
        check("do { APICA::QuitApp() } while (x < 3)\nreturn x", &["W: nothing in it changes `x`"]);
        assert!(!diagnostics("func _f(): int! { do { APICA::QuitApp() } while (APICA::RandomInt(0, 3) < 1) }").is_empty());
    }

    #[test]
    fn unknown_names_are_suggested() {
        let check = |code: &str, hint: &str| {
            let found = diagnostics(code);
            assert!(found.iter().any(|message| message.ends_with(hint)), "{code}\n{found:#?}");
        };
        check("func _f() { APICA::LognInfo(APICA::IsKeyPresed(APICA::Key.A)) }", ", did you mean `IsKeyPressed`?");
        check("func _f() { APICA::LognInfo(APICA::IsKeyPressed(APICA::Key.Spcae)) }", ", did you mean `Space`?");
        check("func _f() { IsKeyPressed(APICA::Key.A) }", ", did you mean `APICA::IsKeyPressed`?");
        check("func _f(count: int!) { APICA::LognInfo(coutn) }", ", did you mean `count`?");
        check("func compute() {}\nfunc _f() { compte() }", ", did you mean `compute`?");
        check("func _f(_x: strng) {}", ", did you mean `string`?");
        check("struct Enemy { public constructor() {} }\nfunc _f(_x: struct<Enmy>) {}", ", did you mean `Enemy`?");
        check("struct Enemy { public var life: int! = 0; public constructor() {} }\nfunc _f(x: struct<Enemy>!) { x.lif = 2 }", ", did you mean `life`?");
        // Nothing looks like it.
        assert!(diagnostics("func _f() { zzzzzz() }").iter().all(|message| !message.contains("did you mean")));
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
    fn a_repeated_key_is_reported() {
        let check = |dict: &str, expected: &[&str]| {
            assert_diagnostics(&format!("func f(): uint! {{ return 1 }}\nfunc _f() {{ const _d = {dict}; f() }}"), expected);
        };
        check("[\"a\": 1, \"b\": 2]", &[]);
        check("[\"a\": 1, \"a\": 2]", &["W: The key `a` is repeated: this value is replaced by a later one and is not compiled"]);
        check("[1: 1, 2: 1, 1: f(), 1: 2]", &["W: later one and is not compiled", "W: is replaced by a later one"]);

        let emit = |dict: &str| {
            compile(&format!(
                "specs {{ id: \"a\", title: \"a\", version: \"1\" }}\nentry init {{\nAPICA::LognInfo({dict})\n}}\nentry update {{}}\nentry quit {{}}\n"
            ))
        };
        assert_eq!(emit("[\"a\": 1, \"b\": 3, \"a\": 2]"), emit("[\"b\": 3, \"a\": 2]"));
    }

    #[test]
    fn a_switch_on_an_enumeration_handles_every_member() {
        let check = |body: &str, expected: &[&str]| {
            assert_diagnostics(
                &format!("enum Color {{ Red, Green, Blue }}\nfunc _f(c: enum<Color>!, n: enum<Color>): int! {{ {body} }}"),
                expected,
            );
        };
        check("switch (c) { case Color.Red: return 1; case Color.Green, Color.Blue: return 2 }", &[]);
        check("switch (c) { case Color.Red: return 1; default: return 2 }", &[]);
        check("switch (n) { case Color.Red, null: return 1; case Color.Green, Color.Blue: return 2 }", &[]);
        check("switch (c) { case Color.Red: return 1 }", &["E: This `switch` on <enum<Color>!> has no `default`: `Green` and `Blue` are not handled"]);
        check("switch (n) { case Color.Red, Color.Green, Color.Blue: return 1 }", &["E: `null` is not handled"]);
        assert_diagnostics(
            "func _f(k: enum<APICA::Key>!) { switch (k) { case APICA::Key.A: return } }",
            &["E: `B`, `C`, `D`, `E`, `F` and 57 others are not handled"],
        );
        assert_diagnostics(
            "enum Kind { A, B }\nstruct _S { public var hp: int!\npublic constructor(k: enum<Kind>!) { switch (k) { case Kind.A: this.hp = 1; case Kind.B: this.hp = 2 } } }",
            &[],
        );

        // The last case needs no comparison.
        let emit = |last: &str| {
            compile(&format!(
                "specs {{ id: \"a\", title: \"a\", version: \"1\" }}\nenum Kind {{ A, B }}\nvar kind: enum<Kind>! = Kind.A\nentry init {{\nkind = Kind.B\nswitch (kind) {{ case Kind.A: APICA::LognInfo(1); {last}: APICA::LognInfo(2) }}\n}}\nentry update {{}}\nentry quit {{}}\n"
            ))
        };
        assert_eq!(emit("case Kind.B"), emit("default"));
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
        err("foreach (const x in 12) {}", "Cannot iterate over <uint!>: expected a list, a dict, a set or a string");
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
        err("var n: int = ?(APICA::RandomInt(0, 1) > 0) : 3 : null\nforeach (const i in 0..n) {}", "The bounds of a range must be <int!> or <uint!>, got <int>");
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
        // The checker is the first function: right after the version and the table of two
        // texts, a `Jump`.
        assert_eq!(&bytecode[8..11], &[A::TextTable as u8, 2, 0]);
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
    fn enumeration_members_have_distinct_values() {
        let errors = analyzer_errors("enum A { X, Y, Z = 1 }\nenum B { P = 3, Q = 2, R }\nentry init {}");
        assert!(errors.iter().any(|e| e.contains("`A.Z` has the value 1, like `A.Y`")), "{errors:?}");
        assert!(errors.iter().any(|e| e.contains("`B.R` has the value 3, like `B.P`")), "{errors:?}");
    }

    #[test]
    fn jumps_cannot_leave_a_finally_block() {
        let errors = |body: &str| analyzer_errors(&format!("entry init {{ while (true) {{ try {{ APICA::LognInfo(1) }} catch (e: error) {{ throw e }} finally {{ {body} }} }} }}"));
        assert!(errors("break").iter().any(|e| e.contains("`break` cannot leave a `finally` block")));
        assert!(errors("if (true) { continue }").iter().any(|e| e.contains("`continue` cannot leave a `finally` block")));
        assert!(!errors("while (true) { break }").iter().any(|e| e.contains("cannot leave")));
        assert!(!errors("foreach (const i in 0..3) { if (i == 1) continue }").iter().any(|e| e.contains("cannot leave")));
    }

    /// Whether one of the warnings of `code` contains `part`.
    fn warns(code: &str, part: &str) -> bool {
        analyzer_warnings(code).iter().any(|w| w.contains(part))
    }

    #[test]
    fn work_repeated_on_every_frame_is_reported() {
        let update = |body: &str| format!("entry update {{ {body} }}");
        assert!(warns(&update("const _f = APICA::LoadFont(\"a.png\")"), "`APICA::LoadFont` runs on every frame here"));
        assert!(warns(&update("const _t = APICA::Every(1.0, lambda() {})"), "`APICA::Every` creates a new timer on every frame"));
        assert!(!warns(&update("if (APICA::IsKeyPressed(APICA::Key.A)) { const _f = APICA::LoadFont(\"a.png\") }"), "every frame"));
        assert!(!warns("entry init { const _f = APICA::LoadFont(\"a.png\") }", "every frame"));
    }

    #[test]
    fn empty_loops_are_reported() {
        assert!(warns("func _f() { while (true) {} }", "This loop does nothing and never ends: its body is empty"));
        assert!(warns("func _f(x: int!) { while (x > 0) {} }", "The body of this loop is empty"));
        assert!(warns("func _f() { foreach (const _i in 0..3) {} }", "The body of this loop is empty"));
        assert!(!warns("func _f(x: int!) { var y = x\nwhile (y > 0) { y-- } }", "is empty"));
    }

    #[test]
    fn needless_code_is_reported() {
        assert!(warns("func _f(i: int!): int! { return i as int! }", "This cast changes nothing: the value is already <int!>"));
        assert!(!warns("func _f(i: int): int! { return i as int! }", "changes nothing"));
        assert!(warns("func _f(a: int!, b: int!): bool! { return !(a == b) }", "`!(a == b)` is simpler as `a != b`"));
        assert!(warns("func _f(a: int!): bool! { if (a > 1) return true else return false }", "This `if` returns its condition"));
        assert!(warns("func _f(a: int!): bool! { if (a > 1) { return false } else { return true } }", "returns the opposite of its condition"));
        assert!(warns("func _f(a: int!): bool! { return ? a > 1 : true : false }", "This ternary gives its condition"));
        assert!(warns("func _f(a: int!): int! { if (a > 1) { return 1 } else { APICA::LognInfo(a) }\nreturn 2 }", "This `else` is not needed"));
        assert!(!warns("func _f(a: int!): int! { if (a > 1) { APICA::LognInfo(a) } else { return 1 }\nreturn 2 }", "else"));
        assert!(warns("func _f(s: string!): uint! { return s?.length }", "`?.` is not needed: the value of type <string!> is never null"));
        assert!(!warns("func _f(s: string): uint { return s?.length }", "is not needed"));
    }

    #[test]
    fn unused_names_are_reported() {
        assert!(warns("func _f(): function<int!, int!>! { return lambda(a: int!): int! { return 1 } }", "Unused parameter `a` of this lambda"));
        assert!(!warns("func _f(): function<int!, int!>! { return lambda(_a: int!): int! { return 1 } }", "Unused parameter"));
        let members = analyzer_warnings("enum E { A, B, _C }\nfunc _f(): enum<E>! { return E.A }");
        assert_eq!(members.iter().filter(|w| w.contains("of enumeration `E`")).collect::<Vec<_>>(), ["Unused member `B` of enumeration `E`"]);
        assert!(!warns("export enum E { A, B }\nfunc _f(): enum<E>! { return E.A }", "Unused member"));
    }

    #[test]
    fn a_default_that_never_runs_is_reported() {
        let switch = |cases: &str| format!("enum E {{ A, B }}\nfunc _f(e: enum<E>!) {{ switch (e) {{ {cases} }} }}");
        assert!(warns(&switch("case E.A: APICA::LognInfo(1)\ncase E.B: APICA::LognInfo(2)\ndefault: APICA::LognInfo(3)"), "This `default` never runs"));
        assert!(!warns(&switch("case E.A: APICA::LognInfo(1)\ndefault: APICA::LognInfo(3)"), "never runs"));
    }

    #[test]
    fn names_follow_the_conventions() {
        let names = |code: &str| analyzer_warnings(code).into_iter().filter(|w| w.contains("is the name of")).collect::<Vec<_>>();
        assert_eq!(
            names("struct point_2d { public var X: int! = 0; public constructor() {} }\nenum color { Red }\nconst max = 3\nfunc do_it(Value: int!): int! { const Local = Value\nreturn Local + max }"),
            [
                "`color` is the name of a type, written in PascalCase: `Color`",
                "`point_2d` is the name of a type, written in PascalCase: `Point2d`",
                "`X` is the name of a variable, written in snake_case: `x`",
                "`do_it` is the name of a function, written in camelCase: `doIt`",
                "`max` is the name of a constant, written in UPPER_CASE: `MAX`",
                "`Value` is the name of a variable, written in snake_case: `value`",
                "`Local` is the name of a variable, written in snake_case: `local`",
            ],
        );
        assert!(names("struct Point { public var x_pos: int! = 0; public constructor() {} }\nconst MAX_LIFE = 3\nfunc _doIt(value: int!): int! { const local_value = value\nconst on_hit = lambda() {}\non_hit()\nreturn local_value + MAX_LIFE }").is_empty());
    }

    #[test]
    fn duplicates_point_to_the_first_declaration() {
        let mut context = Context::init("enum E { A }\nenum E { B }".to_string());
        let mut root = Parser::init(&mut context).parse();
        let mut analyzer = Analyzer::init(&mut context);
        analyzer.require_program_structure = false;
        analyzer.analyze_root(&mut root).unwrap();
        let duplicate = context.diagnostic_bag.diagnostics.iter().find(|d| d.message.contains("already declared")).unwrap();
        assert_eq!(duplicate.related.len(), 1);
        assert!(duplicate.related[0].0.start < duplicate.position.unwrap().start);
        assert!(duplicate.related[0].1.contains("first declared here"));
    }

    #[test]
    fn conditions_and_annotations_are_checked() {
        assert_diagnostics("#if debug\nconst _A = 1\n#else\nconst _A = 2\n#end", &[]);
        assert_diagnostics("#if fast\n#end", &["E: Unknown condition `fast`"]);
        assert_diagnostics("#if debug\nconst _A = 1", &["E: This `#if` has no `#end`"]);
        assert_diagnostics("#end", &["E: This `#end` has no `#if`"]);
        assert_diagnostics("#else", &["E: This `#else` has no `#if`"]);
        assert_diagnostics("#if debug\n#else\n#else\n#end", &["E: already has an `#else`"]);
        assert_diagnostics("#inline\nfunc _f() {}", &["E: Unknown macro `#inline`"]);
        assert_diagnostics("#allow(everything)\nfunc _f() {}", &["E: Unknown warning category `everything`"]);
        assert_diagnostics("func _f() {\n#deprecated\nconst _x = 1\n}", &["E: `#deprecated` must be placed before"]);
        // `@` is not a token anymore.
        assert!(!diagnostics("const _A = @1").is_empty());

        let deprecated = "#deprecated(\"use `g`\")\nfunc f(): int! { return 1 }\nfunc _g(): int! { return f() }";
        assert_diagnostics(deprecated, &["W: `f` is deprecated: use `g`"]);
        assert_diagnostics(&deprecated.replace("func _g", "#allow(deprecated)\nfunc _g"), &[]);
        assert_diagnostics("#deprecated\nstruct S { public constructor() {} }\nconst _S = S()", &["W: `S` is deprecated"]);
        assert_diagnostics("#allow(naming)\nconst lower = 1\nconst _B = lower", &[]);
        assert_diagnostics("const lower = 1\nconst _B = lower", &["W: `lower`"]);

        assert_diagnostics("#todo(\"name it\")\nfunc _f() {\n#todo\n}", &["W: Something is still to do: name it", "W: Something is still to do"]);
        assert_diagnostics("#allow(all)\nfunc _f() { #todo }", &["W: Something is still to do"]);
        assert_diagnostics("#todo(3)", &["E: `#todo(…)` takes a text", "W: Something is still to do"]);
        let mut context = Context::init("#todo(\"later\")\nconst _A = 1".to_string());
        context.release = true;
        let _ = Parser::init(&mut context).parse();
        let errors: Vec<_> = context.diagnostic_bag.diagnostics.iter().filter(|d| d.severity == Severity::Error).collect();
        assert!(errors.len() == 1 && errors[0].message.contains("a `--release` build refuses it: later"));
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

    #[test]
    fn defer_repeat_and_case_ranges_are_checked() {
        let in_function = |body: &str, expected: &[&str]| {
            assert_diagnostics(&format!("func _f(x: int!): int! {{\n{body}\n}}"), expected);
        };
        in_function("defer APICA::LognInfo(x)\nreturn x", &[]);
        in_function("defer { return 1 }\nreturn x", &["E: `return` cannot leave a deferred statement"]);
        in_function("if (x > 0) defer APICA::LognInfo(x)\nreturn x", &["E: `defer` must be placed directly in a block"]);
        in_function("var n = 0\nrepeat (x) n++\nreturn n", &[]);
        in_function("var n = 0\nrepeat (0) n++\nreturn n", &["W: This `repeat` runs 0 times"]);
        in_function("switch (x) { case 0..10: return 1 }\nreturn 0", &[]);
        in_function("switch (x) { case 5..5: return 1 }\nreturn 0", &["W: This range is always empty"]);
        in_function("switch (\"a\") { case \"a\"..\"b\": return 1 }\nreturn 0", &["E: A range in a `case` needs a `switch` on numbers or characters"]);
    }

    #[test]
    fn conditional_members_and_spreads_are_checked() {
        let code = |body: &str| {
            format!("struct S {{ public var life: int! = 1\npublic constructor() {{}}\npublic func hit() {{ this.life-- }} }}\nfunc _f(s: struct<S>) {{\n{body}\n}}")
        };
        assert_diagnostics(&code("s?.hit()\nconst _l: int = s?.life"), &[]);
        assert_diagnostics(&code("s?.life = 2"), &["E: `?.` cannot be assigned"]);
        assert_diagnostics(&code("s?.life++"), &["E: `?.` cannot be changed"]);

        assert_diagnostics("const _A = [1, 2]\nconst _B: list<uint!>! = [..._A, 3]", &[]);
        assert_diagnostics("const _B = [...3]", &["E: `...` spreads a list, not a value of type"]);
    }

    #[test]
    fn spread_arguments_are_checked() {
        let code = |body: &str| format!("func add(a: int!, b: int!): int! {{ return a + b }}\nfunc sum(rest<int!>): int! {{ return rest.length() }}\nfunc _f(l: list<int!>!, s: list<string!>!, n: list<int!>) {{\n{body}\n}}");
        assert_diagnostics(&code("APICA::LogInfo(add(...l), add(1, ...l), sum(1, ...l, ...l), APICA::JoinPath(...s))"), &[]);
        assert_diagnostics(&code("APICA::LogInfo(add(...s))"), &["E: `...` gives elements of type <string!> where `a`"]);
        assert_diagnostics(&code("APICA::LogInfo(add(...l, 2))"), &["E: `...` gives the last arguments", "E: Missing required argument"]);
        assert_diagnostics(&code("APICA::LogInfo(add(...n))"), &["E: `...` needs a list that cannot be null"]);
        assert_diagnostics(&code("APICA::LogInfo(APICA::Max(...l))"), &["E: `...` cannot give the arguments of `APICA::Max`"]);
        assert_diagnostics(&code("l.push(...l)"), &["E: `...` cannot give the arguments of `push`", "E: Argument 1 of `push`"]);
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

    /// Bytecode of a program, and the emitter that wrote it; `release` as with `--release`.
    fn compile_with(code: &str, release: bool) -> (Vec<u8>, usize) {
        let mut context = Context::init(code);
        let mut root = Parser::init(&mut context).parse();
        let mut analyzer = Analyzer::init(&mut context);
        analyzer.release = release;
        analyzer.analyze_root(&mut root).unwrap();
        let mut emitter = Emitter::init();
        emitter.emit_root(&root).unwrap();
        (emitter.buffer, emitter.threaded_jumps)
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
}
