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
entrypoints `init`, `update` and `quit`. The other specs are optional: `width` /
`height` (window), `renderer_width` / `renderer_height` (logical size), `logger` and
`icon`, the path of the application's icon image relative to its directory
(`"assets/icon.png"`), shown by the menu.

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
live in the `APICA::` package (logging, window, keyboard, mouse, sprites, fonts,
shaders, shapes, colours, camera, audio, time, random, maths, animation, collisions,
conversions…), with the constants `APICA::PI` and
`APICA::TAU`.

### Numbers and randomness

```apica
entry init {
    APICA::SetRandomSeed(42)                       // optional: reproducible values
    const roll: int! = APICA::RandomInt(1, 6)      // bounds included
    const small: uint! = APICA::Min(3, 7)          // same type as the arguments
    const ratio: float! = APICA::Clamp(roll, 0, 1.5) // a float argument: a float
    const angle = APICA::Angle(0, 0, 10, 10) * 180 / APICA::PI
    const parsed: int = APICA::ParseInt("0x1F")    // null if not a number
    APICA::LognInfo(roll, small, ratio, angle, parsed)
}
```

Colours are `uint` values `0xAARRGGBB` (alpha first, `0xFF` opaque):
`APICA::RGBColor(255, 136, 0)` and `APICA::RGBAColor(0, 0, 0, 96)` build them, and are
computed at compile time when their channels are literals (a channel above 255 is then
a compile error). `ColorWithAlpha(color, alpha)` is folded the same way; `HSVColor` and
`LerpColor` build colours from a hue or between two colours.

`Wrap(value, min, max)` is typed like `Clamp`; `EaseIn`, `EaseOut`, `EaseInOut`,
`MoveTowards`, `Asin`, `Acos`, `Log`, `Exp` and `Noise2D` work on floats.

`Abs`, `Sign`, `Min`, `Max` and `Clamp` take non-null `int`, `uint` or `float`
arguments and return a `float` if one of them is a float, else an `int` if one is an
int, else a `uint`. The other maths builtins take and return floats.

### Collection methods

These methods read the list, string or dictionary they are called on (`length` and
`is_empty` can also be read without parentheses):

| Receiver        | Method                                                                         |
| --------------- | ------------------------------------------------------------------------------ |
| any of them     | `length(): uint!`, `is_empty(): bool!`                                         |
| `string`        | `contains(text): bool!`, `starts_with(text)`, `ends_with(text)`, `index_of(text): uint` (a character index, `null` if absent), `to_upper()`, `to_lower()`, `trim()`, `replace(from, to)`, `substring(start, end)`, `split(separator): list<string!>!` |
| `list<T>`       | `contains(value: T): bool!`, `index_of(value: T): uint` (`null` if absent), `random_choice(): T` |
| `dict<K, V>`    | `keys(): list<K!>!` (sorted), `values(): list<V>!` (in the order of the keys), `has_key(key: K): bool!` |

A `text` argument is a `string` or a `char`. `substring(start, end)` counts characters,
`end` excluded, from the end when negative. An empty separator splits every character.

These methods modify the list, string or dictionary they are called on:

| Receiver        | Method                                                                         |
| --------------- | ------------------------------------------------------------------------------ |
| `list<T>`       | `push(value: T)`, `insert(index, value: T)`, `pop(): T`, `remove_at(index): T`, `clear()`, `reverse()`, `sort()`, `shuffle()` |
| `string`        | `push(text)` (a `string` or a `char`), `pop(): char!`, `clear()`               |
| `dict<K, V>`    | `remove(key: K): V` (`null` for a missing key), `clear()`                      |

`sort()` orders numbers, strings, characters or booleans, `null` first; `shuffle()`
uses the generator of `APICA::SetRandomSeed`.

A negative index counts from the end (`insert(-1, x)` inserts before the last
element). `pop` on an empty list or string and an index out of bounds throw
`IndexOutOfBoundsError`. The receiver must be a variable, an attribute or a reference:
not a constant, nor a temporary value (`make().push(1)`, `grid[0].push(1)`). A list
passed without `&` is a copy, so `push` changes the caller's list only through a
reference:

```apica
func fill(target: reference<list<int!>!>!, count: int!) {
    for (var i: int! = 0; i < count; i++) target.push(i)
}

entry init {
    var numbers: list<int!>! = []
    numbers.push(10)
    fill(&numbers, 3)
    APICA::LognInfo(numbers) // [10, 0, 1, 2]
}
```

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
enumeration `APICA::Key`, mouse buttons `APICA::MouseButton`.

### Structures

A structure groups attributes and the methods that work on them:

```apica
enum Kind { Flat, Deep }

struct Vector2 {
    private var x: uint
    private var y: uint = 0                    // default value
    public const kind: enum<Kind>

    constructor() { this.x = 0; this.kind = Kind.Flat }
    constructor(x: uint, y: uint) { this.x = x; this.y = y }

    public func getX(): uint { return this.x }
    public func getY(): uint { return this.y }
    public func setX(x: uint) { this.x = x }
    public func add(other: reference<struct<Vector2>>): struct<Vector2> {
        return Vector2(this.x + (*other).getX(), this.y + other.getY())
    }
}

entry init {
    const v: struct<Vector2> = Vector2()
    const v1 = Vector2(12, 4)
    APICA::LognInfo(v.add(&v1))                // Vector2 { x: 12, y: 4, kind: null }
    var w = Vector2(1, 1)
    w.setX(7)
}
```

- Every attribute and method is `public` or `private`. A private member is only used
  by the constructors and methods of its structure.
- Inside a constructor or a method, attributes and methods are reached through `this`:
  `this.x`, `this.getX()`. A bare `x` is not the attribute.
- A structure has at least one constructor. Constructors are overloaded by their number
  of parameters, are called by the structure name (`Vector2(12, 4)`) and return the new
  instance: they cannot use `return`.
- Before the constructor body runs, each attribute holds its default value (`null`
  without one). Every constructor must assign the attributes that are neither nullable
  nor given a default value.
- A `const` attribute is only assigned by a constructor, once (`this.kind = …`), and
  never if it has a default value.
- The type of an instance is `struct<Vector2>` (`struct<Vector2>!` when it cannot be
  null). Two instances are equal when their attributes are.
- Instances, like lists, dictionaries and strings, are passed and assigned by copy.
  `reference<struct<Vector2>>` and `&v` pass the instance itself; `r.x`, `r.getX()` and
  `(*r).getX()` work through a reference.
- A method may modify its instance (`w.setX(7)`), but not on a constant (`v.setX(7)`)
  nor on a temporary value (`Vector2().setX(7)`): both are compile errors. A method
  modifies its instance when it assigns an attribute of `this`, calls such a method on
  `this`, or uses `this` other than to reach a member.
- `export struct` makes a structure usable from the files importing this one:
  `Geometry::Point(1, 2)`, `struct<Geometry::Point>`.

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

Variables, constants, functions, enumerations, structures and import entries can be
exported. Each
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
