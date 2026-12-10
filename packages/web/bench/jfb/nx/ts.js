// The first build of a TypeScript session through the byte path with `DomApplier`: the create rows
// of the report (part H, design D15). Each create starts a session over `Main` again with the rows
// the host made and applies its first batch to a new `DomApplier`;
// `#clear` renders it with none, and the session a build replaces is disposed then. Only the create
// rows are timed.
import { prepareNxIrProgram } from "@nx-lang/ir-runtime";
import { startSession } from "@nx-lang/ir-runtime/session";
import { DomApplier } from "@nx-lang/web";

import { commandCount, factories } from "./factories.js";
import { buildRows } from "./labels.js";
import { mountChrome } from "./page.js";

const container = mountChrome("NX first build, byte path, DomApplier");
const program = prepareNxIrProgram(new Uint8Array(await (await fetch("/build/app.nxir")).arrayBuffer()));
const components = factories((id) => render(id === "clear" ? [] : buildRows(commandCount(id))));

/** The session whose build is on the page. */
let shown;

function render(rows) {
  const session = startSession(program, { root: "Main", arguments: { rows } });
  new DomApplier(container, { components }).apply(session.firstBatch);
  // The session of the build on the page stays until the next build replaces it (see `sink.js`).
  shown?.dispose();
  shown = session;
}

render([]);
