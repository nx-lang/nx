# NX C FFI Bindings

This directory contains the C FFI layer for the NX language runtime.

## Overview

The C FFI is implemented in Rust (`crates/nx-ffi`) and provides a stable C ABI for language bindings.

## Language-Specific Bindings

For language-specific integrations, see:
- [.NET Bindings](../dotnet/README.md)

## Header File

The C header file is located at `bindings/c/nx.h` and is generated from the Rust FFI implementation.

Refresh it with one of the following commands:

```bash
bash tools/generate-nx-ffi-header.sh
```

```powershell
powershell -ExecutionPolicy Bypass -File tools/generate-nx-ffi-header.ps1
```

## Workspace APIs

`NxWorkspaceModule` describes one borrowed logical module for the duration of a native call:

- `identity_ptr` / `identity_len`: UTF-8 logical identity bytes such as `app/main.nx`
- `source_utf8_ptr` / `source_utf8_len`: UTF-8 NX source bytes

Use `nx_validate_workspace` to validate a set of descriptors against an existing
`NxProgramBuildContextHandle`. It returns `NxEvalStatus_Ok` when the validation request succeeds
and serializes a MessagePack diagnostics array into `out_buffer`; an empty array means the
workspace is valid.

Use `nx_build_workspace_program_artifact` to build a reusable `NxProgramArtifactHandle` from the
same descriptors plus an explicit entry identity. The function copies any data needed by the
artifact into NX-owned memory before returning. Static NX errors or a missing entry serialize
diagnostics and return `NxEvalStatus_Error`; malformed pointers, invalid UTF-8, malformed logical
identities, or duplicate normalized identities return `NxEvalStatus_InvalidArgument`.

## Session APIs

A session renders a root of a program artifact and keeps its output current as a value stream
(`docs/nx-value-stream.md`):

| Function | What it does |
| --- | --- |
| `nx_session_start` | Starts a session from a JSON request, `{ "root", "arguments"?, "environment"?, "options"? }`, and returns its handle and the first batch. |
| `nx_session_dispatch` | Takes a dispatch batch and runs its handlers. Answers `{ "effects": [...], "stale": [...] }` as JSON. |
| `nx_session_set_arguments`, `nx_session_set_environment` | Replace the root's arguments or the root environment values, given as a JSON object by name. |
| `nx_session_flush` | Returns one batch for the inputs since the last flush, or a null buffer when nothing changed. |
| `nx_session_realize_item` | Realizes one item of a templated list for a virtualizing host: names the element's node, its template and items fields, the item's index and the template's item and index parameters, and returns the realized item's id. The next flush writes its content. |
| `nx_session_release_item` | Releases a realized item. The next flush frees its content. |
| `nx_session_set_stack_budget` | Sets the native stack later calls may use, for a host that calls from different stack depths. |
| `nx_session_item_failures` | The realized items the last flush emptied because their content failed, as JSON: `[{ "item", "diagnostics" }]`. |
| `nx_session_reset` | Returns a batch that builds the whole output again. |
| `nx_session_reload` | Swaps a new program artifact into the session: hot reload. Each component instance keeps its state where the new program declares it as the old one did. Returns a reset batch in the next epoch. `flags` is `0` or `NX_RELOAD_RESET_ALL`, which starts every instance over. A failed reload changes nothing. |
| `nx_session_reload_report` | What the last successful reload did, as JSON: `{ "all", "changed", "below", "unmatched" }`, each list entry `{ "component", "module", "path" }`; `null` before any reload. |
| `nx_session_undo_flush` | Backs out the last successful flush, reset or reload, for a host that dropped its batch. Returns the discarded inputs as a JSON array, such as `["dispatch 3"]`. Needs `"keepUndo": true` in the start request's `options`. |
| `nx_session_free` | Releases the session. The artifact may be freed before it. |

Values are canonical JSON and batches are bytes; every buffer is released with `nx_free_buffer`.
A call that fails returns `NxEvalStatus_Error` with JSON diagnostics and leaves the handle usable;
a request that cannot be read (JSON that does not parse, an unknown option, a value that is no
canonical value) is the diagnostic `nx-session-request`. So does a call that returns
`NxEvalStatus_Panic`: the session is as it was before the call.
A failed flush changes nothing, and its first diagnostic's `note` lists the inputs it dropped. Use
a session from one thread at a time.

The `maxStackBytes` option, the native stack one call may use, defaults to 512 KiB here. In a
release build a nested component uses about 8 KiB of stack, so the default renders about 60
components nested in one another, and deeper output fails with a diagnostic naming
`maxStackBytes`, not an overflow. The calling thread must have that much stack free:

| Calling thread's stack | What to do |
| --- | --- |
| 1 MiB or more | Nothing. Raise `maxStackBytes` for deeper output: about 820 KiB reaches the default `maxComponentDepth` of 100. |
| 512 KiB (a macOS secondary thread) | Set `maxStackBytes` to what is free, about 256 KiB, which renders about 30 nested components. |

A debug build of the library uses about four times the stack for each level.
