import type { NxGraphicsPreparation, NxGraphicsPreparationRequest } from "./graphics.js";
import type {
  CompletionList,
  DiagnosticReport,
  DocumentSymbol,
  Hover,
  SourceEdit,
  SourceEditAnswer,
  SourceTree,
  SourceTreeVisualizersOption,
  TextPosition
} from "@nx-lang/language-protocol";

import {
  abiVersion,
  resultLengthOffset,
  resultPointerOffset,
  resultStatusOffset,
  statusEvaluationError,
  statusInternalError,
  statusOk,
  type CreateWasiProvider,
  type NxWasmExports
} from "./abi.js";
import {
  NxDisposedResourceError,
  NxEvaluationError,
  NxHostCrashedError,
  NxWasmError
} from "./errors.js";
import type {
  NxBuildContextOptions,
  NxDeclarationName,
  NxDeclarationRef,
  NxDiagnostic,
  NxDiagnosticLabel,
  NxFormatValueOptions,
  NxFunctionSchema,
  NxFunctionSchemaOptions,
  NxGeneratedNxIr,
  NxIrEmitOptions,
  NxIrMetadata,
  NxJsonSchema,
  NxLanguageDocumentInput,
  NxLanguageSnapshotOptions,
  NxLibraryInput,
  NxParameterSchema,
  NxRealizeItemOptions,
  NxReloadEntry,
  NxReloadOptions,
  NxSessionDispatched,
  NxSessionItemFailure,
  NxSessionOptions,
  NxSessionReloaded,
  NxSourceBuildOptions,
  NxTextSpan,
  NxTypeSchema,
  NxTypeSchemaOptions,
  NxValueNode,
  NxValueRole,
  NxValueText,
  NxWorkspaceBuildOptions,
  NxWorkspaceValidateOptions
} from "./types.js";

/** What a source-tree query asks for besides the tree. */
export interface SourceTreeOptions {
  /** Resolve visualizer declarations and attach each declaration's resolved visualizer. */
  visualizers?: SourceTreeVisualizersOption;
  /** List the named values the document can reach, and give properties their suggestion keys. */
  suggestions?: boolean;
}

const encoder = new TextEncoder();
const decoder = new TextDecoder();

/**
 * One instance of the NX WebAssembly module, and the resources built inside it.
 *
 * <para>A host owns a single instance's memory. When a call traps, the instance is gone: the host
 * reports [`NxHostCrashedError`] on that call and on every later one, and the caller creates a
 * replacement from the same compiled module.</para>
 */
export interface NxHost {
  /**
   * Whether a call into this host has trapped. A crashed host answers nothing further.
   */
  readonly crashed: boolean;

  /**
   * Bytes of WebAssembly memory the instance currently holds.
   *
   * <para>The module's allocator reuses freed memory, so this settles once the working set is
   * reached rather than growing with every compile. A caller that keeps one host alive for a long
   * time can watch it to decide when to replace the host.</para>
   */
  readonly memoryBytes: number;

  /**
   * Builds a reusable program artifact from one NX source text: a workspace of one module.
   *
   * @throws NxEvaluationError when NX analysis reports diagnostics.
   * @throws NxHostCrashedError when the module traps, or has already trapped.
   */
  buildProgramArtifact(source: string, options?: NxSourceBuildOptions): NxProgramArtifact;

  /**
   * Builds a reusable program artifact from a workspace of in-memory modules and an entry.
   *
   * @throws NxEvaluationError when NX analysis reports diagnostics, each against the identity of
   * the module it belongs to.
   * @throws NxHostCrashedError when the module traps, or has already trapped.
   */
  buildWorkspaceArtifact(options: NxWorkspaceBuildOptions): NxProgramArtifact;

  /**
   * Analyzes a workspace of in-memory modules without building it, and answers with every
   * diagnostic — errors, warnings, info and hints — each against the identity of the module it
   * belongs to. NX diagnostics are the answer rather than an error, including a workspace the SDK
   * cannot form, such as one with two modules of the same identity.
   *
   * @throws NxHostCrashedError when the module traps, or has already trapped.
   */
  validateWorkspace(options: NxWorkspaceValidateOptions): readonly NxDiagnostic[];

  /**
   * Creates an empty library registry in this host. Libraries loaded into it are analyzed once and
   * reused by every build and validation in a build context created from it.
   *
   * @throws NxHostCrashedError when the module traps, or has already trapped.
   */
  createLibraryRegistry(): NxLibraryRegistry;

  /**
   * Analyzes in-memory documents into an immutable snapshot that answers editor queries.
   *
   * @throws NxEvaluationError when a URI is unparseable or two documents share an identity.
   * @throws NxHostCrashedError when the module traps, or has already trapped.
   */
  createLanguageSnapshot(
    documents: Iterable<NxLanguageDocumentInput>,
    options?: NxLanguageSnapshotOptions
  ): NxLanguageSnapshot;

  /**
   * Abandons the instance and every resource in it.
   *
   * Calling `dispose` more than once is allowed. Operations afterwards throw
   * `NxDisposedResourceError`.
   */
  dispose(): void;

  /**
   * Renders an NX IR image as text with every table index resolved: the same text
   * `nxlang ir explain` prints.
   *
   * @throws NxEvaluationError when the bytes are not an NX IR image this build reads, with a
   * diagnostic saying why.
   * @throws NxHostCrashedError when the module traps, or has already trapped.
   */
  explainNxIr(image: Uint8Array): string;
}

/**
 * Libraries loaded from memory into one host, analyzed once and shared by every build context
 * created from the registry.
 *
 * <para>A library root is immutable for the registry's life: loading it again with the same
 * modules and version does nothing, and loading it with different ones fails. A host that needs to
 * reclaim the memory its libraries hold is replaced, not emptied.</para>
 */
export interface NxLibraryRegistry {
  /**
   * Loads one library. Every library it imports must already be loaded.
   *
   * @returns The library's own warnings, info and hints. Workspace validation and builds against
   * the library leave them out, since they are about text a workspace's author cannot edit, so
   * this is where a host reads them.
   * @throws NxEvaluationError when the library's analysis reports errors, a library it imports is
   * not loaded, or its root is already loaded with other modules or another version. A library that
   * fails to load is not retained.
   * @throws NxDisposedResourceError when this registry has been disposed.
   * @throws NxHostCrashedError when the module traps, or has already trapped.
   */
  loadLibrary(library: NxLibraryInput): readonly NxDiagnostic[];

  /**
   * Loads several libraries in dependency order, whatever order they are given in. A library a
   * library of the list imports must be in the list or already loaded.
   *
   * @returns Each listed library's own warnings, info and hints, in the order the libraries were
   * given; see {@link loadLibrary}.
   * @throws NxEvaluationError as {@link loadLibrary} does, or when the libraries import each other
   * in a cycle. Libraries of the list loaded before the failing one stay loaded.
   * @throws NxDisposedResourceError when this registry has been disposed.
   * @throws NxHostCrashedError when the module traps, or has already trapped.
   */
  loadLibraries(libraries: Iterable<NxLibraryInput>): readonly NxDiagnostic[];

