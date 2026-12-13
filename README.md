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
  --no-debug  build: leave out the names and lines shown in runtime errors
```

A typical workflow:

```sh
apic init                 # creates src/main.apc and assets/
apic build                # compiles src/main.apc into out.apb
apic build -i game.apc -o build/game.apb --werror
```

`apic build` exits with code `0` on success and `1` if compilation fails.

The bytecode holds the paths of the source files (relative to the project), the names of the
functions and the lines, so that a runtime error tells where it comes from. The `--no-debug`
option leaves them out, for a smaller file that says nothing of the source.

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
`if` / `else`, `switch` / `case` / `default` (see below), `while`, `for`, `foreach` (see below),
`break` / `continue`, `try` / `catch` / `finally`,
`throw` with `error(name, details)`, ternaries (`? cond : a : b`), `??` (see below), `typeof<…>`,
casts (`x as float`), formatted strings (`$"Hello {name}!"`), function values and
lambdas, enumerations (see below). Builtin functions
live in the `APICA::` package (logging, window, keyboard, mouse, sprites, fonts,
shaders, shapes, colours, camera, audio, time, random, maths, animation, collisions,
conversions, files…), with the constants `APICA::PI`, `APICA::TAU`,
`APICA::DEFAULT_FONT` and the colours below.

### Switch

```apica
enum State { Title, Playing, Paused, GameOver }

global var state: enum<State>! = State.Title

entry update {
    switch (state) {
        case State.Title, State.GameOver:
            if (APICA::IsKeyJustPressed(APICA::Key.Enter)) state = State.Playing
        case State.Playing:
            const speed: float! = 60.0 * APICA::GetDeltaTime()
            APICA::LognInfo(speed)
        default: APICA::LognInfo("paused")
    }
}
```

The value is evaluated once and compared (`==`) with the case values in order; the first
branch with an equal value runs, and `default` runs when there is none, wherever it is
written. A branch ends at the next `case` or `default`: it never falls through, and no
`break` is needed. `break` and `continue` in a branch act on the enclosing loop, as
anywhere else in it. Several values of one branch are separated by commas, and each
branch has its own variables. A case value can be any expression (`switch (true)` with
conditions as cases works); one that cannot match the type of the value, or a repeated
constant, is a compile error.

### Leaving a `try`

`finally` runs however its `try` is left: at its end, after a `catch`, when an error goes
through it, and before a `return`, `break` or `continue` that leaves it. The value of the
`return` is computed before.

### Null values

```apica
const name: string! = save.name ?? "Player"
const level = cached ?? load_level() ?? 1
```

`value ?? fallback` is the value, or the fallback when the value is null. The fallback is only
evaluated when it is needed, and must have the type of the value. The result cannot be null
when the fallback cannot. `??` binds less than every other operator but the assignments:
`a ?? b + 1` is `a ?? (b + 1)`. `name?.to_upper()` is null when `name` is, instead of
throwing; `?.` calls the builtin methods, not those of the structures. A missing key of a
dict is still a `KeyError`, not `null`.

### Foreach

```apica
const scores: dict<string!, int!>! = ["Zoe": 30, "Ali": 20]

foreach (const tile in [0, 1, 2]) APICA::LognInfo(tile)          // the elements
foreach (const i, tile in [0, 1, 2]) APICA::LognInfo(i, tile)    // their index, a `uint!`, first
foreach (const name in scores) APICA::LognInfo(name)             // the keys, sorted: Ali, Zoe
foreach (const name, score in scores) APICA::LognInfo(name, score)
foreach (const letter in "été") APICA::LognInfo(letter)          // each `char!`
```

`foreach` goes through a list, a dict or a string. With one variable, it is the element,
the key of the dict or the character; with two, the first one is the index or the key.
They are constants: `const` is required, and written once for both. They take their types
from the collection, are new at each step, and an unused one is not reported. `break` and `continue` work as in the other loops.

The collection is evaluated once, and visited as it was when the loop started: changing
the variable it comes from has no effect on the iteration. A value of type `any` is
checked when the loop starts: a `TypeError` is thrown when it is not a collection.
Iterating over `null` throws a `NullOperationError`. `in` stays usable as a name.

A range goes through integers, from its start to the one **before** its end:

```apica
foreach (const i in 0..3) APICA::LognInfo(i)              // 0, 1, 2
foreach (const i in 0..enemies.length) APICA::LognInfo(enemies[i])
```

The bounds are evaluated once. The variable is an `int!` when one of them is, a `uint!`
otherwise. Nothing runs when the start is not below the end: use a `for` to count down.
Ranges only exist in `foreach`, and no list is built.

To modify the collection, iterate over a reference to it: the elements of a list, or the
values of a dict (with two variables), are then references, used like any other.

```apica
var prices: list<int!>! = [10, 20]
foreach (const price in &prices) *price *= 2              // [20, 40]

