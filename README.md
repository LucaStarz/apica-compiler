# apica-compiler

`apic`, the official compiler for the Apica language. It turns Apica source files
(`.apc`) into Apica bytecode (`.apb`), which the Apica runtime then executes. It also
ships a language server for editor support.

The bytecode format and value semantics come from
[`apica-common`](https://github.com/LucaStarz/apica-common), which the compiler shares
with the runtime.

## Installation

Download the `apic` binary for your platform from the
[latest release](https://github.com/LucaStarz/apica-compiler/releases/latest)
(Linux, Windows and macOS, x64 and ARM64).

Or build it from source:

```sh
cargo build --release
# binary: target/release/apic
```

## Usage

```text
apic <command> [options]

Commands:
  init        Initialize a new Apica workspace
  build       Compile Apica source files into bytecode
  pack        Package a bytecode file and its assets into an Apica Distribuable (.apd)
  lsp         Start the Apica Language Server
  version     Print the compiler version
  help        Print this help message

Options:
  -i <path>   Input main source file path   (default: src/main.apc)
  -o <path>   Output bytecode file path     (default: out.apb)
              pack: output .apd file path   (default: the input with .apd)
  -a <dirs>   pack: asset directories, separated by ';'
  --nodes     Display the generated AST nodes
  --werror    Treat warnings as errors
```

A typical workflow:

```sh
apic init                 # creates src/main.apc and assets/
apic build                # compiles src/main.apc into out.apb
apic build -i game.apc -o build/game.apb --werror
```

`apic build` exits with code `0` on success and `1` if compilation fails.

### Distributing an application

```sh
apic pack -i out.apb -a "assets;fonts" -o dist/MyGame.apd
```

An Apica Distribuable (`.apd`) is a ZIP archive holding the bytecode as `<NAME>.apb`,
`NAME` being the name of the `.apd` file (letters, digits, `_` and `-`), and the asset
directories. A relative directory keeps its path in the archive (`res/images` stays
`res/images`), so the application finds its assets where it found them during
development; any other directory is stored under its own name. The menu installs an
`.apd` into `apps/<NAME>/` with `APICA::LoadNewApicaDistribuable()`.

## A minimal program

Every program needs a `specs` block (with `id`, `title` and `version`) and the three
entrypoints `init`, `update` and `quit`.

```apica
specs {
    id: "com.example.hello",
    title: "Hello",
    version: "1.0.0",
    logger: true
}

func greet(name: string!, times: int! = 1) {
    for (var i: int! = 0; i < times; i++)
        APICA::LognInfo("Hello, ", name)
}

entry init {
    greet("Apica", 3)
}

entry update {
    APICA::QuitApp()
}

entry quit {}
```

The language supports typed and non-nullable (`!`) variables and constants, globals,
functions with default parameters, lists and dictionaries, references (`&` / `*`),
`if` / `else`, `while`, `for`, `break` / `continue`, `try` / `catch` / `finally`,
`throw` with `error(name, details)`, ternaries (`? cond : a : b`), `typeof<…>`,
casts (`x as float`), formatted strings (`$"Hello {name}!"`), function values and
lambdas, enumerations (see below). Builtin functions
live in the `APICA::` package (logging, window, keyboard, sprites, fonts, shaders,
time…).

```apica
func check_age(age: int!): int! {
    if (age < 0) throw error("AgeError", $"{age} is not a valid age")
    return age
}

entry init {
    try {
        APICA::LognInfo(check_age(-3))
    } catch (e: AgeError) {
        APICA::LognWarning(e.details())
    }
}
```

### Functions as values

`function<return, param…>` is the type of a function: the first type is the return type
(`null` when it returns nothing), then come the parameter types. Named functions and
lambdas are values like any other:

```apica
func square(x: int!): int! { return x * x }

func apply(f: function<int!, int!>!, x: int!): int! {
    return f(x)
}

entry init {
    const f2 = square                                    // function<int!, int!>!
    const log: function<null, uint> = lambda(a: uint) { APICA::LognInfo(a) }
    const all: function<any, any> = lambda(args<bool>): bool {
        for (var i: uint! = 0; i < args.length(); i++) if (!args[i]) return false
        return true
    }

    log(apply(f2, 4))
    APICA::LognInfo(all([true, false]))                  // variadic: a list<bool>!
}
```

A lambda does not capture anything: its body sees its parameters, the globals and the
functions, but not the locals of the code around it. Calls through a function value take
every argument, by position.

### Enumerations

An enumeration names `uint` constants. Its members are numbered from 0, or from the
value given to the previous member, and only exist at compile time: `Color.Red` compiles
to the literal `35`.

```apica
enum Color { Blue, Red = 0x23, Green }       // 0, 35, 36

func parse_color(raw: uint!): enum<Color>! {
    return raw as enum<Color>                  // checked at runtime
}

entry init {
    const c: enum<Color> = Color.Red
    const c2 = 0x24 as enum<Color>             // checked at compile time
    try {
        APICA::LognInfo(parse_color(5))
    } catch (e: CastError) {
        APICA::LognWarning(e.details())          // No member of enum<Color> has the value 5
    }
    if (APICA::IsKeyPressed(APICA::Key.Space)) APICA::LognInfo(c, c2)
}
```

An `enum<Color>` only accepts values of `Color` (use `as` to convert a number); a
`Color` value is a plain `uint` everywhere else. Keyboard keys are the builtin
enumeration `APICA::Key`.

### Imports

A file uses the exports of other files by importing them. Paths are relative to the
project root (where `apic` runs), and only items marked `export` are visible:

```apica
// src/maths/utils.apc: no `specs` nor entrypoints in an imported file
import (
    export "src/maths/constants.apc" as Constants,   // re-exported
)

export const TWO: int! = 2
export func double(x: int!): int! { return helper(x) }
func helper(x: int!): int! { return x * TWO }        // private to this file
```

```apica
// src/main.apc
import (
    "src/maths/utils.apc" as MathUtils,
)

const c = MathUtils::double(12)
const pi = MathUtils::Constants::PI
```

Variables, constants, functions, enumerations and import entries can be exported. Each
file has its own names, the imported files are initialized before the code using them,
and the whole program compiles to a single `.apb`.

## Pipeline

| Stage    | File                   | Role                                                                 |
| -------- | ---------------------- | -------------------------------------------------------------------- |
| Lexer    | `src/core/lexer.rs`    | Turns source text into tokens (UTF-8 aware)                          |
| Parser   | `src/core/parser.rs`   | Builds the AST (`src/nodes/`) and reports syntax errors              |
| Program  | `src/core/program.rs`  | Loads the imported files, dependencies first                         |
| Analyzer | `src/core/analyzer.rs` | Scopes, types, mandatory blocks, unused symbols, constant folding    |
| Emitter  | `src/core/emitter.rs`  | Writes the `.apb` bytecode                                           |
| LSP      | `src/core/lsp/`        | Diagnostics, hover, completion and semantic tokens over stdio        |

## Language server

`apic lsp` starts a JSON-RPC language server on stdin/stdout for `.apc` files:

- diagnostics, with unused symbols marked as unnecessary;
- hover with types, signatures and the `//` comments written above a declaration;
- context-aware completion (`APICA::` builtins, `.` methods, types after `:` / `<` /
  `as`, `specs` fields, keyword snippets, symbols visible at the cursor);
- signature help while typing call arguments;
- go to definition, find references, document highlights and rename;
- document outline (specs, functions, entrypoints, globals);
- semantic highlighting that tells parameters, constants, variables and builtins apart.

Symbols are resolved by scope, so two variables with the same name in different
functions are never mixed up.

## Development

```sh
cargo test
```

`tests/compile_scripts.rs` compiles every `tests/apc/**/*.apc` file with `--werror`:
each one must compile without errors or warnings. Files imported by these tests live
in `tests/modules/`.

Every push to `main` runs the tests. When the version in `Cargo.toml` changes, it also
builds `apic` for every platform and publishes a release tagged `vX.Y.Z` with the
binaries attached. See [CHANGELOG.md](CHANGELOG.md) for the history.

## License

MIT — see [LICENSE](LICENSE).
