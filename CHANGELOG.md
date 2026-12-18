# Changelog

All notable changes to `apica-compiler` are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [0.14.0]

Requires `apica-common` 0.14.0. The applications need `apica-system` 0.14.0.

### Added

- `set<T>`: values held once each.
- A list spread into the arguments of a call: `move(player, ...position)`.
- 147 builtin functions: interface, window, inputs, drawings, lights, images, sounds, rays, grids,
  saved data, JSON, CSV… The README of `apica-system` describes them.
- List methods `findIndex`, `findLast`, `count(f)`, `sort(f)`, `removeWhere`, `removeValue`, `swap`,
  `getOr`, `removeRange`, `insertAll`, `resize`, `reversed`, `sorted`, `shuffled`, `union`,
  `intersect` and `except`.
- Text methods `insert`, `capitalize`, `toTitleCase`, `reversed`, `lines`, `words`, `removePrefix`,
  `removeSuffix`, `replaceFirst`, `isAlphanumeric`, `isUpper`, `isLower`, `equalsIgnoreCase`,
  `compare`, `codePoint`, `truncate`, `center`, `matches` and `findAll`.
- `Enum.values()`, and `next()` and `previous()` on a member.
- The enumerations `APICA::Color`, `ScalingMode`, `CursorShape`, `InputDevice`, `MessageBoxKind`,
  `SoundGroup`, `Wave`, `AudioEffect`, `Direction`, `Weekday` and `Month`, `BlendMode.Multiply`, and
  the structures `APICA::Size`, `Point`, `Rect` and `RayHit`.

### Changed

- **Breaking**: the named colours are the members of `APICA::Color`: `APICA::WHITE` is now
  `APICA::Color.WHITE`.
- A `switch` with at least four literal cases goes straight to the right one.
- Attributes, elements, operations on numbers and loops take fewer instructions.
- `.apb` files are compressed: about half the size.

### Fixed

- A list, dict or set literal always takes the type of what receives it. In a `list<int!>` assigned
  after its declaration, the elements were `uint`s, and `list[0] -= 3` could give
  18446744073709551614.
- A null `int` variable given a literal holds an `int`, not a `uint`.
- `list == [1, 2]` compares the elements with the type of the list.

## [0.13.4]

Requires `apica-common` 0.13.0. The bytecode does not change.

### Changed

- A variable that is never changed after its declaration is replaced with its value.
- A calculation done several times in one statement is done once, when it is worth it.
- A value written to a variable that is never read afterwards is no longer written, and a variable
  that is no longer needed is no longer declared.
- `!(a < b)` is written `a >= b` on integers and characters, and `!(a && b)` as `!a || !b` when
  both sides can be negated.
- A jump that lands on another jump goes straight to its end.
- The statements that end every branch of an `if` are written once, after it.
- A `foreach` over a small constant range is written turn by turn.
- With `--release`, a function called only once is replaced with its body.
- Operations on known values are computed by the compiler, calls to plain functions included.
- `x as int!` on an `int!` gives `x`.
- `EnterScope` and `ExitScope` are no longer written.

## [0.13.3]

Requires `apica-common` 0.13.0. The bytecode does not change.

### Added

- `typealias Name = type`, used as `typealias<Name>`.
- `flag Name { … }`: members that are bits, combined with `|`, `&`, `^` and `~` into values of
  `flag<Name>`.
- `defer statement`: runs the statement when its block ends, whatever the way.
- `const func`: its calls with constant arguments are computed at compile time.
- Ranges in a `case`: `case 0..10:`.
- `repeat (count) body`.
- `?.` on instances: `enemy?.life`, `enemy?.hit()`.
- Spread in a list literal: `[...a, 4, ...b]`.
- Macros: `#if debug` / `#if release` … `#else` … `#end`, `#deprecated("message")`,
  `#allow(category, …)` and `#todo("what")`, a warning that is an error with `--release`.
- `apic build --release`: keeps the `#if release` code and leaves out the debug information.
- `apic lsp` marks the uses of deprecated declarations as such.

### Changed

- `@` and `@<` are no longer tokens.

### Fixed

- `list<list<int>>!` gives the `!` to the outer list, not the inner one.

## [0.13.2]

Requires `apica-common` 0.13.0. The bytecode does not change.

### Added

- Warnings:
  - a name that does not follow the conventions: PascalCase for the structures and the
    enumerations, camelCase for the functions and the methods, snake_case for the variables, the
    attributes, the parameters and the local constants, UPPER_CASE for the global and static
    constants;
  - an unused parameter of a lambda, member of an enumeration or import;
  - a cast that changes nothing (`x as int!` on an `int!`);
  - `!(a == b)`, an `if` that returns `true` or `false` according to its condition, a ternary
    that gives `true` or `false`;
  - an `else` after an `if` branch that always leaves;
  - a loop with an empty body, and `while (true) {}`, which never ends;
  - `?.` on a value that is never null;
  - a `default` that never runs because the cases handle every member of the enumeration;
  - a resource loaded or a timer created on every frame in `entry update`.
- The messages about a duplicate (declaration, `case`, key of a dict, condition) also point to
  the first one, and `apic lsp` gives it as related information.

### Fixed

- A function declared twice with fewer parameters no longer makes the compiler panic.

## [0.13.1]

