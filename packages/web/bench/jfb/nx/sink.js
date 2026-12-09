// Part H's spike: NX's stage-1 first build replayed to a `DomSink` prototype through the seam, with
// no batch. As in the byte-path column, each create renders `Main` again; only the create rows are
// timed.
import { prepareNxIrProgram } from "@nx-lang/ir-runtime";
import { $session } from "@nx-lang/ir-runtime/session";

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
  $session.start(program, "Main", { rows }, {}, sink);
}

render([]);
