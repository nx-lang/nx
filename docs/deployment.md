# Deployment Runbook

This runbook covers day-to-day releases of the packages and the VS Code extension, and the website
and playground.
One-time environment, registry and hosting setup is in [deployment-setup.md](deployment-setup.md).

## Release Model

Pull requests and `main` builds are artifact-only. They build, verify, and upload NuGet, npm
(editor assets and the workspace packages), Rust crate, and VSIX artifacts without public registry
credentials.

Production publishing has one reviewed release track. The packages and the VS Code extension are
released together, from one tag such as `v1.2.3`, at one version: the extension's language server is
built from the same crates as the runtime, so extension 1.2.3 understands the same NX as SDK 1.2.3.

The tag workflow, `release.yml`, creates a draft GitHub Release titled `NX 1.2.3` with:

- the verified `NxLang.Sdk` `.nupkg` and `.snupkg`;
- one npm tarball per package: the `@nx-lang/language` editor assets and the workspace packages
  `@nx-lang/language-protocol`, `@nx-lang/language-core`, `@nx-lang/language-client`,
  `@nx-lang/ir-runtime`, `@nx-lang/sdk-wasm` (with the WebAssembly module inside),
  `@nx-lang/monaco`, `@nx-lang/value-view`, `@nx-lang/viewer` (unstable, as the source tree it
  reads is), `@nx-lang/previewer` (unstable) and `@nx-lang/agent` (unstable). A workspace
  package's dependency on another is pinned to the release version;
- one `.crate` file per runtime crate: `nx-ir` (the image format), `nx-value` (the host value),
  `nx-value-stream` (the value stream a session writes) and `nx-ir-runtime` (the runtime), which are what a Rust host needs to run compiled NX. Each
  requires the others at exactly the release version;
- one VSIX per extension target (`linux-x64`, `darwin-arm64`, `win32-x64`), each with its
  platform's `nx-lsp`;
- a release manifest and checksums.

Publishing the GitHub Release is the production gate. It triggers `package-publish.yml`, which
validates the release assets and publishes them: NuGet and npm in one job, crates.io in another,
the Visual Studio Marketplace and Open VSX in a third, so an outage of one registry doesn't stop
the others. NuGet, npm and the extension registries are sent the attached files, without a rebuild.

crates.io is the exception in mechanism, not in outcome. Cargo has no command that uploads an
existing `.crate` file: `cargo publish` packages the crate again from the sources. So the
`publish-crates` job checks out the release's tag, packages the four crates at the release
version, and compares the SHA-256 of each with the attached file's. It publishes only when all
four match, and afterwards compares the checksum crates.io recorded for each version with the
attached file's again. What the registry serves is the reviewed file, byte for byte, or the job
fails.

Tags of the retired extension-only track, `vscode-v*`, no longer release anything. `vscode-v0.1.0`
and its GitHub Release stay as history.

The Rust tools `nxlang` and `nx-lsp` are not published by this pipeline, beyond `nx-lsp` shipping
inside the VSIX files, and neither is any crate but the four runtime crates: every other crate of
the workspace is marked `publish = false`.

## Versioning Rules

Version calculation is centralized in `tools/versions/Get-ReleaseVersion.ps1` and uses the local
MinVer CLI tool.

- `v<major>.<minor>.<patch>` tags produce stable NuGet, npm, crate and VSIX versions with no
  prerelease suffix, all equal to the tag's version. The crates' manifests in the repository keep
  `0.1.0`; `scripts/pack-crates.mjs` writes the release version into the package, as
  `pack-packages.mjs` does for npm.
- Pull request package artifacts use unique prerelease versions such as
  `0.1.0-pr.<pr>.<run>.<attempt>`.
- `main` package artifacts use CI prerelease versions such as `0.1.0-ci.<run>.<attempt>`.
- VSIX test artifacts use `major.minor.patch` because VSIX registries do not accept SemVer
  prerelease suffixes.

Only stable `major.minor.patch` release tags are supported in this implementation.

## Publish A Release

