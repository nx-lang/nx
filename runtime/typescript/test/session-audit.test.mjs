/**
 * The `nx-api` session tests that no corpus program can hold, ported by hand: a root that ordinary
 * evaluation fails and the session renders, or the other way about, a comparison of the session
 * with ordinary evaluation, a diagnostic's message, and a limit that is this runtime's own. Each
 * check is named by the Rust test it follows (`crates/nx-api/tests/codegen/ir_session_tests.rs`
 * and `ir_session_update_tests.rs`); the audit that maps every such test to what covers it is
 * `openspec/changes/archive/2026-12-11-add-typescript-session/session-test-audit.md`.
 */
import { spawnSync } from "node:child_process";
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

import { HostMirror } from "@nx-lang/value-stream";

import { environment, evaluateFunction, initializeComponent, prepareNxIrProgram } from "../dist/src/index.js";
import { renderOnce, startSession } from "../dist/src/session/metered.js";

const testRoot = fileURLToPath(new URL(".", import.meta.url));
const repoRoot = resolve(testRoot, "../../..");

let failures = 0;
let passed = 0;
function check(label, run) {
  try {
    run();
    passed += 1;
    console.log(`ok - ${label}`);
  } catch (error) {
    failures += 1;
    console.log(`not ok - ${label}\n  ${String(error?.stack ?? error).split("\n").slice(0, 8).join("\n  ")}`);
  }
}

/** JSON with every object's keys sorted, so two values compare whatever order their members were set in. */
function stable(value) {
  return JSON.stringify(value, (_, held) =>
    held !== null && typeof held === "object" && !Array.isArray(held)
      ? Object.fromEntries(Object.keys(held).sort().map((key) => [key, held[key]]))
      : held);
}

function equal(found, wanted, what = "the value") {
  const [left, right] = [stable(found), stable(wanted)];
  if (left !== right) {
    throw new Error(`${what}: found ${left?.slice(0, 600)}, expected ${right?.slice(0, 600)}`);
  }
}

function assert(condition, message) {
  if (!condition) {
    throw new Error(message);
  }
}

/** The first diagnostic of the failure `run` throws. */
function failure(run) {
  try {
    run();
  } catch (error) {
    if (error?.diagnostics?.[0] !== undefined) {
      return error.diagnostics[0];
    }
    throw error;
  }
  throw new Error("the call returned");
}

/** The program the compiler emits for `source`. */
function programOf(source) {
  const dir = mkdtempSync(join(tmpdir(), "nx-session-audit-"));
  try {
    const path = join(dir, "test.nx");
    writeFileSync(path, source);
    const result = spawnSync("cargo", ["run", "-q", "--locked", "-p", "nx-cli", "--", "codegen", path, "--target", "nx-ir", "--output", join(dir, "ir")], {
      cwd: repoRoot, encoding: "utf8",
    });
    if (result.status !== 0) {
      throw new Error(`the compiler refused the source:\n${result.stdout}\n${result.stderr}`);
    }
    return prepareNxIrProgram(new Uint8Array(readFileSync(join(dir, "ir", "test.nxir"))));
  } finally {
    rmSync(dir, { force: true, recursive: true });
  }
}

/** The token of each handler value a mirror holds, in document order. */
function handlersOf(mirror) {
  const tokens = [];
  const walk = (value) => {
    switch (value.k) {
      case "node": {
        const node = mirror.node(value.key);
        const fields = node.type === null
          ? [...node.named.entries()].sort(([a], [b]) => (a < b ? -1 : a > b ? 1 : 0))
          : [...node.fields.entries()].sort((a, b) => a[0] - b[0]);
        for (const [, inner] of fields) {
          walk(inner);
        }
        return;
      }
      case "list":
        value.items.forEach(walk);
        return;
      case "record":
        for (const [, inner] of value.fields) {
          walk(inner);
        }
        return;
      case "open":
        for (const [, inner] of value.entries) {
          walk(inner);
        }
        return;
      case "handler":
        tokens.push(value.token);
        return;
      default:
    }
  };
  if (mirror.root !== null) {
    walk(mirror.root);
  }
  return tokens;
}

/** A session over `root` and the mirror of a host that applied its first batch. */
function run(program, root, options = {}) {
  const session = startSession(program, { root, arguments: {}, environment: {}, ...options });
  const mirror = new HostMirror();
  mirror.apply(session.firstBatch);
  const tap = (index) => session.dispatchActions([{ token: handlersOf(mirror)[index], action: { $type: "Button.Tapped" } }]);
  return { session, mirror, tap };
}

