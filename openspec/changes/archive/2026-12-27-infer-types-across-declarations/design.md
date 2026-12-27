## Context

Each file is checked on its own, in one pass (`InferenceContext` in `crates/nx-types/src/infer.rs`):

1. Functions get signatures. One without a result type gets a placeholder type, `T0`.
2. Values are inferred from top to bottom, so a value reads the ones below it as unknown.
3. Record and union defaults, then function and component bodies, are checked. By now values are known,
   but functions further down are still `T0`.

Another file in the workspace is visible as source, so it supplies written types only. A library supplies
an interface built from its checked files, where an inferred type is turned back into the source form of
a type. That form is a name, read later as if the library's file had written it, though that file may not
import the type, or may see another one with that name. A type that can't be turned back, because it was
unknown, takes its declaration out of the interface.

An unknown value fits everywhere, so that one mistake isn't reported twice. `T0` fits nowhere. That is
why values are let through and calls are rejected. Values and defaults are checked before any function
body, so there a call of an untyped function is rejected even below it.

## How others do it

| Language | Order and files | Cycles |
| --- | --- | --- |
| TypeScript | On demand, across files | An error that asks for a type (7022, 7023), where the type really depends on itself |
| Kotlin, Scala | On demand, across files | An error that asks for a type |
| Swift | Values on demand, across files; functions must state their result | An error, for values |
| F# | Top to bottom, files in a listed order | Allowed within a `rec` group, by unification |

NX already lets declarations be used in any order and lets files import each other, so the first two rows
fit.

## Decisions

### 1. Work out types in the order declarations read each other

A step before checking looks at every top-level `let` without a type, values and functions, in all files
of the workspace, or of the library being built. For each it lists the others that its source reads.
Those with a written type are left out, since their type is known without looking inside. This gives a
graph; its strongly connected groups, in dependency order, are the order to infer in. Everything else is
checked afterwards, as now.

"Reads" means any use by name in the declaration's own source, after scoping: a parameter named `red` isn't
the top-level `red`. A name behind an import alias (`q.red`, `<q.Title/>`) and a tag that names a
function-typed value (`<h x=1 />`) are uses like any other. It follows neither a component, record, or
environment value, whose types are written, nor a bare name such as `fill=none`, which can only be a case.

Whether a tag reads a value can depend on the value's type: `<footer/>` calls a value `footer` that is a function,
and is the plain element where it isn't. A tag that names a value therefore counts as a read for the order, but
not for a cycle. A circle that only such tags close is inferred as if they were elements. If one of the values
turns out to be a function that a tag before it calls, which is rare, everything is inferred again with that
known, and a real cycle is reported.

Alternatives:

- **On demand**, inferring `red` when something reads it. The order comes for free, but the checker would
  have to stop in the middle of one declaration and start on another, and its scopes, narrowings and
  current component are fields of the context. A list worked out first leaves inference as it is.
- **Ask for a type on every export.** TypeScript has this as an option (`isolatedDeclarations`), so that files can
  be checked in parallel. It is simple, but `export let red = #f00` is the case that prompted this,
  and it leaves order within a file unsolved.
- **Order files, not declarations.** Two files may import each other without any cycle between
  their values.

### 2. Files are checked together

The contexts of all files live until the end. Unannotated declarations are inferred in the graph's order,
each in its own file's context, and the type goes into one table keyed by file and definition. Then each
file is checked, reading types of its own and of other files' declarations from that table. So nothing
is inferred twice, and each diagnostic comes up once. Analyzing a single source is the same with one file.

The editor already analyzes the whole workspace after an edit, so there is no cache by file to
invalidate.

### 3. A cycle asks for a type

`fact` could get `int` from its first branch, then be checked with that. It would take a second, discarded
pass over the group, repeated until the types settle, and a rule for when they don't. A result type on a
recursive function is short, documents it, and is what Kotlin and Scala ask for. TypeScript is a little
looser: it accepts `n * fact(n - 1)`, since a product is a number whatever `fact` returns. Allowing more later
breaks nothing.