  /**
   * Creates a build context that sees this registry's loaded libraries, all of them unless
   * `options.visibleRoots` names some.
   *
   * <para>The context holds the libraries it sees, so it stays usable after the registry is
   * disposed.</para>
   *
   * @throws NxEvaluationError when a visible root is not a loaded library.
   * @throws NxDisposedResourceError when this registry has been disposed.
   * @throws NxHostCrashedError when the module traps, or has already trapped.
   */
  createBuildContext(options?: NxBuildContextOptions): NxProgramBuildContext;

  /**
   * Releases the registry inside the module. Calling `dispose` more than once is allowed.
   */
  dispose(): void;

  [Symbol.dispose](): void;
}

/**
 * The libraries, and the implicit imports, a workspace is built or validated against. Pass it as
 * `buildContext` to {@link NxHost.buildWorkspaceArtifact} or {@link NxHost.validateWorkspace} on
 * the host that created it.
 */
export interface NxProgramBuildContext {
  /**
   * Releases the build context inside the module. Calling `dispose` more than once is allowed.
   */
  dispose(): void;

  [Symbol.dispose](): void;
}

/**
 * A reusable analyzed NX program that can emit deterministic NX IR.
 */
export interface NxProgramArtifact {
  /** Prepares graphics from trusted IR values/origins and supplied text metrics through the
   * shared neutral graphics core. This unstable data contract follows nx-graphics Config and
   * TextRequest/TextRun. Returns { scene, diagnostics }; never evaluates the HIR interpreter. */
  prepareGraphics(request: NxGraphicsPreparationRequest): NxGraphicsPreparation;

  /**
   * Emits NX IR for the modules `options` names, the entry module alone by default: one image per
   * module with its metadata, without a debug section unless asked.
   *
   * @throws NxEvaluationError when IR generation reports NX diagnostics.
   * @throws NxDisposedResourceError when this artifact has already been disposed.
   * @throws NxHostCrashedError when the module traps, or has already trapped.
   */
  generateNxIr(options?: NxIrEmitOptions): readonly NxGeneratedNxIr[];

  /**
   * Spells a value in canonical JSON, as the IR runtimes return it, as NX text annotated against
   * this program: annotated text for the same value, from the same
   * formatter. An `ActionHandler` record, which the runtimes return for a handler, is spelled as
   * that record.
   *
   * <para>Canonical JSON writes a whole `float64` as it writes an `int`, and a constant union case
   * as a bare string, so each number and string is read by the type its record declares for it,
   * or by `options.type` for the whole value. The program is not evaluated, and the artifact stays
   * usable whether the call succeeds or not.</para>
   *
   * @throws NxEvaluationError when the value is not in the canonical format (code
   * `nx-value-invalid`) or has no NX spelling (code `nx-text-unspellable`), naming the value's
   * pointer, or when `options.state` names no component.
   * @throws TypeError when `value` is `undefined`, which JSON cannot carry. The empty value is
   * `null` or `[]`.
   * @throws NxDisposedResourceError when this artifact has already been disposed.
   * @throws NxHostCrashedError when the module traps, or has already trapped.
   */
  formatValue(value: unknown, options?: NxFormatValueOptions): NxValueText;

  /**
   * The diagnostics the build reported without failing — warnings, info and hints — each against
   * the identity of the module it belongs to. A build that reports an error throws instead, so
   * none of these is an error.
   *
   * @throws NxDisposedResourceError when this artifact has already been disposed.
   * @throws NxHostCrashedError when the module traps, or has already trapped.
   */
  diagnostics(): readonly NxDiagnostic[];

  /**
   * JSON Schema for the arguments and the result of the function `reference` names, with its
   * `///` documentation as descriptions and one entry per parameter.
   *
   * <para>The function may be any the program declares, exported or not, in the entry module (the
   * default), another workspace module, or a library module named `<root>/<module>`: the pair a
   * `Function` record carries. A type with no JSON form is part of the answer: the affected schema
   * is absent and a diagnostic says why. The program is not evaluated, and the artifact stays
   * usable.</para>
   *
   * @throws NxEvaluationError with a `schema-unknown-declaration` diagnostic when the program
   * declares no such function.
   * @throws NxDisposedResourceError when this artifact has already been disposed.
   * @throws NxHostCrashedError when the module traps, or has already trapped.
   */
  functionSchema(reference: NxDeclarationRef, options?: NxFunctionSchemaOptions): NxFunctionSchema;

  /**
   * JSON Schema for the declared type `reference` names: a record, action, union, type alias,
   * `<Target>.Update` record or `<Target>.Property` union, written for `options.direction`
   * (`output` by default).
   *
   * @throws NxEvaluationError with a `schema-unknown-declaration` diagnostic when the program
   * declares no such type.
   * @throws NxDisposedResourceError when this artifact has already been disposed.
   * @throws NxHostCrashedError when the module traps, or has already trapped.
   */
  typeSchema(reference: NxDeclarationRef, options?: NxTypeSchemaOptions): NxTypeSchema;

  /**
   * Starts a reactive session over this program: renders `options.root` and keeps it, so that
   * later inputs change only what they reach. The session's `firstBatch` builds the output.
   *
   * <para>The session copies what it needs of the program, so it stays usable after the artifact
   * is disposed.</para>
   *
   * @throws NxEvaluationError when the root does not render, with the runtime's diagnostics.
   * @throws NxDisposedResourceError when this artifact has already been disposed.
   * @throws NxHostCrashedError when the module traps, or has already trapped.
   */
  startSession(options: NxSessionOptions): NxSession;

  /**
   * Releases the artifact inside the module. Calling `dispose` more than once is allowed.
   */
  dispose(): void;

  [Symbol.dispose](): void;
}

/**
 * A root entrypoint rendered and kept: the producer of one value stream, run by the Rust IR
 * runtime inside the module.
 *
 * <para>Batches are the binary value stream (`docs/nx-value-stream.md`): apply them with
 * `DomApplier` from `@nx-lang/web` or `HostMirror` from `@nx-lang/value-stream`, and encode a
 * dispatch with that package's `encodeDispatch`. Every batch is a `Uint8Array` the caller owns.
 * The inputs (`setArguments`, `setEnvironment`, `dispatch`) write nothing; `flush` does.</para>
 *
 * <para>A call that fails throws `NxEvaluationError` and leaves the session usable. A failed
 * `flush` or `reset` goes back to the last successful flush, and its first diagnostic's note
 * names the inputs it discarded.</para>
 */
export interface NxSession {
  /** The batch that builds the root's output: apply it first. */
  readonly firstBatch: Uint8Array;

  /**
   * Runs the handlers a dispatch batch names, each against its component, and answers with the
   * actions no handler took and the tokens the session does not hold.
   *
   * @param batch The bytes `encodeDispatch` of `@nx-lang/value-stream` writes.
   * @throws NxEvaluationError when the batch is refused or a handler fails.
   */
  dispatch(batch: Uint8Array): NxSessionDispatched;

  /** Gives the root new arguments, as canonical JSON values by name. */
  setArguments(values: Readonly<Record<string, unknown>>): void;

  /** Gives the session new root environment values, as canonical JSON values by name. */
  setEnvironment(values: Readonly<Record<string, unknown>>): void;