// ------------------------------------------------------------------------- ir_session_tests.rs

const rendering = programOf(`
  let zero = 0
  let other(item: object, n: int) = { n }
  let unplaced() = <p>{other(<li value={1 / zero} />, 3)}</p>

  environment mode: string = "light"
  component <Box content body:object+ /> = { <div>{provide env.mode="box" { body }}</div> }
  let boxed() = <Box><b>{env.mode}</b></Box>

  let Tree(n: int): object = <div>{Tree(n + 1)}</div>
  let nodes(n: int) = <ul>{for i in 0..n { <li /> }}</ul>
  let keyed() = <p>{for i in 0..3 key 0 { <b>{i}</b> }}</p>
  let deep(n: int): object = { if n > 0 { <div>{deep(n - 1)}</div> } else { <i /> } }
  let read() = <p>{env.mode}</p>

  external component <Label text:string />
  type Entry = { key id  id:int }
  let pair(): Entry+ = { <Entry id=7 /> <Entry id=7 /> }
  let twice() = <div>{for e in pair() { <Label text={"" + e.id} /> }}</div>
`);

check("ir_session_tests.rs: a_fragment_that_is_dropped_is_not_evaluated (a fragment that is never placed)", () => {
  equal(renderOnce(rendering, "unplaced"), { $type: "p", content: 3 });
  // Ordinary evaluation builds the element where it is written, and fails.
  equal(failure(() => evaluateFunction(rendering, "unplaced")).code, "nx-ir-division-by-zero");
});

check("ir_session_tests.rs: a_markup_formula_a_host_supplies_is_placed_where_the_component_puts_it", () => {
  const descriptor = evaluateFunction(rendering, "boxed");
  const held = [descriptor.body].flat();
  equal(held[0].$type, "$content", "what the descriptor holds");
  equal(renderOnce(rendering, "Box", { body: descriptor.body }), { $type: "div", content: { $type: "b", content: "box" } });
});

check("ir_session_tests.rs: a_function_that_renders_itself_ends_at_a_guard", () => {
  equal(failure(() => renderOnce(rendering, "Tree", { n: 0 }, { maxFuel: 50 })).limit, { name: "maxFuel", value: 50 });
  const found = failure(() => renderOnce(rendering, "Tree", { n: 0 }));
  equal(found.code, "nx-ir-resource-limit");
  // The instance depth, or the engine's own stack where it is the smaller: this runtime has no stack budget.
  assert(["maxInstanceDepth", "engine"].includes(found.limit?.name), `the limit is ${JSON.stringify(found.limit)}`);
});

check("ir_session_tests.rs: a_loop_stops_at_the_fuel_where_it_takes_less", () => {
  const found = failure(() => renderOnce(rendering, "nodes", { n: 100_000_000 }, { maxRangeLength: 1_000_000_000, maxFuel: 200_000 }));
  equal(found.limit, { name: "maxFuel", value: 200_000 });
});

check("ir_session_tests.rs: a_range_iterates_in_order_and_a_keyed_range_checks_its_keys_first (the keys)", () => {
  equal(failure(() => renderOnce(rendering, "keyed")).code, "nx-ir-duplicate-key");
});

check("ir_session_tests.rs: rendering_once_is_not_bound_by_the_batch_size", () => {
  equal(renderOnce(rendering, "nodes", { n: 10 }, { maxBatchCells: 40 }), renderOnce(rendering, "nodes", { n: 10 }));
  const found = failure(() => startSession(rendering, { root: "nodes", arguments: { n: 10 }, limits: { maxBatchCells: 40 } }));
  equal(found.limit, { name: "maxBatchCells", value: 40 });
});

check("ir_session_tests.rs: output_nested_through_calls_is_bounded_by_the_instance_depth_and_not_the_call_depth", () => {
  equal(failure(() => evaluateFunction(rendering, "deep", [110])).limit?.name, "maxCallDepth");
  let value = renderOnce(rendering, "deep", { n: 110 });
  for (let level = 0; level < 110; level += 1) {
    equal(value.$type, "div", `level ${level}`);
    value = value.content;
  }
  equal(value.$type, "i");
});

