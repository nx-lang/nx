## 1. Before starting

- [x] 1.1 Merge `main` with PR 123 in it, and check the `value-suggestions` delta against its final text.

## 2. Order and cycles

- [x] 2.1 List what each unannotated top-level value and function reads, after scoping; group and order them across files. Unit tests for shadowed names, bare names, element calls, names behind an import alias, function-typed values used as tags, parameter defaults and files that import each other.
- [x] 2.2 Report `inferred-type-cycle` once for each group, with its cycle, and the two messages (a function on the cycle, values only). Check its members with each other read as unknown.

## 3. Checker

- [x] 3.1 Split `analyze_prepared_module` into preparing, inferring and finishing, with a table of inferred types shared by the files of one analysis; use it for a workspace, a library and a single source. `analyze_prepared_module` stays, as an analysis of one file.
- [x] 3.2 Infer unannotated declarations in the graph's order, then check the rest; sort the checker's diagnostics of a file by position.
- [x] 3.3 Read types of other files' declarations from the table; find records and unions by origin where the file can't name them.
- [x] 3.4 Remove the placeholder result types and `Type::Variable`. Keep the check behind `implicit-case-without-type` and `unit-literal-without-type`, when no file of the analysis has an error (design decision 5).
- [x] 3.5 Stay silent about a value whose own declaration has an error, also in another file.

## 4. Libraries, inherited properties and generated code

- [x] 4.1 Mark an interface item's type as inferred, take it from the library's checked file, and remove `type_to_type_ref` and its helpers.
- [x] 4.2 Read a library function's written result type in the library when it is called as an element.
- [x] 4.3 Read an inherited property's type in the file that declares it, for components and records.
- [x] 4.4 Emit an inferred type in generated TypeScript by its origin, importing it where needed; type-check the output for a type that isn't imported and for one whose name is taken.
- [x] 4.5 Emit a generated module's values after what they read, and compute a value at each read where no such order exists: in files that import each other, and where the value names a function that reads it back. Run the output for each.

## 5. Tests

- [x] 5.1 A test for each scenario in the deltas, and for each row of the proposal's two tables.
- [x] 5.2 Moving a declaration within a file, or to another file, gives the same types and diagnostics: run this over the conformance programs.
- [x] 5.3 An `ir-conformance` program with untyped values and functions across files, run on both runtimes; its IR equals the annotated program's, apart from declared types and source positions.
- [x] 5.4 Fix the NX in the repository that gets new errors, compare its evaluated output before and after, and list the kinds of change in the PR, worded for the release notes. Check ReachMe's flows, and report what they would need.
- [x] 5.5 Compare checking time before and after (design, "Risks").

## 6. Editors

- [x] 6.1 Suggestions: remove `annotated_only` and `values_above`, and their use of `self`; adjust the tests.
- [x] 6.2 Hover and member completion on a value whose type was inferred in another file.

## 7. Documentation

- [x] 7.1 Types page: replace the three notes that ask for annotations on exports with a short section on inference and cycles. Functions page: result types and recursion. Say on both that `{n / 2}` divides integers wherever `n` is declared. Design tokens tutorial: remove the sentence on declaring a color's type.
- [x] 7.2 `specs/future.md`: remove "Types of declarations further down" and the note on inherited property types that PR 123 added; add recursive result types from the other branches, and an error for a cycle of annotated values.

## 8. Review

- [x] 8.1 Run the review loop until high-confidence findings are fixed and verified.

## 9. Property spreads, which main gained meanwhile

- [x] 9.1 A spread of an untyped value or function knows its fields, above, below, in another file and from a library; a spread counts as a read of its operand. A spread in the `inferred-types` conformance program.
- [x] 9.2 Change the `property-spread` spec, and drop the website's advice to annotate a shared look.
- [x] 9.3 Offer values without a type after `...`.
- [x] 9.4 Review the merge.
