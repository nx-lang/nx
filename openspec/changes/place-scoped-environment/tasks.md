## 1. Compiler and IR

- [ ] 1.1 Add the construction read set beside the formula analysis in
      `crates/nx-codegen/src/formulas.rs`: the static read set with handler bodies, formula override
      values, formula bundle entries and nested content formulas left out, transitively through the
      functions and values it names
- [ ] 1.2 Mark placed content while lowering component uses (`crates/nx-codegen/src/ir.rs`): each
      content item of an authored component use, and each attribute bound to an element-typed prop
      (the type checker's element-like test), whose construction read set is not empty
- [ ] 1.3 Emit the `envContent` node (kind `33`, `[33, body]`) and list `environment-v4` exactly when
      a module holds one; `explain` prints `content { … }`
- [ ] 1.4 Treat `envContent` as a hole in the templates section (`ir_templates.rs`), with the
      constructions beneath it as template roots
- [ ] 1.5 Reader validation in `crates/nx-ir` and both runtimes: refuse `envContent` without
      `environment-v4`, and outside a `component` node's content list or element-typed property
- [ ] 1.6 Emitter tests: wrapped and unwrapped content, external components, element-typed props,
      data props, function arguments, handler-only reads, and that every existing corpus image is
      byte-for-byte unchanged (in particular `environment` and `environment-handlers`)

## 2. Rust IR runtime

- [ ] 2.1 Add a content-formula value (`value.rs`): module, declaration, node, fingerprint, captured
      locals in ascending slot order, stamps, `around`; evaluate `envContent` as a capture costing one
      operation (`eval.rs`)
- [ ] 2.2 Stop the `envProvide` stamping walk at content formulas and stamp them (`environment.rs`)
- [ ] 2.3 Place outputs: after each component render and on each entrypoint result, walk the output,
      run each content formula in the place's environment with its stamps inside it, splice, place
      the result, and check it against the bound type
- [ ] 2.4 Run a content formula for every operation that needs its value (member, `is`, presence
      operators, iteration, text, arithmetic, `==`, type checks), and nowhere else
- [ ] 2.5 Handlers made during a run capture `around` and the provides inside the content; take
      slots from the formula's locals
- [ ] 2.6 Host form: write and read `$content` in descriptors (`to_host`/`from_host`), resolve handler
      tokens in locals through the parent instance, refuse stale formulas with
      `nx-ir-boundary-type` at the run
- [ ] 2.7 Instance tree (`tree.rs`, `component.rs`): record the run's reads on the placing node and in
      the reader index; count captured state fields and props as reads of the builder; compare
      formulas by computation for prop skips and the cutoff; route a content-made handler to the
      farthest holder of its content formula
- [ ] 2.8 Stored instances (`stored.rs`) and rebinding: write, check and restore content formulas;
      replace handlers in their locals
- [ ] 2.9 Charge every event of the cost table (design Decision 6) and document it in the format docs

## 3. TypeScript IR runtime

- [ ] 3.1 Mirror 2.1–2.6 and 2.9 in `runtime/typescript/src/index.ts`, including the bare lifecycle's
      host form and dispatch of content-made handlers as effects
- [ ] 3.2 Runtime tests for each scenario in the `environment-values` and `nx-ir-format` deltas

## 4. JavaScript code generation

- [ ] 4.1 Generate content formulas as closures with `module` and `locals`, stamp, place and run them
      through the generated helpers (`emit.rs`, `runtime.rs`)
- [ ] 4.2 `JSON.stringify` of a content formula throws naming the component and prop
- [ ] 4.3 Compare generated output with the IR runtimes on the new corpus program

## 5. Conformance corpus and tests

- [ ] 5.1 Add `specs/ir-conformance/environment-placed-content` covering the cases the
      `nx-ir-format` cost requirement lists, with results, operation counts and lifecycles
- [ ] 5.2 Describe it in `specs/ir-conformance/README.md` and the manifest
- [ ] 5.3 Find and update tests that assert content reads where it is written (start with
      `crates/nx-api/tests/codegen/ir_instance_tree_tests.rs` and `ir_tests.rs`); keep the handler
      tests that assert where-written unchanged
- [ ] 5.4 Run the Rust, TypeScript and codegen test suites and confirm no existing golden moved

## 6. Documentation

- [ ] 6.1 Website `reference/syntax/environment.md`, "Which value a read sees": content written into
      a component reads the environment where it is placed, with the `Box` and `Card` examples
- [ ] 6.2 Same page: a section on what is placed content (content and element-typed props of authored
      components) and what is not (data props, function arguments, values computed earlier, external
      and plain element content), with an example of each
- [ ] 6.3 Same page: operations compute content where they run, with the `List` example and the
      advice to put a provide around the `for`; errors are raised where content is placed
- [ ] 6.4 Same page, "In an action handler": why a handler in placed content still sees where it is
      written (code that runs later versus UI that belongs to its place), with an example
- [ ] 6.5 Update the design-tokens tutorial and the design library reference if they describe content
      reading the parent's environment
- [ ] 6.6 `specs/future.md`: record external components opting in (Open Question 6) and content-run
      reuse (Open Question 2)

## 7. Follow-up for #92

- [ ] 7.1 Tell the owner of `add-reactive-template-runtime` that this change has landed, pointing at
      design.md "Changes #92 needs", so #92 changes its engine, test, model and notes before stage B
