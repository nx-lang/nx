## MODIFIED Requirements

### Requirement: Rust runtime crates ship on the package release track
The package release track SHALL publish to crates.io the crates a Rust host needs to run compiled
NX, which are the image format crate `nx-ir`, the host value crate `nx-value`, the change-stream crate
`nx-change-stream` and the runtime crate `nx-ir-runtime`, and no other crate. Pull request and `main`
builds SHALL package each of the four and verify that the packaged crate builds, without publishing. A release tag SHALL package them at
the tag's version, each depending on the others at exactly that version, and SHALL attach the
packaged `.crate` files to the draft GitHub Release with their checksums in the release manifest.
Publishing the release SHALL publish the four to crates.io from the `production` environment in
dependency order, SHALL verify that each crate the registry then serves is byte for byte the
attached file, and SHALL skip a version the registry already has as an idempotent retry. Every
other crate of the workspace SHALL be marked so that it cannot be published.

#### Scenario: Pull request builds package the runtime crates
- **WHEN** a pull request build runs
- **THEN** CI SHALL package `nx-ir`, `nx-value`, `nx-change-stream` and `nx-ir-runtime`, SHALL build each from its
  packaged contents alone, and SHALL upload the `.crate` files for inspection without publishing

#### Scenario: A packaged crate that depends on the checkout fails the build
- **WHEN** a change makes one of the four crates read a file outside its own directory at build
  time, or depend on a crate that is not published
- **THEN** the pull request build SHALL fail in the packaging step

#### Scenario: A release tag attaches the runtime crates
- **WHEN** a maintainer pushes a valid release tag
- **THEN** CI SHALL attach one `.crate` file per runtime crate to the draft GitHub Release, each
  carrying the tag's version
- **AND** the packaged manifest of `nx-ir-runtime` SHALL depend on `nx-ir`, `nx-value` and
  `nx-change-stream` at exactly that version, and that of `nx-change-stream` on `nx-ir` and `nx-value`

#### Scenario: Publishing a release publishes the runtime crates
- **WHEN** a human publishes the GitHub Release
- **THEN** the publish workflow SHALL publish `nx-ir` and `nx-value`, then `nx-change-stream`, then
  `nx-ir-runtime`
- **AND** a failure of the crates.io publication SHALL NOT stop NuGet, npm or extension publication,
  nor they it

#### Scenario: The published crate is the reviewed file
- **WHEN** the publish workflow has published a crate
- **THEN** it SHALL compare the checksum crates.io records for that version with the checksum of the
  attached `.crate` file and SHALL fail when they differ

#### Scenario: A host builds the runtime from crates.io alone
- **WHEN** a Rust project outside this repository depends on `nx-ir-runtime` at a published version
- **THEN** it SHALL build without a checkout of this repository
- **AND** its build SHALL NOT compile a crate of the NX compiler

#### Scenario: Another workspace crate cannot be published by mistake
- **WHEN** a maintainer runs the publish command for a workspace crate other than the four
- **THEN** the command SHALL refuse because the crate is marked unpublishable

#### Scenario: crates.io publishing is documented
- **WHEN** a maintainer reads `docs/deployment-setup.md` and `docs/deployment.md`
- **THEN** the setup document SHALL describe the crates.io trusted-publisher policy of each crate,
  and the first publication of a new crate name that has to precede it
- **AND** the runbook SHALL list crates.io among the registries to confirm after a release and SHALL
  describe repairing a failed crates.io publication from the same release

#### Scenario: The change-stream crate packages without the compiler
- **WHEN** `nx-change-stream` is packaged
- **THEN** the packaged crate SHALL build from its contents alone, and its manifest SHALL name no
  crate of the NX compiler, its development dependencies on them being left out of the package