check("ir_session_tests.rs: root_environment_values_count_against_the_input_limit", () => {
  const long = "m".repeat(64 * 200);
  equal(failure(() => renderOnce(rendering, "read", {}, { environment: environment({ mode: long }), maxInputSize: 100 })).limit?.name, "maxInputSize");
  equal(failure(() => startSession(rendering, { root: "read", environment: { mode: long }, limits: { maxInputSize: 100 } })).limit?.name, "maxInputSize");
  equal(renderOnce(rendering, "read", {}, { environment: environment({ mode: long }) }).content, long);
  startSession(rendering, { root: "read", environment: { mode: long } }).dispose();
});

check("ir_session_update_tests.rs: a_repeated_key_fails_a_build", () => {
  const started = failure(() => startSession(rendering, { root: "twice" }));
  equal(started.code, "nx-ir-duplicate-key");
  assert(started.message.includes("the key 7"), started.message);
  equal(failure(() => renderOnce(rendering, "twice")).message, started.message, "what rendering once says");
});

check("ir_session_tests.rs: a_descriptor_a_host_supplies_is_normalized_as_props_are (what is refused)", () => {
  const program = programOf(`
    component <Card title:string = "dflt" /> = { <div>{title}</div> }
    component <Slot x:object /> = { <div>{x}</div> }
    let host(x: object) = <section>{x}</section>
  `);
  const refused = (root, x) => failure(() => renderOnce(program, root, { x })).code;
  equal(renderOnce(program, "host", { x: { $type: "Card" } }), { $type: "section", content: { $type: "div", content: "dflt" } });
  equal(refused("host", { $type: "Card", title: 5 }), "nx-ir-boundary-type");
  equal(refused("host", { $type: "Card", subtitle: "no" }), "nx-ir-boundary-field");
  equal(refused("host", { $type: "Card", $env: [{ value: "nowhere::mode", path: [], to: 1 }] }), "nx-ir-environment-name");
  // An `ActionHandler` record names a handler only through a parent instance, and a descriptor
  // placed as data has none.
  const handler = { $type: "ActionHandler", action: "Slot", token: "h1-1" };
  equal(refused("host", { $type: "Slot", x: handler }), "nx-ir-boundary-field");
  equal(refused("Slot", handler), "nx-ir-boundary-field");
});

// ------------------------------------------------------------------ ir_session_update_tests.rs

const listing = (entry, rows) => `
  external component <Button label:string emits { Tapped { } } />
  external component <Label text:string />
  external component <Panel content children?:object+ />
  ${entry}
  type Model = { entries?:Entry+ }
  let entry(i:int): Entry = <Entry id={i} name={"entry " + i} />
  let range(first:int, count:int): Entry* = { for i in first..(first + count) { entry(i) } }
  let at(position:int, entries?:Entry+): Entry* = { for e, i in entries { if i == position { e } } }
  let rest(entries?:Entry+): Entry* = { for e, i in entries { if i > 0 { e } } }
  component <Counter start:int = 0 /> = {
    state { count:int = {start} }
    <Button label={"row " + start + " count " + count} onTapped=<State.Update count={count + 1} /> />
  }
  component <List count:int = 4 /> = {
    state { model:Model = <Model entries={range(1, count)} /> total:int = {count} }
    <Panel>
      <Button label="Rotate" onTapped=<State.Update model=<Model entries={rest(model.entries) at(0, model.entries)} /> /> />
      <Button label="Repeat" onTapped=<State.Update model=<Model entries={model.entries at(0, model.entries)} /> total={total + 1} /> />
      ${rows}
    </Panel>
  }
`;
const KEYED = "type Entry = { key id  id:int name:string }";
const UNKEYED = "type Entry = { id:int name:string }";
const COUNTERS = "{for e in model.entries { <Counter start={e.id} /> }}";

