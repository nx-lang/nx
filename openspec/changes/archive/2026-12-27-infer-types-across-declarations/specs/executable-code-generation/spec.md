## ADDED Requirements

### Requirement: Generated TypeScript names an inferred type by its declaration
Generated TypeScript that spells an inferred type naming a record, union or component SHALL refer to the
declaration that the type comes from, whatever that name means in the module being generated, and SHALL
import it when another module declares it.

#### Scenario: A type the module does not import
- **WHEN** `a.nx` exports `type Palette = { red: int }` and a `palette` of that type, and `main.nx` imports only `palette` and has `export let get() = { palette }`
- **THEN** the TypeScript of `main.nx` SHALL import `Palette` from the module generated for `a.nx`, and SHALL type-check

#### Scenario: A type whose name is taken
- **WHEN** `main.nx` also declares `type Palette = { other: string }`
- **THEN** the result of `get` SHALL still be the `Palette` of `a.nx`

### Requirement: Generated values are ready when they are read
A generated module SHALL give a top-level value the result the IR runtimes give, wherever the values,
unions and environment values it reads are declared: a module SHALL emit what a value reads, directly or
through the functions it names, before the value, and SHALL otherwise keep declarations in source order.
Files that import each other have no loading order that suits both. There, a top-level value that reads
the other file, directly or through what it names in its own, SHALL be generated as a function of no
arguments that each reference calls, as a value that reads the environment is. So SHALL a value that names a
function which reads the value back, directly or through others.

#### Scenario: A value above what it reads
- **WHEN** a file has, in this order, `let card = <Card width={size} title={heading()} />`, `let size = 12`
  and `let heading() = { "Size " + size }`, and a caller loads its generated JavaScript
- **THEN** `card` SHALL have the width `12` and the title `Size 12`
- **AND** the generated TypeScript SHALL type-check

#### Scenario: Files that import each other
- **WHEN** `main.nx` has `export let a = { b + 1 }` and `export let c = 1`, `b.nx` has
  `export let b = { c + 1 }`, each imports the other, and a caller runs generated JavaScript that reads `a`
- **THEN** the result SHALL be `3`, as the IR runtimes give, whichever file loads first

#### Scenario: A value that holds a function reading it back
- **WHEN** a file has `let menu = <Menu count=2 pick={select} />`, `let select(i: int): int = { total + i }`
  and `let total: int = { menu.count + 1 }`, and a caller runs generated JavaScript that reads `total`
- **THEN** the result SHALL be `3`, as the IR runtimes give

## MODIFIED Requirements

### Requirement: Generated code evaluates environment values
Generated TypeScript and JavaScript SHALL evaluate `env.` reads, `provide` blocks, elements with `env.` attributes, bundles, `with`
steps and the entry module's provides with the results the native runtime gives, including the
`$env` field of component descriptors. A caller SHALL run a generated entry function in an
environment with the `nxWithEnvironment` helper, and component evaluation SHALL take an environment
through its options, made from root values with the `nxEnvironment` helper the generated program
exports; an evaluation given none SHALL run with no root values. A component descriptor's `$env`
SHALL be what the generated program's `enter` reads, so a host of generated code composes a child's
environment as a host of the TypeScript runtime does. Its entries SHALL have the runtime's shape,
except that a formula SHALL be a function of no arguments that closes over its captured locals and
reads the environment through the generated helpers, and SHALL hold the runtime's `module` and
`locals`, in place of its `declaration`, `node` and `fingerprint`; such an entry is meaningful only
to the generated program that made it. Serializing a generated formula with `JSON.stringify` SHALL
throw an error naming the environment value rather than drop the entry. The conformance comparison
with the IR runtimes SHALL compare a formula entry by its `value`, `path`, `module` and `locals`,
and by the values reads through it give, not by `declaration`, `node` or `fingerprint`. Because a
bundle's formulas are evaluated where a value is read, a top-level bundle evaluated when the
generated module loads SHALL still follow the environment of each read. A top-level value whose
evaluation can read the environment, directly or through the functions and values it names, SHALL be
generated as a function of no arguments, and each reference to it SHALL call it, so it is computed
in the environment of each read, as the IR runtimes compute it; any other top-level value SHALL
remain a constant evaluated when the module loads, unless what it reads rules that out
(see "Generated values are ready when they are read").

