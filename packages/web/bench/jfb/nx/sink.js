// Part H's spike: the first build of a new session given to a `DomSink` prototype as its sink, with
// no batch. As in the byte-path column, each create starts a session over `Main` again; only the
// create rows are timed.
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

function render(rows) {
  startSession(program, { root: "Main", arguments: { rows }, sink }).dispose();
}

render([]);
