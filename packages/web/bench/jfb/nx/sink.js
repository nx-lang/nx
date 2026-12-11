// NX on `DomSink`, the column D12's gate is judged on: one session of `Main` for the whole page,
// mounted with `mountSession` and flushed after each dispatch (`flush: "sync"`, design D11).
import { prepareNxIrProgram } from "@nx-lang/ir-runtime";
import { mountSession } from "@nx-lang/web/session";

import { factories } from "./factories.js";
import { buildLabels } from "./labels.js";
import { mountChrome } from "./page.js";

const container = mountChrome("NX TS DomSink");
const program = prepareNxIrProgram(new Uint8Array(await (await fetch("/build/app.nxir")).arrayBuffer()));
mountSession(program, { root: "Main" }, container, {
  components: factories(buildLabels),
  flush: "sync",
  onError: (error) => {
    window.nxError = String(error?.stack ?? error);
    console.error(error);
  }
});
window.nx = { column: "sink" };