  /**
   * Realizes one item of a templated list, as a virtualized list in React or SwiftUI renders a
   * visible row: calls the function the element's template field holds with one item, and
   * answers with the realized item's id. The next `flush` writes the content in an
   * `ITEM_REALIZE` op and keeps it current from then on.
   *
   * <para>Unlike those lists, the host decides which items are realized. Realized items are
   * matched by the key of the item's record type when the list changes, and an item's component
   * state lasts until `releaseItem`. An item already realized for the same key and index answers
   * with its id.</para>
   *
   * @throws NxEvaluationError when the request names something the element does not have
   *   (`nx-session-item`) or the template fails. The session is as it was.
   */
  realizeItem(options: NxRealizeItemOptions): number;

  /** Releases a realized item by its id. The next `flush` frees its content and its state. */
  releaseItem(item: number): void;

  /**
   * The realized items the last successful flush emptied because their content failed. Each
   * stays realized, and a later flush builds it again when what it read changes.
   */
  itemFailures(): readonly NxSessionItemFailure[];

  /**
   * Runs what the inputs since the last flush changed, and answers with one batch that brings the
   * host's tree up to date, or `undefined` when there is nothing to say.
   *
   * @throws NxEvaluationError when a computation fails or reaches a limit.
   */
  flush(): Uint8Array | undefined;

  /**
   * Flushes without a batch for it, and answers with a reset batch that builds the output from
   * nothing in the next epoch, for a host that lost its tree.
   */
  reset(): Uint8Array;

  /**
   * Swaps a new program into the session: hot reload. Each component instance keeps its state
   * where the new program declares that state as the old one did, at the same place of the
   * output; an instance whose state declaration changed starts over, with every instance below
   * it. Inputs not yet flushed are taken first, as a flush takes them.
   *
   * <para>The batch is a reset batch in the next epoch: apply it to an empty tree, as `reset`'s.
   * The handler tokens and the realized items of the old epoch are gone. The report names the
   * instances that started over.</para>
   *
   * <para>The session copies what it needs of the program, so it stays usable after the artifact
   * is disposed.</para>
   *
   * @throws NxEvaluationError when the new program does not link or render, or refuses the
   *   root's arguments. The session is as it was, and goes on with the program it had.
   * @throws NxDisposedResourceError when the session or the artifact has been disposed.
   */
  reload(program: NxProgramArtifact, options?: NxReloadOptions): NxSessionReloaded;

  /**
   * Backs out the last successful `flush`, `reset` or `reload`, for a host that could not apply
   * its batch: the host drops the batch, and the session is again what the host shows. Answers
   * with the inputs that are gone with the undone call, each written as a failed flush's note
   * writes it: `["dispatch 3", "realizeItem 2"]`.
   *
   * <para>Only a session started with `keepUndo` keeps what this needs, and only until its next
   * flush.</para>
   *
   * @throws NxEvaluationError with an `nx-session-undo` diagnostic when the session was started
   *   without `keepUndo` or has nothing to undo.
   */
  undoFlush(): readonly string[];

  /** Releases the session inside the module. Calling `dispose` more than once is allowed. */
  dispose(): void;

  [Symbol.dispose](): void;
}

/**
 * An immutable analysis of a document set that answers hover, completions, diagnostics and
 * document symbols.
 *
 * Positions count UTF-16 code units, the way JavaScript strings and browser editors count.
 */
export interface NxLanguageSnapshot {
  /**
   * Hover content at `position` in the document at `uri`, or `null` when there is nothing to say.
   */
  hover(uri: string, position: TextPosition): Hover | null;

  /**
   * Completion candidates at `position` in the document at `uri`.
   */
  completions(uri: string, position: TextPosition): CompletionList;

  /**
   * Diagnostics for every document in the snapshot, plus diagnostics that belong to no document.
   */
  diagnostics(): DiagnosticReport;

  /**
   * Top-level symbols of the document at `uri`.
   */
  documentSymbols(uri: string): DocumentSymbol[];

  /**
   * Every piece of the document at `uri` as a typed node, with the declarations the nodes refer to.
   *
   * Unstable: the answer's shape may change in any release until a later one commits to it.
   *
   * With `options.visualizers`, each declaration entry with a resolved visualizer carries it. With
   * `options.suggestions`, the answer lists the named values the document can reach.
   */
  sourceTree(uri: string, options?: SourceTreeOptions): SourceTree;

  /**
   * The text edits that make `edit` at the node `key` of the document at `uri`, or why there are
   * none.
   *
   * Unstable: the request's and the answer's shapes may change in any release until a later one
   * commits to them.
   */
  sourceEdit(uri: string, key: string, edit: SourceEdit): SourceEditAnswer;

  /**
   * Releases the snapshot inside the module. Calling `dispose` more than once is allowed.
   */
  dispose(): void;

  [Symbol.dispose](): void;
}

/**
 * Instantiates `module` with the WASI imports `createWasiProvider` supplies and returns a host.
 *
 * <para>Each entry point of the package calls this with its own provider; the ABI version check and
 * everything above it is shared.</para>
 *
 * @throws NxWasmError when the module's ABI version is not the one this loader was written against,
 * or the module does not export what the ABI requires.
 */
export function createHost(
  module: WebAssembly.Module,
  createWasiProvider: CreateWasiProvider
): NxHost {
  const provider = createWasiProvider();
  const instance = new WebAssembly.Instance(module, provider.imports);
  const exports = instance.exports as unknown as NxWasmExports;

  // The ABI is checked before the module's initializer runs, so a module that is not an NX SDK
  // module is refused rather than started.
  if (typeof exports.nx_wasm_abi_version !== "function") {
    throw new NxWasmError(
      "The NX wasm module does not export nx_wasm_abi_version, so it is not an NX SDK module."
    );
  }

  const moduleAbiVersion = exports.nx_wasm_abi_version();
  if (moduleAbiVersion !== abiVersion) {
    throw new NxWasmError(
      `The NX wasm module reports ABI version ${moduleAbiVersion}, but this loader was written ` +
        `against ABI version ${abiVersion}. Rebuild the module and the package together.`
    );
  }

  if (!(exports.memory instanceof WebAssembly.Memory)) {
    throw new NxWasmError("The NX wasm module does not export its memory, so it cannot be used.");
  }

  provider.initialize(instance);
  return new WasmHost(exports);
}

class WasmHost implements NxHost {
  readonly #exports: NxWasmExports;
  #crashedOperation: string | undefined;
  #disposed = false;

  constructor(exports: NxWasmExports) {
    this.#exports = exports;
  }

  get crashed(): boolean {
    return this.#crashedOperation !== undefined;
  }

  get memoryBytes(): number {
    return this.#exports.memory.buffer.byteLength;
  }

