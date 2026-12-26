## 1. Before starting

- [x] 1.1 Merge `main` with PR 123 in it, and check the `value-suggestions` delta against its final text.

## 2. Order and circles

- [ ] 2.1 List what each unannotated top-level value and function reads, after scoping; group and order them across files. Unit tests for shadowed names, bare names, element calls, parameter defaults and files that import each other.
- [ ] 2.2 Report `inferred-type-cycle` once for each group, with its circle, and the two messages (a function on the circle, values only).

## 3. Checker

- [ ] 3.1 Split `analyze_prepared_module` into preparing, inferring and finishing, with a table of inferred types shared by the files of one analysis; use it for a workspace, a library and a single source.
- [ ] 3.2 Infer unannotated declarations in the graph's order, then check the rest; keep today's order of diagnostics within a file.
- [ ] 3.3 Read types of other files' declarations from the table; find records and unions by origin where the file can't name them.
- [ ] 3.4 Remove the placeholder result types and `Type::Variable`. Keep the check behind `implicit-case-without-type` and `unit-literal-without-type` as design decision 5 says.
- [ ] 3.5 Stay silent about a value whose own declaration has an error, also in another file.

## 4. Libraries

- [ ] 4.1 Mark an interface item's type as inferred, take it from the library's checked file, and remove `type_to_type_ref` and its helpers.
- [ ] 4.2 Read a library function's written result type in the library when it is called as an element.
- [ ] 4.3 Read an inherited property's type in the file that declares it, for components and records.

## 5. Tests

- [ ] 5.1 A test for each scenario in the deltas, and for each row of the proposal's two tables.
- [ ] 5.2 Moving a declaration within a file, or to another file, gives the same types and diagnostics: run this over the conformance programs.
- [ ] 5.3 An `ir-conformance` program with untyped values and functions across files, run on both runtimes; its IR equals the annotated program's, apart from source positions.
- [ ] 5.4 Fix the NX in the repository that gets new errors, compare its evaluated output before and after, and list the kinds of change in the PR. Check ReachMe's flows, and report what they would need.
- [ ] 5.5 Compare checking time before and after (design, "Risks").

## 6. Editors

- [ ] 6.1 Suggestions: remove `annotated_only` and `values_above`, and their use of `self`; adjust the tests.
- [ ] 6.2 Hover and member completion on a value whose type was inferred in another file.

## 7. Documentation

- [ ] 7.1 Types page: replace the three notes that ask for annotations on exports with a short section on inference and circles. Functions page: result types and recursion. Design tokens tutorial: remove the sentence on declaring a color's type.
- [ ] 7.2 `specs/future.md`: remove "Types of declarations further down" and the note on inherited property types that PR 123 added; add recursive result types from the other branches, and an error for a circle of annotated values.

## 8. Review

- [ ] 8.1 Run the review loop until high-confidence findings are fixed and verified.
