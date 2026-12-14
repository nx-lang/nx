// Rebuilds the vendored apps of js-framework-benchmark from their source at the pinned commit, with
// the upstream toolchain and lockfiles, and copies the built output, the benchmark's stylesheet and
// every license into `vendor/`: React 19, Solid and vanilla JS from upstream, and Effect UI, which is
// not an upstream entry, from its own repository's benchmark app (`packages/ui/benchmark/
// js-framework-benchmark/effect-ui`) at a pinned commit, packed the way its `run.sh` packs it.
//
//   node bench/jfb/vendor.mjs [--only <name,name>] [commit]
//
// `--only` rebuilds the named apps and keeps the others as they are. It needs git, npm, corepack
// (Effect UI pins its pnpm) and network access to github.com and the npm registry. The pinned commits
// and the versions the lockfiles resolved are written to `vendor/vendor.json`; the harness reports them.
import { execFileSync } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";

const here = path.dirname(fileURLToPath(import.meta.url));
const vendorDir = path.join(here, "vendor");
const repository = "https://github.com/krausest/js-framework-benchmark.git";
const pinned = "c821254606a2450de0d90f5c95042ab4ab862e0b";
const argv = process.argv.slice(2);
const onlyAt = argv.indexOf("--only");
const only = onlyAt === -1 ? undefined : argv.splice(onlyAt, 2)[1].split(",");
const commit = argv[0] ?? pinned;
const effectUi = {
  repository: "https://github.com/Effect-TS/ui.git",
  commit: "9a74c8278e18ceea2ef0aa153d1b78fb69a8694a",
  entry: "packages/ui/benchmark/js-framework-benchmark/effect-ui"
};

/** The apps vendored: the upstream directory, and the packages whose versions and licenses are kept. */
const apps = {
  "react-hooks": { directory: "frameworks/keyed/react-hooks", packages: ["react", "react-dom", "scheduler"] },
  solid: { directory: "frameworks/keyed/solid", packages: ["solid-js"], tools: ["babel-preset-solid", "rollup"] },
  // No dependencies and no build: the page loads `src/Main.js` as it is.
  vanillajs: { directory: "frameworks/keyed/vanillajs", packages: [] }
};
const wanted = (name) => only === undefined || only.includes(name);

const run = (command, args, cwd) => execFileSync(command, args, { cwd, stdio: ["ignore", "inherit", "inherit"] });