1. Merge the release change to `main`, including a section for the release version in
   `src/vscode/CHANGELOG.md`, which the Marketplace and Open VSX show as the extension's changelog.
   Check that the Build workflow is green on the commit you will tag, its `🦀 Rust checks`,
   `🦀 Rust tests`, `🦀 Rust tests under the site meter` and `🟦 TypeScript and packages`
   jobs included: each stops at its first failing step, so a formatting miss also skips the
   lint after it, and a failing pnpm test skips the packing.
   If the release adds an npm package that has never been published, set it up
   first, as [Add A New npm Package](#add-a-new-npm-package) describes.
2. Check what the release does to the speed of `@nx-lang/ir-runtime`. Every push to `main` compares
   it with the last release in the `⏱ Runtime performance` job of the Build workflow, and the job's
   summary names each call that is slower than it was in that release. To run the same comparison
   on your own machine, about two minutes:
   ```bash
   node runtime/typescript/bench/compare.mjs --base v1.2.2
   ```
   Look at any call it names before tagging. `runtime/typescript/README.md` (*Performance*) says
   how to read the report.
3. Create and push a release tag:
   ```bash
   git tag v1.2.3
   git push origin v1.2.3
   ```
4. Wait for the Release workflow to finish.
5. Open the draft GitHub Release for `v1.2.3`, titled `NX 1.2.3`.
6. Inspect the attached `.nupkg`, `.snupkg`, npm `.tgz` files, the four `.crate` files, the three
   `.vsix` files, `release-manifest.json`, and `release-checksums.txt`.
7. Confirm the manifest tag, version, commit, artifact names, and checksums match the intended
   release, that every VSIX contains publisher `nx-lang`, extension `nx-language`, and version
   `1.2.3`, and that `nx-ir-runtime-1.2.3.crate` requires `nx-ir`, `nx-value` and
   `nx-value-stream` at `=1.2.3`.
8. Publish the GitHub Release.
9. Approve the `production` environment deployments if reviewers are required.
10. Confirm publication:
    - NuGet.org lists `NxLang.Sdk` 1.2.3.
    - `npm view @nx-lang/sdk-wasm version`, and the same for each package, answers `1.2.3`.
    - crates.io lists `nx-ir`, `nx-value`, `nx-value-stream` and `nx-ir-runtime` 1.2.3:
      `cargo info nx-ir-runtime@1.2.3`, or `https://crates.io/crates/nx-ir-runtime/1.2.3`.
    - The Visual Studio Marketplace and Open VSX list `nx-lang.nx-language` 1.2.3 for all three
      platforms.

The publish job publishes the npm tarballs in dependency order (`scripts/publish-packages.mjs`), so
a consumer installing a just-published package finds its `@nx-lang/*` dependencies on the registry
already, and skips any version the registry has. The crates job does the same
(`scripts/publish-crates.mjs`): `nx-ir` and `nx-value`, then `nx-value-stream`, then `nx-ir-runtime`, each skipped when
crates.io already has the version with the attached file's checksum.

## Add A New npm Package

A workspace package that is not `private` is published by the next release, but npm only accepts a
trusted publisher for a package that already exists, and the publish job authenticates through that
trusted publisher alone. `publish-packages.mjs` stops at the first package it cannot publish, so a
new name has to be set up by hand before the release is published. `@nx-lang/viewer` and
`@nx-lang/previewer` were set up this way for 0.8.0.

1. Publish a `0.0.0` placeholder from an account that owns the `@nx-lang` scope. npm asks for a
   one-time password in the browser, so run this in a terminal of your own:
   ```bash
   name=viewer   # the package name after @nx-lang/
   dir=$(mktemp -d) && cd "$dir"
   printf '{"name":"@nx-lang/%s","version":"0.0.0","description":"Placeholder; the first release is coming.","license":"MIT","repository":{"type":"git","url":"https://github.com/nx-lang/nx.git","directory":"packages/%s"}}\n' "$name" "$name" > package.json
   printf '# @nx-lang/%s\n\nPlaceholder. See https://nxlang.org.\n' "$name" > README.md
   npm publish --access public
   ```
2. Wait until `npm view @nx-lang/<name> version` answers `0.0.0`. A new package takes a few
   minutes to appear, and npm refuses a trusted publisher for it until it does.
3. On npmjs.com, open the package's **Settings** page, and under **Trusted Publisher** choose
   **GitHub Actions** with:
   - organization or user `nx-lang`, repository `nx`;
   - workflow filename `package-publish.yml`;
   - environment name `production`.

   The page shows the publisher as *Pending validation* until the first publish through it, which
   is the release. `npm trust github @nx-lang/<name> --file package-publish.yml --repository
   nx-lang/nx --environment production` does the same from the command line, but answers a bare
   `400 Bad Request` when the npm login's token is one that bypasses two-factor authentication, and
   for a package that has not appeared yet.

The placeholder stays in the package's version list. The release publishes the real version as
`latest` over it.

## Pull Request Artifact Testing

The trusted PR artifact comment workflow posts commands after successful PR artifact builds. Use the
specific workflow run ID from the comment so the downloaded files match the verified build.

NuGet SDK package test:

```bash
gh run download <run-id> -R nx-lang/nx -n deployables-Complete -D nx-package-artifacts
dotnet new console -n nx-sdk-test
dotnet add nx-sdk-test/nx-sdk-test.csproj package NxLang.Sdk --version <package-version> --source "$(pwd)/nx-package-artifacts"
```

npm editor-assets package test:

```bash
gh run download <run-id> -R nx-lang/nx -n editor-assets-package -D nx-editor-assets
mkdir nx-editor-assets-test
cd nx-editor-assets-test
npm init -y
pnpm add ../nx-editor-assets/*.tgz
```

npm workspace packages test (the tarballs depend on each other by version, so add them together):

```bash
gh run download <run-id> -R nx-lang/nx -n npm-packages -D nx-npm-packages
mkdir nx-npm-test
cd nx-npm-test
npm init -y
pnpm add ../nx-npm-packages/*.tgz
```

Runtime crates test (a pull request's version is not on crates.io, so the project is pointed at
the four unpacked packages in its place):

```bash
gh run download <run-id> -R nx-lang/nx -n rust-crates -D nx-rust-crates
mkdir nx-crates
for crate in nx-rust-crates/*.crate; do tar -xzf "$crate" -C nx-crates; done
cargo new nx-runtime-test
cd nx-runtime-test
cat >> Cargo.toml <<'TOML'
nx-ir-runtime = "=<package-version>"

[patch.crates-io]
nx-ir = { path = "../nx-crates/nx-ir-<package-version>" }
nx-value = { path = "../nx-crates/nx-value-<package-version>" }
nx-value-stream = { path = "../nx-crates/nx-value-stream-<package-version>" }
nx-ir-runtime = { path = "../nx-crates/nx-ir-runtime-<package-version>" }
TOML
cargo build
```

VSIX test:

```bash
gh run download <run-id> -R nx-lang/nx -p 'vscode-vsix-*' -D nx-vsix-artifacts
find nx-vsix-artifacts -name '*.vsix' -type f -print0 | xargs -0 -I{} code --install-extension '{}' --force
```

## Artifact Inspection

Use workflow or GitHub Release artifacts rather than rebuilding locally:

```bash
unzip -l NxLang.Sdk.*.nupkg
unzip -l NxLang.Sdk.*.snupkg
tar -tf nx-lang-language-*.tgz
tar -tf nx-lang-sdk-wasm-*.tgz | grep nx.wasm
tar -tzf nx-ir-runtime-*.crate
tar -xzOf nx-ir-runtime-1.2.3.crate nx-ir-runtime-1.2.3/Cargo.toml
unzip -l nx-language-*.vsix
sha256sum -c release-checksums.txt
```

For the SDK package, `tools/packaging/Test-NxSdkPackage.ps1` verifies metadata and native SDK
assets. For editor assets, run `pnpm run verify:package` and `pnpm run smoke:package` from
`src/vscode`. For the workspace packages, `pnpm run verify:packages` at the repository root packs
each one and installs it into a scratch project, and `node scripts/pack-packages.mjs <version>
<dir>` packs them all at one version and checks the packed manifests. For the runtime crates,
`pnpm run verify:crates` packs the four, builds a scratch host project against the packages, and
fails if a crate of the compiler comes with them, and `node scripts/pack-crates.mjs <version>
<dir>` packs them at one version and checks the packed manifests. A crate's package holds only its
`src`, its README and its manifest.

## Repair A Partial Publish

Repair uses the same GitHub Release assets that were already reviewed and partially published.

Rerun the failed job of the Publish release run, or run the workflow again for the release:

```bash
gh workflow run package-publish.yml --ref main -f release_tag=v1.2.3
```

Each publish job validates the release assets before registry writes, and every registry write skips
a version that is already there: `--skip-duplicate` for NuGet, `publish-packages.mjs` for npm,
`publish-crates.mjs` for crates.io, and the VSIX publish script, which checks the Marketplace and
Open VSX separately. So a repair fills in only what is missing.

A failed crates.io publication is repaired the same way, by rerunning `publish-crates` for the
release. The job checks out the release's tag whatever branch the run was dispatched from, and
which of the two failures it was decides what a rerun can do:

- It stopped before publishing, because the crates packaged from the tag were not the attached
  files. Nothing was published. Rerun it once; if it stops again the runner's toolchain is not
  packaging the tag as the release run did, which is a defect to fix in `main` and release as a
  higher version, not something to work around by publishing other bytes.
- It published some of the four and then failed, on an outage or a rate limit. Rerun it: the
  crates already there are skipped, after their checksums are compared with the attached files,
  and the rest are published.

A release made before the crates joined the track has no `.crate` assets, and the job says so and
publishes nothing.

For a local emergency repair from already-downloaded assets:

```bash
dotnet nuget push NxLang.Sdk.*.nupkg --source https://api.nuget.org/v3/index.json --api-key "$NUGET_API_KEY" --skip-duplicate
node scripts/publish-packages.mjs <directory-with-the-release-tgz-files> --version 1.2.3
# From a checkout of the release's tag, with a crates.io token in CARGO_REGISTRY_TOKEN. It
# publishes only if the crates package to the downloaded files, byte for byte.
git switch --detach v1.2.3
node scripts/publish-crates.mjs <directory-with-the-release-crate-files> --version 1.2.3
# The VSIX scripts publish one file per call, so loop over the three platforms.
for vsix in <directory-with-the-release-vsix-files>/nx-language-*.vsix; do
  pnpm -C src/vscode run publish:vsce -- "$(realpath "$vsix")"
  pnpm -C src/vscode run publish:ovsx -- "$(realpath "$vsix")"
done
```

The npm script publishes in dependency order and skips versions the registry already has, so it
can be pointed at the whole set of downloaded `.tgz` files after a partial publish.

Do not rebuild package contents for a repair publish unless the fix requires a new higher version.

## Higher-Version Fixes

Public registry versions are immutable. When a published artifact is bad:

1. Fix the source issue.
2. Publish a higher version by pushing a new release tag.
3. Unlist or deprecate the bad NuGet, npm, or extension version where useful, and yank the bad
   crate versions (`cargo yank nx-ir-runtime@1.2.3`), which keeps existing lock files working and
   stops new projects from selecting them.
4. Update release notes or documentation to steer users to the fixed version.

## Website And Playground

`https://nxlang.org` is two Cloudflare Workers that serve static files, with no origin server:

| Worker | Serves | Built from | Deployed by |
|---|---|---|---|
| `nxlang-website` | everything except `/play` | `sites/website` | `.github/workflows/deploy-website.yml` |
| `nxlang-playground` | `/play` and everything under it | `sites/playground` | `.github/workflows/deploy-playground.yml` |

Each Worker's `wrangler.jsonc` sits beside its site and declares its routes. The playground's routes
are more specific than the website's `nxlang.org/*`, so Cloudflare sends `/play` requests to it. Neither is part of the tag-driven release above.

### Deploy

Both workflows deploy every push to `main` that touches their site, and either can be run by hand
from the Actions tab. Each authenticates with `CLOUDFLARE_API_TOKEN` and `CLOUDFLARE_ACCOUNT_ID` in
the `production` GitHub environment.

- **Website.** Installs only the site's dependencies, runs `astro build`, which fails on a broken
  internal link, then `wrangler deploy`. It needs no Rust. The docs' code-block check, which does,
  runs in `build.yml` on every pull request, so a page reaches `main` already checked. The smoke test
  fetches `/` and a docs page and looks for the commit in their `nx-build` meta tag.
- **Playground.** Builds and tests the whole workspace, the WebAssembly compiler included, keeps
  `sites/playground/dist` as an artifact, and deploys that with `wrangler deploy`. The smoke test
  checks that the shell names this build's entry script and that the compiler module answers.

A Workers deploy is atomic: the previous version keeps serving until every file of the new one is
uploaded. A failed build or test stops the job before the deploy.

To deploy by hand, from the site's folder after building it, with a token in the environment:

```bash
cd sites/website            # or sites/playground
npx wrangler@4.141.0 deploy
```

### Verify

```bash
curl -sI https://nxlang.org/                                   # 200, the landing page
curl -sI https://nxlang.org/language-tour/types/               # 200
curl -sI https://nxlang.org/nope                               # 404, the site's not-found page
curl -sI https://nxlang.org/play                               # 200, cache-control: no-cache
curl -sI https://nxlang.org/play/records                       # 200, the same shell
curl -sI https://nxlang.org/play/assets/nx-<hash>.wasm         # 200, immutable for a year
curl -sI https://nxlang.org/play/assets/missing.js             # 404, not the shell
```

Then open the playground, choose an example and edit it: the output follows, and hover answers in
the source and in the output.

### Roll back

From the site's folder, with a token in the environment:

```bash
npx wrangler@4.141.0 deployments list    # the recent versions
npx wrangler@4.141.0 rollback            # back to the previous version, or name one
```

A rollback takes effect at once. The playground's immutable assets are safe across it, because the
shell is never cached and names the assets of whichever version is live.

A rollback restores a Worker's files, not its routes. After a change that moved a site's routes, as
moving the playground from `/playground` to `/play` did, roll back by reverting the change and
letting the workflows deploy again, or the old files answer on the new routes.

### Change the hosting configuration

Routes, the static-assets settings and the playground's Worker script are in each site's
`wrangler.jsonc` and deploy with it. The cache headers are in `sites/playground/_headers` and
`sites/website/public/_headers`. Zone settings, DNS records and the redirect rule are in the dashboard
and recorded in [deployment-setup.md](deployment-setup.md#website-and-playground-hosting). Change
them there first, then in the dashboard, so the doc stays the record.
