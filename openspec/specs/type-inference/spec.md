# type-inference Specification

## Purpose
How a `let` or function without a written type gets one: from its value or body, wherever it is read, in the order
declarations read each other across files; when a cycle needs a written type; and what a library's inferred types
mean to the programs that import it.
## Requirements
### Requirement: A declaration without a type has the type of its value everywhere
A top-level `let` without a type annotation SHALL have the type inferred from its value, and a function
without a result type SHALL have the result type inferred from its body, wherever it is read: above or
below its declaration, in another file of the workspace or library, and in a file that imports its library.
This SHALL hold for a value, for a function called as `f()` or as an element, and for a function read as a
value, also through an import alias. What the checker accepts, what it reports and the types it finds SHALL
be what they would be had the inferred type been written, whether or not the reading file can name that
type, and SHALL NOT depend on the order of declarations or files. The IR SHALL NOT carry an inferred type
as a declared one.

This SHALL NOT infer a type from how a declaration is used, and SHALL NOT make a type optional where one is
required today.

#### Scenario: A color in another file
- **WHEN** `colors.nx` has `export let red = #f00` and a file that imports it writes `fill={red}` at a `Paint` whose `color` case is implicit
- **THEN** it SHALL be `Paint.color` with that color

#### Scenario: A value declared further down
- **WHEN** a file has `let w: int = {title}` and, below it, `let title = "hi"`
- **THEN** `w` SHALL be reported as expecting `int` and finding `string`
- **AND** the same SHALL be reported when `title` is in another file

#### Scenario: An operator
- **WHEN** a file has `let label = {"v" + n}` and, below it, `let n = 5`
- **THEN** `label` SHALL be the string `v5`

#### Scenario: A division
- **WHEN** a record's `x: float64` is given `{n / 2}`, and `let n = 5` is below it or in another file
- **THEN** `x` SHALL be 2, as it is when `n` is above it
- **AND** `let h = {n / 2}` SHALL be 2 too

#### Scenario: A function above its declaration
- **WHEN** a file has `let a: int = { f() }`, then `let g(): int = { f() }`, then `let f() = { 1 }`
- **THEN** it SHALL be accepted
- **AND** with `let f() = { "x" }`, `a` and `g` SHALL each be reported as finding `string`
- **AND** the same SHALL hold when `f` is in another file

#### Scenario: A value and a default below a function
- **WHEN** a file has `let f() = { 2 }`, and below it `let v = { f() + 1 }` and `type R = { a: int = { f() } }`
- **THEN** it SHALL be accepted, and `v` SHALL be 3

#### Scenario: Behind an import alias
- **WHEN** a file has `import "./ui.nx" as q`, where `ui.nx` has `export let red = #f00` and `export let size() = { 3 }`
- **THEN** `{q.red}` SHALL be a `Color` and `{q.size()}` an `int`

#### Scenario: A function called as an element
- **WHEN** `ui.nx` has `export let <Title/> = <Text t="x" />` with `Text` extending `UI`, and another file writes `<Box kid=<Title/> />` with `kid` typed `UI`
- **THEN** it SHALL be accepted

#### Scenario: A match and a `with`
- **WHEN** a file has `let n = {if s is { on => 1 off => 2 }}` and `let q = {p with { a=3 }}`, and below them `let s = {if ready { State.on } else { State.off }}`, with `ready: boolean`, and `let p = <P a=1 />`
- **THEN** `on` SHALL be the case of `State`, and `q` SHALL be a `P` with 3

#### Scenario: Through several declarations and files
- **WHEN** `a.nx` has `export let x = {y}`, `b.nx` has `export let y = {z}` and `export let z = 3`, and the two files import each other
- **THEN** `x` SHALL be an `int` in every file

#### Scenario: A type the file does not import
- **WHEN** a file imports only `palette` from a file that has `export let palette = <Palette red=#f00 />`
- **THEN** `{palette.red}` SHALL be a `Color` there, and `{palette.blue}` SHALL be reported as an unknown field

#### Scenario: Hover
- **WHEN** the author hovers `red` in a file that imports it from another
- **THEN** the text SHALL show its type

#### Scenario: A type that is not in the value
- **WHEN** a file has `let gap = 12px`, or `let mode = dark`
- **THEN** each SHALL still be an error that asks for a type

### Requirement: A cycle needs a written type
The system SHALL report `inferred-type-cycle` where a declaration without a type reads itself, directly
or through other declarations without a type. Any use by name in a declaration's own source SHALL count as
reading, parameter defaults included, except of a name that a parameter or local binding shadows. Reading a
declaration with a written type SHALL NOT continue the cycle, and neither SHALL using a component, a
record or an environment value.

Declarations that all reach each other SHALL be reported once, at the first of them in file and source
order, naming the declarations of one cycle through it. When a function is on that cycle the message SHALL
suggest a type annotation; when only values are, it SHALL say that the value reads itself, and that a type
annotation allows it.

The declarations on a cycle SHALL still be checked, reading each other, and themselves, as unknown.

#### Scenario: A recursive function
- **WHEN** a file has `let fact(n: int) = { if n == 0 { 1 } else { n * fact(n - 1) } }`
- **THEN** it SHALL be one error that asks for the result type of `fact`
- **AND** with `let fact(n: int): int = …` it SHALL be accepted

#### Scenario: Two functions
- **WHEN** `even` and `odd` call each other and neither has a result type
- **THEN** there SHALL be one error, at the one declared first, that names both
- **AND** a result type on either SHALL be enough

#### Scenario: Two values
- **WHEN** a file has `let a = {b}` and `let b = {a}`
- **THEN** there SHALL be one error, saying that `a` reads itself through `b`
- **AND** with `let a: int = { if false { b } else { 1 } }` it SHALL be accepted, and `a` SHALL be 1

#### Scenario: Across files
- **WHEN** the two values of a cycle are in two files that import each other
- **THEN** there SHALL be one error, in one of the files, that names both

#### Scenario: Another mistake on the cycle
- **WHEN** a recursive function without a result type also reads `nope`, which doesn't exist
- **THEN** both SHALL be reported

#### Scenario: Not a cycle
- **WHEN** a file has `let dot = <Dot/>` and `component <Dot/> = { <b>{size}</b> }`, whose body reads `size`, and `let size = { width(dot) }` with `let width(d: Dot): int = { 1 }`
- **THEN** no `inferred-type-cycle` SHALL be reported

### Requirement: One mistake is reported once
A declaration whose type can't be inferred because of an error in it SHALL be reported where that error
is. What reads the declaration SHALL NOT be reported because its type is missing, in the same file, in
another file or through further declarations. A diagnostic SHALL NOT show a placeholder in place of a type.

#### Scenario: A mistake in another file
- **WHEN** `a.nx` has `export let x = {nope}`, with no `nope`, and another file writes `width={x}` at a union with an implicit case and `{x > 1s}`
- **THEN** the only error SHALL be the undefined name in `a.nx`

#### Scenario: What reads a cycle
- **WHEN** a file has `let a = {b}`, `let b = {a}` and `let c: int = {a}`
- **THEN** the only error SHALL be the cycle

### Requirement: A type from a library is the type the library means
The inferred type of a library's declaration SHALL be the one it has in the library. It SHALL NOT depend on
what the importing file imports or declares, nor on a type of the same name elsewhere in the library.

#### Scenario: Two types with one name
- **WHEN** a library file has `export let red = {palette.red}`, whose type is another library's `Color`, and a sibling file declares its own `Color`
- **THEN** an importer SHALL see `red` as the other library's `Color`