var ages: dict<string!, int!>! = ["Zoe": 30]
foreach (const name, age in &ages) if (name == "Zoe") (*age)++

foreach (const enemy in &enemies) enemy.hp -= 1           // attributes need no `*`
```

The variable is still a constant: it is the reference that does not change. A parameter of type
`reference<list<…>>` is iterated over the same way, without `&` (`*parameter` goes through
copies). Elements added in the loop are not visited, and using one that was removed throws
an `IndexOutOfBoundsError` (a `KeyError` for a dict). A constant, the keys of a dict and the
characters of a string cannot be modified this way.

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

Colours have the type `builtin<color>`, a `uint` `0xAARRGGBB` at runtime (alpha first,
`0xFF` opaque): `APICA::HexColor(0xFFFF8800)`, `APICA::RGBColor(255, 136, 0)` and
`APICA::RGBAColor(0, 0, 0, 96)` build them, and are computed at compile time when their
arguments are literals (a channel above 255 or a value above `0xFFFFFFFF` is then a
compile error). `ColorWithAlpha(color, alpha)` is folded the same way; `HSVColor` and
`LerpColor` build colours from a hue or between two colours. Every builtin taking a
colour (shapes, tints, text, `SetWindowClearColor(color)`) expects a `builtin<color>`:
a plain number needs `HexColor` or `as builtin<color>`. Named colours are constants:
`APICA::WHITE`, `BLACK`, `TRANSPARENT`, `GRAY`, `LIGHT_GRAY`, `DARK_GRAY`, `RED`,
`GREEN`, `BLUE`, `YELLOW`, `CYAN`, `MAGENTA`, `ORANGE`, `PURPLE`, `PINK` and `BROWN`.
`GetColorRed` / `Green` / `Blue` / `Alpha` read a channel (`uint!`); `LightenColor`,
`DarkenColor` and `InvertColor` return a new colour.

`Wrap(value, min, max)` is typed like `Clamp`; `EaseIn`, `EaseOut`, `EaseInOut`,
`MoveTowards`, `Asin`, `Acos`, `Log`, `Exp` and `Noise2D` work on floats.

`Abs`, `Sign`, `Min`, `Max` and `Clamp` take non-null `int`, `uint` or `float`
arguments and return a `float` if one of them is a float, else an `int` if one is an
int, else a `uint`. The other maths builtins take and return floats
(`SmoothStep`, `Fract`, `Hypot`, `Remap`…). `FormatFloat(x, decimals)` gives a
`string!`, and the string methods `to_int`, `to_uint` and `to_float` read a number
from a text, `null` when it is not one.

### Input, polygons and canvases

```apica
entry update {
    const c: char = APICA::GetCharPressed()          // null when nothing was typed
    if (c != null) name += c as string
    if (APICA::IsGamepadButtonJustPressed(0, APICA::GamepadButton.South)) jump()
    const move: float! = APICA::GetGamepadAxis(0, APICA::GamepadAxis.LeftX)

    APICA::BeginCanvas(minimap)                      // minimap: builtin<canvas>!
    APICA::ClearCanvas(minimap, APICA::TRANSPARENT)
    APICA::DrawPolygonAt([0.0, 0.0, 30.0, 0.0, 15.0, 20.0], APICA::GREEN)
    APICA::EndCanvas()
    APICA::DrawCanvasAt(minimap, 8, 8)
}
```

Gamepad buttons and axes are the builtin enumerations `APICA::GamepadButton` (`South`,
`East`, `West`, `North`, `LeftBumper`, `RightBumper`, `LeftTrigger`, `RightTrigger`,
`Select`, `Start`, `Guide`, `LeftStick`, `RightStick`, `DpadUp`, `DpadDown`,
`DpadLeft`, `DpadRight`) and `APICA::GamepadAxis` (`LeftX`, `LeftY`, `RightX`,
`RightY`, `LeftTrigger`, `RightTrigger`). `DrawPolygonAt` and `DrawPolygonOutlineAt`
take the corners as a `list<float!>` of x, y pairs. `CreateCanvas(width, height)`
returns a `builtin<canvas>`, the resource the other canvas builtins expect.

### Text, clipping and blending

```apica
const WHITE_TEXT: builtin<color>! = APICA::WHITE
APICA::DisplayTextAlignedAt(font, "GAME OVER", 160, 40, 16, APICA::TextAlign.Center, WHITE_TEXT)
APICA::DisplayTextWrappedAt(font, description, 8, 8, 120, 8, WHITE_TEXT)   // at most 120 wide
const height: float! = APICA::MeasureWrappedTextHeight(font, description, 120, 8)

APICA::BeginClip(8, 8, 120, 60)                  // draws stay in this rectangle
APICA::EndClip()