Requires `apica-common` 0.13.0. The bytecode does not change.

### Added

- Errors, for programs that were accepted and could only fail or misbehave:
  - a value that can be null where a type that excludes it (`!`) is expected, at any depth
    (`list<int!>!` no longer accepts a `list<int>!`);
  - a `var` or `const` whose type excludes null and that has no value;
  - a cast that always fails, whatever the value (`[1] as int!`);
  - an operator applied to types that do not support it (`a + b` on two instances, `"a" < "b"`,
    `-text`, `x << 2` on a `float`, `name == 3`);
  - the comparison of values of two different enumerations;
  - a shift by a constant of 64 bits or more, 32 for a `char`;
  - two members of an enumeration with the same value;
  - a `break` or `continue` that leaves a `finally` block.
- Null checks: after `x != null` (or `x == null` with a `return`, `throw`, `break` or
  `continue`), with `&&`, `||` and `!`, in an `if`, a `while`, a `for` or a ternary, a nullable
  local, parameter or constant is non-null. So is a variable assigned a value that cannot be
  null, until it is assigned again.
- A value of type `any` (an element of a list of mixed values…) stored where a type is
  expected is converted at run time, and throws a `ConversionError` when it does not fit.

### Changed

- `x as T` is non-null when `x` is, whatever the nullability of `T`; `error.name()` is non-null
  on a non-null error; `? c : a : b` is nullable when either value is.

## [0.13.0]

Requires `apica-common` 0.13.0. The bytecode changes: the applications need `apica-system` 0.13.0.

### Added

- `apic doc [-i main.apc] [-o doc.html]`: writes the documentation of a program and of the files
  it imports into one HTML page, with its own style, a search field and links between the items.
