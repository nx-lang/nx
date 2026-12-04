## 1. Compiler and IR

- [x] 1.1 Add the own read set beside the formula analysis in `crates/nx-codegen/src/formulas.rs`:
      the static read set of a markup node's properties and content, with handler bodies, formula
      override values, formula bundle entries and nested deferred markup left out, transitively
      through the functions and values it names
- [x] 1.2 Count in the own read set the operations that run a markup formula: a member read or field
      pattern whose operand's type is or can be markup, and `==`/`!=`, text and an external argument
      whose operand's type can be or hold markup. Take each operand's static type from the type
      checker's result on the codegen model (`CodegenExpression::ty`, filled from `nx-types`
      inference); an operand with no type counts as one that can be markup
- [x] 1.3 Compute output position for markup in component bodies (through `provide`, `if`, `if … is`,
      `for`, braced sequences and plain or external elements; not through authored component uses)
- [x] 1.4 Wrap each markup node whose own read set is not empty and whose place is not known in an
      `envContent` node (kind `33`), list `environment-v4` exactly when a module holds one, and print
      `content { … }` in `explain`
- [x] 1.5 Treat `envContent` as a hole in the templates section (`ir_templates.rs`), its body the root
      of its own template
- [x] 1.6 Reader validation in `crates/nx-ir` and both runtimes: refuse `envContent` without
      `environment-v4`, and one whose body is not an `element` or `component` node
- [x] 1.7 Emitter tests: output position, `let`, function results, record fields, iterated children,
      handler-only reads, prop defaults, nested markup
- [x] 1.8 Regenerate the corpus images and confirm that exactly the images Decision 11 lists change
      (`environment`, `design-tokens-theme`, `environment-values-at-read`), and that their results do
      not; update the design if the compiler finds another

## 2. Rust IR runtime

- [x] 2.1 Add the markup-formula value (`value.rs`): module, declaration, node, fingerprint, captured
      locals in ascending slot order, stamps, `around`; evaluate `envContent` as a capture costing one
      operation, capturing `around` always (`eval.rs`)
- [x] 2.2 Stop the `envProvide` stamping walk at markup formulas and stamp them (`environment.rs`)
- [x] 2.3 Place outputs: after each component render and on each entrypoint result, walk the output,
      run each formula in the place's environment with the capture list starting from its `around`,
      replace and place the result
- [x] 2.4 Every run (placing, operation, settling) applies its stamps as an `envProvide`: layers
      for reads, then added to every authored descriptor and formula the result reaches; test the
      `Card`/`p`/`Icon` case
- [x] 2.5 Type checks and normalization (`normalize.rs`, `bind_content`, `bind_parameter`): check a
      formula by the type its node names, count it as one item, never empty
- [x] 2.6 Run a formula for member reads, field patterns, `==` and text, in the operation's
      environment; never for sequence operations
- [x] 2.7 Settle values written to state, emitted actions, host effects and external function
      arguments, at every depth
- [x] 2.8 Handlers made during a run: capture `around` and the provides inside the run; take slots from
      the formula's locals; read state live against the owner
- [x] 2.9 Host form: write and read `$content` in descriptors' props, `$env` entry values and handler
      captures (`to_host`, `from_host`), resolve handler tokens in locals through the parent instance,
      refuse stale formulas and, on a host-supplied formula's first run, a type mismatch with the prop
      it was entered in, with `nx-ir-boundary-type`
- [x] 2.10 Equality: run what placement would run, compare formulas in authored descriptors' props by
      computation
- [x] 2.11 Instance tree (`tree.rs`, `component.rs`), as much as keeps its tests and the specs passing
      until #92 retires it: record a run's reads on the placing node and in the reader index; count
      captures as reads of the builder except handler-only state; compare formulas by computation for
      prop skips and the cutoff; record the building node on each formula and route a run's handler to it
      (a host-supplied formula: the farthest holder); handlers from module-level functions run there
      for their environment and give host effects
- [x] 2.12 `kept.rs` and `reuse.rs`: a kept top-level value that holds a formula does not record the
      formula's reads, and no run is kept
- [x] 2.13 Stored instances (`stored.rs`) and rebinding: write, check and restore formulas in props;
      replace handlers in their locals