  buildProgramArtifact(source: string, options: NxSourceBuildOptions = {}): NxProgramArtifact {
    const handle = this.#handle("nx_wasm_program_build", (argument) =>
      this.#exports.nx_wasm_program_build(argument.pointer, argument.length),
      { source, fileName: options.fileName ?? "input.nx" }
    );
    return new WasmProgramArtifact(this, handle);
  }

  buildWorkspaceArtifact(options: NxWorkspaceBuildOptions): NxProgramArtifact {
    const context = this.#contextHandle(options.buildContext);
    const handle = this.#handle("nx_wasm_workspace_build", (argument) =>
      this.#exports.nx_wasm_workspace_build(context, argument.pointer, argument.length),
      { ...workspacePayload(options), entry: options.entry }
    );
    return new WasmProgramArtifact(this, handle);
  }

  validateWorkspace(options: NxWorkspaceValidateOptions): readonly NxDiagnostic[] {
    const context = this.#contextHandle(options.buildContext);
    const raw = this.callWithArgument<unknown>(
      "nx_wasm_workspace_validate",
      (exports, pointer, length) => exports.nx_wasm_workspace_validate(context, pointer, length),
      workspacePayload(options)
    );
    return normalizeDiagnostics(raw);
  }

  createLibraryRegistry(): NxLibraryRegistry {
    const operation = "nx_wasm_registry_new";
    const handle = asHandle(
      operation,
      this.call<unknown>(operation, (exports) => exports.nx_wasm_registry_new())
    );
    return new WasmLibraryRegistry(this, handle);
  }

  /**
   * The module handle of a build context this host created, or `0` for none.
   */
  #contextHandle(context: NxProgramBuildContext | undefined): number {
    if (context === undefined) {
      return 0;
    }
    if (!(context instanceof WasmProgramBuildContext) || !context.belongsTo(this)) {
      throw new NxWasmError("The build context was not created by this host.");
    }
    return context.live();
  }

  createLanguageSnapshot(
    documents: Iterable<NxLanguageDocumentInput>,
    options: NxLanguageSnapshotOptions = {}
  ): NxLanguageSnapshot {
    const payload = {
      documents: Array.from(documents, (document) => ({
        uri: document.uri,
        source: document.source,
        ...(document.identity === undefined ? {} : { identity: document.identity }),
        ...(document.version === undefined ? {} : { version: document.version })
      })),
      implicitImports: Array.from(options.implicitImports ?? [])
    };
    const handle = this.#handle("nx_wasm_snapshot_new", (argument) =>
      this.#exports.nx_wasm_snapshot_new(argument.pointer, argument.length),
      payload
    );
    return new WasmLanguageSnapshot(this, handle);
  }

  dispose(): void {
    this.#disposed = true;
  }

  /**
   * Runs one module operation that takes no JSON argument and parses its payload.
   *
   * @internal
   */
  call<T>(operation: string, run: (exports: NxWasmExports) => number): T {
    const result = this.#enter(operation, () => run(this.#exports));
    return parseJson(operation, decoder.decode(this.#read(operation, result))) as T;
  }

  /**
   * Runs one module operation over a JSON argument and parses its payload.
   *
   * @internal
   */
  explainNxIr(image: Uint8Array): string {
    return this.callWithBytes<string>(
      "nx_wasm_ir_explain",
      (exports, pointer, length) => exports.nx_wasm_ir_explain(pointer, length),
      image
    );
  }

  callWithArgument<T>(
    operation: string,
    run: (exports: NxWasmExports, pointer: number, length: number) => number,
    argument: unknown
  ): T {
    return this.callWithBytes<T>(operation, run, encoder.encode(JSON.stringify(argument)));
  }

  /**
   * Makes one call whose argument is raw bytes and whose payload is JSON.
   */
  callWithBytes<T>(
    operation: string,
    run: (exports: NxWasmExports, pointer: number, length: number) => number,
    bytes: Uint8Array
  ): T {
    return parseJson(operation, decoder.decode(this.callForBytes(operation, run, bytes))) as T;
  }

  /**
   * Makes one call whose argument is raw bytes and whose payload is bytes the export documents,
   * copied out of the module's memory before the result is released.
   */
  callForBytes(
    operation: string,
    run: (exports: NxWasmExports, pointer: number, length: number) => number,
    bytes: Uint8Array
  ): Uint8Array {
    const pointer = this.#write(operation, bytes);
    try {
      const result = this.#enter(operation, () =>
        run(this.#exports, pointer, bytes.length)
      );
      return this.#read(operation, result);
    } finally {
      this.#release(operation, pointer, bytes.length);
    }
  }

  /**
   * Releases a handle, tolerating a crashed or disposed host so `dispose` never throws.
   *
   * @internal
   */
  free(operation: string, run: (exports: NxWasmExports) => void): void {
    if (this.#crashedOperation !== undefined || this.#disposed) {
      return;
    }

    try {
      run(this.#exports);
    } catch (error) {
      this.#crashedOperation = operation;
      throw new NxHostCrashedError(operation, causeOption(error));
    }
  }

  #handle(
    operation: string,
    run: (argument: { pointer: number; length: number }) => number,
    argument: unknown
  ): number {
    return asHandle(
      operation,
      this.callWithArgument<unknown>(
        operation,
        (_exports, pointer, length) => run({ pointer, length }),
        argument
      )
    );
  }

  #write(operation: string, bytes: Uint8Array): number {
    if (bytes.length === 0) {
      return 0;
    }

    const pointer = this.#enter(operation, () => this.#exports.nx_wasm_alloc(bytes.length));
    if (pointer === 0) {
      throw new NxWasmError(`The NX wasm module could not allocate ${bytes.length} bytes.`);
    }

    new Uint8Array(this.#exports.memory.buffer).set(bytes, pointer);
    return pointer;
  }

  #release(operation: string, pointer: number, length: number): void {
    if (pointer === 0 || this.#crashedOperation !== undefined) {
      return;
    }

    this.#enter(operation, () => {
      this.#exports.nx_wasm_free(pointer, length);
      return 0;
    });
  }

  /**
   * Makes the one call that can trap, and turns a trap into a crashed host.
   *
   * Memory is read only through fresh views afterwards, because a growth during the call detaches
   * every buffer taken before it. The module answers with an address, which JavaScript receives as a
   * signed number, so one past 2 GiB arrives negative and is made unsigned here.
   */
  #enter(operation: string, run: () => number): number {
    if (this.#crashedOperation !== undefined) {
      throw new NxHostCrashedError(this.#crashedOperation);
    }
    if (this.#disposed) {
      throw new NxDisposedResourceError("NxHost");
    }

    try {
      return run() >>> 0;
    } catch (error) {
      this.#crashedOperation = operation;
      throw new NxHostCrashedError(operation, causeOption(error));
    }
  }

  /**
   * Reads a result record's payload, copied out of the module's memory, and releases the record.
   * A success answers with the bytes; a failure throws the error the status names.
   */
  #read(operation: string, result: number): Uint8Array {
    if (result === 0) {
      throw new NxWasmError(`${operation} answered with a null result record.`);
    }

    const view = new DataView(this.#exports.memory.buffer);
    const status = view.getUint32(result + resultStatusOffset, true);
    const pointer = view.getUint32(result + resultPointerOffset, true);
    const length = view.getUint32(result + resultLengthOffset, true);
    const payload =
      pointer === 0 || length === 0
        ? new Uint8Array(0)
        : new Uint8Array(this.#exports.memory.buffer, pointer, length).slice();

    this.#enter(operation, () => {
      this.#exports.nx_wasm_result_free(result);
      return 0;
    });

    switch (status) {
      case statusOk:
        return payload;
      case statusEvaluationError: {
        const diagnostics = normalizeDiagnostics(parseJson(operation, decoder.decode(payload)));
        throw new NxEvaluationError(evaluationMessage(diagnostics), diagnostics);
      }
      case statusInternalError:
        throw new NxWasmError(String(parseJson(operation, decoder.decode(payload))));
      default:
        throw new NxWasmError(`${operation} answered with unknown status ${status}.`);
    }
  }
}