The rule is about reading, not about whether the type really needs it. In `let tree(n: int) = { … <div>{tree(n
- 1)}</div> … }` the result is a `div` whatever `tree` returns, but "a function that calls itself needs a
result type" is easier to know than "unless the call is inside an element". The cost is that such functions
work today and will need a type. Three are in this repository, all in tests or conformance programs.

One error is reported for each group, at the declaration that comes first, with one cycle through it
spelled out. Each declaration of the group is still checked, with the group's members read as unknown,
so other mistakes in it are reported and hover works inside it. What reads the group is silent about it.
When a cycle has only values, it usually never finishes, so the message says first that `a` reads itself,
and then that a type lets it be used if that is meant.

### 4. A type crosses files as the type, not as its name

The table holds the checker's own types, which carry where each record and union is declared. A library's
interface item says that its type is inferred, and the importer takes it from the library's checked file,
which the library already keeps. The code that turns a type back into source form (`type_to_type_ref` and
its helpers) goes away, and with it the missing declarations and the mixed-up names. Written types still
cross as source, read in the file that wrote them.

Calling a library's function as an element reads its written result type in the calling file by mistake,
where `f()` reads it in the library's. It gets the same fix.

An inherited property's type is lost in a similar way: every property of a component is read in the file
that declares the component, though each one already records the file that wrote it. The check of an
element's properties will use that record, as the check of the component's own body does.

### 5. Unknown means that an error was reported

After this, a value has no type only if something is wrong with it, or with what it reads, and that has
been reported. So:

- What reads such a value stays silent, also in another file.
- `T0` and the type variable behind it are removed.
- `implicit-case-without-type`, `unit-literal-without-type` and `spread-without-type` no longer happen for an
  unannotated value or call. `let gap = 12px` keeps the second, and a spread of a type's name the third. The
  check behind them stays, and runs when no file of the analysis has an error. It catches a gap in the
  checker, and it is what a caller gets who analyzes one file alone while a peer of it has untyped
  declarations: there, asking for a type is still the right answer.

### 6. Generated TypeScript follows the declaration

A signature in generated TypeScript spells an inferred type by its name, looked up in the current file. With
types crossing files, `let get() = { palette }` can have a type that the file doesn't import, or one whose
name it uses for something else. The emitter will find the type by its declaring origin and import it, under
an alias, as it does for other references. The type arguments of a generic record are spelled too.

Values need an order there as well. A generated `const` can't be read before its line has run, so `let card =
<Card width={size} />` above `let size = 12` fails when the module loads, as it already does with the types
written out. A module will emit what a value reads before the value. Files that import each other have no order
that suits both; there, a value that reads the other file becomes a function that is called at each read, as
values that read the environment are today. So does a value that names a function which reads it back, as `let
menu = <Menu pick={select} />` can: from the names alone, no order is safe.

### 7. The IR stays without the type

The IR keeps a declared type, and the runtimes check values against it. A declaration without a type goes
on having none there. Adding the inferred one would grow the IR and add checks for something the checker has
proved, and some inferred types, such as an element's, have no written form.

## Risks

- **A division changes silently.** `{n / 2}` with a lost `int` is a float division today. The checker can't
  warn, since it doesn't know what the author saw. The release notes say so, and the run below compares
  evaluated output as well as errors.
- **Existing programs get new errors.** Each is a value that was wrong, a recursive function, or a cycle.
  The change runs on all NX in the repository and on ReachMe's flows before it merges, and the release
  notes list the kinds.
- **A type in a file that can't name it.** A file may now hold a record or union that none of its imports
  reach. Lookups by name have to go through the declaration's origin, as `nominal-type-identity` asks. This is
  the main risk in the code, so the tests cover field reads, matches, `with`, `for` keys and implicit cases on such a
  type, through two files and through a library.
- **Diagnostics come in another order.** Today's order is that of the checker's passes. The type checker's
  diagnostics of a file will be sorted by position, so that output doesn't depend on the graph.
- **Checking time.** Listing what each declaration reads is one walk over its source. The time to check
  the playground's largest example and `@nx/design` is measured before and after. Result: no difference on
  real programs (7 ms for the largest example, 4 ms for a theme over `@nx/design`), and about 10 to 25% more on 8,000
  untyped declarations in a single chain through 40 files, 330 ms instead of 300.