#### Scenario: A generated top-level value that reads the environment follows the read
- **WHEN** NX source declares `environment space: int = 4`, `environment gap: int = 0`,
  `let tv: int = { env.space * 3 }` and
  `let b() = { provide env.gap={tv} { provide env.space=1 { env.gap } } }`, and a caller runs the
  generated JavaScript for `b`
- **THEN** the result SHALL be `3`, as the IR runtimes give

#### Scenario: A generated function reads a provided value
- **WHEN** NX source declares `environment locale: string = "en-US"` and
  `let label() = { provide env.locale="fr-FR" { env.locale } }`, and a caller runs the generated
  JavaScript for `label`
- **THEN** the result SHALL be `"fr-FR"`

#### Scenario: A generated component reads a root value
- **WHEN** a caller evaluates a generated component whose body reads `env.colorMode` with an
  environment whose `colorMode` is `dark`
- **THEN** the generated output SHALL equal the native runtime's for the same environment

#### Scenario: A generated main-module theme follows a local mode
- **WHEN** the main module contains `provide env with brand`, `brand`'s `color` matches on
  `env.colorMode`, and generated JavaScript evaluates
  `let darkAccent() = { provide env.colorMode=dark { env.color.accent } }`
- **THEN** the result SHALL be `brand`'s dark accent, as in the IR runtimes

#### Scenario: A generated formula in `$env`
- **WHEN** generated JavaScript renders `<Card env.gap={env.space * 2} />`
- **THEN** the `Card` descriptor's `$env` entry for `gap` SHALL hold a function in `formula`
- **AND** entering the descriptor and reading `env.gap` under `env.space=1` SHALL give `2`
- **AND** `JSON.stringify` of the descriptor SHALL throw an error naming `gap`

### Requirement: Generated code reuses derived results within one call
Generated TypeScript and JavaScript SHALL reuse derived results within one call of a generated entry
function or one component evaluation under the rule the IR runtimes follow: a top-level value that
reads the environment, an environment value's default, an entry-module provide and a captured
formula SHALL be evaluated again only when an environment value the last evaluation read would now
be found from a different override, an entry-module bundle being kept for each value read. The
generated helpers SHALL carry an evaluation counter, off unless a test turns it on, that counts each
evaluation of a default, provide, formula or top-level value. The generated environment state SHALL
give each layer it pushes an identity of its own, and the kept results SHALL belong to that state.
`nxWithEnvironment` SHALL make a new state for each call, so no result is kept from one such call
to the next. A call made outside `nxWithEnvironment` runs in the module's own state, whose roots
never change and whose layers are numbered for its whole life, so a result kept there SHALL stay
valid for later calls in it, and a result kept for a layer SHALL be dropped with the layer. Reuse SHALL change no result.

#### Scenario: A generated default is evaluated once in one environment
- **WHEN** generated JavaScript evaluates
  `let both() = { [env.color.accent, env.color.surface] }`, where `color`'s default reads
  `env.colorMode`
- **THEN** `color`'s default SHALL be evaluated once, as the generated helpers' test-only
  evaluation counter shows
- **AND** the result SHALL equal the IR runtimes'

#### Scenario: A generated value follows a new override of what it reads
- **WHEN** NX source declares `environment space: int = 4`, `let tv: int = { env.space * 3 }` and
  `let pair() = { [tv, provide env.space=1 { tv }] }`, and a caller runs the generated JavaScript
  for `pair`
- **THEN** the result SHALL be `[12, 3]`, as the IR runtimes give