class WasmProgramArtifact implements NxProgramArtifact {
  readonly #host: WasmHost;
  #handle: number | undefined;

  constructor(host: WasmHost, handle: number) {
    this.#host = host;
    this.#handle = handle;
  }

  generateNxIr(options: NxIrEmitOptions = {}): readonly NxGeneratedNxIr[] {
    const handle = this.#live();
    const operation = "nx_wasm_program_nx_ir";
    const bundle = this.#host.callForBytes(
      operation,
      (exports, pointer, length) => exports.nx_wasm_program_nx_ir(handle, pointer, length),
      encoder.encode(
        JSON.stringify({
          ...(options.modules === undefined ? {} : { modules: Array.from(options.modules) }),
          debug: options.debug === true
        })
      )
    );
    return readNxIrBundle(operation, bundle);
  }

  prepareGraphics(request: NxGraphicsPreparationRequest): NxGraphicsPreparation {
    const handle = this.#live();
    const bytes = encoder.encode(JSON.stringify(request, (_key, value: unknown) => {
      if (typeof value === "number" && !Number.isFinite(value)) {
        throw new NxWasmError("Graphics preparation requires finite numbers before JSON encoding.");
      }
      return value;
    }));
    return this.#host.callWithBytes<NxGraphicsPreparation>(
      "nx_wasm_program_graphics_prepare",
      (exports, pointer, length) => exports.nx_wasm_program_graphics_prepare(handle, pointer, length),
      bytes,
    );
  }

  formatValue(value: unknown, options: NxFormatValueOptions = {}): NxValueText {
    const handle = this.#live();
    if (value === undefined) {
      throw new TypeError("formatValue needs a value; the empty value is null or [].");
    }
    const raw = this.#host.callWithArgument<unknown>(
      "nx_wasm_program_format_value",
      (exports, pointer, length) => exports.nx_wasm_program_format_value(handle, pointer, length),
      {
        value,
        ...(options.type === undefined ? {} : { type: options.type }),
        ...(options.state === undefined ? {} : { state: options.state })
      }
    );
    return normalizeValueText(raw);
  }

  diagnostics(): readonly NxDiagnostic[] {
    const handle = this.#live();
    const raw = this.#host.call<unknown>("nx_wasm_program_diagnostics", (exports) =>
      exports.nx_wasm_program_diagnostics(handle)
    );
    return normalizeDiagnostics(raw);
  }

  functionSchema(
    reference: NxDeclarationRef,
    options: NxFunctionSchemaOptions = {}
  ): NxFunctionSchema {
    const handle = this.#live();
    const raw = this.#host.callWithArgument<unknown>(
      "nx_wasm_program_function_schema",
      (exports, pointer, length) =>
        exports.nx_wasm_program_function_schema(handle, pointer, length),
      { reference: declarationRef(reference), options: functionSchemaOptions(options) }
    );
    return normalizeFunctionSchema(raw);
  }

  typeSchema(reference: NxDeclarationRef, options: NxTypeSchemaOptions = {}): NxTypeSchema {
    const handle = this.#live();
    const raw = this.#host.callWithArgument<unknown>(
      "nx_wasm_program_type_schema",
      (exports, pointer, length) => exports.nx_wasm_program_type_schema(handle, pointer, length),
      {
        reference: declarationRef(reference),
        options: options.direction === undefined ? {} : { direction: options.direction }
      }
    );
    return normalizeTypeSchema(raw);
  }

  startSession(options: NxSessionOptions): NxSession {
    const handle = this.#live();
    const operation = "nx_wasm_session_start";
    const payload = this.#host.callForBytes(
      operation,
      (exports, pointer, length) => exports.nx_wasm_session_start(handle, pointer, length),
      encoder.encode(
        JSON.stringify({
          root: options.root,
          arguments: options.arguments ?? {},
          environment: options.environment ?? {},
          options:
            options.keepUndo === undefined
              ? (options.limits ?? {})
              : { ...options.limits, keepUndo: options.keepUndo }
        })
      )
    );
    if (payload.length < 4) {
      throw new NxWasmError(`${operation} answered with no session handle.`);
    }
    // Four bytes of handle, then the first batch.
    const session = new DataView(payload.buffer, payload.byteOffset, 4).getUint32(0, true);
    return new WasmSession(this.#host, session, payload.slice(4));
  }

  dispose(): void {
    const handle = this.#handle;
    if (handle === undefined) {
      return;
    }

    this.#handle = undefined;
    this.#host.free("nx_wasm_program_free", (exports) => exports.nx_wasm_program_free(handle));
  }

  [Symbol.dispose](): void {
    this.dispose();
  }

  #live(): number {
    if (this.#handle === undefined) {
      throw new NxDisposedResourceError("NxProgramArtifact");
    }
    return this.#handle;
  }

  /** The artifact's handle inside the module `host` runs, for a session of that module. */
  handleIn(host: WasmHost): number {
    if (host !== this.#host) {
      throw new NxWasmError("The program artifact belongs to another NX host.");
    }
    return this.#live();
  }
}

const noBytes = new Uint8Array(0);

/** The bit of `nx_wasm_session_reload`'s flags that starts every component instance over. */
const reloadResetAll = 1;

function reloadEntries(raw: unknown): NxReloadEntry[] {
  return (Array.isArray(raw) ? raw : []).map((entry) => {
    const record = asRecord(entry, "reload entry");
    return {
      component: String(record["component"]),
      module: String(record["module"]),
      path: String(record["path"])
    };
  });
}

class WasmSession implements NxSession {
  readonly #host: WasmHost;
  #handle: number | undefined;
  readonly firstBatch: Uint8Array;

  constructor(host: WasmHost, handle: number, firstBatch: Uint8Array) {
    this.#host = host;
    this.#handle = handle;
    this.firstBatch = firstBatch;
  }

