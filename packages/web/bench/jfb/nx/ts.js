// NX's stage-1 first build through the byte path with `DomApplier`: the create rows of the report
// before the TypeScript session exists (part H, design D15). With no session, each create renders
// `Main` again with the rows the host made and applies the first batch to a new `DomApplier`;
// `#clear` renders it with none. Only the create rows are timed.
import { prepareNxIrProgram } from "@nx-lang/ir-runtime";
import { $session } from "@nx-lang/ir-runtime/session";
import { DomApplier } from "@nx-lang/web";

import { commandCount, factories } from "./factories.js";
import { buildRows } from "./labels.js";
import { mountChrome } from "./page.js";

const container = mountChrome("NX first build, byte path, DomApplier");
const program = prepareNxIrProgram(new Uint8Array(await (await fetch("/build/app.nxir")).arrayBuffer()));
const components = factories((id) => render(id === "clear" ? [] : buildRows(commandCount(id))));

function render(rows) {
  const { batch } = $session.start(program, "Main", { rows }, {}, "batch");
  new DomApplier(container, { components }).apply(batch);
}

render([]);