APICA::SetBlendMode(APICA::BlendMode.Additive)   // lights add up
APICA::DrawCircleAt(x, y, 12, APICA::ORANGE)
APICA::SetBlendMode(APICA::BlendMode.Alpha)
```

`APICA::TextAlign` (`Left`, `Center`, `Right`) and `APICA::BlendMode` (`Alpha`,
`Additive`, `Subtract`) are builtin enumerations.

### Collection methods

These methods read the list, string or dictionary they are called on (`length` and
`is_empty` can also be read without parentheses):

| Receiver        | Method                                                                         |
| --------------- | ------------------------------------------------------------------------------ |
| any of them     | `length(): uint!`, `is_empty(): bool!`                                         |
| `string`        | `contains(text): bool!`, `starts_with(text)`, `ends_with(text)`, `index_of(text): uint` and `last_index_of(text): uint` (a character index, `null` if absent), `count(text): uint!`, `to_upper()`, `to_lower()`, `trim()`, `trim_start()`, `trim_end()`, `replace(from, to)`, `substring(start, end)`, `split(separator): list<string!>!`, `repeat(count)`, `pad_left(width, fill)`, `pad_right(width, fill)`, `char_at(index): char!`, `chars(): list<char!>!` |
| `string`, `char` | `is_digit(): bool!`, `is_alpha()`, `is_whitespace()` (on a string: every character, and at least one) |
| `list<T>`       | `contains(value: T): bool!`, `index_of(value: T): uint` and `last_index_of(value: T): uint` (`null` if absent), `count(value: T): uint!`, `random_choice(): T`, `first(): T`, `last(): T`, `min(): T`, `max(): T` (`null` for an empty list), `sum()` (a list of numbers: their type, `0` when empty), `slice(start, end): list<T>!`, `join(separator): string!` |
| `dict<K, V>`    | `keys(): list<K!>!` (sorted), `values(): list<V>!` (in the order of the keys), `has_key(key: K): bool!`, `get(key: K, default: V): V` |

These methods of a `list<T>` call a function on each element, in order. The function (a
named one or a lambda) takes one element:

| Method                                    | Result                                             |
| ----------------------------------------- | -------------------------------------------------- |
| `map(f: function<R, T>): list<R>!`        | what `f` returns for each element                  |
| `filter(f: function<bool!, T>): list<T>!` | the elements `f` accepts                           |
| `find(f: function<bool!, T>): T`          | the first element `f` accepts, `null` without one  |
| `any(f: function<bool!, T>): bool!`       | whether `f` accepts an element (`false` when empty) |
| `all(f: function<bool!, T>): bool!`       | whether `f` accepts every element (`true` when empty) |
| `sort_by(f: function<K, T>)`              | nothing: sorts the list by the key `f` returns     |

`find`, `any` and `all` stop at the first element that decides. `sort_by` modifies its
receiver like `sort`, orders keys of the same types (numbers, strings, characters,
booleans), and keeps the order of elements with equal keys. An exception thrown by the
function goes through the method and leaves the list unchanged.

```apica
func is_alive(e: struct<Enemy>!): bool! { return e.life > 0 }

enemies.sort_by(lambda(e: struct<Enemy>!): float! { return e.y })   // draw order
const names: list<string!>! = enemies.filter(is_alive).map(lambda(e: struct<Enemy>!): string! { return e.name })
if (!enemies.any(is_alive)) win()
```

A `text` argument is a `string` or a `char`. `substring(start, end)` and
`slice(start, end)` count from the start, `end` excluded, from the end when negative;
`char_at(-1)` is the last character. An empty separator splits every character.
`join` writes every element like `as string`. `pad_left` and `pad_right` fill with one
character up to `width` characters; `repeat`, `pad_left`, `pad_right` and `join` make
at most 16 MiB of text. `min` and `max` order like `sort`; `sum` wraps around like `+`.

These methods modify the list, string or dictionary they are called on:

| Receiver        | Method                                                                         |
| --------------- | ------------------------------------------------------------------------------ |
| `list<T>`       | `push(value: T)`, `insert(index, value: T)`, `pop(): T`, `remove_at(index): T`, `clear()`, `reverse()`, `sort()`, `shuffle()`, `extend(other: list<T>)`, `fill(value: T)` |
| `string`        | `push(text)` (a `string` or a `char`), `pop(): char!`, `clear()`               |
| `dict<K, V>`    | `remove(key: K): V` (`null` for a missing key), `clear()`, `merge(other: dict<K, V>)` (its entries replace those with the same key) |

`sort()` orders numbers, strings, characters or booleans, `null` first; `shuffle()`
uses the generator of `APICA::SetRandomSeed`.

A negative index counts from the end (`insert(-1, x)` inserts before the last
element). `pop` on an empty list or string and an index out of bounds throw
`IndexOutOfBoundsError`. The receiver must be a variable, an attribute, an element of a
list or a dict (`grid[0].push(1)`) or a reference: not a constant, nor a temporary value
(`make().push(1)`). A list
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

`&` takes a reference to a variable, an attribute (`&player.hp`), an element of a list
(`&numbers[0]`) or a value of a dict (`&scores["Zoe"]`), which must exist. The reference
follows the position or the key, not the element: after `numbers.remove_at(0)`, it designates
the element that took the place. Using it when nothing is there any more throws an
`IndexOutOfBoundsError` or a `KeyError`.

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
        APICA::LognInfo(e.stack_trace) // where it comes from, the innermost call first
    }
}
```