  dispatch(batch: Uint8Array): NxSessionDispatched {
    const handle = this.#live();
    const raw = asRecord(
      this.#host.callWithBytes<unknown>(
        "nx_wasm_session_dispatch",
        (exports, pointer, length) => exports.nx_wasm_session_dispatch(handle, pointer, length),
        batch
      ),
      "dispatch result"
    );
    const effects = Array.isArray(raw["effects"]) ? raw["effects"] : [];
    const stale = Array.isArray(raw["stale"]) ? raw["stale"] : [];
    return {
      effects: effects.map((effect) => {
        const record = asRecord(effect, "effect");
        const component = record["component"];
        return {
          component: typeof component === "string" ? component : null,
          action: record["action"]
        };
      }),
      stale: stale.map(Number)
    };
  }

  setArguments(values: Readonly<Record<string, unknown>>): void {
    const handle = this.#live();
    this.#host.callForBytes(
      "nx_wasm_session_set_arguments",
      (exports, pointer, length) => exports.nx_wasm_session_set_arguments(handle, pointer, length),
      encoder.encode(JSON.stringify(values))
    );
  }

  setEnvironment(values: Readonly<Record<string, unknown>>): void {
    const handle = this.#live();
    this.#host.callForBytes(
      "nx_wasm_session_set_environment",
      (exports, pointer, length) =>
        exports.nx_wasm_session_set_environment(handle, pointer, length),
      encoder.encode(JSON.stringify(values))
    );
  }

  realizeItem(options: NxRealizeItemOptions): number {
    const handle = this.#live();
    return this.#host.callWithBytes<number>(
      "nx_wasm_session_realize_item",
      (exports, pointer, length) => exports.nx_wasm_session_realize_item(handle, pointer, length),
      encoder.encode(JSON.stringify(options))
    );
  }

  releaseItem(item: number): void {
    const handle = this.#live();
    this.#host.callForBytes(
      "nx_wasm_session_release_item",
      (exports) => exports.nx_wasm_session_release_item(handle, item),
      noBytes
    );
  }

  itemFailures(): readonly NxSessionItemFailure[] {
    const handle = this.#live();
    return this.#host.callWithBytes<NxSessionItemFailure[]>(
      "nx_wasm_session_item_failures",
      (exports) => exports.nx_wasm_session_item_failures(handle),
      noBytes
    );
  }

  flush(): Uint8Array | undefined {
    const handle = this.#live();
    const batch = this.#host.callForBytes(
      "nx_wasm_session_flush",
      (exports) => exports.nx_wasm_session_flush(handle),
      noBytes
    );
    return batch.length === 0 ? undefined : batch;
  }

  reset(): Uint8Array {
    const handle = this.#live();
    return this.#host.callForBytes(
      "nx_wasm_session_reset",
      (exports) => exports.nx_wasm_session_reset(handle),
      noBytes
    );
  }

  reload(program: NxProgramArtifact, options: NxReloadOptions = {}): NxSessionReloaded {
    const handle = this.#live();
    if (!(program instanceof WasmProgramArtifact)) {
      throw new NxWasmError("The program artifact was not built by an NX host.");
    }
    const artifact = program.handleIn(this.#host);
    const flags = options.resetAll === true ? reloadResetAll : 0;
    const batch = this.#host.callForBytes(
      "nx_wasm_session_reload",
      (exports) => exports.nx_wasm_session_reload(handle, artifact, flags),
      noBytes
    );
    const raw = asRecord(
      this.#host.callWithBytes<unknown>(
        "nx_wasm_session_reload_report",
        (exports) => exports.nx_wasm_session_reload_report(handle),
        noBytes
      ),
      "reload report"
    );
    return {
      batch,
      report: {
        all: raw["all"] === true,
        changed: reloadEntries(raw["changed"]),
        below: reloadEntries(raw["below"]),
        unmatched: reloadEntries(raw["unmatched"])
      }
    };
  }

  undoFlush(): readonly string[] {
    const handle = this.#live();
    const discarded = this.#host.callWithBytes<unknown>(
      "nx_wasm_session_undo_flush",
      (exports) => exports.nx_wasm_session_undo_flush(handle),
      noBytes
    );
    return Array.isArray(discarded) ? discarded.map(String) : [];
  }

  dispose(): void {
    const handle = this.#handle;
    if (handle === undefined) {
      return;
    }

    this.#handle = undefined;
    this.#host.free("nx_wasm_session_free", (exports) => exports.nx_wasm_session_free(handle));
  }

  [Symbol.dispose](): void {
    this.dispose();
  }

  #live(): number {
    if (this.#handle === undefined) {
      throw new NxDisposedResourceError("NxSession");
    }
    return this.#handle;
  }
}

class WasmLibraryRegistry implements NxLibraryRegistry {
  readonly #host: WasmHost;
  #handle: number | undefined;

  constructor(host: WasmHost, handle: number) {
    this.#host = host;
    this.#handle = handle;
  }

  loadLibrary(library: NxLibraryInput): readonly NxDiagnostic[] {
    return this.loadLibraries([library]);
  }

  loadLibraries(libraries: Iterable<NxLibraryInput>): readonly NxDiagnostic[] {
    const handle = this.#live();
    const raw = this.#host.callWithArgument<unknown>(
      "nx_wasm_registry_load",
      (exports, pointer, length) => exports.nx_wasm_registry_load(handle, pointer, length),
      {
        libraries: Array.from(libraries, (library) => ({
          root: library.root,
          ...(library.version === undefined ? {} : { version: library.version }),
          modules: library.modules.map((module) => ({
            identity: module.identity,
            source: module.source
          }))
        }))
      }
    );
    return normalizeDiagnostics(raw);
  }

  createBuildContext(options: NxBuildContextOptions = {}): NxProgramBuildContext {
    const handle = this.#live();
    const operation = "nx_wasm_build_context_new";
    const context = asHandle(
      operation,
      this.#host.callWithArgument<unknown>(
        operation,
        (exports, pointer, length) => exports.nx_wasm_build_context_new(handle, pointer, length),
        {
          ...(options.visibleRoots === undefined
            ? {}
            : { visibleRoots: Array.from(options.visibleRoots) }),
          implicitImports: Array.from(options.implicitImports ?? [])
        }
      )
    );
    return new WasmProgramBuildContext(this.#host, context);
  }

  dispose(): void {
    const handle = this.#handle;
    if (handle === undefined) {
      return;
    }

    this.#handle = undefined;
    this.#host.free("nx_wasm_registry_free", (exports) => exports.nx_wasm_registry_free(handle));
  }

  [Symbol.dispose](): void {
    this.dispose();
  }

  #live(): number {
    if (this.#handle === undefined) {
      throw new NxDisposedResourceError("NxLibraryRegistry");
    }
    return this.#handle;
  }
}

class WasmProgramBuildContext implements NxProgramBuildContext {
  readonly #host: WasmHost;
  #handle: number | undefined;

  constructor(host: WasmHost, handle: number) {
    this.#host = host;
    this.#handle = handle;
  }

  /**
   * Whether `host` created this context: a handle means nothing in another instance's memory.
   *
   * @internal
   */
  belongsTo(host: WasmHost): boolean {
    return this.#host === host;
  }

  /**
   * @internal
   */
  live(): number {
    if (this.#handle === undefined) {
      throw new NxDisposedResourceError("NxProgramBuildContext");
    }
    return this.#handle;
  }

  dispose(): void {
    const handle = this.#handle;
    if (handle === undefined) {
      return;
    }

    this.#handle = undefined;
    this.#host.free("nx_wasm_build_context_free", (exports) =>
      exports.nx_wasm_build_context_free(handle)
    );
  }

  [Symbol.dispose](): void {
    this.dispose();
  }
}

class WasmLanguageSnapshot implements NxLanguageSnapshot {
  readonly #host: WasmHost;
  #handle: number | undefined;

  constructor(host: WasmHost, handle: number) {
    this.#host = host;
    this.#handle = handle;
  }

