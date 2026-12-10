/**
 * `renderOnce`, by hand: the scenarios of the `add-typescript-render-once` spec that the corpus
 * runner (`render-once.test.mjs`) does not name one by one, the host form a render returns, the
 * limits, the reports, and the hole bodies every computation of a build goes through.
 */
import { spawnSync } from "node:child_process";
import { mkdtempSync, readdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

import { HostMirror, splitBatches } from "@nx-lang/value-stream";

import { environment, evaluateFunction, linkNxIrProgram, prepareNxIrModule, prepareNxIrProgram } from "../dist/src/index.js";
import { renderOnce as renderGuarded } from "../dist/src/session/index.js";
import { $session, renderOnce } from "../dist/src/session/metered.js";
import { linkOrder } from "../dist/src/session/schema.js";

const testRoot = fileURLToPath(new URL(".", import.meta.url));
const repoRoot = resolve(testRoot, "../../..");
const corpusRoot = join(repoRoot, "specs/ir-conformance");
const recordsRoot = join(repoRoot, "specs/value-stream/render-once");
const scriptsRoot = join(repoRoot, "specs/value-stream/runtime");

let failures = 0;
function check(label, run) {
  try {
    run();
    console.log(`ok - ${label}`);
  } catch (error) {
    failures += 1;
    console.log(`not ok - ${label}\n  ${String(error?.stack ?? error).split("\n").join("\n  ")}`);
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
    throw new Error(`${what}: found ${left}, expected ${right}`);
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

/** The image the compiler emits for `source`. */
function compile(source) {
  const dir = mkdtempSync(join(tmpdir(), "nx-session-"));
  try {
    const path = join(dir, "test.nx");
    writeFileSync(path, source);
    const result = spawnSync("cargo", ["run", "-q", "-p", "nx-cli", "--", "codegen", path, "--target", "nx-ir", "--output", join(dir, "ir")], {
      cwd: repoRoot, encoding: "utf8",
    });
    if (result.status !== 0) {
      throw new Error(`the compiler refused the source:\n${result.stdout}\n${result.stderr}`);
    }
    return new Uint8Array(readFileSync(join(dir, "ir", "test.nxir")));
  } finally {
    rmSync(dir, { force: true, recursive: true });
  }
}

const programOf = (source) => prepareNxIrProgram(compile(source));

function loadProgram(name) {
  const dir = join(corpusRoot, name, "expected");
  const modules = new Map();
  for (const file of readdirSync(dir)) {
    if (file.endsWith(".nxir") && !file.endsWith(".stripped.nxir")) {
      const module = prepareNxIrModule(new Uint8Array(readFileSync(join(dir, file))));
      modules.set(module.identity, module);
    }
  }
  return modules;
}

const link = (modules, entry) => linkNxIrProgram(modules.get(entry), { resolve: (identity) => modules.get(identity) });
const components = link(loadProgram("components"), "main.nx");

// ------------------------------------------------------------------------------- the scenarios

check("a component is rendered in place", () => {
  const program = programOf(`
    component <Card title:string /> = { <div class="card">{title}</div> }
    let root() = <section><Card title="Hi" /></section>
  `);
  equal(renderOnce(program, "root"), { $type: "section", content: { $type: "div", class: "card", content: "Hi" } });
  // The guarded build renders the same, from the same prepared program.
  equal(renderGuarded(program, "root"), renderOnce(program, "root"));
});

check("markup reads the environment where it is placed", () => {
  const program = programOf(`
    environment mode: string = "root"
    component <Box content children:object /> = { provide env.mode="box" { <div>{children}</div> } }
    component <Page /> = { <Box><b>{env.mode}</b></Box> }
    let root() = <Page />
  `);
  equal(renderOnce(program, "root"), { $type: "div", content: { $type: "b", content: "box" } });
  equal(renderOnce(program, "Page"), { $type: "div", content: { $type: "b", content: "box" } }, "the component root");
});

check("the options take an environment as the other evaluation APIs do", () => {
  const program = programOf(`
    environment mode: string = "root"
    let root() = <b>{env.mode}</b>
  `);
  equal(renderOnce(program, "root"), { $type: "b", content: "root" });
  equal(renderOnce(program, "root", {}, { environment: environment({ mode: "host" }) }), { $type: "b", content: "host" });
});

const nesting = `
  component <Nest depth:int /> = { if depth > 0 { <div><Nest depth={depth - 1} /></div> } else { <i /> } }
  let root(depth:int) = <Nest depth={depth} />
`;

check("component nesting is bounded", () => {
  const program = programOf(nesting);
  // The root's instance and a hundred under it are 101 levels.
  const found = failure(() => renderOnce(program, "root", { depth: 100 }));
  equal([found.code, found.limit], ["nx-ir-resource-limit", { name: "maxComponentDepth", value: 100 }]);
  assert(renderOnce(program, "root", { depth: 99 }).$type === "div", "a hundred levels render");
  equal(failure(() => renderOnce(program, "root", { depth: 5 }, { maxComponentDepth: 3 })).limit, { name: "maxComponentDepth", value: 3 });
});

check("template nesting is bounded", () => {
  const program = programOf(nesting);
  equal(failure(() => renderOnce(program, "root", { depth: 20 }, { maxInstanceDepth: 4 })).limit, { name: "maxInstanceDepth", value: 4 });
});

// The image rewritten without its templates section: header, directory and the other sections.
function withoutTemplates(image) {
  const view = new DataView(image.buffer, image.byteOffset, image.byteLength);
  const directory = Array.from({ length: view.getUint32(12, true) }, (_, entry) => {
    const at = 16 + entry * 12;
    return [view.getUint32(at, true), view.getUint32(at + 4, true), view.getUint32(at + 8, true)];
  });
  const templates = prepareNxIrModule(image).artifact.templatesSection;
  assert(templates !== undefined, "the image has a templates section to take out");
  // The templates section is the directory's last kind.
  const kind = Math.max(...directory.map(([found]) => found));
  const kept = directory.filter(([found]) => found !== kind);
  const directoryEnd = 16 + kept.length * 12;
  const total = directoryEnd + kept.reduce((sum, [, , length]) => sum + length, 0);
  const rewritten = new Uint8Array(total);
  rewritten.set(image.subarray(0, 8));
  const out = new DataView(rewritten.buffer);
  out.setUint32(8, total, true);
  out.setUint32(12, kept.length, true);
  let offset = directoryEnd;
  kept.forEach(([found, from, length], entry) => {
    out.setUint32(16 + entry * 12, found, true);
    out.setUint32(20 + entry * 12, offset, true);
    out.setUint32(24 + entry * 12, length, true);
    rewritten.set(image.subarray(from, from + length), offset);
    offset += length;
  });
  return rewritten;
}

check("an image without templates is refused, and still evaluates", () => {
  const image = compile(`
    let count() = { 1 + 2 }
    let root() = <b>{count()}</b>
  `);
  const bare = prepareNxIrProgram(withoutTemplates(image));
  assert(bare.entry.module.artifact.templatesSection === undefined, "the rewritten image still has a templates section");
  const found = failure(() => renderOnce(bare, "root"));
  equal(found.code, "nx-ir-templates");
  assert(found.message.includes(`'${bare.entry.module.identity}'`), `the diagnostic does not name the module: ${found.message}`);
  equal(evaluateFunction(bare, "count"), 3);
  equal(renderOnce(prepareNxIrProgram(image), "root"), { $type: "b", content: 3 });
});

check("the first batch is the Rust batch", () => {
  const rendered = $session.render(components, "root");
  const wanted = splitBatches(new Uint8Array(readFileSync(join(scriptsRoot, "components/main.nx--root.nxcs"))))[0];
  equal(Buffer.from(rendered.batch).toString("hex"), Buffer.from(wanted).toString("hex"), "the batch");
});

check("a loop that does not end stops at the output limit", () => {
  const program = programOf("let root(n:int) = { for i in 0..n { <i /> } }");
  const meter = {};
  const usage = {};
  const found = failure(() => renderOnce(program, "root", { n: 100_000_000 }, { maxRangeLength: 200_000_000, meter, usage }));
  equal([found.code, found.limit], ["nx-ir-resource-limit", { name: "maxLiveNodes", value: 1_000_000 }]);
  // A failed render leaves no report.
  equal([meter, usage], [{}, {}], "the reports of a failed render");
  equal(failure(() => renderOnce(program, "root", { n: 50 }, { maxFuel: 20 })).limit, { name: "maxFuel", value: 20 });
  // It fails while creating the node past the limit: the fuel of five rows is not enough to get
  // there, and the fuel of six is.
  const fuelOf = (n) => {
    const spent = {};
    renderOnce(program, "root", { n }, { usage: spent });
    return spent.fuel;
  };
  const limitOf = (maxFuel) => failure(() => renderOnce(program, "root", { n: 100_000_000 }, { maxRangeLength: 200_000_000, maxLiveNodes: 5, maxFuel })).limit;
  equal(limitOf(fuelOf(5)), { name: "maxFuel", value: fuelOf(5) }, "with the fuel of five rows");
  equal(limitOf(fuelOf(6)), { name: "maxLiveNodes", value: 5 }, "with the fuel of six rows");
});

check("a loop that makes no node stops at the item limit", () => {
  // Each iteration holds a row and a leaf of one item, so the render fails creating the row of
  // iteration 2,000,001, holding 4,000,000 items.
  const program = programOf("let root(n:int) = { for i in 0..n { i } }");
  const found = failure(() => renderOnce(program, "root", { n: 100_000_000 }, { maxRangeLength: 200_000_000 }));
  equal([found.code, found.limit], ["nx-ir-resource-limit", { name: "maxLiveItems", value: 4_000_000 }]);
  // Three iterations hold six items; a fourth row passes six.
  equal($session.render(program, "root", { n: 3 }, { maxLiveItems: 6 }).liveItems, 6, "three rows of one item");
  equal(failure(() => renderOnce(program, "root", { n: 4 }, { maxLiveItems: 6 })).limit, { name: "maxLiveItems", value: 6 });
  const fuelOf = (n) => {
    const spent = {};
    renderOnce(program, "root", { n }, { usage: spent });
    return spent.fuel;
  };
  // The fourth row is counted before its iteration is charged: the fuel of three rows is enough
  // to reach it.
  equal(failure(() => renderOnce(program, "root", { n: 100 }, { maxLiveItems: 6, maxFuel: fuelOf(3) })).limit, { name: "maxLiveItems", value: 6 });
});

check("what maxLiveItems counts", () => {
  // A leaf of one value is one item, a leaf of a list its items, an empty leaf none; a value hole's
  // items are its leaf's, counted once; a template instance and a block's slot are not counted.
  const items = (source, args = {}) => $session.render(programOf(source), "root", args).liveItems;
  equal(items("let root() = { 3 }"), 1, "one value");
  equal(items("let root() = { 1 2 3 }"), 3, "a list");
  equal(items("let root(names?:string+) = <div>{names}</div>", { names: ["ada", "kai", "lin"] }), 1 + 3, "a value hole of three");
  equal(items("let root(names?:string+) = <div>{names}</div>"), 1, "an empty value hole");
  equal(items("let root() = <ul>{for i in 0..3 { <li /> }}</ul>"), 1 + 3 * 2, "rows of an instance each");
});

check("a build fails at the node that passes maxLiveNodes", () => {
  // Rows of data nodes, template instances, a component and a handler, and an error of the program in row 40.
  const source = `
    action Pressed = { at:int }
    external component <Button label:string emits { Tapped { } } />
    type Cell = { at:int content items:object+ }
    component <Mark at:int emits { Pressed } /> = { <Button label="mark" onTapped=<Pressed at={at} /> /> }
    let root(n:int, stop:int) = {
      for i in 0..n {
        <Cell at={i}>
          <Mark at={100 / (stop - i)} />
          {for j in 0..3 { <i>{j}</i> }}
        </Cell>
      }
    }
  `;
  const program = programOf(source);
  const usage = {};
  renderOnce(program, "root", { n: 30, stop: 1000 }, { usage });
  const whole = usage.fuel;
  assert(whole > 100, `the build spends ${whole} fuel`);
  const limitOf = (args, options) => {
    const found = failure(() => renderOnce(program, "root", args, options));
    return [found.code, found.limit ?? null];
  };
  // Out of fuel at every event before the sixth node is created, and past it at the node.
  let reached;
  for (let maxFuel = 0; maxFuel < whole; maxFuel += 1) {
    const found = limitOf({ n: 30, stop: 1000 }, { maxFuel, maxLiveNodes: 5 });
    if (reached === undefined && found[1]?.name === "maxLiveNodes") {
      reached = maxFuel;
    }
    equal(
      found,
      ["nx-ir-resource-limit", reached === undefined ? { name: "maxFuel", value: maxFuel } : { name: "maxLiveNodes", value: 5 }],
      `the failure with ${maxFuel} fuel`,
    );
  }
  assert(reached !== undefined && reached < whole / 4, `the build reaches the sixth node with ${reached} fuel`);
  // An error of the program after the limit is passed is not reached.
  const under = failure(() => renderOnce(program, "root", { n: 60, stop: 40 }));
  assert(under.code !== "nx-ir-resource-limit", `the program's error is ${under.code}`);
  equal(limitOf({ n: 60, stop: 40 }, { maxLiveNodes: 5 }), ["nx-ir-resource-limit", { name: "maxLiveNodes", value: 5 }], "the limit before the program's error");
});

check("a loop that does not end stops at the output limit in a small heap", () => {
  // What the build holds is bounded by `maxLiveNodes`: a host with little memory lowers it, and a
  // runaway loop then stops at it well inside the heap. The guarded build is the one a client ships.
  const dir = mkdtempSync(join(tmpdir(), "nx-session-heap-"));
  try {
    writeFileSync(join(dir, "test.nxir"), compile("let root(n:int) = { for i in 0..n { <i /> } }"));
    const script = `
      import { readFileSync } from "node:fs";
      import { prepareNxIrProgram } from ${JSON.stringify(new URL("../dist/src/index.js", import.meta.url).href)};
      import { renderOnce } from ${JSON.stringify(new URL("../dist/src/session/index.js", import.meta.url).href)};
      const program = prepareNxIrProgram(new Uint8Array(readFileSync(${JSON.stringify(join(dir, "test.nxir"))})));
      try {
        renderOnce(program, "root", { n: 100_000_000 }, { maxRangeLength: 200_000_000, maxLiveNodes: 100_000 });
        console.log("returned");
      } catch (error) {
        console.log(JSON.stringify(error?.diagnostics?.[0]?.limit ?? String(error)));
      }
    `;
    const result = spawnSync(process.execPath, ["--max-old-space-size=256", "--input-type=module", "-e", script], { encoding: "utf8" });
    equal([result.status, result.stdout.trim()], [0, JSON.stringify({ name: "maxLiveNodes", value: 100_000 })], `the render in a 256 MB heap${result.status === 0 ? "" : `:\n${result.stderr.slice(0, 2000)}`}`);
  } finally {
    rmSync(dir, { force: true, recursive: true });
  }
});

check("the meter equals the record, and a render reports its fuel", () => {
  const record = JSON.parse(readFileSync(join(recordsRoot, "components.json"), "utf8"))["main.nx::labels"];
  const meter = { sites: "stale", flushes: "stale" };
  const usage = { operations: 5, inputSize: 5, fuel: 5 };
  renderOnce(components, "labels", {}, { meter, usage, maxOperations: 1, origins: { entries: [] } });
  equal(meter, record.meter, "the meter");
  equal(usage, { fuel: 8 }, "the usage");
  assert(!("time" in meter) && !("elapsed" in meter), "the report holds a time");
  // The guarded build takes no meter, and reports the same fuel.
  const ignored = {};
  const guardedUsage = {};
  renderGuarded(components, "labels", {}, { meter: ignored, usage: guardedUsage });
  equal([ignored, guardedUsage], [{}, { fuel: 8 }], "the guarded build's reports");
});

check("the guards are the options', and a bad one is refused", () => {
  for (const name of ["maxFuel", "maxInstanceDepth", "maxComponentDepth", "maxLiveNodes", "maxLiveItems", "maxBatchCells", "maxCallDepth", "maxRangeLength", "maxInputSize"]) {
    for (const value of [-1, 1.5, "7", Number.NaN, 2 ** 53]) {
      const found = failure(() => renderOnce(components, "root", {}, { [name]: value }));
      equal(found.code, "nx-ir-options", `${name}: ${String(value)}`);
      assert(found.message.includes(name), `the diagnostic does not name ${name}: ${found.message}`);
    }
  }
  equal(failure(() => renderOnce(components, "root", {}, { maxLiveNodes: 2 })).limit, { name: "maxLiveNodes", value: 2 });
  equal(failure(() => renderOnce(components, "root", {}, { maxLiveItems: 1 })).limit, { name: "maxLiveItems", value: 1 });
  // A render hands no batch to a host, so the batch size does not bind it.
  equal(renderOnce(components, "root", {}, { maxBatchCells: 10 }), renderOnce(components, "root"), "a render past maxBatchCells");
  equal(failure(() => renderOnce(components, "root", { extra: "abcdefgh" }, { maxInputSize: 1 })).limit, { name: "maxInputSize", value: 1 });
  equal(failure(() => renderOnce(components, "root", {}, { meter: 5 })).code, "nx-ir-options");
  equal(failure(() => renderOnce(components, "root", {}, { meter: Object.freeze({}) })).code, "nx-ir-options");
  equal(failure(() => renderOnce(components, "root", {}, { usage: Object.freeze({}) })).code, "nx-ir-options");
  equal(failure(() => renderOnce(components, "missing")).code, "nx-ir-missing-entrypoint");
});

check("a render refused for its options leaves no earlier report", () => {
  const usage = {};
  const meter = {};
  renderOnce(components, "labels", {}, { usage, meter });
  assert(usage.fuel === 8 && meter.sites !== undefined && meter.flushes !== undefined, "the first render reports");
  equal(failure(() => renderOnce(components, "labels", {}, { usage, meter, maxFuel: -1 })).code, "nx-ir-options");
  equal([usage, meter], [{}, {}], "the reports after a refused limit");
  // A meter that cannot be written to refuses the call, and the usage is cleared all the same.
  const stale = { operations: 5, inputSize: 5, fuel: 99 };
  equal(failure(() => renderOnce(components, "labels", {}, { usage: stale, meter: 5 })).code, "nx-ir-options");
  equal(stale, {}, "the usage after a refused meter");
  // The guarded build takes no meter and clears the usage the same way.
  const guarded = { fuel: 99 };
  equal(failure(() => renderGuarded(components, "labels", {}, { usage: guarded, maxBatchCells: 1.5 })).code, "nx-ir-options");
  equal(guarded, {}, "the guarded build's usage after a refused limit");
});

// ------------------------------------------------------------------------------ the host form

check("a render returns the runtime's host form", () => {
  const program = programOf(`
    abstract external component <Node />
    external component <Button extends Node label:string emits { Tapped { } } />
    external component <Meter extends Node level:float64 count:int note?:string />
    action Saved = { }
    type Point = { x:int y:float64 }
    component <Form extends Node emits { Saved } /> = { <Button label="Save" onTapped=<Saved /> /> }
    let numbers() = <Meter level=1.5 count=3 />
    let point() = <Point x=2 y=0.25 />
    let whole() = <span n=7 f=2.5 t=true>{"a"} {3}</span>
    let empty(): string? = {}
    let button() = <Form />
    let two() = { <Form /> <Form /> }
  `);
  equal(renderOnce(program, "numbers"), { $type: "Meter", level: 1.5, count: 3 });
  equal(renderOnce(program, "point"), { $type: "Point", x: 2, y: 0.25 });
  equal(renderOnce(program, "whole"), { $type: "span", n: 7, f: 2.5, t: true, content: ["a", 3] });
  equal(renderOnce(program, "empty"), []);
  const button = renderOnce(program, "button");
  equal(button, { $type: "Button", label: "Save", onTapped: { $type: "ActionHandler", action: "Button.Tapped", token: "0" } });
  assert(typeof button.onTapped.token === "string", "the token is no string");
  equal(renderOnce(program, "two").map((each) => each.onTapped.token), ["0", "1"], "the tokens, in op order");
});

// --------------------------------------------------------------- numbers beyond the safe range

/** The `whole` field of the `Typed` record a `host-values` root renders, as the mirror reads its tag. */
function wholeOf(program, root, args) {
  const rendered = $session.render(program, root, args);
  const mirror = new HostMirror();
  mirror.apply(rendered.batch);
  equal(rendered.value.whole, evaluateFunction(program, root, Object.values(args)).whole, `the value of ${root}`);
  return [mirror.readTagged().fields.whole, rendered.value.whole];
}

const float = (value) => {
  const bytes = Buffer.alloc(8);
  bytes.writeDoubleBE(value);
  return { float: bytes.toString("hex") };
};

check("a whole number beyond 2^53 at an int field is the float it is, and never wraps", () => {
  const program = link(loadProgram("host-values"), "main.nx");
  // What a host passes where the parameter says `int`: Rust writes the same float.
  for (const value of [2 ** 53 + 2, -(2 ** 53) - 2, 2 ** 60, 2 ** 63, 1e20, -1e20, 1e300]) {
    equal(wholeOf(program, "typedFields", { whole: value, real: 3 }), [float(value), value], `the host's ${value}`);
  }
  equal(wholeOf(program, "typedFields", { whole: 2 ** 53, real: 3 }), [{ int: "9007199254740992" }, 2 ** 53], "2^53");
  equal(wholeOf(program, "typedFields", { whole: -(2 ** 53), real: 3 }), [{ int: "-9007199254740992" }, -(2 ** 53)], "-2^53");
  // What the program computes. Within the safe range it is Rust's int.
  equal(wholeOf(program, "squared", { x: 2 ** 26 }), [{ int: "4503599627370496" }, 2 ** 52], "2^26 squared");
  equal(wholeOf(program, "negated", { x: 0 })[0], { int: "0" }, "0 negated");
  // Beyond it this runtime holds a number, which it writes as the float it is. Rust holds a
  // 64-bit int there: `94906266 * 94906266` is the int `9007199326062756`, and `2^40 * 2^40`
  // wraps to the int `0` (`a_computed_int_beyond_the_safe_range_is_a_wrapping_64_bit_int`).
  equal(wholeOf(program, "squared", { x: 94906266 }), [float(9007199326062756), 9007199326062756], "94906266 squared");
  equal(wholeOf(program, "squared", { x: 2 ** 40 }), [float(2 ** 80), 2 ** 80], "2^40 squared");
  equal(wholeOf(program, "squared", { x: 2 ** 32 }), [float(2 ** 64), 2 ** 64], "2^32 squared");
});

check("an unbounded recursion of fragments fails with a resource limit and no value", () => {
  const program = programOf(`
    let nest(depth:int): object = { if depth > 0 { <div>{nest(depth - 1)}</div> } else { <i /> } }
    component <Deep /> = { <div><Deep /></div> }
    let calls() = { nest(1000000) }
    let instances() = <Deep />
  `);
  for (const root of ["calls", "instances"]) {
    let value;
    const found = failure(() => {
      value = renderOnce(program, root, {}, { maxCallDepth: 10_000_000, maxComponentDepth: 10_000_000, maxInstanceDepth: 10_000_000 });
    });
    equal(found.code, "nx-ir-resource-limit", root);
    assert(found.limit?.name !== undefined, `${root}: the diagnostic names no limit`);
    assert(value === undefined, `${root}: the failed render gave a value`);
  }
});

// ----------------------------------------------------------------------------- the hole bodies

check("every hole run of every corpus render was asked of the hole bodies", () => {
  let renders = 0;
  let sites = 0;
  const problems = [];
  const visit = (label, program, root, args, options) => {
    const order = linkOrder(program).map((module) => module.identity);
    const asked = new Map();
    const bodies = {
      run(body, context, engine) {
        for (const at of body.sites) {
          const kind = ["template", "hole", "node"][at.kind];
          const key = kind === "hole" ? `${order[at.module]} hole ${at.index}.${at.hole}` : `${order[at.module]} ${kind} ${at.index}`;
          asked.set(key, (asked.get(key) ?? 0) + 1);
        }
        return $session.bodies.run(body, context, engine);
      },
    };
    const meter = {};
    try {
      $session.render(program, root, args, { ...options, meter }, bodies);
    } catch (error) {
      if (error?.diagnostics === undefined) {
        throw error;
      }
      return;
    }
    renders += 1;
    const ran = new Map();
    for (const site of meter.sites ?? []) {
      // The computations of the engine are its hole runs: a hole's, and a node's.
      if (site.holeRun !== undefined && (site.kind === "hole" || site.kind === "node")) {
        ran.set(site.kind === "hole" ? `${site.module} hole ${site.template}.${site.hole}` : `${site.module} node ${site.node}`, site.holeRun);
      }
    }
    for (const key of new Set([...ran.keys(), ...asked.keys()])) {
      sites += 1;
      if (ran.get(key) !== asked.get(key)) {
        problems.push(`${label}: ${key} ran ${ran.get(key) ?? 0} times and was asked for ${asked.get(key) ?? 0} times`);
      }
    }
  };
  for (const file of readdirSync(recordsRoot).sort()) {
    const name = file.replace(/\.json$/, "");
    const manifest = JSON.parse(readFileSync(join(corpusRoot, name, "program.json"), "utf8"));
    const modules = loadProgram(name);
    for (const entrypoint of manifest.entrypoints ?? []) {
      const program = link(modules, entrypoint.module);
      const params = program.functionEntrypoints.get(entrypoint.function)?.kind.params ?? [];
      const args = Object.fromEntries((entrypoint.arguments ?? []).slice(0, params.length).map((argument, index) => [params[index].name, argument]));
      const options = entrypoint.environment === undefined ? {} : { environment: environment(entrypoint.environment) };
      visit(`${name} ${entrypoint.function}`, program, entrypoint.function, args, options);
    }
  }
  for (const name of readdirSync(scriptsRoot).sort()) {
    // The limit probes are no scripts.
    if (name === "probes") {
      continue;
    }
    for (const file of readdirSync(join(scriptsRoot, name)).sort()) {
      if (file.endsWith(".json") && !file.endsWith(".expected.json")) {
        const script = JSON.parse(readFileSync(join(scriptsRoot, name, file), "utf8"));
        const options = Object.keys(script.environment ?? {}).length > 0 ? { environment: environment(script.environment) } : {};
        visit(`${name}/${file}`, link(loadProgram(script.program), script.module), script.root, script.arguments ?? {}, options);
      }
    }
  }
  assert(problems.length === 0, `${problems.length} sites differ:\n${problems.slice(0, 20).join("\n")}`);
  assert(renders >= 400 && sites >= 1000, `only ${renders} renders and ${sites} sites were checked`);
});

// --------------------------------------------------------------- the first build's seam

// `$session.start` is test-only (part H's benchmark pages call it, and part B1's commit replaces
// it): in each of its three modes it runs the build `renderOnce` runs.
check("$session.start gives the ops, fuel and batch of a render's first build in each mode", () => {
  const program = link(loadProgram("rows"), "main.nx");
  const args = { count: 50 };
  const rendered = $session.render(program, "Page", args);
  const ops = $session.start(program, "Page", args, {}, "ops");
  equal(ops.batch, undefined, "the batch of \"ops\"");
  equal(ops.fuel, rendered.fuel, "the fuel of \"ops\"");
  equal(ops.liveNodes, rendered.liveNodes, "the live nodes of \"ops\"");
  assert(ops.ops > 50, `only ${ops.ops} ops`);

  const batch = $session.start(program, "Page", args, {}, "batch");
  assert(Buffer.from(batch.batch).equals(Buffer.from(rendered.batch)), "the batch differs from the render's");
  equal([batch.ops, batch.fuel, batch.liveNodes], [ops.ops, ops.fuel, ops.liveNodes], "the counts of \"batch\"");
  // Like `renderOnce`'s, the seam's batch is not bound by `maxBatchCells`.
  equal($session.start(program, "Page", args, { maxBatchCells: 1 }, "batch").batch.length, rendered.batch.length);

  const calls = [];
  let frame;
  const sink = {
    begin(given) {
      frame = given;
      calls.push("begin");
    },
    root: () => calls.push("root"),
    create: () => calls.push("create"),
    createOpen: () => calls.push("createOpen"),
    instance: () => calls.push("instance"),
    end: () => calls.push("end"),
  };
  const replayed = $session.start(program, "Page", args, {}, sink);
  equal([replayed.batch, replayed.ops, replayed.fuel], [undefined, ops.ops, ops.fuel], "the counts of a sink");
  equal([calls[0], calls.at(-1)], ["begin", "end"], "the sink's first and last calls");
  equal(calls.length - 2, ops.ops, "one sink call for each op");
  equal(calls.filter((name) => name === "root").length, 1, "the root ops");
  assert(typeof frame.type === "function" && typeof frame.value === "function" && typeof frame.token === "function", "the frame");
});

if (failures > 0) {
  process.exitCode = 1;
}