check("ir_session_update_tests.rs: a_repeated_key_fails_the_flush_and_leaves_the_session_as_it_was", () => {
  const cases = [
    [KEYED, COUNTERS, "the key 1, the key of their type 'Entry'"],
    [UNKEYED, "{for e in model.entries key e.id { <Counter start={e.id} /> }}", "the key 1, which the loop wrote"],
    [UNKEYED, "{for e in model.entries key { e.name e.id } { <Counter start={e.id} /> }}", 'the key ["entry 1", 1], which the loop wrote'],
    [UNKEYED, "{for e in model.entries key e { <Counter start={e.id} /> }}", 'the key Entry { id=1 name="entry 1" }, which the loop wrote'],
    ["type Entry = { key { name id }  id:int name:string }", COUNTERS, `the key ["entry 1", 1], the key of their type 'Entry'`],
  ];
  for (const [entry, rows, expected] of cases) {
    const { session, mirror, tap } = run(programOf(listing(entry, rows)), "List");
    const before = stable(handlersOf(mirror));
    tap(1);
    let thrown;
    try {
      session.flush();
    } catch (error) {
      thrown = error;
    }
    const diagnostic = thrown?.diagnostics?.[0];
    equal(diagnostic?.code, "nx-ir-duplicate-key", expected);
    assert(diagnostic.message.includes(expected), `${diagnostic.message} does not say: ${expected}`);
    assert(diagnostic.message.includes("key i"), diagnostic.message);
    // The session is as it was before the tap: its next flush writes nothing, and a tap still
    // reaches the list it showed.
    equal(session.flush(), undefined, "the flush after the failure");
    equal(stable(handlersOf(mirror)), before);
    tap(0);
    const batch = session.flush();
    assert(batch !== undefined, "the rotation wrote nothing");
    mirror.apply(batch);
  }
});

check("ir_session_update_tests.rs: matching_a_key_costs_what_comparing_it_with_itself_does", () => {
  const labels = (key) => `{for e in model.entries ${key} { <Label text={e.name} /> }}`;
  const fuel = (entry, rows) => {
    const { session } = run(programOf(listing(entry, rows)), "List", { arguments: { count: 6 } });
    return session.fuelSpent;
  };
  const none = fuel(UNKEYED, labels(""));
  // One unit for each of the six items: an integer, and a string shorter than 64 code units.
  equal(fuel(UNKEYED, labels("key e.id")), none + 6, "an integer the loop wrote");
  equal(fuel(KEYED, labels("")), none + 6, "the key of the type");
  equal(fuel(UNKEYED, labels("key e.name")), none + 6, "a string");
  // A composite of two: the list and each item. A record of two fields: the record and each value.
  equal(fuel(UNKEYED, labels("key { e.id e.name }")), none + 18, "a composite");
  equal(fuel(UNKEYED, labels("key e")), none + 18, "a record");
});

// ----------------------------------------- comparisons, the session against ordinary evaluation