const work = fs.mkdtempSync(path.join(os.tmpdir(), "jfb-"));
const source = path.join(work, "js-framework-benchmark");
try {
  run("git", ["init", "-q", source], work);
  run("git", ["remote", "add", "origin", repository], source);
  run(
    "git",
    ["sparse-checkout", "set", "--no-cone", "/LICENSE", "/css/", ...Object.values(apps).map((a) => `/${a.directory}/`)],
    source
  );
  run("git", ["fetch", "-q", "--depth", "1", "--filter=blob:none", "origin", commit], source);
  run("git", ["checkout", "-q", "FETCH_HEAD"], source);

  const previous = only === undefined || !fs.existsSync(path.join(vendorDir, "vendor.json"))
    ? undefined
    : JSON.parse(fs.readFileSync(path.join(vendorDir, "vendor.json"), "utf8"));
  if (only === undefined) {
    fs.rmSync(vendorDir, { recursive: true, force: true });
  }
  fs.mkdirSync(vendorDir, { recursive: true });
  fs.copyFileSync(path.join(source, "LICENSE"), path.join(vendorDir, "LICENSE-js-framework-benchmark"));

  // The stylesheet every app links, with Bootstrap 3's CSS and glyph font (MIT).
  const css = path.join(vendorDir, "css");
  fs.mkdirSync(path.join(css, "bootstrap", "dist"), { recursive: true });
  for (const file of ["currentStyle.css", "main.css"]) {
    fs.copyFileSync(path.join(source, "css", file), path.join(css, file));
  }
  fs.copyFileSync(path.join(source, "css", "bootstrap", "LICENSE"), path.join(css, "bootstrap", "LICENSE"));
  fs.mkdirSync(path.join(css, "bootstrap", "dist", "css"), { recursive: true });
  fs.copyFileSync(
    path.join(source, "css", "bootstrap", "dist", "css", "bootstrap.min.css"),
    path.join(css, "bootstrap", "dist", "css", "bootstrap.min.css")
  );
  fs.cpSync(path.join(source, "css", "bootstrap", "dist", "fonts"), path.join(css, "bootstrap", "dist", "fonts"), {
    recursive: true
  });

  const manifest = previous ?? { repository, commit, apps: {} };
  if (previous !== undefined && previous.commit !== commit) {
    throw new Error(`--only keeps apps vendored at ${previous.commit}; rebuild all to move to ${commit}`);
  }
  for (const [name, app] of Object.entries(apps)) {
    if (!wanted(name)) {
      continue;
    }
    const dir = path.join(source, app.directory);
    run("npm", ["ci", "--no-audit", "--no-fund"], dir);
    run("npm", ["run", "build-prod"], dir);
    const out = path.join(vendorDir, name);
    fs.rmSync(out, { recursive: true, force: true });
    fs.mkdirSync(out, { recursive: true });
    fs.copyFileSync(path.join(dir, "index.html"), path.join(out, "index.html"));
    const built = fs.existsSync(path.join(dir, "dist")) ? "dist" : "src";
    fs.cpSync(path.join(dir, built), path.join(out, built), { recursive: true });
    const lockFile = path.join(dir, "package-lock.json");
    const lock = fs.existsSync(lockFile) ? JSON.parse(fs.readFileSync(lockFile, "utf8")) : { packages: {} };
    const versions = {};
    for (const pkg of [...app.packages, ...(app.tools ?? [])]) {
      versions[pkg] = lock.packages[`node_modules/${pkg}`].version;
    }
    for (const pkg of app.packages) {
      fs.copyFileSync(path.join(dir, "node_modules", pkg, "LICENSE"), path.join(out, `LICENSE-${pkg}`));
    }
    const upstream = JSON.parse(fs.readFileSync(path.join(dir, "package.json"), "utf8"));
    manifest.apps[name] = { directory: app.directory, license: upstream.license, versions };
  }
  if (wanted("effect-ui")) {
    manifest.apps["effect-ui"] = vendorEffectUi(work);
  }
  fs.writeFileSync(path.join(vendorDir, "vendor.json"), `${JSON.stringify(manifest, null, 2)}\n`);
  console.log(`vendored js-framework-benchmark ${commit} into ${path.relative(process.cwd(), vendorDir)}`);
} finally {
  fs.rmSync(work, { recursive: true, force: true });
}

/**
 * Effect UI's benchmark app, built as its `run.sh` builds it: the repository at the pinned commit,
 * built with its own pnpm, `packages/ui` packed to a tarball, and the app installed against it and
 * built with Vite.
 */
function vendorEffectUi(work) {
  const repo = path.join(work, "effect-ui-repo");
  run("git", ["init", "-q", repo], work);
  run("git", ["remote", "add", "origin", effectUi.repository], repo);
  run("git", ["fetch", "-q", "--depth", "1", "origin", effectUi.commit], repo);
  run("git", ["checkout", "-q", "FETCH_HEAD"], repo);
  run("corepack", ["pnpm", "install", "--frozen-lockfile"], repo);
  run("corepack", ["pnpm", "build"], repo);
  const entry = path.join(work, "effect-ui-entry");
  fs.cpSync(path.join(repo, effectUi.entry), entry, { recursive: true });
  run("corepack", ["pnpm", "pack", "--pack-destination", entry], path.join(repo, "packages", "ui"));
  run("npm", ["install", "--no-audit", "--no-fund"], entry);
  run("npm", ["run", "build-prod"], entry);
  const out = path.join(vendorDir, "effect-ui");
  fs.rmSync(out, { recursive: true, force: true });
  fs.mkdirSync(out, { recursive: true });
  fs.copyFileSync(path.join(entry, "index.html"), path.join(out, "index.html"));
  fs.cpSync(path.join(entry, "dist"), path.join(out, "dist"), { recursive: true });
  fs.copyFileSync(path.join(repo, "LICENSE"), path.join(out, "LICENSE-effect-ui"));
  fs.copyFileSync(path.join(entry, "node_modules", "effect", "LICENSE"), path.join(out, "LICENSE-effect"));
  const lock = JSON.parse(fs.readFileSync(path.join(entry, "package-lock.json"), "utf8"));
  const upstream = JSON.parse(fs.readFileSync(path.join(entry, "package.json"), "utf8"));
  return {
    repository: effectUi.repository,
    commit: effectUi.commit,
    directory: effectUi.entry,
    license: upstream.license,
    versions: { effect: lock.packages["node_modules/effect"].version, vite: lock.packages["node_modules/vite"].version }
  };
}