- Doxygen comments: `/** … */`, `/*! … */`, `///`, `//!`, their trailing forms (`///<`,
  `/**< … */`…) and the commands `@brief`, `@param`, `@return`, `@throws`, `@note`, `@code`…,
  also written with `\`.
- `apic lsp`: the documentation is formatted in the hover, and shown for the parameters, the
  completion of members and of imported items, the hover of `Alias::item` and each parameter of
  the signature help.
- `apic lsp`: completion of the commands and of the names of the parameters inside a
  documentation comment.
- Warnings about the code that never runs because a condition is known at compile time: a branch
  of an `if`, of a ternary or of a `switch`, a `while` or `for` that is false from the start, a
  `foreach` over something empty.
- Errors, for what can only be a mistake:
  - a function or a lambda whose return type is not nullable and that can end without `return`;
  - an operation that always fails: a division or a modulo by zero, a negative shift, an
    operand that is null, an element missing from a literal or from a constant list or dict;
  - a `switch` on an enumeration that has no `default` and does not handle every member (and
    `null`, if the value can be null);
  - a reference to a constant given to a function that can modify it, or stored: the constant
    could be modified through it;
  - a function that calls itself on every path.
- Warnings about the code after a `return`, `throw`, `break`, `continue` or endless loop, about
  `=` in a condition, about an expression whose value is not used (`x == 3` on its own line) and
  about a key repeated in a dict literal.
- Warnings about:
  - the parameters and the `private` attributes and methods that nothing uses, unless their name
    starts with `_`;
  - the comparisons whose result is known: `x == x`, `x >= 0` on a `uint`, `null` compared with a
    type that is never null, `x > 5 && x < 2`;
  - the identical branches of an `if`, and a condition already tested by a previous `if`;
  - `x = x`, an `if` with an empty body, and an empty `catch`, unless its variable starts with `_`;
  - a loop whose condition depends on nothing that the loop changes;
  - `==` and `!=` on a computed float, and the overflows between integer constants.
- `apic lsp`: the code that never runs is faded out.
- Static members of the structures: `public static const MAX_LIFE: int! = 10`,
  `private static var alive`, `public static func wave(…)`, reached by `Enemy.MAX_LIFE` and
  `Enemy.wave(3)`.
- `do { … } while (condition)`. A condition that is false from the start (the loop runs only
  once) or never tested is a warning.
- The errors on an unknown name suggest the closest one: variables, functions, types, builtins,
  attributes, methods, members of an enumeration, parameters and imports.
- Builtins: `After`, `Every`, `Tween`, `CancelTimer` and `IsTimerActive`, with the enumeration
  `APICA::Easing`; `ParticleConfig`, `EmitParticles`, `DrawParticles`, `ClearParticles` and
  `GetParticleCount`; `FindPath`; `BindAction` and `IsActionPressed`, `IsActionJustPressed`,
  `IsActionReleased` and `IsActionJustReleased`.
- List methods `reduce`, `zip`, `groupBy` and `distinct`.

### Changed

- **Breaking**: the builtin methods have camelCase names, like the rest of the language:
  `to_upper` is now `toUpper`, `is_empty` is `isEmpty`, `remove_at` is `removeAt`, `stack_trace`
  is `stackTrace`, `bin_repr` is `binRepr`… The error on an old name gives the new one. The
  applications already compiled still run.
- A property (`text.length`) is compiled like the call of the method, by number instead of by name.
- The code of these warnings is not compiled, in `for`, `foreach` and `switch` too and whatever
  the type of the condition (`if (0)`, `if (null)`): only `if` and `while` on a boolean were
  simplified. `while (true)` and `for (;true;)` no longer test their condition, and
  `false && x` and `true || x` are constants.
- Neither are the code after a jump, the expressions that do nothing, the values replaced by a
  repeated key, the comparisons of the last `case` of a `switch` that handles every member of an
  enumeration, and the jumps and returns that nothing reaches.
- A call to a short function or method that only returns an expression is replaced with this
  expression: about 15 times faster in a loop that does little else.
- The constant lists and dicts used at each turn of a loop are built once, before it.
- The functions that only code that never runs calls are not compiled, nor are `x * 1`, `x + 0`,
  `!!b` and `b == true`, replaced with their operand when it has the same type.
- A constructor can assign an attribute in a `switch` that handles every member of an
  enumeration, without `default`.
- `apic lsp`: nothing else is completed inside a comment.
- The builtin functions and the reading methods called with constants are computed by the
  compiler (`APICA::Sqrt(2)`, `"a".toUpper()`, `LIST.length`). Conditions that depend on them
  are then known, and can be reported as always false.
- The calculations that give the same result at each turn of a loop are done once, before it.
- Each text is written once in the bytecode, and the operations on variables and constants, the
  comparisons that jump, the updates of a variable and the reads of an element are single
  instructions: loops run two to three times faster, and reading the elements of a list in a
  variable no longer copies the list.

### Fixed

- The value of an assignment to an element (`x = (list[i] = 3)`, `if (list[i] = 3)`) stopped the
  program with a `StackUnderflow`.

## [0.12.0]

Requires `apica-common` 0.12.0.

### Added

- `foreach (const item in collection)` and `foreach (const key, item in collection)`, for
  lists, dicts, strings and `any` values holding one of them. The collection is evaluated once,
  and changing it in the loop does not change the iteration.
- The builtin functions `MoveRectInTilemap`, `GetAnimationFrame`, `WorldToScreenX`,
  `WorldToScreenY`, `SetCameraBounds` and `SetCameraRotation`.
- `foreach (const item in &collection)`: the items are references to the elements of the
  list or the values of the dict, to modify them.
- `foreach (const i in start..end)`: the integers from `start` to the one before `end`,
  without building a list.
- `value ?? fallback`: the fallback when the value is null, evaluated only then. A fallback
  that can never be used is a warning.
- `&list[i]` and `&dict[key]`: references to an element of a list or a value of a dict.
- The instances and collections held by a collection are modified in place:
  `enemies[0].hp -= 1`, `enemies[0].hit(2)`, `grid[0].push(1)`.
- The bytecode holds the names and the lines of the source, shown in the stack trace of
  runtime errors. `apic build --no-debug` leaves them out.
- `apic lsp`: the `foreach` snippet.

### Changed

- `stack_trace` is a `list<string!>!` rather than a list of unknown elements.

### Fixed

- `grid[y][x] = v`, `grid[y][x] += v` and `grid[y][x]++` modify the inner list: they had no
  effect.
- `&` on a value that cannot be referenced (`&f()`) is a compile error: it produced an
  invalid bytecode.
- An instance can be modified through a reference held by an attribute or a collection, even
  a constant one: it was refused.
- `finally` also runs when a `return`, `break` or `continue` leaves the `try` or a `catch`,
  and when a `catch` throws: it was skipped.
- `value?.method()` is null when the value is null, without evaluating the arguments: it
  threw a `NullMethodError`.
- `list[f()] += 1`, `list[f()]++` and `grid[f()][0] = v` call `f` once: they called it twice.
- `numbers as list<float!>!` converts the numbers of the collection (in `apica-common`).

## [0.11.0]

Requires `apica-common` 0.11.0.

### Added

- `switch (value) { case a, b: …  default: … }`. Branches never fall through and need no
  `break`; `break` and `continue` in a branch act on the enclosing loop. A case value that
  cannot match, a repeated constant and a second `default` are errors. It compiles to
  comparisons and jumps: the bytecode has no new instruction.
- `break` or `continue` out of a loop, and `case` or `default` out of a `switch`, have
  their own error message.
- Completion snippets for `switch`, `case` and `default`.
- List methods taking a function of one element, named or lambda: `map` (the new list is
  typed after what the function returns), `filter`, `find`, `any`, `all`, and `sort_by`
  (modifying the list, ordered by the key the function returns). The parameter and the
  return type of the function are checked.
- Text builtins `DisplayTextAlignedAt` with the builtin enumeration `APICA::TextAlign`
  (`Left`, `Center`, `Right`), `DisplayTextWrappedAt` and `MeasureWrappedTextHeight`;
  `BeginClip` and `EndClip`.
- `SetBlendMode` with the builtin enumeration `APICA::BlendMode` (`Alpha`, `Additive`,
  `Subtract`).
- `CheckLinesCollision`, `CheckLineRectCollision`, `IsPointInPolygon`, `GetMouseDeltaX`,
  `GetMouseDeltaY` and `VibrateGamepad`.
- `UninstallApp`, `IsWindowFocused`, `GetAppName` and `GetOwnVersion`.
- File builtins `RenameFile`, `CopyFile`, `DirectoryExists` and `GetFileSize`.
- `SetShaderFloat`, `SetShaderColor`, `DrawTilemapAt`, `DrawSprite2DRegionAt`,
  `DrawGradientRectangleAt` and `SaveScreenshot`.
- `GetLastKeyPressed` (an `enum<APICA::Key>`, null when none) and `GetKeyName`.
- `MoveRect` and the builtin structure `APICA::MoveResult` it returns.
- `SetSoundPan`, `FadeMusic` and `GetMusicLength`.
- Completion of the error name `AppUninstallError`.

## [0.10.0]

Requires `apica-common` 0.10.0 (bytecode version 4).

### Added

- Resource types `builtin<spritesheet>`, `builtin<font>`, `builtin<shader>`,
  `builtin<sound>` and `builtin<file>`: what `LoadSpritesheet2D`, `LoadAppIcon`,
  `LoadFont`, `LoadShader`, `LoadSound` and `OpenFile` return, and what the builtins
  using them expect. They compile to `uint!` but only accept their own kind; a resource
  fits a `uint`, and `x as builtin<font>` turns a number into one.
- Builtin constant `APICA::DEFAULT_FONT`, the built-in font (`builtin<font>!`).
- Colour type `builtin<color>`: what `RGBColor`, `RGBAColor`, `HSVColor`, `LerpColor`,
  `ColorWithAlpha`, `GetSystemFavoriteColor` and the new `HexColor(argb)` return, and
  what every builtin taking a colour expects. `HexColor` with a literal is computed at
  compile time, and a value above `0xFFFFFFFF` is then an error.
- File builtins: `OpenFile(path, mode)` with the builtin enumeration `APICA::FileMode`,
  `CloseFile`, `ReadFile`, `ReadLine`, `WriteFile`, `WriteLine`, `FileExists`,
  `DeleteFile`, `ListFiles` and `CreateDirectory`.
- Methods `value.serialize()` (any value but a function, a reference, a type or an
  error, structure instances included) and `text.deserialize()` (gives `any`).
- String methods `repeat`, `pad_left`, `pad_right`, `char_at`, `chars`, `count`,
  `last_index_of`, `trim_start`, `trim_end`, and `is_digit`, `is_alpha`,
  `is_whitespace` (also on a `char`).
- List methods `join`, `slice`, `first`, `last`, `min`, `max`, `sum` (lists of
  numbers), `count`, `last_index_of`, and `extend`, `fill` (modifying the list);
  dictionary methods `get(key, default)` and `merge` (modifying the dictionary). They
  are typed after their receiver.
- Colour constants `APICA::WHITE`, `BLACK`, `TRANSPARENT`, `GRAY`, `LIGHT_GRAY`,
  `DARK_GRAY`, `RED`, `GREEN`, `BLUE`, `YELLOW`, `CYAN`, `MAGENTA`, `ORANGE`, `PURPLE`,
  `PINK` and `BROWN` (`builtin<color>!`).
- Input and window builtins: `GetCharPressed()` (the next character typed, `char`,
  null when none), gamepads `IsGamepadConnected`, `IsGamepadButtonPressed`,
  `IsGamepadButtonJustPressed`, `IsGamepadButtonJustReleased`, `IsGamepadButtonReleased`
  and `GetGamepadAxis` with the builtin enumerations `APICA::GamepadButton` and
  `APICA::GamepadAxis`, `SetFullscreen`, `IsFullscreen`, `SetCursorVisible`,
  `GetClipboardText` and `SetClipboardText`.
- Audio builtins `StopSound`, `SetSoundPitch`, `IsSoundPlaying`, `IsMusicPlaying`,
  `GetMusicPosition` and `SeekMusic`; colour builtins `GetColorRed`, `GetColorGreen`,
  `GetColorBlue`, `GetColorAlpha`, `LightenColor`, `DarkenColor` and `InvertColor`.
- Drawing builtins `DrawPixelAt`, `DrawPolygonAt(points, color)` and
  `DrawPolygonOutlineAt` (`points` is a `list<float!>` of x, y pairs), `DrawArcAt`
  and `DrawSectorAt`; canvases, of the new type `builtin<canvas>`: `CreateCanvas`,
  `UnloadCanvas`, `BeginCanvas`, `EndCanvas`, `ClearCanvas`, `DrawCanvasAt` and
  `DrawCanvasExAt`.
- Utility builtins `SmoothStep`, `Fract`, `Hypot`, `Remap`, `FormatFloat(x, decimals)`
  and `GetActualTimestamp()` (seconds); string methods `to_int`, `to_uint` and
  `to_float` (null when the text is not a number).
- `x as struct<Name>` casts directly, like `as enum<…>`.
- Language server: the resource types (completion, hover, highlighting), the file
  builtins, `FileMode`, `GamepadButton`, `GamepadAxis`, `DEFAULT_FONT`, the new
  builtins and methods, the element type of list parameters (`list<float!>`), and `FileError`,
  `SerializationError` and `DistribuableInstallError` among the error names.

### Changed

- `SetWindowClearColor(color)` takes a `builtin<color>` instead of three channels.
- Passing a plain number where a resource or a colour is expected is now an error: write
  `APICA::DEFAULT_FONT` instead of `0` for the built-in font. `builtin` can no longer
  name a function, a structure or an enumeration.

## [0.9.0]

Requires `apica-common` 0.9.0 (bytecode version 3).

### Added

- Random builtins: `RandomInt(min, max)`, `RandomUint(min, max)`, `RandomFloat()`,
  `RandomFloatRange(min, max)`, `RandomBool()`, `Chance(probability)` and
  `SetRandomSeed(seed)`.
- Maths builtins: `Abs`, `Sign`, `Min`, `Max` and `Clamp` take any non-null number and
  are typed after their arguments (`float`, else `int`, else `uint`); `Sqrt`, `Pow`,
  `Floor`, `Ceil`, `Round`, `Lerp`, `Sin`, `Cos`, `Tan`, `Atan2`, `ToRadians`,
  `ToDegrees`, `Distance` and `Angle` work on floats.
- Builtin constants `APICA::PI` and `APICA::TAU`, replaced by their value at compile
  time; assigning, incrementing or referencing them is an error.
- Conversion builtins: `ParseInt`, `ParseUint` and `ParseFloat` (nullable result);
  `x as string` turns any value into text.
- Mouse builtins: `GetMouseX`, `GetMouseY`, `GetMouseWheel` and
  `IsMouseButton(Just)Pressed` / `IsMouseButton(Just)Released`, with the builtin
  enumeration `APICA::MouseButton`.
- Language server: the new builtins, `MouseButton` and the constants in `APICA::`
  completion; numeric builtins shown as `number`; hover of the constants.
- Window, time and text builtins: `GetWindowWidth`, `GetWindowHeight`,
  `GetRendererWidth`, `GetRendererHeight`, `GetFPS`, `GetElapsedTime`,
  `MeasureTextWidth(font, text, size)` and `MeasureTextHeight`.
- Collision builtins: `CheckRectsCollision`, `CheckCirclesCollision`,
  `CheckCircleRectCollision`, `IsPointInRect` and `IsPointInCircle`.
- String methods `contains`, `starts_with`, `ends_with`, `index_of`, `to_upper`,
  `to_lower`, `trim`, `replace`, `substring` and `split`; list methods `contains`,
  `index_of`, `random_choice`, and `reverse`, `sort`, `shuffle` (modifying the list);
  dictionary methods `keys`, `values` and `has_key`. They are typed after their
  receiver, and the language server shows their parameters. Methods taking arguments
  compile to the new `BuiltinMethodCallWithArguments` opcode.
- Rendering builtins: `DrawSprite2DExAt(spritesheet, frame, x, y, width, height,
  rotation, flip_x, flip_y, tint)`, `DrawTriangleAt`, `DrawTriangleOutlineAt`,
  `SetCamera(x, y, zoom)`, `ResetCamera`, `GetMouseWorldX` and `GetMouseWorldY`.
- Colour builtins `RGBColor(red, green, blue)` and `RGBAColor(red, green, blue,
  alpha)`, returning a `uint!` `0xAARRGGBB`. With literal channels they are computed at
  compile time, and a channel above 255 is a compile error.
- Audio builtins: `LoadSound`, `UnloadSound`, `PlaySound`, `PlayMusic`, `StopMusic`,
  `PauseMusic`, `ResumeMusic`, `SetMusicVolume`, `SetMasterVolume` and
  `GetMasterVolume`.
- Colour builtins `HSVColor`, `LerpColor` and `ColorWithAlpha` (the latter computed
  at compile time with literal arguments, like `RGBColor`); `EaseIn`, `EaseOut`, `EaseInOut`,
  `Wrap` (typed after its arguments, like `Clamp`), `MoveTowards`, `Asin`, `Acos`,
  `Log`, `Exp` and `Noise2D`.
- `ShakeCamera`, `DisplayTextColoredAt`, `DrawRoundedRectangleAt` and
  `DrawRoundedRectangleOutlineAt`.

### Changed

- Programs are emitted in bytecode version 3: they need Apica 0.9.0 or later.
- Only `length`, `is_empty`, `name`, `details` and `stack_trace` can be read without
  parentheses: `n.bin_repr` used to compile and fail when the program ran.
- **Breaking:** colours are now `0xAARRGGBB` (see `apica-system`): `0xFF8800` is a
  transparent orange, write `0xFFFF8800` or `APICA::RGBColor(255, 136, 0)`. The test
  scripts were migrated.

### Fixed

- Integer literals were limited to 32 bits (`4294967296` or `0x1_0000_0000` was an
  error): they now take the full `uint` range, up to `18_446_744_073_709_551_615`.
  Float literals were rounded to 32-bit precision (`0.1` was `0.10000000149…`): they
  now keep their double precision, and an infinite one (`1e400`) is an error.

## [0.8.1]

### Fixed

- Language server semantic tokens: structure names (declarations, constructor calls),
  attributes, enumeration names and members are now colored; imported items
  (`Alias::Name`) and the members of imported structures are colored too. `struct<…>`
  and `enum<…>` are types. Keywords (`struct`, `enum`, `public`, `private`,
  `constructor`, `this`) are left to the editor's grammar, like `var` or `func`.

## [0.8.0]

Requires `apica-common` 0.8.0 (bytecode version 2).

### Added

- Structures: `struct Name { … }` with `public` / `private` attributes (`var` or
  `const`, with an optional default value) and methods, and constructors overloaded by
  their number of parameters. `this` gives access to the instance in constructors and
  methods; the type of an instance is `struct<Name>`. `export struct` exports one.
- Compile-time checks: at least one constructor per structure, a visibility on every
  member, private members only used by their structure, non-nullable attributes without
  default value assigned by every constructor, constant attributes assigned once by a
  constructor, no `return` in a constructor, no modifying method called on a constant or
  a temporary instance.
- `&instance.attribute` gives a reference to an attribute.
- Language server: completion of attributes and methods after `instance.` (private ones
  after `this.`), `struct<…>` types, the `struct`, `constructor`, `public`, `private` and
  `this` keywords, hover of structures and attributes, structures in the outline.
- Shape builtins: `DrawRectangleAt(x, y, width, height, color)`,
  `DrawRectangleOutlineAt`, `DrawCircleAt(x, y, radius, color)`, `DrawCircleOutlineAt`,
  `DrawEllipseAt(x, y, radius_x, radius_y, color)`, `DrawEllipseOutlineAt` and
  `DrawLineAt(x1, y1, x2, y2, thickness, color)`.
- `icon` spec: path of the application's icon image, relative to its directory (an
  absolute path or one with `..` is an error).
- Builtin structure `APICA::AppInfo` (read-only attributes: `name` and one per spec).
  `APICA::GetInstalledApps()` returns `list<struct<APICA::AppInfo>!>!` instead of the
  names.
- Builtins `LoadAppIcon(app_name)` and `DrawSprite2DScaledAt(spritesheet, frame, x, y,
  width, height)`.
- Collection methods that modify their receiver: `push`, `insert`, `pop`, `remove_at`
  and `clear` on lists, `push`, `pop` and `clear` on strings, `remove` and `clear` on
  dictionaries. Their arguments and result are typed against the receiver, which must
  be a variable, an attribute or a reference (not a constant or a temporary value).

### Fixed

- Statements whose value is unused (`x = 1`, `f()`, `x++`…) no longer leave it on the
  VM stack: a loop of more than about 16 000 iterations used to end in a stack overflow.
- `value.` followed by `}` or `)` (an expression being typed) no longer swallows the
  closing token, which broke the analysis of the rest of the file.

## [0.7.0]

Requires `apica-common` 0.7.0.

### Added

- Builtins `APICA::GetInstalledApps(): list<string!>!` and
  `APICA::GetAppVersion(app_name: string!): string` (both require the `MENU` right).

### Changed

- `BuiltinFunctionInfo::return_enum` becomes `return_detail` (`ReturnDetail`): a builtin
  function can return an enumeration or a typed list; language server signatures show
  `enum<…>` and `list<…>` for parameters and results.
- Module prefixes are built from `SOURCE_EXTENSION` instead of a hard-coded `.apc`.
- The language server colors builtin functions, methods and the `error` constructor
  through a single branch.
- Clippy cleanup (collapsed `if`, `strip_prefix`, `str::parse`).

### Removed

- The unused `Severity::Success` and `Severity::Information` diagnostic levels.
- The unreachable "unknown specification" branch of the parser.

## [0.6.0]

Requires `apica-common` 0.6.0.

### Added

- `apic pack -i <file.apb> [-a "dir1;dir2"] [-o <path/NAME.apd>]` packages a bytecode
  file and its asset directories into an Apica Distribuable: a ZIP archive holding
  `<NAME>.apb` and the directories. The output defaults to the input with `.apd`.
- Builtin `APICA::LoadNewApicaDistribuable(): string` (requires the `MENU` right):
  installs an `.apd` file picked by the user and returns the name of the installed
  application, `null` if the user cancelled.
- System settings builtins: `APICA::SetSystemBirthday(birthday: string!)` (`"MM-DD"`),
  `APICA::SetSystemHourFormat(hour_format: enum<APICA::HourFormat>!)` and
  `APICA::SetSystemFavoriteColor(color: uint!)` (`0xRRGGBB`), which require the `MENU`
  right, and `APICA::GetSystemBirthday(): string` (`null` until set),
  `APICA::GetSystemHourFormat(): enum<APICA::HourFormat>!` and
  `APICA::GetSystemFavoriteColor(): uint!`.
- Builtin enumeration `APICA::HourFormat` (`H12`, `H24`), with completion, hover and
  highlighting in the language server like `APICA::Key`.
- A builtin function can return an enumeration (`BuiltinFunctionInfo::return_enum`);
  language server signatures show `enum<…>` for enumeration parameters and results.

## [0.5.1]

### Fixed

- `apic lsp` accepts `--stdio`, which language clients (such as the VS Code extension)
  add to the server command: the server used to exit with `Invalid option`.
- The language server no longer reports a missing `specs` block or missing entrypoints
  (`entry init`, `entry update`, `entry quit`): library files and files other than the
  main one used to show these errors. They are still reported when compiling.

## [0.5.0]

Requires `apica-common` 0.5.0.

### Added

- Function types `function<return, param…>`: the first type is the return type
  (`null` for a function that returns nothing), the others are the parameter types. A
  variadic parameter `args<T>` appears as `list<T>!`.
- `lambda(params): type { body }` expressions. A lambda does not capture: its body only
  sees its parameters, the globals and the functions; using a local of the enclosing
  code is a compile error. Lambda parameters cannot have default values.
- User functions can be used as values (`const f = square`) and passed, returned or
  stored like any value. A `function<null, …>` accepts any function with the same
  parameters and ignores its result.
- Calls through function values: `f(x)` when `f` is a variable (a variable shadows a
  function of the same name), and on any call, index or lambda expression
  (`fns[0](1)`, `make()(2)`, `lambda(): int! { return 1 }()`). Arguments are positional
  and all required. Calling an `any` value requires a cast to a `function<…>` type.
- Language server: `lambda` snippet, and signature help for calls through function
  variables.
- Enumerations: `enum Color { Blue, Red = 0x23, Green }` at top level. Members are
  `uint` constants (0 first, then the previous value plus one; explicit values are
  constant expressions) read with `Color.Red`, of type `enum<Color>`. Enumerations only
  exist at compile time: their values compile to `uint` literals.
- `enum<Name>` only accepts values of that enumeration; its values are plain `uint`
  for every other numeric type, and arithmetic on them gives numbers.
- `value as enum<Name>`: a literal is checked at compile time; any other value is
  checked at runtime by a function generated for the enumeration, which throws a
  `CastError` when no member has that value (`null` stays `null`).
- Language server: completion of enumeration members after `Name.`, hover, outline and
  `enum` snippet.

- Imports: `import ( "src/maths/utils.apc" as MathUtils, export "…" as Other )` (or
  `import "…" as Name`) at top level. Paths are relative to the project root, the
  directory the compiler runs from. Exported items are reached as `MathUtils::cos(12)`,
  `MathUtils::PI`, `MathUtils::Color.Red`, `enum<MathUtils::Color>`, and re-exported
  imports as `MathUtils::Other::name`.
- `export` before a top-level `var`, `const`, `func` or `enum` (and before an import
  entry) makes it visible from the files importing the file. Everything else stays
  private to its file, so names of different files never clash.
- Imported files are compiled into the same bytecode, dependencies first: their globals
  are initialized before the code importing them. A file imported several times is
  loaded once. Import cycles, missing files, duplicate aliases, `specs` or entrypoints
  in an imported file, unexported or unknown names are compile errors, and an imported
  variable cannot be assigned from another file.
- Diagnostics of each file are shown under its path. The language server resolves
  imports from the workspace root (unsaved open files included), reports the errors of
  an imported file on its import, completes exported names after `Alias::` and shows
  the imported path on hover.

### Changed

- **Breaking:** `import` and `export` are keywords.
- **Breaking:** the `APICA::KEY_*` constants are replaced by the builtin enumeration
  `APICA::Key` (`APICA::KEY_SPACE` becomes `APICA::Key.Space`, `KEY_LSHIFT` becomes
  `Key.LeftShift`, `KEY_0` becomes `Key.Digit0`…). `IsKeyPressed`, `IsKeyJustPressed`,
  `IsKeyReleased` and `IsKeyJustReleased` take an `enum<APICA::Key>!` instead of a
  `uint`. The key values are unchanged.

### Fixed

- `return` with no value followed by `}` on the same line (`{ return }`) no longer
  reports a syntax error.
- A `global` variable declared inside an entrypoint or a function is found by the other
  entrypoints and functions (they used to read another slot, and got `null`).

## [0.4.0]

First tracked release. Complete rewrite of the compiler on top of `apica-common` 0.4.0:
the lexer, parser, analyzer, emitter and language server are rewritten, and the AST
nodes are reorganised by category.

### Added

#### Language

- Declarations: `specs` block, `entry init` / `update` / `quit`, `func` with typed
  parameters, default values and return types, `var` / `const`, `global` variables.
- Types with explicit non-nullability (`int!`, `list<int!>!`), generics
  (`list<…>`, `dict<…, …>`) and `reference<…>`.
- Literals: integers (decimal, hexadecimal, octal, binary), floats with exponents,
  characters, strings, raw strings (`` `…` ``), formatted strings
  (`$"x = {x}"`, with `{{` / `}}` for literal braces), list literals
  (`[…]`), dictionary literals (`["k": v]`, `[:]`), `null`, `true` / `false`.
- Control flow: `if` / `else if` / `else`, `while`, `for`, `break`, `continue`,
  `return`, `try` / `catch (e: ErrorName)` / `finally`, `throw`.
- Errors: `error(name: string!, details: string = null): error!` creates an error value
  (compiled to the `BuildError` opcode). `throw` only accepts `error` values, and
  `catch (e: Name)` catches errors whose name is `Name`, including custom ones.
  `error` and the other builtin type names cannot be used as function names.
- Expressions: unary, binary and ternary operators, compound assignments,
  prefix / postfix increments and decrements, indexing (including negative indices),
  references (`&x`) and dereferences (`*x`), casts (`x as float`,
  `x as typeof<…>`), `typeof<…>`, prefix ternary (`? cond : a : b`).
- Function call arguments and parenthesised expressions can span several lines,
  with an optional trailing comma.
- Blocks can be written on a single line: a closing `}` also ends a statement
  (`func f(): int! { return 1 }`).
- Calls to user functions, to builtin functions of the `APICA::` package and to
  builtin methods (`length`, `is_empty`, `bin_repr`, `oct_repr`, `hex_repr`, `name`,
  `details`, `stack_trace`).

#### Analyzer

- Scope and symbol resolution, type checking and assignability, function signature
  checks (duplicates, arguments, default parameters).
- Checks for the mandatory `specs` block (`id`, `title`, `version`) and the three
  entrypoints.
- Warnings for unused variables, constants, globals and functions.
- Constant folding of unary and binary operations on literals, and of casts applied
  to literals: an impossible cast such as `"12" as int` is a compile error.

#### Emitter

- Variables are resolved through lexical scopes: names declared in a block, a
  function or an entrypoint no longer leak into later code, so a name reused in
  another function or `catch` clause cannot overwrite a live variable.
- Calls use the index the VM assigns to emitted functions, so removing an unused
  function no longer shifts the calls to the functions declared after it.
- `continue` inside a `for` loop jumps to the step expression instead of the
  condition (it used to skip the step and loop forever).
- `++` / `--` through a reference (`(*r)++`) or on an indexed element (`list[i]++`)
  are lowered to explicit assignments, so the target is actually updated.
- Values stored into a numeric slot (declaration, argument, default value, `return`)
  are converted to its type: `const x: int! = 0` holds an `int`, so `~x == -1`.
  Literals are converted at compile time, other values with a `Cast`.
- `finally` also runs when no `catch` clause matches, before the error is rethrown.

#### Command line

- `apic init`: creates `src/`, `assets/` and a starter `src/main.apc`.
- `apic build -i <path> -o <path>`, with `--nodes` (prints the AST) and `--werror`
  (treats warnings as errors).
- `apic version`, `apic help`.

#### Diagnostics

- Error and warning reports with source excerpt, multi-line spans and correct column
  alignment for UTF-8 text.
- Types in messages use `apica-common`'s `repr_type`, with their full nullability:
  ``Argument for `a` in `f` expects <int!>, got <string!>``.

#### Language server

- `apic lsp`: zero-dependency JSON-RPC server over stdio, using UTF-16 positions:
  - diagnostics, with unused symbols tagged as unnecessary;
  - hover with types, function signatures (including default values) and `//` doc
    comments;
  - context-aware completion: builtins after `APICA::`, methods after `.`, types and
    error names after `:` / `<` / `as`, `specs` fields, keyword snippets, and only the
    symbols visible at the cursor;
  - signature help with the active parameter;
  - go to definition, find references, document highlights, rename (with validation
    of the new name);
  - document outline (specs fields, functions, entrypoints, globals);
  - semantic tokens for parameters, constants (`readonly`), declarations and builtins
    (`defaultLibrary`), also inside formatted strings.