check("ir_session_tests.rs: comparisons_agree_with_ordinary_evaluation_for_every_shape_of_markup", () => {
  const shapes = [
    ["text", `"a"`],
    ["plain", "<i />"],
    ["plainText", "<i>a</i>"],
    ["deferred", "piece()"],
    ["deferredOther", `<b class="x">{env.mode}</b>`],
    ["capturesText", `around("a")`],
    ["capturesMarkup", "around(<i />)"],
    ["capturesOtherMarkup", "around(<u />)"],
    ["capturesDeferred", "around(piece())"],
    ["capturesRecord", `titled(<Tab title="t" body=<i /> />)`],
    ["capturesDeferredRecord", `titled(<Tab title="t" body={piece()} />)`],
    ["capturesList", "listed({ <i /> <u /> })"],
    ["capturesDeferredList", "listed({ piece() <i /> })"],
    ["stamped", `provide env.mode="dark" { piece() }`],
    ["stampedPlain", `provide env.mode="dark" { <i /> }`],
    ["stampedCapture", `provide env.mode="dark" { around(<i />) }`],
    ["record", `<Tab title="t" body={piece()} />`],
    ["recordPlain", `<Tab title="t" body=<i /> />`],
    ["recordCapture", `<Tab title="t" body={around(<i />)} />`],
    ["list", "piece() <i />"],
    ["listCapture", "around(<i />) around(<u />)"],
    ["member", "tab().body"],
    ["memberCapture", "capturedTab().body"],
    ["applied", `apply(tab(), <Tab.Update title="u" />).body`],
    ["capturesDescriptor", "around(<Leaf />)"],
    ["descriptor", "<Leaf />"],
    ["unionCase", "<Shape.some view={piece()} />"],
    ["unionCasePlain", "<Shape.some view=<i /> />"],
    ["unionCaseCapture", "<Shape.some view={around(<i />)} />"],
  ];
  // Values a copy passed on, placed: the output is compared, not an answer about it.
  const placed = [
    `apply(tab(), <Tab.Update title="u" />).body`,
    `apply(capturedTab(), <Tab.Update title="u" />).body`,
    `apply(tab(), merge(<Tab.Update title="u" />, <Tab.Update body={around(<i />)} />)).body`,
    `apply(tab(), <Tab.Update body={around(<i />)} />).body`,
    `diff(tab(), capturedTab()).body`,
    `apply(<Holder body={around(<i />)} />, <Holder.Update />).body`,
  ];
  // Markup that holds a handler, which only a component's body can write. Each is written twice
  // in a comparison, so two of one kind are two constructions.
  const handlers = [
    `<Button label="k" onTapped=<State.Update saved="x" /> />`,
    `<Button label={env.mode} onTapped=<State.Update saved="x" /> />`,
    `<Button label={env.mode} onTapped=<State.Update saved={env.mode} /> />`,
    `around(<Button label="k" onTapped=<State.Update saved="x" /> />)`,
  ];
  let source = `
    external component <Button label:string emits { Tapped { } } />
    environment mode: string = "light"
    type Tab = { title:string body:object }
    type Holder = { body:object+ }
    component <Box content body:object+ /> = { <div>{body}</div> }
    let piece(): object = <b>{env.mode}</b>
    let around(x: object): object = <b class={env.mode}>{x}</b>
    let titled(t: Tab): object = <b class={env.mode}>{t.title}{t.body}</b>
    let listed(xs: object+): object = <b class={env.mode}>{xs}</b>
    let tab(): Tab = <Tab title="t" body={piece()} />
    let capturedTab(): Tab = <Tab title="t" body={around(<i />)} />
    let literal(items: object+) = { if items is { "a" => "a" else => "other" } }
    type Shape = none | some { view:object }
    component <Leaf /> = { <u>{env.mode}</u> }
    let boxed() = <Box>{piece()}</Box>
    let boxedCapture() = <Box>{around(<i />)}</Box>
    let hostAlone(given: object+) = <p>{literal(given)}</p>
  `;
  const roots = [];
  for (const [name, shape] of shapes) {
    source += `let ${name}(): object+ = { ${shape} }\n`;
  }
  for (const [left] of shapes) {
    source += `let alone_${left}() = <p>{literal(${left}())}</p>\n`
      + `let listed_${left}() = <p>{literal({ ${left}() ${left}() "a" })}</p>\n`
      + `let hostDiff_${left}(given: object+) = <p>{changed(diff(<Holder body={given} />, <Holder body={${left}()} />))}</p>\n`
      + `let hostEqual_${left}(given: object+) = <p>{given == ${left}()}</p>\n`;
    roots.push(`alone_${left}`, `listed_${left}`);
    for (const [right] of shapes) {
      source += `let diff_${left}_${right}() = <p>{changed(diff(<Holder body={${left}()} />, <Holder body={${right}()} />))}</p>\n`
        + `let equal_${left}_${right}() = <p>{${left}() == ${right}()}</p>\n`;
      roots.push(`diff_${left}_${right}`, `equal_${left}_${right}`);
    }
  }
  placed.forEach((expression, index) => {
    source += `let placed_${index}() = <div>{provide env.mode="inner" { ${expression} }}</div>\n`;
    roots.push(`placed_${index}`);
  });
  const components = [];
  handlers.forEach((first, left) => {
    source += `component <Alone_${left} /> = {\n  state { saved:string = "" }\n  <p>{literal({ ${first} ${first} })}</p>\n}\n`;
    components.push(`Alone_${left}`);
    handlers.forEach((second, right) => {
      source += `component <Diff_${left}_${right} /> = {\n  state { saved:string = "" }\n`
        + `  <p>{changed(diff(<Holder body={${first}} />, <Holder body={${second}} />))}</p>\n}\n`
        + `component <Equal_${left}_${right} /> = {\n  state { saved:string = "" }\n  <p>{${first} == ${second}}</p>\n}\n`;
      components.push(`Diff_${left}_${right}`, `Equal_${left}_${right}`);
    });
  });
  const program = programOf(source);
  const outcome = (work) => {
    try {
      return stable(work());
    } catch (error) {
      if (error?.diagnostics?.[0] === undefined) {
        throw error;
      }
      return `fails: ${error.diagnostics[0].code}`;
    }
  };
  const differences = [];
  const compare = (root, given) => {
    const session = outcome(() => renderOnce(program, root, given === undefined ? {} : { given }));
    const ordinary = outcome(() => evaluateFunction(program, root, given === undefined ? [] : [given]));
    if (session !== ordinary) {
      differences.push(`${root}: session ${session}, ordinary ${ordinary}`);
    }
  };
  for (const root of roots) {
    compare(root);
  }
  // A markup formula a host holds: the content ordinary evaluation hands it in a descriptor.
  for (const boxed of ["boxed", "boxedCapture"]) {
    const given = evaluateFunction(program, boxed).body;
    assert(JSON.stringify(given).includes("$content"), `${boxed} holds ${JSON.stringify(given)}`);
    compare("hostAlone", given);
    for (const [name] of shapes) {
      compare(`hostDiff_${name}`, given);
      compare(`hostEqual_${name}`, given);
    }
  }
  // A component root: the session against the bare lifecycle's first render.
  for (const component of components) {
    const session = outcome(() => renderOnce(program, component));
    const ordinary = outcome(() => initializeComponent(program, component, {}).rendered);
    if (session !== ordinary) {
      differences.push(`${component}: session ${session}, ordinary ${ordinary}`);
    }
  }
  equal(renderOnce(program, "diff_capturesMarkup_capturesMarkup"), { $type: "p" });
  equal(renderOnce(program, "alone_text"), { $type: "p", content: "a" });
  assert(differences.length === 0, `${differences.length} of the comparisons differ:\n${differences.slice(0, 30).join("\n")}`);
});