  hover(uri: string, position: TextPosition): Hover | null {
    const handle = this.#live();
    return this.#host.callWithArgument<Hover | null>(
      "nx_wasm_snapshot_hover",
      (exports, pointer, length) => exports.nx_wasm_snapshot_hover(handle, pointer, length),
      { uri, line: position.line, character: position.character }
    );
  }

  completions(uri: string, position: TextPosition): CompletionList {
    const handle = this.#live();
    return this.#host.callWithArgument<CompletionList>(
      "nx_wasm_snapshot_completions",
      (exports, pointer, length) => exports.nx_wasm_snapshot_completions(handle, pointer, length),
      { uri, line: position.line, character: position.character }
    );
  }

  diagnostics(): DiagnosticReport {
    const handle = this.#live();
    return this.#host.call<DiagnosticReport>("nx_wasm_snapshot_diagnostics", (exports) =>
      exports.nx_wasm_snapshot_diagnostics(handle)
    );
  }

  documentSymbols(uri: string): DocumentSymbol[] {
    const handle = this.#live();
    return this.#host.callWithArgument<DocumentSymbol[]>(
      "nx_wasm_snapshot_document_symbols",
      (exports, pointer, length) =>
        exports.nx_wasm_snapshot_document_symbols(handle, pointer, length),
      { uri }
    );
  }

  sourceTree(uri: string, options?: SourceTreeOptions): SourceTree {
    const handle = this.#live();
    return this.#host.callWithArgument<SourceTree>(
      "nx_wasm_snapshot_source_tree",
      (exports, pointer, length) => exports.nx_wasm_snapshot_source_tree(handle, pointer, length),
      {
        uri,
        ...(options?.visualizers === undefined ? {} : { visualizers: options.visualizers }),
        ...(options?.suggestions === true ? { suggestions: true } : {}),
      }
    );
  }

  sourceEdit(uri: string, key: string, edit: SourceEdit): SourceEditAnswer {
    const handle = this.#live();
    return this.#host.callWithArgument<SourceEditAnswer>(
      "nx_wasm_snapshot_source_edit",
      (exports, pointer, length) => exports.nx_wasm_snapshot_source_edit(handle, pointer, length),
      { uri, key, edit }
    );
  }

  dispose(): void {
    const handle = this.#handle;
    if (handle === undefined) {
      return;
    }

    this.#handle = undefined;
    this.#host.free("nx_wasm_snapshot_free", (exports) => exports.nx_wasm_snapshot_free(handle));
  }

  [Symbol.dispose](): void {
    this.dispose();
  }

  #live(): number {
    if (this.#handle === undefined) {
      throw new NxDisposedResourceError("NxLanguageSnapshot");
    }
    return this.#handle;
  }
}

/**
 * Splits an NX IR bundle into its artifacts.
 *
 * The bundle is what the module answers `nx_wasm_program_nx_ir` with: a little-endian `u32` header
 * length, a JSON header `[{ identity, metadata, offset, length }]`, padding to four bytes, then the
 * images at the offsets the header gives, measured from the start of the bundle. Each image is
 * sliced out as its own copy so a caller holds nothing but its artifact.
 */
function readNxIrBundle(operation: string, bundle: Uint8Array): readonly NxGeneratedNxIr[] {
  if (bundle.byteLength < 4) {
    throw new NxWasmError(`${operation} answered with a bundle that has no header.`);
  }
  const headerLength = new DataView(bundle.buffer, bundle.byteOffset, bundle.byteLength).getUint32(0, true);
  if (4 + headerLength > bundle.byteLength) {
    throw new NxWasmError(`${operation} answered with a bundle whose header does not fit.`);
  }
  const header = parseJson(operation, decoder.decode(bundle.subarray(4, 4 + headerLength)));
  if (!Array.isArray(header)) {
    throw new NxWasmError(`${operation} answered with a bundle header that is not a list.`);
  }
  return header.map((raw) => {
    const entry = asRecord(raw, "bundle entry");
    const offset = entry["offset"];
    const length = entry["length"];
    if (typeof offset !== "number" || typeof length !== "number" || offset + length > bundle.byteLength) {
      throw new NxWasmError(`${operation} answered with an image outside its bundle.`);
    }
    return {
      identity: String(entry["identity"]),
      bytes: bundle.slice(offset, offset + length),
      metadata: entry["metadata"] as NxIrMetadata
    };
  });
}

/**
 * The JSON a workspace build or validation sends for its modules and implicit imports.
 */
function workspacePayload(options: NxWorkspaceValidateOptions): {
  modules: unknown[];
  implicitImports?: string[];
} {
  return {
    modules: options.modules.map((module) => ({
      identity: module.identity,
      source: module.source,
      ...(module.version === undefined ? {} : { version: module.version })
    })),
    // Sent only when given: a list, even an empty one, replaces the build context's own.
    ...(options.implicitImports === undefined
      ? {}
      : { implicitImports: Array.from(options.implicitImports) })
  };
}

function asHandle(operation: string, handle: unknown): number {
  if (typeof handle !== "number" || !Number.isInteger(handle) || handle <= 0) {
    throw new NxWasmError(`${operation} answered with something that is not a handle.`);
  }
  return handle;
}

function parseJson(operation: string, payload: string): unknown {
  if (payload === "") {
    return null;
  }

  try {
    return JSON.parse(payload) as unknown;
  } catch (error) {
    throw new NxWasmError(`${operation} answered with malformed JSON.`, causeOption(error));
  }
}

function causeOption(error: unknown): ErrorOptions | undefined {
  return error instanceof Error ? { cause: error } : undefined;
}

function evaluationMessage(diagnostics: readonly NxDiagnostic[]): string {
  const first = diagnostics[0];
  return first === undefined ? "NX evaluation failed." : first.message;
}

function normalizeDiagnostics(raw: unknown): readonly NxDiagnostic[] {
  if (!Array.isArray(raw)) {
    throw new NxWasmError("The NX wasm module returned diagnostics in an unexpected shape.");
  }

  return raw.map(normalizeDiagnostic);
}

function normalizeDiagnostic(raw: unknown): NxDiagnostic {
  const value = asRecord(raw, "diagnostic");
  return {
    severity: normalizeSeverity(value["severity"]),
    message: typeof value["message"] === "string" ? value["message"] : "",
    labels: Array.isArray(value["labels"]) ? value["labels"].map(normalizeDiagnosticLabel) : [],
    ...(typeof value["code"] === "string" ? { code: value["code"] } : {}),
    ...(typeof value["help"] === "string" ? { help: value["help"] } : {}),
    ...(typeof value["note"] === "string" ? { note: value["note"] } : {})
  };
}

function normalizeDiagnosticLabel(raw: unknown): NxDiagnosticLabel {
  const value = asRecord(raw, "diagnostic label");
  return {
    file: typeof value["file"] === "string" ? value["file"] : "",
    span: normalizeTextSpan(value["span"]),
    primary: value["primary"] === true,
    ...(typeof value["message"] === "string" ? { message: value["message"] } : {})
  };
}

