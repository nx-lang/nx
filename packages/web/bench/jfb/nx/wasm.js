// NX on `@nx-lang/sdk-wasm`'s session with `DomApplier`: the session's column of the report. The
// page builds `app.nx` with the SDK at startup, and each dispatch is flushed and applied at once
// (the `"sync"` flush of design D11).
import { compileNxModule, createNxHost } from "@nx-lang/sdk-wasm";
import { DomApplier } from "@nx-lang/web";

import { commandArgs, factories } from "./factories.js";
import { buildLabels } from "./labels.js";
import { mountChrome } from "./page.js";

const container = mountChrome("NX on sdk-wasm with DomApplier");
const [module, source] = await Promise.all([
  compileNxModule(fetch("/build/nx.wasm")),
  fetch("/build/app.nx").then((response) => response.text())
]);
const host = createNxHost(module);
const artifact = host.buildProgramArtifact(source, { fileName: "app.nx" });
const session = artifact.startSession({ root: "Main" });
artifact.dispose();

const applier = new DomApplier(container, {
  send(bytes) {
    session.dispatch(bytes);
    const batch = session.flush();
    if (batch !== undefined) {
      applier.apply(batch);
    }
  },
  components: factories((id, context) => context.dispatch("onClicked", commandArgs(id, buildLabels)))
});
applier.apply(session.firstBatch);
window.nx = { column: "wasm", memoryBytes: () => host.memoryBytes };
