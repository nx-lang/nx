// Rebuilds the vendored React 19 and Solid apps of js-framework-benchmark from their source at the
// pinned commit, with the upstream toolchain and lockfiles, and copies the built output, the
// benchmark's stylesheet and every license into `vendor/`.
//
//   node bench/jfb/vendor.mjs [commit]
//
// It needs git, npm and network access to github.com and the npm registry. The pinned commit and
// the versions the lockfiles resolved are written to `vendor/vendor.json`; the harness reports them.
import { execFileSync } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";

const here = path.dirname(fileURLToPath(import.meta.url));
const vendorDir = path.join(here, "vendor");
const repository = "https://github.com/krausest/js-framework-benchmark.git";
const pinned = "c821254606a2450de0d90f5c95042ab4ab862e0b";
const commit = process.argv[2] ?? pinned;

/** The apps vendored: the upstream directory, and the packages whose versions and licenses are kept. */
const apps = {
  "react-hooks": { directory: "frameworks/keyed/react-hooks", packages: ["react", "react-dom", "scheduler"] },
  solid: { directory: "frameworks/keyed/solid", packages: ["solid-js"], tools: ["babel-preset-solid", "rollup"] }
};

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

  fs.rmSync(vendorDir, { recursive: true, force: true });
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

  const manifest = { repository, commit, apps: {} };
  for (const [name, app] of Object.entries(apps)) {
    const dir = path.join(source, app.directory);
    run("npm", ["ci", "--no-audit", "--no-fund"], dir);
    run("npm", ["run", "build-prod"], dir);
    const out = path.join(vendorDir, name);
    fs.mkdirSync(out, { recursive: true });
    fs.copyFileSync(path.join(dir, "index.html"), path.join(out, "index.html"));
    fs.cpSync(path.join(dir, "dist"), path.join(out, "dist"), { recursive: true });
    const lock = JSON.parse(fs.readFileSync(path.join(dir, "package-lock.json"), "utf8"));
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
  fs.writeFileSync(path.join(vendorDir, "vendor.json"), `${JSON.stringify(manifest, null, 2)}\n`);
  console.log(`vendored js-framework-benchmark ${commit} into ${path.relative(process.cwd(), vendorDir)}`);
} finally {
  fs.rmSync(work, { recursive: true, force: true });
}
