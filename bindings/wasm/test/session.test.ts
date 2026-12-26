import { execFileSync } from "node:child_process";
import { fileURLToPath } from "node:url";

import { evaluateFunction, prepareNxIrProgram } from "@nx-lang/ir-runtime";
import { HostMirror, TypeKind, decodeBatch } from "@nx-lang/value-stream";
import { DomApplier, type ExternalContext } from "@nx-lang/web";
import { JSDOM } from "jsdom";
import { afterAll, beforeAll, describe, expect, it } from "vitest";

import * as sdk from "../src/node.js";
import { NxDisposedResourceError, NxEvaluationError } from "../src/errors.js";
import type { NxHost, NxSession } from "../src/host.js";
import { createNxHost } from "../src/node.js";
import { nxModule } from "./support.js";

const counter = `
external component <Label text:string />
external component <Button label:string emits { Tapped { } } />
environment unit: string = "taps"

component <Counter start:int = 0 emits { Changed { value:int } } /> = {
  state { count:int = {start} }
  <div class="counter">
    <p>{count + " " + env.unit}</p>
    <Button label="More" onTapped={<State.Update count={count + 1} /> <Counter.Changed value={count + 1} />} />
    <Button label="Loop" onTapped=<State.Update count={count + 1000} /> />
    {for i in 0..count { <i>{i}</i> }}
  </div>
}
`;

const templatedList = `
abstract external component <Node />
external component <Label extends Node text:string />
external component <List extends Node TItem:type ItemsSource?:TItem+ ItemTemplate?:<function Item:TItem Index:int />: Node />

type Contact = {
  key email

  email: string
  weight: int = 1
}

let <Row Item:Contact Index:int />: Node = <Label text={Item.email + " " + 100 / Item.weight + " #" + Index} />

let page(weight:int = 1) =
  <List TItem=Contact ItemsSource={<Contact email="ada" /> <Contact email="kai" weight={weight} />} ItemTemplate={Row} />
`;