- [x] 2.14 Charge every event of the cost table (design Decision 11)
- [x] 2.15 Rust tests, one per scenario group of the `environment-values`, `nx-ir-format`,
      `component-action-handlers`, `component-instance-tree`, `reactivity` and `value-equality` deltas:
      placement through `let`, functions, records and iteration; data in content; output position;
      twice and never; errors at the place; a component inside themed markup (stamped run
      results); markup that reads forwarded markup; a choice in content (reads where written) and the same choice inside `<Logo />` or a `span`
      (reads the place);
      a host-supplied formula of the wrong type; a formula in an override's value; member read; settling; handlers made by a run, tapped
      twice and placed twice; equality; host form and stale formulas; stored instances. The
      member-read group has no test: the type checker refuses a member read on a markup type
      (`object` or a component type), so no checked program reaches one (design Decision 1b)

## 3. TypeScript IR runtime

- [x] 3.1 Mirror 2.1–2.10 and 2.14 in `runtime/typescript/src/index.ts`, including the bare lifecycle's
      host form and dispatch of a run's handlers as effects
- [x] 3.2 TypeScript tests for the same scenario groups as 2.15

## 4. JavaScript code generation

- [x] 4.1 Generate markup formulas as closures with `module` and `locals`; stamp, place, run, settle
      and compare them through the generated helpers (`emit.rs`, `runtime.rs`)
- [x] 4.2 `JSON.stringify` of a formula throws naming the component and the prop that hold it
- [x] 4.3 Generated `==` and the other operations that read markup give the IR runtimes' results
- [x] 4.4 Compare generated output with the IR runtimes on the new corpus program

## 5. Value stream

- [x] 5.1 Add type kind `6`, content, the `$content` type and `$content` nodes inside `$env` and
      `locals` open records to `crates/nx-value-stream`'s encoder,
      decoder, reference producer and both mirrors
- [x] 5.2 Add a producer golden for an entrypoint whose result holds an authored descriptor with a
      formula in a prop, and check that no existing golden moves

## 6. Conformance corpus and tests

- [x] 6.1 Add `specs/ir-conformance/environment-placed-content` covering the cases the `nx-ir-format`
      cost requirement lists, with results, operation counts and lifecycles
- [x] 6.2 Describe it in `specs/ir-conformance/README.md` and the manifest; regenerate the moved
      goldens of 1.8
- [x] 6.3 Find and update tests that assert markup reads where it is written (start with
      `crates/nx-api/tests/codegen/ir_instance_tree_tests.rs` and `ir_tests.rs`); keep the handler
      tests that assert where-written
- [x] 6.4 Check the playground examples (`settings-screen.nx`, `visual-test-cases.nx`, `graphics.nx`),
      the website examples, the fiddle catalog and `examples/` for markup whose output changes, and
      update what was written for the old rule
- [x] 6.5 Run the Rust, TypeScript, codegen and value-stream test suites

## 7. Documentation

- [x] 7.1 Format documentation: the `envContent` node, `environment-v4`, the host form, the content
      stream type and the cost table
- [x] 7.2 Website `reference/syntax/environment.md`: rewrite "Which value a read sees" and "In an action
      handler" to be short and easy for casual users. Lead with the comparison: environment values
      work like React context, SwiftUI's environment and Compose's CompositionLocal: markup reads the
      value from where it ends up in the UI, so a `Card` that provides `env.surface` themes the
      content passed into it (one short `Card` example). Then say what is also the same as those
      platforms: a handler is the author's code and sees the author's state and environment, as a
      React callback closes over its parent's scope; a condition or loop written in content is
      evaluated where it is written, as in JSX and SwiftUI view builders, so a choice that must follow
      the place goes in a component (`<Logo/>` reading `env.surface`). Then highlight only what
      differs from them, briefly: there is no `useContext`/`@Environment` declaration, any `env.x`
      inside markup reads at the place; and the rule holds however markup travels (`let`, helper
      function, record field). Keep it to a few short paragraphs and two or three small examples;
      move edge cases (operations that run markup, settling into state, errors at the place, markup
      in a component's own output) to a brief "Details" subsection at the end.
- [x] 7.5 Update the design-tokens tutorial and the design library reference where they describe
      markup reading the caller's environment
- [x] 7.6 `specs/env-future.md` (the environment follow-ups, by repo convention): run reuse (Open Question 2) and external components (Open Question 4)

## 8. Follow-up for #92

- [x] 8.1 Once this lands, hand the owner of `add-reactive-template-runtime` design.md "Changes #92
      needs" (18 items) and track each item to a change in #92's design, deltas, tests or tasks
      before its stage B (handed over at merge; tracked on #92)
