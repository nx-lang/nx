## Why

The NX runtimes rebuild a UI by evaluating the whole value again. In the binary-runtime spike, a
row selection in a 1,000-row table took 8 ms on today's Rust runtime, against 0.04 ms for a
template-with-holes core that re-ran one hole. The census of the example programs found that
60–90% of the property values a UI produces are static, yet nothing in the IR says which ones.

The plan for the runtime ("NX template runtime and change stream") moves both runtimes to
templates with prop-level holes, per-hole reactivity and a value-shaped change stream to hosts.
This change is its first phase. It makes the compiler say, once and ahead of time, which parts of
every construction are fixed and which are expressions, so later phases can instantiate structure
without evaluating it and re-run only the holes whose reads changed.

## What Changes

- **A new IR section, `templates` (section kind `7`).** It describes the node table rather than
  replacing any of it: every construction node (`record`, `element`, `component`, and `unionCase`
  of a case that is not constant) belongs to exactly one template node. A template is a tree of
  construction nodes joined by property values and content items, and it holds:
  - its static entries, sorted by field and position, each a literal that is already the field's
    value, a number at a `float32` field once rounded to the nearest `float32`;
  - its holes, each an ordinary node of the node table. A value hole fills one field. An items
    hole puts zero or more items into a list field. A default hole computes a field's default. A
    spread hole applies a `$spread` binding bag.
- **Fields are addressed by index, not name.** Records, union cases and components use the
  position in their declaration's flattened field (or prop) list. Intrinsic elements use a
  per-module element shape, a tag and the property names the module uses on it. A handler property
  addresses the component's emit list.
- **Defaults are resolved at compile time where they can be.** A field the construction leaves out
  whose default is a local literal becomes a static entry. Any other default, and every default of a
  declaration in a linked module, becomes a default hole. A template therefore describes the
  complete record.
- **Spreads.** Binding bags are not templates. A spread hole lists the target fields its bags can
  set, and a default those bags may override is a conditional default hole.
- **Templates split where structure becomes dynamic.** `if`, `ifIs`, `for`, `forRange`, calls,
  `provide` blocks, slot reads and every other non-construction expression in an element's content or
  a many-valued content field are items holes. In a single-valued field they are value holes. A construction node beneath one is the root of its own template.
- **`nxlang ir explain` prints the templates**, and `--stats` reports per-module counts of
  templates, template nodes, static fields and holes by kind. Phase 3 needs those numbers to judge
  the cost of small templates.
- **No schema bump, no required feature and no runtime behavior change for a well-formed image.** The section is additive,
  and readers already skip section kinds they don't know. The Rust IR reader validates the section
  and refuses a malformed one with `nx-ir-templates`, which the TypeScript runtime won't do until
  phase 4.
  The Rust runtime gains a test-only template expander. It rebuilds every construction from static
  fields and holes and must produce the same value as ordinary evaluation for every conformance
  corpus entrypoint and component lifecycle. The TypeScript runtime is unchanged.
- **Cost model unchanged.** Operation counts are identical because nothing evaluates through
  templates yet. Counting in template terms comes with the metered build of the reactive runtime
  (phase 3).

## Capabilities

### New Capabilities

- `ir-templates`: the templates section, its tables, how the compiler extracts templates, field
  addressing, validation, the explain output, and the expander's equivalence check.

### Modified Capabilities

- `nx-ir-format`: the section list gains `templates`, which the compiler always emits, and the
  flat-tables requirement names it.

## Impact

- **Format crate** (`crates/nx-ir`): `NxIrTemplates` in the model, the section writer and reader in
  `image.rs` with validation, and the explain text and stats in `explain.rs`.
- **Compiler** (`crates/nx-codegen/src/ir.rs`): template extraction after the node table is built.
  Field indices come from the flattened declarations it already writes.
- **Rust IR runtime** (`crates/nx-ir-runtime`): opens images through `nx-ir`, which now validates the
  section, and gets the test-only expander, which also checks field references into linked modules.
  No evaluation or linking path changes.
- **TypeScript IR runtime**: no change. It skips the unknown section. A test confirms that an image
  with the section prepares and evaluates as before.
- **CLI** (`crates/nx-cli`): `ir explain --stats`.
- **Corpus**: images are regenerated, so they grow by the templates section. Operation counts and
  values are unchanged.
- **Docs**: `docs/nx-ir-format.md` gets a *Templates* section and the section-kind row.
- **Later phases**, not part of this change: `add-change-stream` (values, strings and ops, and the
  schema a host receives, built from these field indices), type-level keys (`key email`,
  `key { workspace email }`), and `add-reactive-template-runtime`, the Rust live tree that
  instantiates templates.