check("ordinary evaluation compares two markup formulas by computation with and without an operation budget (RF56)", () => {
  // The equality change of the audit's finding 1 is the evaluator's, not the session's: `diff`,
  // `==` over records and patterns compare two formulas of one markup node by the locals the
  // markup reads, a state field only a handler body reads left out, whether or not the evaluation
  // has an operation budget. Before, an evaluation with no budget compared them as records.
  const program = programOf(`
    external component <Button label:string emits { Tapped { } } />
    environment mode: string = "light"
    type Holder = { body:object+ }
    component <Box content body:object+ /> = { <div>{body}</div> }
    component <Saver /> = {
      state { saved:string = "" }
      <Box><Button label={env.mode} onTapped=<State.Update saved={saved + "!"} /> /></Box>
    }
    component <Shown /> = {
      state { saved:string = "" }
      <Box><Button label={env.mode + saved} onTapped=<State.Update saved={saved + "!"} /> /></Box>
    }
    let differ(left: object+, right: object+) = { changed(diff(<Holder body={left} />, <Holder body={right} />)) }
    let alike(left: object+, right: object+) = { <Holder body={left} /> == <Holder body={right} /> }
  `);
  // The formula ordinary evaluation hands a host for the content, and the one a later render
  // would: the same markup node, with another value of the state field.
  const formulas = (component) => {
    const first = initializeComponent(program, component, {}).rendered.body;
    assert(JSON.stringify(first).includes("$content") && first[0].locals.saved === "", `${component} hands its host ${JSON.stringify(first)}`);
    return [first, [{ ...first[0], locals: { ...first[0].locals, saved: "x" } }]];
  };
  const budgets = [{}, { maxOperations: 2 ** 40 }];
  // Only the handler's body reads `saved` in `Saver`: the two formulas are the same computation.
  const [handlerOnly, handlerOnlyLater] = formulas("Saver");
  // The markup itself reads `saved` in `Shown`: the two differ.
  const [read, readLater] = formulas("Shown");
  const answers = budgets.map((options) => {
    const budget = options.maxOperations === undefined ? "no budget" : "a budget";
    equal(evaluateFunction(program, "differ", [handlerOnly, handlerOnlyLater], options), [], `${budget}: a state field only the handler reads`);
    equal(evaluateFunction(program, "differ", [handlerOnly, handlerOnly], options), [], `${budget}: one formula twice`);
    equal(evaluateFunction(program, "differ", [read, readLater], options), ["body"], `${budget}: a state field the markup reads`);
    // `==` runs the markup where it is and compares what it built, handlers included.
    return [[handlerOnly, handlerOnlyLater], [handlerOnly, handlerOnly], [read, readLater], [read, read]]
      .map(([left, right]) => evaluateFunction(program, "alike", [left, right], options));
  });
  equal(answers[0], answers[1], "== with no budget and with one");
  equal(answers[1], [false, true, false, true], "==");
});

console.log(`# ${passed} audit checks pass`);
if (failures > 0) {
  console.log(`# ${failures} audit checks fail`);
  process.exit(1);
}
