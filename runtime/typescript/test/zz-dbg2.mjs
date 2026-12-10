import { readFileSync } from "node:fs";
import * as m from "../dist/src/session/metered.js";
import { link, loadProgram } from "./session-runner.mjs";
const script = JSON.parse(readFileSync(process.argv[2], "utf8"));
const session = m.startSession(link(loadProgram(script.program), script.module), { root: script.root, arguments: script.arguments, environment: script.environment, limits: script.options });
const d0 = m.$session.dump(session);
console.log(Object.keys(d0.now.live));
for (const s of d0.now.live.slots ?? []) console.log(JSON.stringify(s).slice(0, 1500));
console.log("kept", JSON.stringify(d0.now.live.kept).slice(0, 3000));
