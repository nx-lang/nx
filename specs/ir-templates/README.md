# NX IR templates conformance

Images every reader of the NX IR format must refuse for their templates section, and pairs of
images every runtime must refuse to link. `docs/nx-ir-format.md` documents the section and the
`ir-templates` capability states the checks.

| Path | Content |
| --- | --- |
| `refused/<name>.nxir` | An image whose templates section is malformed in one way. A reader refuses it with `nx-ir-templates` before it answers anything about the image. |
| `refused/link/<name>/app.nx.nxir`, `ui.nx.nxir` | A module, `app.nx`, compiled against one revision of the library `ui.nx`, and another revision of that library. Each image opens on its own. Linking the two with the version check off fails with `nx-ir-templates-link`, naming the module, the template and the declaration. |
| `run/<name>.nxir` | An image every reader opens and every runtime links, whose marks are false: it fails when it runs. `false-scalar-on-an-element-value` marks scalar a value hole whose node gives an element, so `render_once` and a session's start of its root fail with `nx-ir-templates-scalar` after the value entry's hole run. |
| `run/run.json` | Each run image by name: its `file`, the `root` to run, and the `code` and `message` the Rust runtime reports. Written by `a_false_scalar_mark_fails_the_build` in the same test file, under `NX_UPDATE_CORPUS=1`. |
| `refused/refused.json` | `images` and `links`, by name. An image's entry holds its `file`, the `code` of the diagnostic and the `message` the Rust runtime reports. A link's entry holds its `module` and `library` files, the `code`, the `message`, and `names`: the strings the message must contain in any runtime, which are the module, the word `template ` that precedes the template's index, and the declaration. |

The files are written by the Rust tests that make each refusal
(`crates/nx-codegen/src/ir_templates_tests.rs`): every mutation the reader tests refuse in memory is
kept here as the image they built. Run them with `NX_UPDATE_CORPUS=1` to rewrite the directory
after an intended change, and review the diff; without it the test fails when a file is not what
the tests build, and checks that the Rust runtime refuses each committed file as `refused.json`
records. The TypeScript runtime's tests (`runtime/typescript/test/templates.test.mjs`) prepare every
image and link every pair, and expect the same code and message.

```sh
NX_UPDATE_CORPUS=1 cargo test -p nx-codegen --lib ir_templates
```