- The analyzer records every symbol declaration and reference, so the language server
  resolves names by scope instead of by name.

#### Tooling

- `tests/compile_scripts.rs`: every `tests/apc/**/*.apc` file must compile with
  `--werror`.
- GitHub Actions workflow `release.yml`: on every push to `main`, it runs
  `cargo test --all-targets --locked`. When the version in `Cargo.toml` changes, it
  builds `apic` for Linux, Windows and macOS (x64 and ARM64) and publishes a `vX.Y.Z`
  release with the binaries.
- MIT license declared in `Cargo.toml`.

### Changed

- `apica-common` is now pulled from GitHub at tag `v0.4.2` (adds `BuildError` and the
  `<type>` representation used in messages).
- The crate only builds the `apic` binary.
- The only dependency is `apica-common`: `bitflags`, `lsp-server`, `lsp-types` and
  `serde_json` are removed. The language server and JSON handling are implemented
  by hand.

### Removed

- The previous module layout: `core::analyzer::*` (split checks), `core::commands::*`,
  `core::context::*`, `utils::info`, `utils::modifiers`, `utils::diag`, `utils::chars`
  and the old `nodes::specials` nodes.
- The previous `ci-cd.yml` workflow (replaced by `release.yml`).

[Unreleased]: https://github.com/LucaStarz/apica-compiler/compare/v0.13.3...HEAD
[0.13.3]: https://github.com/LucaStarz/apica-compiler/releases/tag/v0.13.3
[0.13.2]: https://github.com/LucaStarz/apica-compiler/releases/tag/v0.13.2
[0.13.1]: https://github.com/LucaStarz/apica-compiler/releases/tag/v0.13.1
[0.13.0]: https://github.com/LucaStarz/apica-compiler/releases/tag/v0.13.0
[0.12.0]: https://github.com/LucaStarz/apica-compiler/releases/tag/v0.12.0
[0.11.0]: https://github.com/LucaStarz/apica-compiler/releases/tag/v0.11.0
[0.10.0]: https://github.com/LucaStarz/apica-compiler/releases/tag/v0.10.0
[0.9.0]: https://github.com/LucaStarz/apica-compiler/releases/tag/v0.9.0
[0.8.1]: https://github.com/LucaStarz/apica-compiler/releases/tag/v0.8.1
[0.8.0]: https://github.com/LucaStarz/apica-compiler/releases/tag/v0.8.0
[0.7.0]: https://github.com/LucaStarz/apica-compiler/releases/tag/v0.7.0
[0.6.0]: https://github.com/LucaStarz/apica-compiler/releases/tag/v0.6.0
[0.5.1]: https://github.com/LucaStarz/apica-compiler/releases/tag/v0.5.1
[0.5.0]: https://github.com/LucaStarz/apica-compiler/releases/tag/v0.5.0
[0.4.0]: https://github.com/LucaStarz/apica-compiler/releases/tag/v0.4.0
