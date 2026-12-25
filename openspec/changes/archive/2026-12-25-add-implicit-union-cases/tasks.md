## 1. Syntax

- [x] 1.1 Add the `implicit` modifier to a union case in `crates/nx-syntax/grammar.js`; regenerate; parser tests for a case named `implicit`, for one-line and multi-line case lists, and for a clause after the case.
- [x] 1.2 Lower it to the HIR union case, and carry it in interface metadata for imported unions.

## 2. Type checker

- [x] 2.1 Check the declaration: one implicit case for each union, its one required field (inherited fields included), and a field type that no value of the union satisfies.
- [x] 2.2 At a site whose item type is such a union, extend the walk from the site to every form the spec lists, whether or not anything in it is pending, and to content with several items; keep, convert or report each leaf; types of the joined forms.
- [x] 2.3 Leaves with an occurrence, item by item, as a `for` with no key and a name no source can write, with the field's check on its variable.
- [x] 2.3a Report values of unknown type at such a site; check a record or union-case default against the fields before it, at their declared types, and report a name that means nothing there.
- [x] 2.4 Suffixes that only the implicit case's field accepts, a numeric type or a union.
- [x] 2.5 Rewrite to the resolved union case after every other rewrite, moving what checking recorded for the expression (design decision 9).
- [x] 2.6 Diagnostics: the mismatch message, a value that may be empty, element text, and a hint beside operators.
- [x] 2.7 Tests for each scenario in `implicit-union-cases` and the `unit-literals` delta, and IR and generated-code equality with the long form for every kind of leaf; an `ir-conformance` program run on both runtimes.

## 3. Standard library

- [x] 3.1 Mark `Paint.color` implicit; shorten the examples and docs that write it out; regenerate the fixtures that hold library offsets, the graphics preview manifests included.

## 4. Editors

- [x] 4.1 Hover, source tree and protocol types (Rust, wasm, Node, TypeScript).
- [x] 4.2 Viewer: number, color and text editors at such a site; a playground "Visual test cases" entry checked in a browser.
- [x] 4.3 Tree-sitter queries and the TextMate grammar.

## 5. Documentation

- [x] 5.1 Website: types, graphics and style guide pages; `nx-grammar.md` and `nx-grammar-spec.md`. The changelog is written with each release.
- [x] 5.2 Replace the first item under "Numbers With Units" in `specs/future.md` with the design's "Next" list.

## 6. Review

- [x] 6.1 Run the review loop until high-confidence findings are fixed and verified.