function normalizeTextSpan(raw: unknown): NxTextSpan {
  const value = asRecord(raw, "text span");
  return {
    startByte: numericField(value, "start_byte", "startByte"),
    endByte: numericField(value, "end_byte", "endByte"),
    startLine: numericField(value, "start_line", "startLine"),
    startColumn: numericField(value, "start_column", "startColumn"),
    endLine: numericField(value, "end_line", "endLine"),
    endColumn: numericField(value, "end_column", "endColumn")
  };
}

/** A reference as the module reads it, with only the fields it knows. */
function declarationRef(reference: NxDeclarationRef): NxDeclarationRef {
  return reference.module === undefined
    ? { name: reference.name }
    : { module: reference.module, name: reference.name };
}

function functionSchemaOptions(options: NxFunctionSchemaOptions): object {
  return options.hostSuppliedTypes === undefined
    ? {}
    : { hostSuppliedTypes: Array.from(options.hostSuppliedTypes, declarationRef) };
}

/**
 * Reads a function's schema from the module: the schema documents pass through as the module
 * wrote them, and diagnostics and the declaration's span take the SDK's shape.
 */
function normalizeFunctionSchema(raw: unknown): NxFunctionSchema {
  const value = asRecord(raw, "function schema");
  if (
    typeof value["module"] !== "string" ||
    typeof value["name"] !== "string" ||
    typeof value["resultType"] !== "string" ||
    !Array.isArray(value["parameters"])
  ) {
    throw new NxWasmError("The NX wasm module returned a function schema in an unexpected shape.");
  }
  return {
    module: value["module"],
    name: value["name"],
    ...documentation(value),
    parameters: value["parameters"].map(normalizeParameterSchema),
    ...(isSchema(value["inputSchema"]) ? { inputSchema: value["inputSchema"] } : {}),
    ...(isSchema(value["outputSchema"]) ? { outputSchema: value["outputSchema"] } : {}),
    resultType: value["resultType"],
    ...(value["declaration"] === undefined || value["declaration"] === null
      ? {}
      : { declaration: normalizeTextSpan(value["declaration"]) }),
    diagnostics: normalizeDiagnostics(value["diagnostics"] ?? [])
  };
}

function normalizeParameterSchema(raw: unknown): NxParameterSchema {
  const value = asRecord(raw, "parameter schema");
  if (typeof value["name"] !== "string" || typeof value["type"] !== "string") {
    throw new NxWasmError("The NX wasm module returned a parameter in an unexpected shape.");
  }
  const typeRef = declarationName(value["typeRef"]);
  const hostSupplied = declarationName(value["hostSupplied"]);
  const hostSuppliedWithin = declarationNames(value["hostSuppliedWithin"]);
  return {
    name: value["name"],
    type: value["type"],
    required: value["required"] === true,
    ...(typeof value["description"] === "string" ? { description: value["description"] } : {}),
    ...(typeRef === undefined ? {} : { typeRef }),
    ...(hostSupplied === undefined ? {} : { hostSupplied }),
    ...(hostSuppliedWithin.length === 0 ? {} : { hostSuppliedWithin })
  };
}

function normalizeTypeSchema(raw: unknown): NxTypeSchema {
  const value = asRecord(raw, "type schema");
  if (typeof value["module"] !== "string" || typeof value["name"] !== "string") {
    throw new NxWasmError("The NX wasm module returned a type schema in an unexpected shape.");
  }
  return {
    module: value["module"],
    name: value["name"],
    ...documentation(value),
    ...(isSchema(value["schema"]) ? { schema: value["schema"] } : {}),
    diagnostics: normalizeDiagnostics(value["diagnostics"] ?? [])
  };
}

function documentation(value: Record<string, unknown>): {
  description?: string;
  summary?: string;
} {
  return {
    ...(typeof value["description"] === "string" ? { description: value["description"] } : {}),
    ...(typeof value["summary"] === "string" ? { summary: value["summary"] } : {})
  };
}

function declarationName(raw: unknown): NxDeclarationName | undefined {
  if (typeof raw !== "object" || raw === null) {
    return undefined;
  }
  const value = raw as Record<string, unknown>;
  return typeof value["module"] === "string" && typeof value["name"] === "string"
    ? { module: value["module"], name: value["name"] }
    : undefined;
}

/** The declaration names of a list, which is absent when it is empty. */
function declarationNames(raw: unknown): NxDeclarationName[] {
  return Array.isArray(raw)
    ? raw.map(declarationName).filter((name): name is NxDeclarationName => name !== undefined)
    : [];
}

function isSchema(raw: unknown): raw is NxJsonSchema {
  return typeof raw === "object" && raw !== null && !Array.isArray(raw);
}

const valueRoles: ReadonlySet<string> = new Set<NxValueRole>([
  "record",
  "property",
  "sequence",
  "case",
  "scalar",
  "function",
  "empty"
]);

/**
 * Reads `{ text, nodes }` from the module, turning each declaration's snake_case span into the
 * SDK's `NxTextSpan` and leaving out what the module left out.
 */
function normalizeValueText(raw: unknown): NxValueText {
  const value = asRecord(raw, "evaluated value");
  if (typeof value["text"] !== "string" || !Array.isArray(value["nodes"])) {
    throw new NxWasmError("The NX wasm module returned an evaluated value in an unexpected shape.");
  }
  return { text: value["text"], nodes: value["nodes"].map(normalizeValueNode) };
}

function normalizeValueNode(raw: unknown): NxValueNode {
  const value = asRecord(raw, "value node");
  const role = value["role"];
  if (typeof role !== "string" || !valueRoles.has(role)) {
    throw new NxWasmError(`The NX wasm module returned a value node with an unknown role.`);
  }
  return {
    start: typeof value["start"] === "number" ? value["start"] : 0,
    end: typeof value["end"] === "number" ? value["end"] : 0,
    role: role as NxValueRole,
    ...(typeof value["color"] === "string" ? { color: value["color"] } : {}),
    ...(value["colorOutsideSrgb"] === true ? { colorOutsideSrgb: true } : {}),
    ...(typeof value["parent"] === "number" ? { parent: value["parent"] } : {}),
    ...(typeof value["type"] === "string" ? { type: value["type"] } : {}),
    ...(typeof value["name"] === "string" ? { name: value["name"] } : {}),
    ...(value["optional"] === true ? { optional: true } : {}),
    ...(typeof value["count"] === "number" ? { count: value["count"] } : {}),
    ...(value["declaration"] === undefined || value["declaration"] === null
      ? {}
      : { declaration: normalizeTextSpan(value["declaration"]) }),
    pointer: typeof value["pointer"] === "string" ? value["pointer"] : ""
  };
}

function normalizeSeverity(value: unknown): NxDiagnostic["severity"] {
  return value === "warning" || value === "info" || value === "hint" ? value : "error";
}

function numericField(value: Record<string, unknown>, snake: string, camel: string): number {
  const field = value[snake] ?? value[camel];
  return typeof field === "number" ? field : 0;
}

function asRecord(value: unknown, name: string): Record<string, unknown> {
  if (typeof value === "object" && value !== null) {
    return value as Record<string, unknown>;
  }

  throw new NxWasmError(`The NX wasm module returned an invalid ${name}.`);
}
