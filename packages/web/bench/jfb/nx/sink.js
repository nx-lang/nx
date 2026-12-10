// Part H's spike: the first build of a new session given to a `DomSink` prototype as its sink, with
// no batch. As in the byte-path column, each create starts a session over `Main` again, and the
// session it replaces is disposed then; only the create rows are timed.
import { prepareNxIrProgram } from "@nx-lang/ir-runtime";
import { startSession } from "@nx-lang/ir-runtime/session";

import { DomSinkSpike } from "./dom-sink-spike.js";
import { commandCount, factories } from "./factories.js";
import { buildRows } from "./labels.js";
import { mountChrome } from "./page.js";

const container = mountChrome("NX first build, DomSink spike");
const program = prepareNxIrProgram(new Uint8Array(await (await fetch("/build/app.nxir")).arrayBuffer()));
const sink = new DomSinkSpike(container, {
  components: factories((id) => render(id === "clear" ? [] : buildRows(commandCount(id))))
});

/** The session whose build is on the page. */
let shown;

function render(rows) {
  const session = startSession(program, { root: "Main", arguments: { rows }, sink });
  // The session of the build on the page stays until the next build replaces it, as a page's
  // session stays for as long as its DOM does, and as React's tree and Solid's signals do in their
  // columns. With none alive, the collection the benchmark forces before a timed click clears
  // every object shape the engine's optimized code holds weakly, V8 discards that code, and the
  // timed click runs the engine from its first tier again (design.md, *Where the create-1k time
  // goes*). The memory row then counts a live session too.
  shown?.dispose();
  shown = session;
}

render([]);
