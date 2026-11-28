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
  lsp         Start the Apica Language Server
  version     Print the compiler version
  help        Print this help message

Options:
  -i <path>   Input main source file path   (default: src/main.apc)
  -o <path>   Output bytecode file path     (default: out.apb)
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
casts (`x as float`) and formatted strings (`$"Hello {name}!"`). Builtin functions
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

## Pipeline

| Stage    | File                   | Role                                                                 |
| -------- | ---------------------- | -------------------------------------------------------------------- |
| Lexer    | `src/core/lexer.rs`    | Turns source text into tokens (UTF-8 aware)                          |
| Parser   | `src/core/parser.rs`   | Builds the AST (`src/nodes/`) and reports syntax errors              |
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
each one must compile without errors or warnings.

Every push to `main` runs the tests. When the version in `Cargo.toml` changes, it also
builds `apic` for every platform and publishes a release tagged `vX.Y.Z` with the
binaries attached. See [CHANGELOG.md](CHANGELOG.md) for the history.

## License

MIT — see [LICENSE](LICENSE).