describe("a reactive session", () => {
  let host: NxHost;

  beforeAll(() => {
    host = createNxHost(nxModule);
  });

  afterAll(() => {
    host.dispose();
  });

  /** A page that applies a session's batches to a DOM and sends its buttons' taps back. */
  function page(session: NxSession): {
    container: Element;
    effects: unknown[];
    applier: DomApplier;
    button(label: string): HTMLElement;
  } {
    const { document } = new JSDOM("<!doctype html><body></body>").window;
    const container = document.createElement("main");
    const effects: unknown[] = [];
    const applier = new DomApplier(container, {
      send: (bytes) => effects.push(...session.dispatch(bytes).effects),
      components: {
        Button: (context: ExternalContext) => {
          const element = document.createElement("button");
          element.textContent = context.fields["label"] as string;
          element.addEventListener("click", () => context.dispatch("onTapped"));
          return element;
        }
      }
    });
    applier.apply(session.firstBatch);
    return {
      container,
      effects,
      applier,
      button: (label) =>
        Array.from(container.querySelectorAll("button")).find((button) => button.textContent === label)!
    };
  }

  it("drives a counter end to end through DomApplier", () => {
    const artifact = host.buildProgramArtifact(counter, { fileName: "main.nx" });
    const session = artifact.startSession({ root: "Counter", arguments: { start: 2 } });
    // The session holds what it needs of the program.
    artifact.dispose();
    try {
      expect(session.firstBatch).toBeInstanceOf(Uint8Array);
      const { container, effects, applier } = page(session);
      const document = container.ownerDocument;
      expect(container.querySelector("p")!.textContent).toBe("2 taps");

      // The button's factory dispatches the handler's token; nothing is written until the flush.
      container.querySelector("button")!.click();
      expect(effects).toEqual([{ component: "Counter", action: { $type: "Counter.Changed", value: 3 } }]);
      expect(container.querySelector("p")!.textContent).toBe("2 taps");
      const batch = session.flush();
      expect(batch).toBeInstanceOf(Uint8Array);
      applier.apply(batch!);
      expect(container.querySelector("p")!.textContent).toBe("3 taps");
      expect(applier.brokenReason).toBeNull();

      // A flush with no input since the last one says nothing.
      expect(session.flush()).toBeUndefined();

      // A root environment value reaches its reader, and the state the component holds stays.
      session.setEnvironment({ unit: "clicks" });
      session.setArguments({ start: 9 });
      applier.apply(session.flush()!);
      expect(container.querySelector("p")!.textContent).toBe("3 clicks");

      // A reset builds the same output from nothing, for a host that lost its tree.
      const rebuilt = document.createElement("main");
      new DomApplier(rebuilt, {
        components: { Button: () => document.createElement("button") }
      }).apply(session.reset());
      expect(rebuilt.querySelector("p")!.textContent).toBe("3 clicks");
    } finally {
      session.dispose();
    }
  });

  it("realizes an item of a templated list and reads it back with HostMirror", () => {
    using artifact = host.buildProgramArtifact(templatedList, { fileName: "main.nx" });
    using session = artifact.startSession({ root: "page" });
    const mirror = new HostMirror();
    mirror.apply(session.firstBatch);
    // The root is the list's node.
    const root = decodeBatch(session.firstBatch).ops.find((op) => op.op === "root")!;
    const list = root.op === "root" && root.value.tag === "node" ? root.value.id : -1;
    const request = { node: list, template: "ItemTemplate", items: "ItemsSource", index: 1, item: "Item" };

    // A parameter the template's function type does not have is refused, and changes nothing.
    try {
      session.realizeItem({ ...request, item: "Row" });
      expect.unreachable("the request names no parameter");
    } catch (error) {
      expect((error as NxEvaluationError).diagnostics[0]!.code).toBe("nx-session-item");
    }

    const item = session.realizeItem({ ...request, indexParam: "Index" });
    expect(item).toBe(0);
    // The same key and index is the same item.
    expect(session.realizeItem({ ...request, indexParam: "Index" })).toBe(0);
    mirror.apply(session.flush()!);
    expect(mirror.readItemsTagged()).toEqual([
      {
        item: 0,
        element: "List",
        field: "ItemTemplate",
        index: 1,
        content: { record: "Label", fields: { text: { string: "kai 100 #1" } } }
      }
    ]);
    expect(session.itemFailures()).toEqual([]);

    // An item whose content fails is emptied and reported, and the flush goes through.
    session.setArguments({ weight: 0 });
    mirror.apply(session.flush()!);
    expect(mirror.readItemsTagged()[0]).toMatchObject({ item: 0, content: { empty: true } });
    const failures = session.itemFailures();
    expect(failures.map((failure) => failure.item)).toEqual([0]);
    expect(failures[0]!.diagnostics[0]!.code).toBe("nx-ir-division-by-zero");

    session.releaseItem(item);
    mirror.apply(session.flush()!);
    expect(mirror.realizedItems.size).toBe(0);
  });

  it("throws on a flush that runs out of fuel, and goes on", () => {
    using artifact = host.buildProgramArtifact(counter, { fileName: "main.nx" });
    using session = artifact.startSession({ root: "Counter", limits: { maxFuel: 200 } });
    const view = page(session);

    // "Loop" adds a thousand to the count, and the body writes a row for each.
    view.button("Loop").click();
    let failure: unknown;
    try {
      session.flush();
    } catch (error) {
      failure = error;
    }
    expect(failure).toBeInstanceOf(NxEvaluationError);
    const diagnostics = (failure as NxEvaluationError).diagnostics;
    expect(diagnostics[0]!.code).toBe("nx-ir-resource-limit");
    expect(diagnostics[0]!.help).toBe("The limit reached is maxFuel (200).");
    expect(diagnostics[0]!.note).toBe("In main.nx::Counter. Discarded inputs: dispatch 0.");
    expect(host.crashed).toBe(false);

    // The session is what it was after its last flush: the next tap counts from there.
    view.button("More").click();
    const batch = session.flush();
    expect(batch).toBeInstanceOf(Uint8Array);
    const mirror = new HostMirror();
    mirror.apply(session.reset());
    expect(JSON.stringify(mirror.readTagged())).toContain("1 taps");
  });

  it("throws on a flush that holds more rows than maxLiveItems, and goes on", () => {
    using artifact = host.buildProgramArtifact(counter, { fileName: "main.nx" });
    using session = artifact.startSession({ root: "Counter", limits: { maxLiveItems: 100 } });
    const view = page(session);

    // "Loop" adds a thousand rows, each holding a row, a leaf and the leaf of its text.
    view.button("Loop").click();
    let failure: unknown;
    try {
      session.flush();
    } catch (error) {
      failure = error;
    }
    expect(failure).toBeInstanceOf(NxEvaluationError);
    const diagnostics = (failure as NxEvaluationError).diagnostics;
    expect(diagnostics[0]!.code).toBe("nx-ir-resource-limit");
    expect(diagnostics[0]!.help).toBe("The limit reached is maxLiveItems (100).");

    // A tap that stays within the limit flushes.
    view.button("More").click();
    expect(session.flush()).toBeInstanceOf(Uint8Array);
    const mirror = new HostMirror();
    mirror.apply(session.reset());
    expect(JSON.stringify(mirror.readTagged())).toContain("1 taps");
  });

  /** The text of the counter's paragraph in what a reset or reload batch builds. */
  function built(batch: Uint8Array): { mirror: HostMirror; text: string } {
    const mirror = new HostMirror();
    mirror.apply(batch);
    const text = /"(\w+ )?\d+ taps"/.exec(JSON.stringify(mirror.readTagged()))?.[0] ?? "";
    return { mirror, text };
  }

  it("reloads an edited program and keeps the count", () => {
    using artifact = host.buildProgramArtifact(counter, { fileName: "main.nx" });
    using session = artifact.startSession({ root: "Counter", arguments: { start: 2 } });
    const view = page(session);
    // A tap the host has not flushed is taken by the reload.
    view.button("More").click();

    const edited = host.buildProgramArtifact(counter.replace('{count + " "', '{"count " + count + " "'), {
      fileName: "main.nx"
    });
    const reloaded = session.reload(edited);
    // The session holds what it needs of the new program.
    edited.dispose();
    expect(built(reloaded.batch).text).toBe('"count 3 taps"');
    expect(decodeBatch(reloaded.batch).header).toMatchObject({ reset: true, epoch: 1 });
    expect(reloaded.report).toEqual({ all: false, changed: [], below: [], unmatched: [] });

    // Reset all starts every instance over: the report says so and lists none.
    const restarted = session.reload(artifact, { resetAll: true });
    expect(built(restarted.batch).text).toBe('"2 taps"');
    expect(restarted.report).toEqual({ all: true, changed: [], below: [], unmatched: [] });
    expect(decodeBatch(restarted.batch).header.epoch).toBe(2);
  });

  it("leaves the session as it was when a reload fails", () => {
    using artifact = host.buildProgramArtifact(counter, { fileName: "main.nx" });
    using session = artifact.startSession({ root: "Counter" });
    const view = page(session);
    view.button("More").click();
    view.applier.apply(session.flush()!);

    // The new program has no root of that name.
    using other = host.buildProgramArtifact("let page() = { 1 }", { fileName: "main.nx" });
    expect(() => session.reload(other)).toThrowError(NxEvaluationError);
    expect(host.crashed).toBe(false);

    // The session goes on with the program and the tokens it had.
    view.button("More").click();
    view.applier.apply(session.flush()!);
    expect(view.container.querySelector("p")!.textContent).toBe("2 taps");

    const disposed = host.buildProgramArtifact(counter, { fileName: "main.nx" });
    disposed.dispose();
    expect(() => session.reload(disposed)).toThrowError(NxDisposedResourceError);
  });

  it("undoes a flush and a reload the host could not apply", () => {
    using artifact = host.buildProgramArtifact(counter, { fileName: "main.nx" });
    using session = artifact.startSession({ root: "Counter", keepUndo: true });
    const view = page(session);

    view.button("More").click();
    // The host drops this batch and undoes the flush: the tap is gone with it.
    expect(session.flush()).toBeInstanceOf(Uint8Array);
    expect(session.undoFlush()).toEqual(["dispatch 0"]);
    expect(session.flush()).toBeUndefined();

    // An undone reload: the session runs the old program, and the page's tokens still run.
    const reloaded = session.reload(artifact, { resetAll: true });
    expect(reloaded.report.all).toBe(true);
    expect(session.undoFlush()).toEqual([]);
    view.button("More").click();
    view.applier.apply(session.flush()!);
    expect(view.container.querySelector("p")!.textContent).toBe("1 taps");
    expect(view.applier.brokenReason).toBeNull();
  });

  it("refuses to undo in a session started without keepUndo", () => {
    using artifact = host.buildProgramArtifact(counter, { fileName: "main.nx" });
    using session = artifact.startSession({ root: "Counter" });
    const view = page(session);
    view.button("More").click();
    view.applier.apply(session.flush()!);
    try {
      session.undoFlush();
      expect.unreachable("the session keeps nothing to undo with");
    } catch (error) {
      expect(error).toBeInstanceOf(NxEvaluationError);
      expect((error as NxEvaluationError).diagnostics[0]!.code).toBe("nx-session-undo");
    }
    // The session goes on.
    view.button("More").click();
    view.applier.apply(session.flush()!);
    expect(view.container.querySelector("p")!.textContent).toBe("2 taps");
  });

  it("refuses a root it cannot render, a batch it cannot read and a disposed session", () => {
    using artifact = host.buildProgramArtifact(counter, { fileName: "main.nx" });
    expect(() => artifact.startSession({ root: "Missing" })).toThrowError(NxEvaluationError);

    const session = artifact.startSession({ root: "Counter" });
    try {
      session.dispatch(new Uint8Array([1, 2, 3]));
      expect.unreachable("bytes that are no dispatch batch are refused");
    } catch (error) {
      expect(error).toBeInstanceOf(NxEvaluationError);
      expect((error as NxEvaluationError).diagnostics[0]!.code).toBe("nx-ir-dispatch");
    }
    expect(session.flush()).toBeUndefined();

    session.dispose();
    session.dispose();
    expect(() => session.flush()).toThrowError(NxDisposedResourceError);
  });

  it("offers a session and no evaluation", () => {
    using artifact = host.buildProgramArtifact("let root() = { 42 }");
    expect(typeof artifact.startSession).toBe("function");
    const names = [...Object.keys(sdk), ...Object.getOwnPropertyNames(Object.getPrototypeOf(artifact))];
    // `NxEvaluationError` is the error a failed call throws, here as before.
    expect(names.filter((name) => /evaluat/i.test(name) && !name.endsWith("Error"))).toEqual([]);
  });

  // `nx-ir-format`, "A markup formula is captured, stamped and placed": a host that holds a
  // `$content` record gives it back in a root's argument, and the session places it where the
  // program puts it. The session's stream holds no content type.
  it("places a $content record a host passes as a root argument", () => {
    const boxed = `
environment mode: string = "light"
component <Box content body:object+ /> = { <div>{provide env.mode="box" { body }}</div> }
let boxed() = <Box><b>{env.mode}</b></Box>
`;
    using artifact = host.buildProgramArtifact(boxed, { fileName: "main.nx" });
    // What ordinary evaluation hands a host for the box's content.
    const descriptor = evaluateFunction(prepareNxIrProgram(artifact.generateNxIr()[0]!.bytes), "boxed") as {
      body: { $type: string }[];
    };
    expect(descriptor.body[0]!.$type).toBe("$content");

    using session = artifact.startSession({ root: "Box", arguments: { body: descriptor.body } });
    expect(decodeBatch(session.firstBatch).types.some((type) => type.kind === TypeKind.content)).toBe(false);
    const mirror = new HostMirror();
    mirror.apply(session.firstBatch);
    expect(mirror.readTagged()).toEqual({
      element: "div",
      ns: 0,
      fields: { content: { element: "b", ns: 0, fields: { content: { string: "box" } } } }
    });

    const { document } = new JSDOM("<!doctype html><body></body>").window;
    const container = document.createElement("main");
    new DomApplier(container).apply(session.firstBatch);
    expect(container.innerHTML).toBe("<div><b>box</b></div>");
  });

  // The stack budget is measured on the module's linear-memory stack, 16 MiB, and stands for the
  // engine's native stack, which is what can overflow and which the module cannot measure. The
  // default budget, 512 KiB, ends a root that renders itself before this engine's stack does,
  // with the nesting limits out of the way.
  it("ends a function that renders itself at the default maxStackBytes, not at a trap", () => {
    using artifact = host.buildProgramArtifact("let Tree(n: int): object = <div>{Tree(n + 1)}</div>", {
      fileName: "main.nx"
    });
    let failure: unknown;
    try {
      artifact.startSession({
        root: "Tree",
        arguments: { n: 0 },
        limits: { maxInstanceDepth: 1_000_000, maxFuel: 1_000_000_000 }
      });
    } catch (error) {
      failure = error;
    }
    expect(failure).toBeInstanceOf(NxEvaluationError);
    const diagnostic = (failure as NxEvaluationError).diagnostics[0]!;
    expect(diagnostic.code).toBe("nx-ir-resource-limit");
    expect(diagnostic.help).toBe("The limit reached is maxStackBytes (524288).");
    expect(host.crashed).toBe(false);

    // With every default it ends at a guard too, whichever comes first.
    expect(() => artifact.startSession({ root: "Tree", arguments: { n: 0 } })).toThrowError(NxEvaluationError);
    expect(host.crashed).toBe(false);
  });

  // On a native stack smaller than the default budget, here a quarter of V8's default, the
  // default budget cannot stop the run and the engine traps. A host there sets the budget to what
  // it has free, and the run ends in a diagnostic naming `maxStackBytes`.
  it("ends it at maxStackBytes on a stack smaller than the default budget, when the host fits the budget", () => {
    const fixture = fileURLToPath(new URL("./fixtures/session-small-stack.mjs", import.meta.url));
    const output = execFileSync(process.execPath, ["--stack-size=246", "--no-warnings", fixture], {
      encoding: "utf8",
      stdio: ["ignore", "pipe", "ignore"]
    });
    const result = JSON.parse(output.trim().split("\n").at(-1)!) as Record<string, unknown>;
    expect(result["byDefault"]).toEqual({ error: "NxHostCrashedError", help: null, crashed: true });
    expect(result["fitted"]).toEqual({
      error: "NxEvaluationError",
      help: "The limit reached is maxStackBytes (131072).",
      crashed: false
    });
  });

  it("reports a request it cannot read as diagnostics, and the session goes on", () => {
    using artifact = host.buildProgramArtifact(counter, { fileName: "main.nx" });
    const code = (call: () => unknown): string | undefined => {
      try {
        call();
      } catch (error) {
        expect(error).toBeInstanceOf(NxEvaluationError);
        return (error as NxEvaluationError).diagnostics[0]!.code;
      }
      return undefined;
    };
    // A limit the session does not have, as plain JavaScript can pass one.
    const limits = { maxfuel: 1 } as object;
    expect(code(() => artifact.startSession({ root: "Counter", limits }))).toBe("nx-session-request");

    using session = artifact.startSession({ root: "Counter" });
    // Values that are no canonical values.
    expect(code(() => session.setArguments({ start: { $type: 5 } }))).toBe("nx-session-request");
    expect(code(() => session.setEnvironment({ unit: { $type: 5 } }))).toBe("nx-session-request");
    expect(session.flush()).toBeUndefined();
    expect(host.crashed).toBe(false);
  });
});
