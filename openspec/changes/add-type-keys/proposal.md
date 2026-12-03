## Why

A list of records has no way to say which field names an item. A `for` over `members` can only
match old and new rows by position, so inserting a member at the top looks like every row changed.
The reactive template runtime (`add-reactive-template-runtime`, PR #92) needs a row key to keep rows,
their DOM nodes and their component state across a reorder. Its Decision 6 makes this change its
prerequisite: the `for` and `forRange` nodes gain one optional key operand, which the compiler fills
from `for … key …` or from the item type's `key` clause, and an absent operand means position.

Keys belong on the type, not on each loop, because a type knows what identifies it. This is how
SQL primary keys, EF Core `HasKey`, Prisma `@id`/`@@id` and GraphQL federation `@key` work: declared
once, beside the fields, and used by everything that needs identity.

The `key` clause declares which fields form the type's default key. It is a hint: `for` uses it as
its default, and tools may use it later. It is not a type in the language. This follows SQL, where
a table has one primary key and may have other unique keys, each naming its key columns one by one,
and there is no key object. There is no `T.Key`, nothing wraps a key, and hosts never see a key type.

## What Changes

- A record body may start with a **key clause**: `key email` for one field, or
  `key { workspace email }` for a composite key, in the sequence syntax `emits` uses. The fields
  are named, not paths. They are in written order and may be inherited. A key field must be
  required and single-valued, and its type must be a *key type*: `string`, `int`, `int32`, `int64`,
  `boolean`, a constant union (an enum), an alias or constrained type of one of them, or a record
  built only from key types (required, single-valued, not recursive), compared by value field by
  field. So an author can wrap a key themselves: `type MemberRef = { workspace: string email: string }`
  and `key ref`.
- A record whose base declares a key inherits it and cannot declare another. A union that extends a
  keyed abstract record has that key too.
- **`for … key <expr>`** sets a loop's key: `for m in members key m.email { … }`, or a composite
  `key { m.workspace m.email }`. With no `key` written, a `for` over items whose type has a key
  uses that key. With neither, rows match by position, as today. A row's key value is the field's
  value for a one-field key and the list of field values in clause order for a composite key.
- **NX IR**: `for` and `forRange` nodes gain a trailing optional key node behind a new required
  feature, `keys-v1`. Images without keys are byte-identical. The reader validates the operand,
  `ir explain` prints it, and today's two runtimes accept it and don't evaluate it, so every value
  and operation count is unchanged until PR #92 evaluates it.
- Diagnostics for a misplaced key clause, an unknown, repeated or unsuitable key field, a key
  redeclared under an inherited one, and a `for` key of an unsuitable type.
- Tooling: both highlighters scope `key`, hover shows the clause, completion offers fields inside
  it, and the source tree gets a `keyClause` role and a loop's key child. Generated C# and
  TypeScript types and declaration schemas do not change.
- Docs: the language reference (`types`, `for`), the style guide, `nx-grammar.md`,
  `nx-grammar-spec.md`, `docs/nx-ir-format.md` and `runtime/typescript/README.md`. The corpus gets a
  `keys` program.

Not in scope: keyed rows at run time, the move rule and `nx-ir-duplicate-key` (PR #92); and keys for
component state, Update records on lists and Visual identity, which are later users of this clause.

## Capabilities

### New Capabilities

- `type-keys`: the key clause on a record, its field rules and inheritance, `for … key …`, the
  default key a `for` takes from its item type, and their diagnostics.

### Modified Capabilities

- `nx-ir-format`: `for` and `forRange` carry an optional trailing key node behind `keys-v1`.
- `source-tree`: a `keyClause` role for the key clause, and a loop's key expression as a child of
  the loop.
- `editor-syntax-highlighting`: `key` is scoped as a keyword in a record body and in a `for`
  header, and as a name everywhere else.
- `editor-language-service`: hover shows a record's key clause, and completion offers the record's
  fields inside a key clause.
- `cli-code-generation`: a key clause leaves generated types unchanged.

The runtime rule (accept `keys-v1`, validate the key, don't evaluate it) is stated once, in
`nx-ir-format`, for both runtimes. `rust-ir-runtime` and `typescript-ir-runtime` have no delta, so
tasks 5.1 and 5.2 implement that one requirement.

## Impact

- **Parser:** `crates/nx-syntax` (`grammar.js`, the generated parser, `syntax_kind.rs`,
  `validation.rs`, `queries/highlights.scm`). NX has one parser, tree-sitter, which the Rust crates,
  the WASM SDK and the language service all use. The TextMate grammar
  (`src/vscode/syntaxes/nx.tmLanguage.json`) serves VS Code, Monaco (through Shiki) and the website.
- **Compiler:** `crates/nx-hir` (`RecordDef` gains the key clause, `Expr::For` a key, the module
  interface carries the key), `crates/nx-types` (key rules, default key,
  `for` key typing), `crates/nx-codegen` (`CodegenExpressionKind::For` key, emission, `keys-v1`).
- **IR and runtimes:** `crates/nx-ir` (layout, validation, `explain`, the feature constant),
  `crates/nx-ir-runtime` and `runtime/typescript` (know `keys-v1`, read and skip the operand). The JS
  emitter ignores the key.
- **Tooling:** `crates/nx-language-service` (hover, completion, source tree),
  `packages/language-protocol` (the `keyClause` role), `packages/viewer` (renders the new role).
  `typegen` and the declaration schema export don't change.
- **Corpus:** a new `specs/ir-conformance/keys` program. No existing golden changes, because no
  corpus program declares a key or writes `for … key`.
- **Compatibility:** `key` is a contextual keyword, so existing fields, attributes and members
  named `key` (`Pair.key`, `<Row key={…} />`) keep working.
