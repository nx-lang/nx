// NX on the TypeScript session's byte path with `DomApplier`: one session of `Main` for the whole
// page, each dispatch batch run and flushed at once and its batch applied (the `"sync"` flush of
// design D11). What `DomSink` saves over this column is the batch's encoding and decoding.
import { prepareNxIrProgram } from "@nx-lang/ir-runtime";
import { startSession } from "@nx-lang/ir-runtime/session";
import { DomApplier } from "@nx-lang/web";

import { factories } from "./factories.js";
import { buildLabels } from "./labels.js";
import { mountChrome } from "./page.js";

const container = mountChrome("NX TS byte path, DomApplier");
const program = prepareNxIrProgram(new Uint8Array(await (await fetch("/build/app.nxir")).arrayBuffer()));
const session = startSession(program, { root: "Main" });
const applier = new DomApplier(container, {
  send(bytes) {
    session.dispatch(bytes);
    const batch = session.flush();
    if (batch !== undefined) {
      applier.apply(batch);
    }
  },
  components: factories(buildLabels)
});
applier.apply(session.firstBatch);
window.nx = { column: "ts" };