An error has a `name`, `details` and a `stack_trace`, a list of lines such as
`check_age (src/main.apc:2)`, empty when the application was built with `--no-debug`. An
error thrown again keeps its first stack trace.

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

### Resources

What the system loads for an application has its own type, written `builtin<…>`:
`builtin<spritesheet>` (`LoadSpritesheet2D`, `LoadAppIcon`), `builtin<font>`
(`LoadFont`, a font file or an image, and `APICA::DEFAULT_FONT` for the built-in one), `builtin<shader>`
(`LoadShader`), `builtin<sound>` (`LoadSound`), `builtin<file>` (`OpenFile`) and
`builtin<canvas>` (`CreateCanvas`); colours are
`builtin<color>` (see above). In
bytecode they are plain `uint!` identifiers, but the compiler keeps them apart: a font
cannot be passed where a sound is expected, nor a number where a font is expected. A
resource fits a `uint`, and `as builtin<font>` turns a number into one.

```apica
const title: builtin<font>! = APICA::LoadFont("assets/title.png")
const sheets: list<builtin<spritesheet>!>! = [APICA::LoadSpritesheet2D("assets/hero.png", 4, 2)]
APICA::DisplayTextAt(title, "Hello", 8.0, 8.0, 16.0)
APICA::DisplayTextAt(APICA::DEFAULT_FONT, "Hi", 8.0, 32.0, 8.0)
const id: uint! = title                          // a resource is a uint
APICA::PlaySound(title, 1)                       // error: expects <builtin<sound>!>, got <builtin<font>!>
```

`builtin` is reserved for these types: no function, structure or enumeration can take
it.

### Files and serialization

An application reads and writes files in its own directory, the one holding its
`.apb`. `APICA::OpenFile(path, mode)` opens one with a member of `APICA::FileMode`:

| Mode        | Missing file | Existing file              | Reads | Writes |
| ----------- | ------------ | -------------------------- | ----- | ------ |
| `Read`      | `FileError`  | kept                       | yes   | no     |
| `Overwrite` | created      | emptied                    | no    | yes    |
| `Append`    | created      | kept, writes at the end    | no    | yes    |
| `CreateNew` | created      | `FileError`                | no    | yes    |
| `ReadWrite` | created      | kept                       | yes   | yes    |

`ReadFile(f)` gives the rest of the file, `ReadLine(f)` its next line (`null` at the
end), `WriteFile(f, text)` and `WriteLine(f, text)` write, `CloseFile(f)` closes it
(files still open are closed when the application ends). `FileExists(path)`,
`DeleteFile(path)` (a file or an empty directory), `ListFiles(directory)` (`""` for
the application directory; directories end with `/`) and `CreateDirectory(path)` need
no open file. Paths are relative, use `/` and cannot contain `..`; the bytecode
(`.apb`), distribuables (`.apd`) and the icon of the application can be read but not
written, renamed or deleted. `CopyFile(from, to)` and `RenameFile(from, to)` replace an
existing file `to` (`RenameFile` also moves directories), `DirectoryExists(path)` tells
whether `path` is a directory and `GetFileSize(path)` gives the size of a file in bytes.
Every failure throws `FileError`.

`value.serialize()` turns any value but a function, a reference, a type or an error
into text that keeps its exact type; `text.deserialize()` gives the value back, as
`any`: `as` restores its type (and checks it). Broken text throws `SerializationError`.

```apica
struct Save {
    public var name: string!
    public var best: uint! = 0
    constructor(name: string!) { this.name = name }
}

func store(save: struct<Save>!) {
    const f: builtin<file>! = APICA::OpenFile("saves/slot1.txt", APICA::FileMode.Overwrite)
    APICA::WriteFile(f, save.serialize())    // struct<Save>{name: "Ada", best: 12u}
    APICA::CloseFile(f)
}

func restore(): struct<Save> {
    if (!APICA::FileExists("saves/slot1.txt")) return null
    const f = APICA::OpenFile("saves/slot1.txt", APICA::FileMode.Read)
    const text = APICA::ReadFile(f)
    APICA::CloseFile(f)
    return text.deserialize() as struct<Save>!
}
```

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
