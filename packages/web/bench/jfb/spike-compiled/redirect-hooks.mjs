// SPIKE: the hooks of redirect.mjs.
import path from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

const here = path.dirname(fileURLToPath(import.meta.url));
let variant = "base";

export function initialize(data) {
  variant = data.variant;
}

const DIST = /runtime\/typescript\/dist\/src\/(index|session\/index|session\/metered)\.js$/;

export async function resolve(specifier, context, next) {
  const resolved = await next(specifier, context);
  const match = DIST.exec(resolved.url);
  if (match !== null && !context.parentURL?.includes("/spike-compiled/")) {
    return { ...resolved, url: pathToFileURL(path.join(here, "out", `runtime-${variant}`, `${match[1]}.js`)).href };
  }
  return resolved;
}
