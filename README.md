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
  doc         Write the documentation of the source files into an HTML page
  lsp         Start the Apica Language Server
  version     Print the compiler version
  help        Print this help message

Options:
  -i <path>   Input main source file path   (default: src/main.apc)
  -o <path>   Output bytecode file path     (default: out.apb)
              pack: output .apd file path   (default: the input with .apd)
              doc: output HTML file path    (default: doc.html)
  -a <dirs>   pack: asset directories, separated by ';'
  --nodes     Display the generated AST nodes
  --werror    Treat warnings as errors
  --no-debug  build: leave out the names and lines shown in runtime errors
  --release   build: keep the `#if release` code instead of the `#if debug` code, and
              leave out the names and lines shown in runtime errors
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

### Documenting a program

```sh
apic doc -i src/main.apc -o doc/index.html
```

`apic doc` writes one HTML page holding the documentation of the main file and of all the
files it imports: structures, enumerations, functions, constants, variables and entrypoints,
with their signatures and the comments that document them. The page has its own style (light
and dark), a search field and links between the items; it needs no other file and no network.
The main file can also be a library, without `specs` nor entrypoints. Code that does not
compile is refused, and a `@param` that names no parameter is a warning (an error with
`--werror`). See [Documentation comments](#documentation-comments).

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

A case can also be a range, `start..end`, which holds the values from `start` included to `end`
excluded, on a `switch` on numbers or characters:

```apica
switch (score) {
    case 0..50: APICA::LognInfo("low")
    case 50..90, 100: APICA::LognInfo("good")
}
```

A range is never matched by `null`, and a range that holds no value is reported.

### Do while

```apica
do {
    dice = APICA::RandomInt(1, 6)
} while (dice == last)
```

The body runs once before the condition is tested for the first time. `break` leaves the loop,
and `continue` goes to the test. The condition does not see the variables declared in the body.

### Repeat

```apica
repeat (3) APICA::LognInfo("hello")
repeat (lives) {
    if (APICA::RandomInt(1, 6) == 6) break
}
```

`repeat (count) body` runs its body `count` times: the count is evaluated once, before the first
run. `break` and `continue` work as in any loop. `repeat` stays a valid name: `repeat(3)` alone
on its line, or followed by an operator, is a call.

### Defer

```apica
func save(path: string!) {
    APICA::LognInfo("saving")
    defer APICA::LognInfo("saved")
    defer { cleanup() }
    write(path)                                // may throw
}
```

`defer statement` runs the statement when the block it is written in ends: after its last
statement, on `return`, `break` or `continue`, and when an error leaves it. The deferred
statements of a block run in the reverse order of their writing. `defer` must be written directly
in a block, and a deferred statement cannot itself leave with `return`, `break` or `continue`.
`defer` stays a valid name.

### Conditions known at compile time

```apica
const DEBUG: bool! = false

entry update {
    if (DEBUG) APICA::LognInfo("frame")    // warning: never runs, not compiled
}
```

A condition made of literals and constants is computed by the compiler, which leaves out the
code that can never run and reports it with a warning:

- the branch of an `if` or of a ternary that is never chosen;
- a `while` or `for` whose condition is false from the start (`for (var i = 3; i < 3; i++)`), a
  `foreach` over an empty range, list, dict or string;
- the branches of a `switch` on a known value that cannot run.

A condition that is always true is not tested at run time either: `while (true)` costs nothing,
without any warning. `false && x` and `true || x` do not evaluate `x`.

### Mistakes found by the compiler

These are errors:

- a function or a lambda whose return type is not nullable (`int!`) and that can end without
  `return`. A `throw`, an endless loop or a `switch` that always runs a branch also count;
- an operation that always fails: `x / 0`, `x % 0`, `x << -1`, `x + null`, `[1, 2][5]`, or an
  element missing from a constant list or dict. Code that a known condition excludes is not
  concerned: `if (STEP != 0) x / STEP` compiles when `STEP` is 0;
- a reference to a constant that could be used to modify it: `&LIST` can only be given to a
  function that just reads its parameter, not to one that modifies it, keeps it or returns it,
  nor be stored in a variable;
- a function that calls itself whatever happens, and so never ends;
- a `switch` on an enumeration without `default` that does not handle every member, and `null`
  if the value can be null. `default:` with nothing after it ignores the others;
- a value that can be null where a `!` type is expected, and a `!` variable without a value
  (see [Null values](#null-values));
- a cast that always fails, whatever the value: `[1] as int!`, `"12" as int!` (use
  `toInt()`), an instance as another structure;
- an operator on types that do not support it: `a + b` on two instances, `"a" < "b"`, `-text`,
  `x << 2` on a `float`, `name == 3`;
- the comparison of values of two different enumerations: `Color.Red == Shape.Circle`;
- a shift by a constant of 64 bits or more (32 for a `char`): `1 << 70`;
- two members of an enumeration with the same value: `enum A { X, Y, Z = 1 }`;
- a `break` or a `continue` that leaves a `finally` block: it would cancel the error or the
  `return` in progress.

These are warnings:

| Code | Is it compiled? |
| --- | --- |
| after a `return`, `throw`, `break`, `continue` or an endless loop | no |
| `if (x = 3)`, an assignment in a condition | yes |
| `x == 3` or `name.toUpper()` on its own line: the value is not used | no, unless it can throw or call a function |
| `["a": 1, "a": 2]`: the last value of a repeated key wins | the value replaced is not, unless it can throw or call a function |
| `x = x` | no for a variable, yes for an element or an attribute |
| `if (x > 3) {}`, with nothing in it | no, unless the condition can throw or call a function |
| a comparison with a known result: `x == x`, `x >= 0` on a `uint`, `x == null` on a type that is never null, `x > 5 && x < 2` | yes |
| an `if` and its `else` that do the same thing, or an `else if` whose condition was already tested | yes |
| `catch (e: error) {}`, which hides the error: name the variable `_e` if it is deliberate | yes |
| a loop that nothing can stop: `while (x > 100)` when its body neither changes `x` nor leaves it | yes |
| `==` or `!=` on a computed float (`a + 0.2 == 0.3`); `x * 2` and `x / 8` are exact | yes |
| a calculation on integer constants that overflows: `2 - 3` is a `uint` | yes |
| a parameter, or a `private` attribute or method, that nothing uses: a name starting with `_` is ignored | the method is not |
| a parameter of a lambda, a member of an enumeration or an import that nothing uses (an exported enumeration or import is left alone) | yes |
| `x as int!` when `x` is already an `int!` | yes |
| `!(a == b)` instead of `a != b`, `if (c) return true else return false` instead of `return c`, `? c : true : false` instead of `c` | yes |
| an `else` after an `if` branch that always leaves: its code can follow the `if` | yes |
| `while (true) {}`, which never ends, and any other loop with an empty body | yes |
| `x?.y` or `x ?? y` when `x` is never null | yes |
| a `default` in a `switch` whose cases handle every member of the enumeration | yes |
| `APICA::LoadFont`, `LoadSound`, `CreateCanvas`… or a timer (`Every`, `After`) called whatever happens in `entry update`, so on every frame | yes |
| a name that does not follow the conventions below | yes |

The names follow these conventions, and a leading `_` is ignored:

| Name | Convention | Example |
| --- | --- | --- |
| structure, enumeration | PascalCase | `PlayerShip` |
| function, method | camelCase | `drawField` |
| variable, attribute, parameter, local constant | snake_case | `life_left` |
| global or static constant | UPPER_CASE | `MAX_LIFE` |

A name declared twice, a repeated case or key, a condition tested twice: the message also points to
the first one.

The editors that use `apic lsp` fade out the code that never runs.

The error on an unknown name suggests the closest one that exists: ``Unknown builtin function
`APICA::IsKeyPresed`, did you mean `IsKeyPressed`?``

### What the compiler simplifies

None of this changes what a program does:

- a function that nothing reaches is not compiled, even if code that never runs calls it;
- a call to a function or a method that is only `return expression` is replaced with the
  expression, when it is short, calls nothing and cannot throw: `double(x)` costs the same as
  `x * 2`;
- a builtin function or a reading method called with constants is computed by the compiler, when
  it depends on nothing else: `APICA::Sqrt(2)`, `"a".toUpper()`, `LEVELS.length` on a constant
  list. One that fails (`APICA::Sqrt(-1)`) is left to the program, which can catch the error;
- the lists and dicts made of constants only that each turn of a loop uses are built once,
  before the loop, and so are the calculations that give the same result at each turn
  (`width * 2 - margin`), when they cannot throw;
- each text is written once in the bytecode, however many times the program uses it, and the
  operations on variables, the comparisons that decide a jump and the updates such as `i++` or
  `x += 2` are one instruction each;
- `x * 1`, `x / 1`, `x + 0`, `x - 0`, `!!b`, `b == true` and `b == false` are replaced with `x`,
  `b` or `!b` when the type of the result stays the same.
- a variable that is never changed after its declaration is replaced with its value, and the
  operations on known values, calls to plain functions included, are computed by the compiler;
- a value written to a variable that is never read afterwards is not written, and a variable that
  is not needed any more is not declared;
- a calculation done several times in one statement (`x * y + x * y`) is done once, when it is
  worth it;
- `!(a < b)` is written `a >= b` on integers and characters (not on floats, because of NaN), and
  `!(a && b)` is written `!a || !b` when both sides can be negated;
- a jump that lands on another jump goes straight to the end, and the statements that end every
  branch of an `if` are written once, after it;
- a `foreach` over a small constant range, with a short body and no `break` or `continue`, is
  written turn by turn, without the loop;
- with `--release`, a function called only once is replaced with its body;
- a `switch` with at least four literal cases (integers, characters or texts) goes straight to the
  right one, however many there are;
- reading and changing an attribute or an element (`enemies[i].x += dx`), the operations between
  numbers of known types and the end of a loop are one instruction each;
- the whole `.apb` file is compressed;
- `x as int!` on an `int!` is `x`, and the scopes of the blocks no longer cost an instruction.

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
`a ?? b + 1` is `a ?? (b + 1)`. `name?.toUpper()` is null when `name` is, instead of
throwing. On an instance, `enemy?.life` and `enemy?.hit()` are null (and do nothing, the
arguments included) when `enemy` is null; such a member cannot be assigned or changed. A
missing key of a dict is still a `KeyError`, not `null`.

A value that can be null does not fit where a `!` type is expected: in a declaration, an
assignment, an argument, a `return`, or inside a type (`list<int!>!` does not accept a
`list<int>!`). A `var` or a `const` whose type excludes null must be given a value. The
compiler knows when a value cannot be null:

```apica
func greet(name: string) {
    if (name == null) return           // `name` is a `string!` after this line
    show(name)
}

if (best != null && best > score) show(best)   // and in the rest of the condition
const label = ?(item != null) : item.title : "-"
var count: int = 0                             // `count` is not null until it is assigned
```

The test works on `!=` and `==` with `null`, `&&`, `||` and `!`, in an `if`, a `while`, a `for`
and a ternary; `if (x == null) return` (or `throw`, `break`, `continue`) also covers the rest of
the block. Assigning a value that can be null, or taking `&x`, ends it. It applies to the
locals, the parameters and the constants, not to the global variables, which any function
call can change: copy one into a constant first. `x as T` is never null when `x` is not.

A list of values of different types, such as `[1, "a"]`, is a `list<any>!`. A value of type
`any` stored where a type is expected (`const n: int! = mixed[0]`, an argument, a `return`) is
converted at run time, and throws a `ConversionError` when it does not fit.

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
the members of `APICA::Color`, from `WHITE`, `BLACK` and `TRANSPARENT` to `SKY_BLUE` or
`PASTEL_PINK`; the editor lists them all.
`GetColorRed` / `Green` / `Blue` / `Alpha` read a channel (`uint!`); `LightenColor`,
`DarkenColor` and `InvertColor` return a new colour.

`Wrap(value, min, max)` is typed like `Clamp`; `EaseIn`, `EaseOut`, `EaseInOut`,
`MoveTowards`, `Asin`, `Acos`, `Log`, `Exp` and `Noise2D` work on floats.

`Abs`, `Sign`, `Min`, `Max` and `Clamp` take non-null `int`, `uint` or `float`
arguments and return a `float` if one of them is a float, else an `int` if one is an
int, else a `uint`. The other maths builtins take and return floats
(`SmoothStep`, `Fract`, `Hypot`, `Remap`…). `FormatFloat(x, decimals)` gives a
`string!`, and the string methods `toInt`, `toUint` and `toFloat` read a number
from a text, `null` when it is not one.

### Input, polygons and canvases

```apica
entry update {
    const c: char = APICA::GetCharPressed()          // null when nothing was typed
    if (c != null) name += c as string
    if (APICA::IsGamepadButtonJustPressed(0, APICA::GamepadButton.South)) jump()
    const move: float! = APICA::GetGamepadAxis(0, APICA::GamepadAxis.LeftX)

    APICA::BeginCanvas(minimap)                      // minimap: builtin<canvas>!
    APICA::ClearCanvas(minimap, APICA::Color.TRANSPARENT)
    APICA::DrawPolygonAt([0.0, 0.0, 30.0, 0.0, 15.0, 20.0], APICA::Color.GREEN)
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

### Timers, particles, paths and actions

```apica
var x: float! = 0.0
var sparks = APICA::ParticleConfig()

entry init {
    APICA::After(2.0, start)                                    // once, in two seconds
    const timer = APICA::Every(0.5, lambda() { spawn() })       // twice a second
    APICA::Tween(&x, 100.0, 0.5, APICA::Easing.Bounce)          // x goes to 100 in half a second

    sparks.count = 40
    sparks.color_end = APICA::Color.RED
    APICA::BindAction("jump", [APICA::Key.Space, APICA::Key.Up], [APICA::GamepadButton.South])
}

entry update {
    if (APICA::IsActionJustPressed("jump")) APICA::EmitParticles(x, 200, sparks)
    APICA::DrawParticles()
}
```

`After` and `Every` take a function without parameters, and give a `builtin<timer>!` for
`CancelTimer`. `Tween` takes a reference to a number that still exists at the next frame: a
global variable, or an attribute or an element of one. A local is a compile error.
`FindPath(tiles, columns, start, end, solid_tiles)` gives a `list<uint!>!`. See the README of
[apica-system](https://github.com/LucaStarz/apica-system) for what they do.

### Text, clipping and blending

```apica
const WHITE_TEXT: builtin<color>! = APICA::Color.WHITE
APICA::DisplayTextAlignedAt(font, "GAME OVER", 160, 40, 16, APICA::TextAlign.Center, WHITE_TEXT)
APICA::DisplayTextWrappedAt(font, description, 8, 8, 120, 8, WHITE_TEXT)   // at most 120 wide
const height: float! = APICA::MeasureWrappedTextHeight(font, description, 120, 8)

APICA::BeginClip(8, 8, 120, 60)                  // draws stay in this rectangle
APICA::EndClip()

APICA::SetBlendMode(APICA::BlendMode.Additive)   // lights add up
APICA::DrawCircleAt(x, y, 12, APICA::Color.ORANGE)
APICA::SetBlendMode(APICA::BlendMode.Alpha)
```

`APICA::TextAlign` (`Left`, `Center`, `Right`) and `APICA::BlendMode` (`Alpha`,
`Additive`, `Subtract`, `Multiply`) are builtin enumerations.

### Builtin enumerations and structures

| Enumeration            | Members                                                                  |
| ---------------------- | ------------------------------------------------------------------------ |
| `APICA::Color`         | named colours: their values are `builtin<color>`s                        |
| `APICA::ScalingMode`   | `Fit`, `Stretch`, `Integer`                                              |
| `APICA::CursorShape`   | `Default`, `Pointer`, `Text`, `Crosshair`, `Move`, `ResizeHorizontal`, `ResizeVertical`, `NotAllowed`, `Wait` |
| `APICA::InputDevice`   | `Keyboard`, `Mouse`, `Gamepad`                                           |
| `APICA::MessageBoxKind` | `Info`, `Warning`, `Error`, `Confirmation`                              |
| `APICA::SoundGroup`    | `Music`, `Effects`, `Voice`                                              |
| `APICA::Wave`          | `Sine`, `Square`, `Triangle`, `Sawtooth`, `Noise`                        |
| `APICA::AudioEffect`   | `NoEffect`, `LowPass`, `Echo`, `Reverb`                                  |
| `APICA::Direction`     | `Up`, `Right`, `Down`, `Left`                                            |
| `APICA::Weekday`       | `Monday` (1) to `Sunday` (7)                                             |
| `APICA::Month`         | `January` (1) to `December` (12)                                         |

`APICA::Size` (`width`, `height`), `APICA::Point` (`x`, `y`), `APICA::Rect` (`x`, `y`, `width`,
`height`) and `APICA::RayHit` (`x`, `y`, `normal_x`, `normal_y`, `distance`, `index`) are the
structures some builtin functions return: `struct<APICA::Size>!`.

The README of [apica-system](https://github.com/LucaStarz/apica-system#builtins) lists every builtin
function and what it does.

### Collection methods

These methods read the list, string or dictionary they are called on (`length` and
`isEmpty` can also be read without parentheses):

| Receiver        | Method                                                                         |
| --------------- | ------------------------------------------------------------------------------ |
| any of them     | `length(): uint!`, `isEmpty(): bool!`                                         |
| `string`        | `contains(text): bool!`, `startsWith(text)`, `endsWith(text)`, `indexOf(text): uint` and `lastIndexOf(text): uint` (a character index, `null` if absent), `count(text): uint!`, `toUpper()`, `toLower()`, `trim()`, `trimStart()`, `trimEnd()`, `replace(from, to)`, `substring(start, end)`, `split(separator): list<string!>!`, `repeat(count)`, `padLeft(width, fill)`, `padRight(width, fill)`, `center(width, fill)`, `charAt(index): char!`, `chars(): list<char!>!`, `lines(): list<string!>!`, `words(): list<string!>!`, `capitalize()`, `toTitleCase()`, `reversed()`, `removePrefix(text)`, `removeSuffix(text)`, `replaceFirst(from, to)`, `truncate(length)`, `equalsIgnoreCase(text): bool!`, `compare(text): int!` (negative when it comes before `text`), `matches(pattern): bool!` and `findAll(pattern): list<string!>!` (regular expressions) |
| `string`, `char` | `isDigit(): bool!`, `isAlpha()`, `isAlphanumeric()`, `isUpper()`, `isLower()`, `isWhitespace()` (on a string: every character, and at least one) |
| `char`          | `codePoint(): uint!` (`APICA::FromCodePoint` does the opposite)               |
| `list<T>`       | `contains(value: T): bool!`, `indexOf(value: T): uint` and `lastIndexOf(value: T): uint` (`null` if absent), `count(value: T): uint!`, `randomChoice(): T`, `first(): T`, `last(): T`, `min(): T`, `max(): T` (`null` for an empty list), `sum()` (a list of numbers: their type, `0` when empty), `slice(start, end): list<T>!`, `distinct(): list<T>!` (without the repeated elements, in the order of the first ones), `join(separator): string!`, `getOr(index, default: T): T` (the default out of bounds), `reversed()`, `sorted()`, `shuffled()` (a new list), `union(other)`, `intersect(other)`, `except(other)` (without repeated elements) |
| `dict<K, V>`    | `keys(): list<K!>!` (sorted), `values(): list<V>!` (in the order of the keys), `hasKey(key: K): bool!`, `get(key: K, default: V): V` |

These methods of a `list<T>` call a function on each element, in order. The function (a
named one or a lambda) takes one element:

| Method                                    | Result                                             |
| ----------------------------------------- | -------------------------------------------------- |
| `map(f: function<R, T>): list<R>!`        | what `f` returns for each element                  |
| `filter(f: function<bool!, T>): list<T>!` | the elements `f` accepts                           |
| `find(f: function<bool!, T>): T`          | the first element `f` accepts, `null` without one  |
| `any(f: function<bool!, T>): bool!`       | whether `f` accepts an element (`false` when empty) |
| `all(f: function<bool!, T>): bool!`       | whether `f` accepts every element (`true` when empty) |
| `findLast(f: function<bool!, T>): T`      | the last element `f` accepts, `null` without one   |
| `findIndex(f: function<bool!, T>): uint`  | the index of the first element `f` accepts, `null` without one |
| `count(f: function<bool!, T>): uint!`     | how many elements `f` accepts                      |
| `removeWhere(f: function<bool!, T>): uint!` | removes the elements `f` accepts, and returns how many |
| `sort(f: function<int!, T, T>)`           | nothing: sorts the list, `f(a, b)` being negative when `a` comes first |
| `sortBy(f: function<K, T>)`              | nothing: sorts the list by the key `f` returns     |
| `reduce(start: R, f: function<R, R, T>): R` | what `f` returns for the result so far and each element: `start` first, then what it returned (`start` when empty) |
| `zip(other: list<U>, f: function<R, T, U>): list<R>!` | what `f` returns for each pair of elements at the same index, up to the end of the shorter list |
| `groupBy(f: function<K, T>): dict<K, list<T>!>!` | the elements by the key `f` returns, in order |

`find`, `any` and `all` stop at the first element that decides. `sortBy` modifies its
receiver like `sort`, orders keys of the same types (numbers, strings, characters,
booleans), and keeps the order of elements with equal keys. An exception thrown by the
function goes through the method and leaves the list unchanged.

```apica
func is_alive(e: struct<Enemy>!): bool! { return e.life > 0 }

enemies.sortBy(lambda(e: struct<Enemy>!): float! { return e.y })   // draw order
const names: list<string!>! = enemies.filter(is_alive).map(lambda(e: struct<Enemy>!): string! { return e.name })
if (!enemies.any(is_alive)) win()

func add(total: int!, x: int!): int! { return total + x }
const total: int! = [1, 2, 3].reduce(0, add)                          // 6
const by_kind = enemies.groupBy(lambda(e: struct<Enemy>!): string! { return e.kind })
```

A `text` argument is a `string` or a `char`. `substring(start, end)` and
`slice(start, end)` count from the start, `end` excluded, from the end when negative;
`charAt(-1)` is the last character. An empty separator splits every character.
`join` writes every element like `as string`. `padLeft` and `padRight` fill with one
character up to `width` characters; `repeat`, `padLeft`, `padRight` and `join` make
at most 16 MiB of text. `min` and `max` order like `sort`; `sum` wraps around like `+`.

These methods modify the list, string or dictionary they are called on:

| Receiver        | Method                                                                         |
| --------------- | ------------------------------------------------------------------------------ |
| `list<T>`       | `push(value: T)`, `insert(index, value: T)`, `pop(): T`, `removeAt(index): T`, `clear()`, `reverse()`, `sort()`, `shuffle()`, `extend(other: list<T>)`, `fill(value: T)`, `swap(i, j)`, `removeValue(value: T): bool!` (the first one; whether there was one), `removeRange(start, end)`, `insertAll(index, other: list<T>)`, `resize(length, value: T)` (`value` fills the new places) |
| `string`        | `push(text)` (a `string` or a `char`), `insert(index, text)`, `pop(): char!`, `clear()` |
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
follows the position or the key, not the element: after `numbers.removeAt(0)`, it designates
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
        APICA::LognInfo(e.stackTrace) // where it comes from, the innermost call first
    }
}
```

An error has a `name`, `details` and a `stackTrace`, a list of lines such as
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

`Color.values()` is the list of the members, and `next()` and `previous()` on a value give the
member after or before it, the first one following the last one.

### Flags

A flag names bits that combine: its members are 1, 2, 4… (or the value given, then the next
free bit), and a value of `flag<Right>` is any combination of them.

```apica
flag Right { Read, Write, Run }

entry init {
    var rights: flag<Right> = Right.Read | Right.Write
    rights = rights & ~Right.Write
    if ((rights & Right.Read) != 0) APICA::LognInfo("can read")
    const raw = 5 as flag<Right>                // checked: every bit must be a member
}
```

`|`, `&`, `^` and `~` on values of one flag give a value of that flag. A flag has 64 members at
most, and `export flag` makes it usable from the files importing this one.

### Type aliases

```apica
typealias Grid = list<list<int!>!>!

func cell(grid: typealias<Grid>, x: uint!, y: uint!): int! { return grid[y][x] }
```

`typealias Name = type` gives a name to a type, written `typealias<Name>` where a type is
expected. `typealias<Name>!` excludes null even when the type does not. An alias cannot stand for
itself, and `export typealias` makes it usable from the files importing this one.

### Sets

```apica
var seen: set<int!>! = [3, 1, 3]                 // {1, 3}
if (seen.add(5)) APICA::LognInfo("5 is new")
foreach (const n in seen) APICA::LognInfo(n)
const ids = [4, 4, 7] as set<int!>!
```

A `set<T>` holds each value once, and finds one at the same speed whatever its size. `T` is one of
the types of the keys of a `dict`. A list literal becomes a set where one is expected, and `as`
converts between lists and sets. `foreach`, `as string` and the conversion to a list go through it
in increasing order.

Its methods are `contains(value)`, `length()`, `isEmpty()`, `isSubsetOf(other)`,
`union(other)`, `intersect(other)`, `except(other)` (new sets), and, to modify it, `add(value): bool!`
(whether it was not there), `remove(value): bool!` (whether it was there), `extend(values)` and
`clear()`.

### Spreading a list

```apica
const first = [1, 2]
const all = [...first, 3, ...[4, 5]]             // [1, 2, 3, 4, 5]
```

`...list` in a list literal puts the elements of a list there. In a call, they become arguments:

```apica
const position: list<float!>! = [3.0, 4.0]
move(player, ...position)                        // move(player, 3.0, 4.0)
APICA::JoinPath("maps", ...parts)
```

Only a function taking any number of arguments accepts something after a spread, or several of them;
for the others, the spread comes last. The elements are converted to the types of the parameters,
and a list of the wrong length throws `ArgumentError`. `APICA::Min`, `Max` and `Clamp` take no spread:
use `list.min()` and `list.max()`.

### Functions computed at compile time

```apica
const func cells(width: uint!, height: uint!): uint! {
    var count: uint! = 0
    foreach (const _row in 0..height) count += width
    return count
}

const TOTAL: uint! = cells(16, 9)              // compiles to 144
```

A call of a `const func` whose arguments are all constants is computed when the program is
compiled, and replaced with its result; other calls run as usual. A failure (a division by zero…)
is then a compile error, as is a computation that does not end within a million steps or nests
more than 64 calls. The body only computes with numbers, booleans, characters and texts: its
parameters and locals, the operators, `if`, `switch`, `while`, `for`, `foreach` on a range,
`repeat`, the builtin functions and methods that only depend on their arguments, and other
`const func`s. Globals, lists, dicts, structures, lambdas, `try`, `throw` and `defer` are refused.
A `const func` whose calls are all computed is not compiled.

### Macros

Macros start with `#`:

```apica
#if debug
const LOG_LEVEL: uint! = 3
#else
const LOG_LEVEL: uint! = 1
#end

#deprecated("call `area` instead")
func surface(w: int!, h: int!): int! { return w * h }

#allow(unused, naming)
func Old_Helper() {}

func load() {
    #todo("handle a missing file")
}
```

- `#if debug` or `#if release` … `#else` … `#end` keeps one of the branches: the `debug` one,
  unless the program is built with `--release`. They can be nested, and the other branch is not
  compiled at all.
- `#deprecated`, or `#deprecated("message")`, written before a function, a structure, an
  enumeration, a flag, a member or a global, warns where it is used.
- `#allow(category, …)`, before a declaration or a statement, silences the warnings of these
  categories in it: `unused`, `naming`, `deprecated`, `dead_code`, `style`, `performance`,
  `suspicious`, or `all`.
- `#todo`, or `#todo("what")`, anywhere a statement or a declaration can be written, is a
  warning that no `#allow` silences, and an error when the program is built with `--release`.

### Resources

What the system loads for an application has its own type, written `builtin<…>`:
`builtin<spritesheet>` (`LoadSpritesheet2D`, `LoadAppIcon`), `builtin<font>`
(`LoadFont`, a font file or an image, and `APICA::DEFAULT_FONT` for the built-in one), `builtin<shader>`
(`LoadShader`), `builtin<sound>` (`LoadSound`), `builtin<file>` (`OpenFile`),
`builtin<canvas>` (`CreateCanvas`) and `builtin<timer>` (`After`, `Every`, `Tween`); colours are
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

#### Static members

A `static` member belongs to the structure, not to its instances:

```apica
struct Enemy {
    public static const MAX_LIFE: int! = 10
    public static var alive: int! = 0

    public var life: int! = Enemy.MAX_LIFE

    public constructor() { Enemy.alive++ }

    public static func wave(count: int!): list<struct<Enemy>!>! {
        var enemies: list<struct<Enemy>!>! = []
        for (var i = 0; i < count; i++) enemies.push(Enemy())
        return enemies
    }
}

entry init {
    const enemies = Enemy.wave(3)
    APICA::LognInfo(Enemy.alive, " / ", Enemy.MAX_LIFE)
}
```

- It is always written with the name of its structure, inside it too: `Enemy.alive`, neither
  `alive` nor `this.alive`. A static function has no `this`.
- `public` and `private` mean the same as for the other members.
- A static attribute is a global variable: its type can be left out when it has a value, and it
  is initialized where its structure is declared, before the globals that follow.
- The static members of an exported structure are reached through the import
  (`Game::Enemy.wave(3)`). Like any variable of another file, a static attribute is only
  modified by its own file.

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

### Documentation comments

The documentation follows [Doxygen](https://www.doxygen.nl/manual/docblocks.html). It is used
by `apic doc` and by the language server.

```apica
/**
 * @brief Length of a path.
 *
 * Adds the distances between the points, see `distance`.
 *
 * @param points The points, in order.
 * @param[in] scale Multiplies the result.
 * @return The length, in pixels.
 * @throws MathError when the result is too big
 * @note The points are not modified.
 */
export func path_length(points: list<int!>!, scale: int! = 1): int! {
    return points.length() as int! * scale
}

/// State of a door.
enum Door {
    Open,   ///< Lets everybody through.
    Closed, /**< Nobody passes. */
}
```

- `/** … */`, `/*! … */`, `///` and `//!` document the declaration right below them.
  `/**< … */`, `/*!< … */`, `///<` and `//!<` document what precedes them on the line: an
  attribute, a member of an enumeration, a parameter…
- Without any of those, the `//` comments right above a declaration are its documentation.
- Commands start with `@` or `\`: `@brief`, `@details`, `@param`, `@return`, `@retval`,
  `@throws`, `@note`, `@warning`, `@deprecated`, `@see`, `@since`, `@version`, `@date`,
  `@author`, `@copyright`, `@todo`, `@bug`, `@pre`, `@post`, `@invariant`, `@par`, `@example`,
  and `@code` … `@endcode`. Without `@brief`, the first paragraph is the short description.
- `@p name`, `@c value`, `@b word`, `@e word` and `@ref Item` apply to one word. `name()`,
  `#name` and `` `name` `` link to the item they name, `Alias::name` to an imported one.
- The text is in Markdown: lists, `` `code` ``, `**bold**`, `*italic*`, links and blocks of
  code between ```` ``` ````. HTML is shown as it is written.
- `@file` documents the file, and so does a first comment that belongs to no declaration.

## Pipeline

| Stage     | Folder                    | Role                                                                 |
| --------- | ------------------------- | -------------------------------------------------------------------- |
| Lexer     | `src/core/syntax/lexer/`  | Turns source text into tokens (UTF-8 aware)                          |
| Parser    | `src/core/syntax/parser/` | Builds the AST (`src/nodes/`) and reports syntax errors              |
| Program   | `src/core/program/`       | Loads the imported files, dependencies first                         |
| Analyzer  | `src/core/analyzer/`      | Scopes, types, mandatory blocks, unused symbols                      |
| Lints     | `src/core/lints/`         | Suspicious code: comparisons, branches, loops, recursion, references |
| Optimizer | `src/core/optimizer/`     | Constant folding, inlining, loop invariants, simplifications         |
| Emitter   | `src/core/emitter/`       | Writes the `.apb` bytecode                                           |
| Commands  | `src/core/commands/`      | The commands of `apic` and their tests                               |
| Docs      | `src/core/docs/`          | Reads the documentation comments, writes the page of `apic doc`      |
| LSP       | `src/core/lsp/`           | Diagnostics, hover, completion and semantic tokens over stdio        |

## Language server

`apic lsp` starts a JSON-RPC language server on stdin/stdout for `.apc` files:

- diagnostics, with unused symbols marked as unnecessary;
- hover with types, signatures and the [documentation](#documentation-comments) of the item;
- context-aware completion (`APICA::` builtins, `.` methods, the static members of a structure, types after `:` / `<` /
  `as`, `specs` fields, keyword snippets, symbols visible at the cursor);
- completion of the commands (`@param`, `@return`…) and of the names of the parameters inside a
  documentation comment;
- signature help while typing call arguments, with the documentation of each parameter;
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
in `tests/modules/`, and code that never runs, which compiles with warnings, in
`tests/warnings/`.

Every push to `main` runs the tests. When the version in `Cargo.toml` changes, it also
builds `apic` for every platform and publishes a release tagged `vX.Y.Z` with the
binaries attached. See [CHANGELOG.md](CHANGELOG.md) for the history.

## License

MIT — see [LICENSE](LICENSE).
