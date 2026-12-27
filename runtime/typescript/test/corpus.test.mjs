/**
 * The conformance corpus, from the runtime's side: every artifact in `specs/ir-conformance` is
 * prepared, linked where its module table requires, and evaluated, and each named entrypoint's
 * canonical value must equal the result the interpreter recorded. Each lifecycle is initialized
 * and its batches dispatched in order, and every rendered output, tokens included, and every
 * effect list must equal what the interpreter recorded. An entrypoint that names arguments, a
 * case, is evaluated with them, and its recorded result is the Rust runtime's. Every evaluation
 * must cost exactly the operations recorded for it, stop where the recorded failures say a smaller
 * budget stops it, and have exactly the input size recorded for it, where one is; and the usage
 * report must give the recorded numbers. A case marked as one that fails must fail with the code
 * the Rust runtime's diagnostic had and name the argument it named, or none; and a call a limit
 * refuses names no argument. Every evaluation's origins report must give the entries the Rust
 * runtime's report recorded, which is what shows that the two report the same origins, and the
 * report must change nothing the call returns.
 */
import { existsSync, readdirSync, readFileSync, statSync } from "node:fs";
import { join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

import {
  NxIrRuntimeError,
  dispatchComponentActions,
  environment,
  evaluateFunction,
  initializeComponent,
  linkNxIrProgram,
  prepareNxIrModule,
  tryPrepareNxIrModule,
} from "../dist/src/index.js";

const testRoot = fileURLToPath(new URL(".", import.meta.url));
const corpusRoot = resolve(testRoot, "../../../specs/ir-conformance");

function loadCorpus() {
  return readdirSync(corpusRoot)
    .filter((name) => statSync(join(corpusRoot, name)).isDirectory())
    .sort()
    .map((name) => {
      const dir = join(corpusRoot, name);
      const manifest = JSON.parse(readFileSync(join(dir, "program.json"), "utf8"));
      const artifacts = new Map();
      const strippedArtifacts = new Map();
      for (const identity of manifest.emit) {
        const file = identity.replaceAll("/", "__");
        artifacts.set(identity, new Uint8Array(readFileSync(join(dir, "expected", `${file}.nxir`))));
        strippedArtifacts.set(identity, new Uint8Array(readFileSync(join(dir, "expected", `${file}.stripped.nxir`))));
      }
      const results = JSON.parse(readFileSync(join(dir, "expected", "results.json"), "utf8"));
      const operations = JSON.parse(readFileSync(join(dir, "expected", "operations.json"), "utf8"));
      // Only a program with a case marked as one that fails has recorded diagnostics.
      const diagnosticsPath = join(dir, "expected", "diagnostics.json");
      const diagnostics = existsSync(diagnosticsPath) ? JSON.parse(readFileSync(diagnosticsPath, "utf8")) : {};
      const origins = JSON.parse(readFileSync(join(dir, "expected", "origins.json"), "utf8"));
      return { name, manifest, artifacts, strippedArtifacts, results, diagnostics, operations, origins };
    });
}

function stableJson(value) {
  if (Array.isArray(value)) {
    return `[${value.map(stableJson).join(",")}]`;
  }
  if (value !== null && typeof value === "object" && value.$nxKind === "actionHandler") {
    // A handler held in state (RF81): its module and declaration are the linked program, which
    // refers to itself, so it is written by what names it and what it captured.
    const { component, emit, owner, node, body, captured } = value;
    return `handler${stableJson({ component, emit, owner: owner ?? null, node, body, captured })}`;
  }
  if (value !== null && typeof value === "object" && value.$nxKind === "functionReference") {
    // A function held in state, for the same reason, is written as the host is given it.
    return stableJson(value.toJSON());
  }
  if (value !== null && typeof value === "object") {
    const entries = Object.entries(value)
      .sort(([left], [right]) => left.localeCompare(right))
      .map(([key, item]) => `${JSON.stringify(key)}:${stableJson(item)}`);
    return `{${entries.join(",")}}`;
  }
  return JSON.stringify(value);
}

/**
 * Whether a call failed on the limit `name`, with a diagnostic that names no argument: a limit is
 * not in a value the host passed, wherever it is reached.
 */
function stoppedBy(error, name) {
  const diagnostic = error instanceof NxIrRuntimeError ? error.diagnostics[0] : undefined;
  return diagnostic?.limit?.name === name && diagnostic.argument === undefined;
}

/**
 * Checks that an evaluation costs exactly `recorded` operations: under that budget it succeeds,
 * and under one less it fails on the budget.
 */
function checkCount(what, recorded, run) {
  if (!Number.isSafeInteger(recorded)) {
    throw new Error(`${what}: no operation count is recorded (found ${JSON.stringify(recorded)})`);
  }
  try {
    run({ maxOperations: recorded });
  } catch (error) {
    throw new Error(`${what} fails under its recorded count of ${recorded} operations: ${error instanceof Error ? error.message : String(error)}`);
  }
  if (recorded === 0) {
    return;
  }
  try {
    run({ maxOperations: recorded - 1 });
  } catch (error) {
    if (stoppedBy(error, "maxOperations")) {
      return;
    }
    throw new Error(`${what} under ${recorded - 1} operations, one less than recorded, fails otherwise than on the budget, or names an argument: ${error instanceof Error ? error.message : String(error)}`);
  }
  throw new Error(`${what} succeeds under ${recorded - 1} operations, one less than recorded`);
}

/**
 * `options` with the root environment values a case is evaluated with, when it names any. Only a
 * case names them.
 */
function withEnvironment(entrypoint, options) {
  if (entrypoint.environment === undefined) {
    return options;
  }
  if (entrypoint.case === undefined) {
    throw new Error(`${entrypoint.module}::${entrypoint.function}: only a case names an \`environment\``);
  }
  return { ...options, environment: environment(entrypoint.environment) };
}

/**
 * The key an entrypoint's result, count, failures and input size are kept under:
 * `identity::function`, and `identity::function#case` for a case, an entrypoint with arguments.
 * The two members go together.
 */
function entrypointKey(program, entrypoint) {
  if ((entrypoint.arguments === undefined) !== (entrypoint.case === undefined)) {
    throw new Error(`${program.name} ${entrypoint.module}::${entrypoint.function}: \`arguments\` and \`case\` go together`);
  }
  // `fails` is a boolean, and leaving it out is `false`, as the Rust readers of the corpus have it.
  if (entrypoint.fails !== undefined && typeof entrypoint.fails !== "boolean") {
    throw new Error(`${program.name} ${entrypoint.module}::${entrypoint.function}: \`fails\` is \`true\` or \`false\``);
  }
  if (entrypoint.fails && entrypoint.arguments === undefined) {
    throw new Error(`${program.name} ${entrypoint.module}::${entrypoint.function}: only a case is marked \`fails\``);
  }
  const key = `${entrypoint.module}::${entrypoint.function}`;
  return entrypoint.case === undefined ? key : `${key}#${entrypoint.case}`;
}

/**
 * The options an evaluation is compared with its recorded result under: an input limit equal to
 * its recorded input size where one is recorded, so that the size is shown to admit the call and
 * yield the result, and none otherwise.
 */
function underRecordedSize(recorded) {
  return recorded === undefined ? {} : { maxInputSize: recorded };
}

/**
 * Checks that an evaluation's input has exactly the `recorded` size, where one is recorded: the
 * call is refused for its input under a limit one less. That it proceeds under the size itself is
 * checked where its result is compared.
 */
function checkInputSize(what, recorded, run) {
  if (recorded === undefined || recorded === 0) {
    return;
  }
  try {
    run({ maxInputSize: recorded - 1 });
  } catch (error) {
    if (stoppedBy(error, "maxInputSize")) {
      return;
    }
    throw new Error(`${what} under an input limit of ${recorded - 1}, one less than its recorded input size, fails otherwise than on the limit, or names an argument: ${error instanceof Error ? error.message : String(error)}`);
  }
  throw new Error(`${what} proceeds under an input limit of ${recorded - 1}, one less than its recorded input size`);
}

/**
 * Checks that a case marked as one that fails fails with the `recorded` diagnostic: its code, and
 * the argument it names or none. Nothing else is recorded for such a case.
 */
function checkFails(recorded, run) {
  let value;
  try {
    value = run({});
  } catch (error) {
    if (!(error instanceof NxIrRuntimeError)) {
      throw error;
    }
    const actual = error.diagnostics.map(({ code, argument }) => ({ code, argument }));
    if (stableJson(actual) !== stableJson([{ code: recorded?.code, argument: recorded?.argument }])) {
      throw new Error(`expected to fail with ${stableJson(recorded)}, got ${stableJson(actual)}: ${error.message}`);
    }
    return;
  }
  throw new Error(`is marked \`fails\` and gives ${stableJson(value)}`);
}

/**
 * Checks that the usage report of an evaluation gives its recorded operation count and, where one
 * is recorded, its input size, under a budget and a limit it cannot reach.
 */
function checkUsage(what, count, inputSize, run) {
  const usage = {};
  run({ maxOperations: 2 ** 40, maxInputSize: 2 ** 40, usage });
  if (usage.operations !== count) {
    throw new Error(`${what}: the usage report gives ${usage.operations} operations, and ${count} are recorded`);
  }
  if (inputSize !== undefined && usage.inputSize !== inputSize) {
    throw new Error(`${what}: the usage report gives an input size of ${usage.inputSize}, and ${inputSize} is recorded`);
  }
}

let failures = 0;

for (const program of loadCorpus()) {
  for (const [variant, sources] of [
    ["with debug", program.artifacts],
    ["stripped", program.strippedArtifacts],
  ]) {
    const modules = new Map();
    for (const [identity, image] of sources) {
      modules.set(identity, prepareNxIrModule(image));
    }
    // A program's own emitted modules, and only those — no corpus program emits the prelude. So the
    // `ranges` program, whose image links `@nx/prelude.nx`, resolves that slot through the runtime's
    // built-in prelude on every run of this loop, in both variants: the fallback is covered here,
    // incidentally but genuinely. Adding the prelude to `modules` would remove that silently.
    const resolve = (identity) => modules.get(identity);
    for (const entrypoint of program.manifest.entrypoints) {
      let label = `${program.name} (${variant}) ${entrypoint.module}::${entrypoint.function}`;
      try {
        const key = entrypointKey(program, entrypoint);
        label = `${program.name} (${variant}) ${key}`;
        const module = modules.get(entrypoint.module);
        if (module === undefined) {
          throw new Error(`the corpus emits no artifact for ${entrypoint.module}`);
        }
        const linked = linkNxIrProgram(module, { resolve });
        const run = (options) => evaluateFunction(linked, entrypoint.function, entrypoint.arguments ?? [], withEnvironment(entrypoint, options));
        if (entrypoint.fails) {
          checkFails(program.diagnostics[key], run);
          console.log(`ok - ${label} fails as recorded`);
          continue;
        }
        const count = program.operations.counts[key];
        const inputSize = program.operations.inputSizes?.[key];
        checkCount("the evaluation", count, run);
        checkInputSize("the evaluation", inputSize, run);
        checkUsage("the evaluation", count, inputSize, run);
        const actual = run(underRecordedSize(inputSize));
        const expected = program.results[key];
        if (stableJson(actual) !== stableJson(expected)) {
          throw new Error(`expected ${stableJson(expected)}, got ${stableJson(actual)}`);
        }
        console.log(`ok - ${label}`);
      } catch (error) {
        failures += 1;
        console.log(`not ok - ${label}: ${error instanceof Error ? error.message : String(error)}`);
      }
    }
    for (const lifecycle of program.manifest.lifecycles ?? []) {
      const label = `${program.name} (${variant}) ${lifecycle.module}::${lifecycle.component} lifecycle`;
      try {
        const module = modules.get(lifecycle.module);
        if (module === undefined) {
          throw new Error(`the corpus emits no artifact for ${lifecycle.module}`);
        }
        const linked = linkNxIrProgram(module, { resolve });
        const key = `${lifecycle.module}::${lifecycle.component}`;
        const expected = program.results[key];
        const counts = program.operations.counts[key] ?? {};
        const inputSizes = program.operations.inputSizes?.[key] ?? {};
        const expect = (what, actual, wanted) => {
          if (stableJson(actual) !== stableJson(wanted)) {
            throw new Error(`${what}: expected ${stableJson(wanted)}, got ${stableJson(actual)}`);
          }
        };
        const initialize = (options) => initializeComponent(linked, lifecycle.component, lifecycle.props ?? {}, options);
        checkCount("initialization", counts.initial, initialize);
        checkInputSize("initialization", inputSizes.initial, initialize);
        checkUsage("initialization", counts.initial, inputSizes.initial, initialize);
        const initialized = initialize(underRecordedSize(inputSizes.initial));
        expect("initial rendered output", initialized.rendered, expected.initial);
        let instance = initialized.instance;
        lifecycle.batches.forEach((batch, index) => {
          const dispatch = (options) => dispatchComponentActions(linked, instance, batch, options);
          const inputSize = inputSizes.batches?.[index];
          checkCount(`batch ${index}`, counts.batches?.[index], dispatch);
          checkInputSize(`batch ${index}`, inputSize, dispatch);
          checkUsage(`batch ${index}`, counts.batches?.[index], inputSize, dispatch);
          const dispatched = dispatch(underRecordedSize(inputSize));
          expect(`batch ${index} rendered output`, dispatched.rendered, expected.batches[index].rendered);
          expect(`batch ${index} effects`, dispatched.effects, expected.batches[index].effects);
          instance = dispatched.instance;
        });
        console.log(`ok - ${label}`);
      } catch (error) {
        failures += 1;
        console.log(`not ok - ${label}: ${error instanceof Error ? error.message : String(error)}`);
      }
    }
  }
}

// Templates: every corpus image carries a templates section, kind 7, which this runtime reads and
// validates when it prepares the image. The same image without the section must prepare and
// evaluate exactly as with it: every entrypoint's value and every lifecycle's rendered output and
// effects are equal, at equal operation counts. With cells of the section overwritten the image is
// refused with `nx-ir-templates`, as the Rust reader refuses it, or read as valid, and nothing else.
const TEMPLATES_SECTION = 7;

/** The image's directory as `[kind, offset, length]` entries. */
function directoryOf(image) {
  const view = new DataView(image.buffer, image.byteOffset, image.byteLength);
  return Array.from({ length: view.getUint32(12, true) }, (_, entry) => {
    const at = 16 + entry * 12;
    return [view.getUint32(at, true), view.getUint32(at + 4, true), view.getUint32(at + 8, true)];
  });
}

/** The image rewritten without its templates section: header, directory and the other sections. */
function withoutTemplates(image) {
  const kept = directoryOf(image).filter(([kind]) => kind !== TEMPLATES_SECTION);
  const directoryEnd = 16 + kept.length * 12;
  const total = directoryEnd + kept.reduce((sum, [, , length]) => sum + length, 0);
  const rewritten = new Uint8Array(total);
  rewritten.set(image.subarray(0, 8));
  const view = new DataView(rewritten.buffer);
  view.setUint32(8, total, true);
  view.setUint32(12, kept.length, true);
  let offset = directoryEnd;
  kept.forEach(([kind, from, length], entry) => {
    view.setUint32(16 + entry * 12, kind, true);
    view.setUint32(20 + entry * 12, offset, true);
    view.setUint32(24 + entry * 12, length, true);
    rewritten.set(image.subarray(from, from + length), offset);
    offset += length;
  });
  return rewritten;
}

/**
 * The image with cells of its templates section overwritten: its first, middle and last cells and
 * every fifth one between, with values no well-formed section holds there.
 */
function withDamagedTemplates(image) {
  const damaged = image.slice();
  const view = new DataView(damaged.buffer);
  for (const [kind, offset, length] of directoryOf(image)) {
    if (kind !== TEMPLATES_SECTION) {
      continue;
    }
    const cells = length / 4;
    for (let cell = 0; cell < cells; cell += 1) {
      if (cell === 0 || cell === cells - 1 || cell === Math.floor(cells / 2) || cell % 5 === 2) {
        view.setUint32(offset + cell * 4, cell % 2 === 0 ? 0xffffffff : 0x7ffffffe, true);
      }
    }
  }
  return damaged;
}

/** What a run returned and what it cost, as one comparable string, or the failure it raised. */
function outcome(run) {
  const usage = {};
  try {
    const value = run({ maxOperations: 2 ** 40, maxInputSize: 2 ** 40, usage });
    return stableJson({ value, operations: usage.operations });
  } catch (error) {
    return `failed: ${error instanceof Error ? error.message : String(error)}`;
  }
}

/**
 * Prepares an image whose templates section was damaged at `where`, and counts a failure unless it
 * was refused with `nx-ir-templates` alone or prepared. Returns whether it was refused.
 */
function refusedForTemplates(damaged, where) {
  let result;
  try {
    result = tryPrepareNxIrModule(damaged);
  } catch (error) {
    failures += 1;
    console.log(`not ok - ${where} threw: ${error instanceof Error ? error.message : String(error)}`);
    return false;
  }
  if (result.ok) {
    return false;
  }
  const others = result.diagnostics.filter((diagnostic) => diagnostic.code !== "nx-ir-templates");
  if (others.length > 0 || result.diagnostics.length === 0) {
    failures += 1;
    console.log(`not ok - ${where} was refused with ${others.map((diagnostic) => `${diagnostic.code}: ${diagnostic.message}`).join("; ") || "no diagnostic"}`);
  }
  return true;
}

let templateComparisons = 0;
let damagedSections = 0;
for (const program of loadCorpus()) {
  const variants = [
    program.strippedArtifacts,
    new Map([...program.strippedArtifacts].map(([identity, image]) => [identity, withoutTemplates(image)])),
  ];
  for (const [identity, image] of program.strippedArtifacts) {
    if (!directoryOf(image).some(([kind]) => kind === TEMPLATES_SECTION)) {
      failures += 1;
      console.log(`not ok - ${program.name}/${identity} has no templates section`);
      continue;
    }
    if (!prepareNxIrModule(image).artifact.hasTemplates) {
      failures += 1;
      console.log(`not ok - ${program.name}/${identity} was prepared without its templates section`);
    }
    // The first cell of a damaged section is no count of shapes the section can hold.
    if (refusedForTemplates(withDamagedTemplates(image), `${program.name}/${identity} with a damaged templates section`)) {
      damagedSections += 1;
    } else {
      failures += 1;
      console.log(`not ok - ${program.name}/${identity} prepared with a damaged templates section`);
    }
  }
  const linkedVariants = variants.map((sources) => {
    const modules = new Map([...sources].map(([identity, image]) => [identity, prepareNxIrModule(image)]));
    return (identity) => linkNxIrProgram(modules.get(identity), { resolve: (other) => modules.get(other) });
  });
  const compare = (label, runOf) => {
    const [withSection, withoutSection] = linkedVariants.map((link) => outcome((options) => runOf(link, options)));
    if (withSection !== withoutSection) {
      failures += 1;
      console.log(`not ok - ${label}: with the templates section ${withSection}, without it ${withoutSection}`);
    } else {
      templateComparisons += 1;
    }
  };
  for (const entrypoint of program.manifest.entrypoints) {
    compare(`${program.name} ${entrypointKey(program, entrypoint)}`, (link, options) =>
      evaluateFunction(link(entrypoint.module), entrypoint.function, entrypoint.arguments ?? [], withEnvironment(entrypoint, options)),
    );
  }
  for (const lifecycle of program.manifest.lifecycles ?? []) {
    compare(`${program.name} ${lifecycle.module}::${lifecycle.component} lifecycle`, (link, options) => {
      const linked = link(lifecycle.module);
      const initialized = initializeComponent(linked, lifecycle.component, lifecycle.props ?? {}, options);
      const initialOperations = options.usage.operations;
      let instance = initialized.instance;
      const batches = lifecycle.batches.map((batch) => {
        const dispatched = dispatchComponentActions(linked, instance, batch, options);
        instance = dispatched.instance;
        return { rendered: dispatched.rendered, effects: dispatched.effects, operations: options.usage.operations };
      });
      return { initial: initialized.rendered, initialOperations, batches };
    });
  }
}
console.log(`ok - ${templateComparisons} corpus runs evaluate the same with the templates section and without it`);
console.log(`ok - ${damagedSections} images with a damaged templates section refused with nx-ir-templates`);

// The damage sweep over the templates section: every cell of the section, in every corpus image
// whose section is small enough to sweep, overwritten with each of four values. The reader refuses
// the image with `nx-ir-templates` or reads it as valid; it never throws and never reports another
// diagnostic, and an image it reads still links and evaluates or fails with the runtime's own error.
const SWEPT_TEMPLATE_CELLS = 400;
let sweptImages = 0;
let sweptRefused = 0;
let sweptOpened = 0;
for (const program of loadCorpus()) {
  let intact;
  for (const [identity, image] of program.strippedArtifacts) {
    const section = directoryOf(image).find(([kind]) => kind === TEMPLATES_SECTION);
    if (section === undefined || section[2] / 4 > SWEPT_TEMPLATE_CELLS) {
      continue;
    }
    sweptImages += 1;
    const entrypoints = program.manifest.entrypoints.filter((entrypoint) => entrypoint.module === identity);
    for (let offset = section[1]; offset < section[1] + section[2]; offset += 4) {
      for (const value of [0, 1, 0xffffffff, 0x7ffffff0]) {
        const damaged = image.slice();
        const view = new DataView(damaged.buffer);
        if (view.getUint32(offset, true) === value) {
          continue;
        }
        view.setUint32(offset, value, true);
        const where = `${program.name}/${identity} with templates cell ${(offset - section[1]) / 4} = ${value}`;
        if (refusedForTemplates(damaged, where)) {
          sweptRefused += 1;
          continue;
        }
        sweptOpened += 1;
        intact ??= new Map([...program.strippedArtifacts].map(([other, bytes]) => [other, prepareNxIrModule(bytes)]));
        for (const entrypoint of entrypoints) {
          try {
            const linked = linkNxIrProgram(prepareNxIrModule(damaged), { resolve: (other) => intact.get(other) });
            evaluateFunction(linked, entrypoint.function, entrypoint.arguments ?? [], withEnvironment(entrypoint, {}));
          } catch (error) {
            if (!(error instanceof NxIrRuntimeError)) {
              failures += 1;
              console.log(`not ok - ${where}, ${entrypoint.function}() threw a ${error?.constructor?.name}: ${error instanceof Error ? error.message : String(error)}`);
            }
          }
        }
      }
    }
  }
}
console.log(`ok - templates damage sweep over ${sweptImages} images: ${sweptRefused} refused with nx-ir-templates, ${sweptOpened} read as valid, none failed another way`);

// A budget below an evaluation's count stops it at the node the corpus records: the same
// declaration and, from the image with its debug section, the same span. Equal counts alone do not
// show that two runtimes charge in the same order; these do.
let recordedFailures = 0;
for (const program of loadCorpus()) {
  const modules = new Map([...program.artifacts].map(([identity, image]) => [identity, prepareNxIrModule(image)]));
  const resolve = (identity) => modules.get(identity);
  for (const [key, records] of Object.entries(program.operations.failures ?? {})) {
    // A key is `identity::function`, or `identity::function#case` for a case, whose arguments
    // are the entrypoint's: the entrypoint is found by its key, not by parsing the key.
    const entrypoint = program.manifest.entrypoints.find((candidate) => entrypointKey(program, candidate) === key);
    if (entrypoint === undefined) {
      failures += 1;
      console.log(`not ok - ${program.name}: failures are recorded for ${key}, which is no entrypoint`);
      continue;
    }
    const linked = linkNxIrProgram(modules.get(entrypoint.module), { resolve });
    for (const record of records) {
      recordedFailures += 1;
      const label = `${program.name} ${key} under ${record.budget} operations`;
      try {
        evaluateFunction(linked, entrypoint.function, entrypoint.arguments ?? [], withEnvironment(entrypoint, { maxOperations: record.budget }));
        failures += 1;
        console.log(`not ok - ${label}: succeeds`);
      } catch (error) {
        const diagnostic = error instanceof NxIrRuntimeError ? error.diagnostics[0] : undefined;
        // A budget that runs out while an argument is checked is still not in the argument.
        const actual = stableJson({ argument: diagnostic?.argument, declaration: diagnostic?.declaration, limit: diagnostic?.limit, source: diagnostic?.source });
        const wanted = stableJson({ argument: undefined, declaration: record.declaration, limit: { name: "maxOperations", value: record.budget }, source: record.source });
        if (actual === wanted) {
          console.log(`ok - ${label} stops at its recorded node`);
        } else {
          failures += 1;
          console.log(`not ok - ${label}: expected ${wanted}, got ${error instanceof NxIrRuntimeError ? actual : String(error)}`);
        }
      }
    }
  }
}
if (recordedFailures === 0) {
  failures += 1;
  console.log("not ok - the corpus records no failures");
}

/**
 * Runs `run` with an origins report and without one, and checks that the report gives `recorded`
 * and that `returned` reads the same from both, and the usage report the same operations, since
 * an origins report changes neither. Returns what the run with the report returned.
 */
function checkOrigins(recorded, run, returned) {
  const origins = {};
  const usage = {};
  const plainUsage = {};
  // A budget no call reaches, so that the usage report counts operations.
  const maxOperations = Number.MAX_SAFE_INTEGER;
  const reported = run({ origins, usage, maxOperations });
  const plain = run({ usage: plainUsage, maxOperations });
  if (stableJson(returned(reported)) !== stableJson(returned(plain))) {
    throw new Error("gives another value with an origins report than without one");
  }
  if (usage.operations !== plainUsage.operations) {
    throw new Error(`costs ${usage.operations} operations with an origins report and ${plainUsage.operations} without one`);
  }
  if (stableJson(origins.entries) !== stableJson(recorded ?? [])) {
    throw new Error(`the origins report gives ${stableJson(origins.entries)}, and ${stableJson(recorded ?? [])} is recorded`);
  }
  return reported;
}

// Every evaluation's origins report gives the entries the Rust runtime's report recorded from the
// images with their debug sections, and nothing from the stripped ones; a call that fails leaves
// it empty.
for (const program of loadCorpus()) {
  for (const [variant, sources, debug] of [
    ["with debug", program.artifacts, true],
    ["stripped", program.strippedArtifacts, false],
  ]) {
    const modules = new Map([...sources].map(([identity, image]) => [identity, prepareNxIrModule(image)]));
    const resolve = (identity) => modules.get(identity);
    const recorded = (key) => (debug ? program.origins[key] : []);
    for (const entrypoint of program.manifest.entrypoints) {
      const key = entrypointKey(program, entrypoint);
      const label = `${program.name} (${variant}) ${key} origins`;
      try {
        const linked = linkNxIrProgram(modules.get(entrypoint.module), { resolve });
        const run = (options) => evaluateFunction(linked, entrypoint.function, entrypoint.arguments ?? [], withEnvironment(entrypoint, options));
        if (entrypoint.fails) {
          const origins = { entries: [{ path: "", module: "an earlier call", start: 0, end: 0 }] };
          try {
            run({ origins });
          } catch {
            // Expected; what the report holds is checked below.
          }
          if (origins.entries.length !== 0) {
            throw new Error("the failed call left entries");
          }
        } else {
          checkOrigins(recorded(key), run, (value) => value);
        }
        console.log(`ok - ${label}`);
      } catch (error) {
        failures += 1;
        console.log(`not ok - ${label}: ${error instanceof Error ? error.message : String(error)}`);
      }
    }
    for (const lifecycle of program.manifest.lifecycles ?? []) {
      const key = `${lifecycle.module}::${lifecycle.component}`;
      const label = `${program.name} (${variant}) ${key} lifecycle origins`;
      try {
        const linked = linkNxIrProgram(modules.get(lifecycle.module), { resolve });
        const expected = recorded(key);
        let { instance } = checkOrigins(
          expected?.initial,
          (options) => initializeComponent(linked, lifecycle.component, lifecycle.props ?? {}, options),
          ({ rendered, state }) => ({ rendered, state }),
        );
        lifecycle.batches.forEach((batch, index) => {
          try {
            ({ instance } = checkOrigins(
              expected?.batches?.[index],
              (options) => dispatchComponentActions(linked, instance, batch, options),
              ({ rendered, effects, state }) => ({ rendered, effects, state }),
            ));
          } catch (error) {
            throw new Error(`batch ${index}: ${error instanceof Error ? error.message : String(error)}`);
          }
        });
        console.log(`ok - ${label}`);
      } catch (error) {
        failures += 1;
        console.log(`not ok - ${label}: ${error instanceof Error ? error.message : String(error)}`);
      }
    }
  }
}

// An image that uses environment values but does not list `environment-v1` is refused naming the
// feature: each environment image with the feature's name swapped for another of the same length.
{
  const feature = new TextEncoder().encode("environment-v1");
  const other = new TextEncoder().encode("constraints-v1");
  const program = loadCorpus().find((candidate) => candidate.name === "environment");
  for (const [identity, image] of program.artifacts) {
    const damaged = image.slice();
    let found = false;
    for (let index = 0; index + feature.length <= damaged.length; index += 1) {
      if (feature.every((byte, offset) => damaged[index + offset] === byte)) {
        damaged.set(other, index);
        found = true;
      }
    }
    const result = tryPrepareNxIrModule(damaged);
    const messages = result.ok ? [] : result.diagnostics.map((diagnostic) => diagnostic.message);
    if (
      found &&
      messages.length === 1 &&
      messages[0].includes("requires the feature 'environment-v1' the module does not list")
    ) {
      console.log(`ok - environment/${identity} without environment-v1 is refused naming the feature`);
    } else {
      failures += 1;
      console.log(`not ok - environment/${identity} without environment-v1: ${JSON.stringify(messages)}`);
    }
  }
}

// Damage: every corpus image cut at every four-byte boundary, and every cell of the smallest one
// with a function entrypoint overwritten, must be refused with a diagnostic or read as a valid
// image, never thrown. A damaged image that prepared is then linked and each of its entrypoints
// evaluated, and anything that throws must be the runtime's own error, since a stranger's share
// is evaluated, not just opened.
const corpus = loadCorpus();
const images = corpus.flatMap((program) =>
  [...program.artifacts, ...program.strippedArtifacts].map(([identity, image]) => ({ program, identity, image })),
);
let refusedTruncations = 0;
for (const { image } of images) {
  for (let end = 0; end < image.byteLength; end += 4) {
    const result = tryPrepareNxIrModule(image.subarray(0, end));
    if (result.ok) {
      failures += 1;
      console.log(`not ok - an image cut at ${end} of ${image.byteLength} bytes prepared`);
    } else {
      refusedTruncations += 1;
    }
  }
}
console.log(`ok - ${refusedTruncations} truncated images refused`);
const subject = images
  .filter(({ program, identity }) => program.manifest.entrypoints.some((entrypoint) => entrypoint.module === identity))
  .reduce((best, candidate) => (candidate.image.byteLength < best.image.byteLength ? candidate : best));
const subjectEntrypoints = subject.program.manifest.entrypoints.filter((entrypoint) => entrypoint.module === subject.identity);
const intactModules = new Map([...subject.program.strippedArtifacts].map(([identity, image]) => [identity, prepareNxIrModule(image)]));
let opened = 0;
let refused = 0;
let evaluated = 0;
let evaluationsFailed = 0;
for (let offset = 0; offset < subject.image.byteLength; offset += 4) {
  for (const value of [0, 1, 0xffffffff, 0x7ffffff0]) {
    const damaged = subject.image.slice();
    new DataView(damaged.buffer).setUint32(offset, value, true);
    let result;
    try {
      result = tryPrepareNxIrModule(damaged);
    } catch (error) {
      failures += 1;
      console.log(`not ok - cell ${offset / 4} = ${value} threw: ${error instanceof Error ? error.message : String(error)}`);
      continue;
    }
    if (!result.ok) {
      refused += 1;
      continue;
    }
    opened += 1;
    for (const { function: name, arguments: args } of subjectEntrypoints) {
      try {
        const linked = linkNxIrProgram(result.value, { resolve: (identity) => intactModules.get(identity) });
        evaluateFunction(linked, name, args ?? []);
        evaluated += 1;
      } catch (error) {
        if (error instanceof NxIrRuntimeError) {
          evaluationsFailed += 1;
        } else {
          failures += 1;
          console.log(`not ok - cell ${offset / 4} = ${value}, ${name}() threw a ${error?.constructor?.name}: ${error instanceof Error ? error.message : String(error)}`);
        }
      }
    }
  }
}
console.log(`ok - ${subject.program.name}/${subject.identity}: ${opened} damaged images opened, ${refused} refused, none threw`);
console.log(`ok - ${evaluated} entrypoint evaluations of damaged images succeeded, ${evaluationsFailed} failed with a runtime error, none threw anything else`);

if (failures > 0) {
  throw new Error(`${failures} corpus entrypoint(s) failed`);
}
