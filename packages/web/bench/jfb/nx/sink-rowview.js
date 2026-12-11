// Spike: the DomSink column over app-rowview.nx, the row as a stateless authored component.
import { prepareNxIrProgram } from "@nx-lang/ir-runtime";
import { mountSession } from "@nx-lang/web/session";

import { factories } from "./factories.js";
import { buildLabels } from "./labels.js";
import { mountChrome } from "./page.js";

const container = mountChrome("NX TS DomSink, RowView component");
const program = prepareNxIrProgram(new Uint8Array(await (await fetch("/build/app-rowview.nxir")).arrayBuffer()));
mountSession(program, { root: "Main" }, container, {
  components: factories(buildLabels),
  flush: "sync",
  onError: (error) => {
    window.nxError = String(error?.stack ?? error);
    console.error(error);
  }
});
window.nx = { column: "sink-rowview" };
