import type { NxProgramBuildContext } from "./host.js";

/**
 * Severity level reported for an NX diagnostic.
 */
export type NxSeverity = "error" | "warning" | "info" | "hint";

/**
 * Half-open source span with byte offsets and 1-based line and column positions.
 */
export interface NxTextSpan {
  /**
   * Starting byte offset, inclusive.
   */
  readonly startByte: number;

  /**
   * Ending byte offset, exclusive.
   */
  readonly endByte: number;

  /**
   * Starting line number, using 1-based indexing.
   */
  readonly startLine: number;

  /**
   * Starting column number, using 1-based indexing.
   */
  readonly startColumn: number;

  /**
   * Ending line number, using 1-based indexing.
   */
  readonly endLine: number;

  /**
   * Ending column number, using 1-based indexing.
   */
  readonly endColumn: number;
}

/**
 * A value spelled as NX text, with a node for each value, property and sequence in it.
 *
 * <para>The text is what `nxlang run` prints for the same program. Nodes are in text order, and
 * each parent comes before its children.</para>
 */
export interface NxValueText {
  /**
   * The value's NX spelling.
   */
  readonly text: string;

  /**
   * What each part of `text` is.
   */
  readonly nodes: readonly NxValueNode[];
}

/**
 * What kind of thing an {@link NxValueNode} is.
 *
 * - `record`: a record, written as an element.
 * - `property`: one `name=value` property of a record.
 * - `sequence`: a sequence with at least one item.
 * - `case`: a constant union case.
 * - `scalar`: a number, string or boolean.
 * - `function`: a function value.
 * - `empty`: the empty value, `{}`.
 */
export type NxValueRole =
  | "record"
  | "property"
  | "sequence"
  | "case"
  | "scalar"
  | "function"
  | "empty";

/**
 * What one range of an {@link NxValueText}'s text is.
 *
 * <para>A number, string, boolean or `{}` written directly as a property's value has no node of
 * its own: the property's node describes it.</para>
 */
export interface NxValueNode {
  /**
   * CSS presentation of a validated canonical Color value, in the color's own space.
   */
  readonly color?: string;

  /**
   * Whether `color` is outside sRGB, so an sRGB screen shows it differently.
   */
  readonly colorOutsideSrgb?: boolean;

  /**
   * First UTF-16 code unit of the node's text, so `text.slice(start, end)` is the node.
   */
  readonly start: number;

  /**
   * UTF-16 code unit one past the node's text.
   */
  readonly end: number;

  /**
   * Index in `nodes` of the enclosing node, or absent at the top.
   */
  readonly parent?: number;

  /**
   * What kind of thing the node is.
   */
  readonly role: NxValueRole;

  /**
   * The node's type spelled in NX: `Task`, `string`, `Status`, `Task*`. A property's is its
   * declared type. An empty value and a function value have none.
   */
  readonly type?: string;

  /**
   * A property's name, or a function value's.
   */
  readonly name?: string;

  /**
   * Whether a property is declared optional, as `subtitle?:string` is.
   */
  readonly optional?: boolean;

  /**
   * A sequence's length.
   */
  readonly count?: number;

  /**
   * Where the entry module declares what the node is: its record or component, union case,
   * property or function. Absent when the entry module does not declare it.
   */
  readonly declaration?: NxTextSpan;

  /**
   * The RFC 6901 JSON pointer of the node's value within the value's canonical JSON form: `""` for
   * the whole value, `/content/0` for the first item of its `content`. A property's is its value's.
   */
  readonly pointer: string;
}

/**
 * Source location attached to an NX diagnostic.
 */
export interface NxDiagnosticLabel {
  /**
   * Logical file or workspace identity for the labeled span.
   */
  readonly file: string;

  /**
   * Span of source associated with this label.
   */
  readonly span: NxTextSpan;

  /**
   * Optional message specific to this label.
   */
  readonly message?: string;

  /**
   * Whether this label marks the primary location for the diagnostic.
   */
  readonly primary: boolean;
}

/**
 * Structured diagnostic reported by NX build or IR generation.
 */
export interface NxDiagnostic {
  /**
   * Diagnostic severity.
   */
  readonly severity: NxSeverity;

  /**
   * Stable diagnostic code when one is available.
   */
  readonly code?: string;

  /**
   * Primary diagnostic message.
   */
  readonly message: string;

  /**
   * Source labels related to this diagnostic.
   */
  readonly labels: readonly NxDiagnosticLabel[];

  /**
   * Optional help text with remediation guidance.
   */
  readonly help?: string;

  /**
   * Optional note with additional context.
   */
  readonly note?: string;
}

/**
 * Structured metadata emitted alongside an NX IR artifact.
 */
export interface NxIrMetadata {
  /**
   * Workspace identity of the module the artifact carries.
   */
  readonly identity: string;

  /**
   * Fingerprint of the module's source text, as a decimal string so it compares without `number`
   * precision loss. It is also the first module-table entry's fingerprint in the artifact.
   */
  readonly fingerprint: string;

  /**
   * NX IR schema version.
   */
  readonly schemaVersion: number;

  /**
   * IR runtime ABI required by this artifact.
   */
  readonly runtimeAbi: string;

  /**
   * Runtime feature flags required before loading this artifact.
   */
  readonly requiredFeatures: readonly string[];

  /**
   * Names of the module's top-level functions, in declaration order.
   */
  readonly functionEntrypoints: readonly string[];

  /**
   * Names of the module's top-level components, in declaration order.
   */
  readonly componentEntrypoints: readonly string[];
}

/**
 * What to emit from a program artifact.
 */
export interface NxIrEmitOptions {
  /**
   * Identities of the modules to emit an artifact for. Omitted, the entry module alone is emitted;
   * an empty list emits every module of the program, entry first.
   */
  readonly modules?: readonly string[];

  /**
   * Whether each artifact carries its debug section: spans and source text. Off by default, since
   * the IR travels inside shares where nobody reads it.
   */
  readonly debug?: boolean;
}

/**
 * One NX IR artifact generated from an NX program artifact: its image and its metadata.
 */
export interface NxGeneratedNxIr {
  /**
   * Workspace identity of the module the artifact carries.
   */
  readonly identity: string;

  /**
   * The artifact as an NX IR image, copied out of the module's memory. The bytes are the caller's:
   * they outlive the artifact and the host, and `@nx-lang/ir-runtime` reads them in place.
   */
  readonly bytes: Uint8Array;

  /**
   * Structured metadata for the generated artifact.
   */
  readonly metadata: NxIrMetadata;
}

/**
 * Options for building a program artifact from a single NX source text.
 */
export interface NxSourceBuildOptions {
  /**
   * Logical file name used in diagnostics and local import normalization. Defaults to `input.nx`.
   */
  readonly fileName?: string;
}

/**
 * One module of an in-memory workspace.
 */
export interface NxWorkspaceModuleInput {
  /**
   * Workspace identity NX resolves imports by, such as `drawnui.nx` or `app/main.nx`.
   */
  readonly identity: string;

  /**
   * Complete source text.
   */
  readonly source: string;

  /**
   * The version string every artifact built from this workspace records for this module in its
   * module table, so a runtime linking against a prepared module can tell whether it is the one
   * the artifact was built against. NX never reads it. Records `""` when omitted.
   */
  readonly version?: string;
}

/**
 * Options for building a program artifact from a workspace of in-memory modules.
 */
export interface NxWorkspaceBuildOptions extends NxWorkspaceValidateOptions {
  /**
   * Identity of the module the program is built for.
   */
  readonly entry: string;
}

/**
 * Options for validating a workspace of in-memory modules.
 */
export interface NxWorkspaceValidateOptions {
  readonly modules: readonly NxWorkspaceModuleInput[];

  /**
   * Identities every other module imports implicitly, as if it began with a wildcard import of
   * each: a workspace module, or the root of a library the build context can see. A listed module
   * imports nothing implicitly itself. An identity that names neither fails the build with a
   * diagnostic naming it, and one that names both is ambiguous. When given, even as an empty list,
   * it replaces the build context's own implicit imports.
   */
  readonly implicitImports?: readonly string[];

  /**
   * The libraries the workspace is analyzed against, from this host's registry. Without one the
   * workspace sees no libraries.
   */
  readonly buildContext?: NxProgramBuildContext;
}

/**
 * One module of a library loaded from memory.
 */
export interface NxLibraryModuleInput {
  /**
   * Identity relative to the library's root, such as `QuestionFlow.nx` or `steps/Choice.nx`.
   */
  readonly identity: string;

  /**
   * Complete source text.
   */
  readonly source: string;
}

/**
 * A library loaded from memory into an {@link NxLibraryRegistry}.
 */
export interface NxLibraryInput {
  /**
   * Logical root the library is named by, such as `libraries/question-flow`. Its modules are named
   * `<root>/<identity>` in diagnostics and NX IR, and another library imports it by a relative
   * path to this root, such as `import "../question-flow"`.
   */
  readonly root: string;

  /**
   * The version every NX IR image of one of the library's modules records, so a runtime linking an
   * entry against a prepared library module can tell whether it is the one the entry was built
   * against. NX never reads it. Records `""` when omitted.
   */
  readonly version?: string;

  readonly modules: readonly NxLibraryModuleInput[];
}

/**
 * Options for creating a build context from a registry.
 */
export interface NxBuildContextOptions {
  /**
   * The roots of the loaded libraries the context makes visible, with the libraries they depend on.
   * Every loaded library is visible when omitted.
   */
  readonly visibleRoots?: readonly string[];

  /**
   * Identities every workspace module built or validated in this context imports implicitly; see
   * {@link NxWorkspaceValidateOptions.implicitImports}.
   */
  readonly implicitImports?: readonly string[];
}

/**
 * Options for analyzing documents into a language snapshot.
 */
export interface NxLanguageSnapshotOptions {
  /**
   * Identities every document imports implicitly; see `NxWorkspaceBuildOptions.implicitImports`.
   */
  readonly implicitImports?: readonly string[];
}

/**
 * One in-memory document submitted to a language snapshot.
 */
export interface NxLanguageDocumentInput {
  /**
   * Logical URI the document is addressed by in queries, such as `nx://tenant/form.nx`.
   */
  readonly uri: string;

  /**
   * Complete source text.
   */
  readonly source: string;

  /**
   * Workspace identity NX resolves imports by, such as `tenant/form.nx`. Derived from the URI when omitted.
   */
  readonly identity?: string;

  /**
   * Editor version of the text, echoed back in every result for that document.
   */
  readonly version?: number;
}

/**
 * A JSON value inside a schema document.
 */
export type NxJsonSchemaValue =
  | null
  | boolean
  | number
  | string
  | readonly NxJsonSchemaValue[]
  | NxJsonSchema;

/**
 * A JSON Schema draft 2020-12 document or subschema: plain JSON a caller can store, serialize or
 * hand to a validator as it is.
 */
export interface NxJsonSchema {
  readonly [key: string]: NxJsonSchemaValue;
}

/**
 * A declaration named by the identity of the module that declares it and its declared name: the
 * pair a canonical `Function` record carries.
 */
export interface NxDeclarationRef {
  /**
   * Identity of the declaring module in the program, `<root>/<module>` for a library module.
   * Defaults to the entry module.
   */
  readonly module?: string;

  /**
   * Declared name, such as `findPlans` or `User.Update`.
   */
  readonly name: string;
}

/**
 * A declaration the program holds, by module identity and name.
 */
export interface NxDeclarationName {
  readonly module: string;
  readonly name: string;
}

/**
 * Options for {@link NxProgramArtifact.functionSchema}.
 */
export interface NxFunctionSchemaOptions {
  /**
   * Types whose parameters the host fills in itself. A parameter declared with one of them, or
   * with a record that extends one, is left out of the input schema and marked `hostSupplied`. A
   * listed type the program does not declare matches nothing.
   */
  readonly hostSuppliedTypes?: readonly NxDeclarationRef[];
}

/**
 * The schema of one function: JSON Schema for its arguments and its result, its documentation and
 * its parameters.
 */
export interface NxFunctionSchema {
  readonly module: string;
  readonly name: string;

  /**
   * The function's `///` documentation as Markdown, with doc links written as code.
   */
  readonly description?: string;

  /**
   * The first Markdown block of `description`.
   */
  readonly summary?: string;

  /**
   * One entry per declared parameter, in declaration order.
   */
  readonly parameters: readonly NxParameterSchema[];

  /**
   * An object schema with one property per argument, keyed by parameter name. Absent, with an
   * error diagnostic, when a parameter's type has no JSON form.
   */
  readonly inputSchema?: NxJsonSchema;

  /**
   * The schema of the result. Absent, with an error diagnostic, when the result type has no JSON
   * form.
   */
  readonly outputSchema?: NxJsonSchema;

  /**
   * The result type in NX spelling, declared or inferred.
   */
  readonly resultType: string;

  /**
   * The whole declaration's span in `module`'s source. Absent when the artifact holds no source
   * for the module.
   */
  readonly declaration?: NxTextSpan;

  /**
   * Why a schema is absent: `schema-inexpressible-type` or `schema-ambiguous-discriminator`.
   */
  readonly diagnostics: readonly NxDiagnostic[];
}

/**
 * One declared parameter of a function.
 */
export interface NxParameterSchema {
  readonly name: string;

  /**
   * The declared type in NX spelling.
   */
  readonly type: string;

  /**
   * Whether a caller must supply it: it has neither the `?` mark nor a default.
   */
  readonly required: boolean;

  readonly description?: string;

  /**
   * The record or union the parameter is declared with, ignoring its `?` mark. A parameter
   * declared through a type alias names what the alias denotes, through any number of aliases, so
   * `type` keeps the author's spelling and this names the declaration. Absent for any other type,
   * an alias of an occurrence such as `type Plans = Plan+` included.
   */
  readonly typeRef?: NxDeclarationName;

  /**
   * The listed host-supplied type this parameter matched. Such a parameter is not in the input
   * schema.
   */
  readonly hostSupplied?: NxDeclarationName;

  /**
   * The listed host-supplied types this parameter's type holds without being one: under an
   * occurrence, as a field of a record or of a union case, through a type alias or as a type
   * argument, at any depth, in the order they were listed. A record that is two of the listed
   * types is named for both. A type derived from a listed type, its `.Update`, `.Property` or a
   * component's `.State`, is another type and holds none of it. Absent when it holds none. Such a parameter is still in the
   * input schema, and a caller decides what to make of it.
   */
  readonly hostSuppliedWithin?: readonly NxDeclarationName[];
}

/**
 * Which way a value crosses the host boundary. `input` is a value a host supplies, which asks for
 * `$type` only where a runtime needs it to choose a shape; `output` is a value a runtime returns,
 * which always carries it.
 */
export type NxSchemaDirection = "input" | "output";

/**
 * Options for {@link NxProgramArtifact.formatValue}.
 */
export interface NxFormatValueOptions {
  /**
   * The NX type of the whole value, such as `float64` or `Status?`. Canonical JSON writes a whole
   * `float64` as it writes an `int`, and a constant union case as a bare string, so a number or a
   * string with no declared property around it is read by this type.
   */
  readonly type?: string;

  /**
   * The component whose state the value is: an object of its state fields, spelled one
   * `name=value` per line in declaration order, each typed and declared by its field.
   */
  readonly state?: string;
}

/**
 * Options for {@link NxProgramArtifact.typeSchema}.
 */
export interface NxTypeSchemaOptions {
  /**
   * The direction to write the schema for. Defaults to `output`.
   */
  readonly direction?: NxSchemaDirection;
}

/**
 * The schema of one declared type.
 */
export interface NxTypeSchema {
  readonly module: string;
  readonly name: string;
  readonly description?: string;
  readonly summary?: string;

  /**
   * Absent, with an error diagnostic, when the type has no JSON form.
   */
  readonly schema?: NxJsonSchema;

  readonly diagnostics: readonly NxDiagnostic[];
}

/**
 * The limits of a session, by the names its diagnostics give them. Each one left out keeps the
 * runtime's default.
 */
export interface NxSessionLimits {
  /** The fuel of one call: each hole run, instantiation, call, iteration and handler costs one. */
  maxFuel?: number;
  /** How deeply template instances may nest. */
  maxInstanceDepth?: number;
  /**
   * The most nodes the output may hold, checked each time the count rises, so a call fails while
   * creating the node or template instance that takes it above the limit.
   */
  maxLiveNodes?: number;
  /**
   * The most rows of for blocks and items of leaves (a value hole's items among them) the session
   * may hold, checked as `maxLiveNodes` is. It bounds a loop that makes no node.
   */
  maxLiveItems?: number;
  /** The most 32-bit cells one batch may hold. */
  maxBatchCells?: number;
  /** How deeply function calls may nest in one computation. */
  maxCallDepth?: number;
  /** How deeply component instances may nest. */
  maxComponentDepth?: number;
  /** The most integers one range may hold when a loop iterates it. */
  maxRangeLength?: number;
  /**
   * How much stack one call may use, in bytes, measured on the module's own stack as a stand-in
   * for the engine's native stack, whose overflow is a trap. 512 KiB by default, which ends a
   * runaway build before V8's default stack does; lower it on a thread with a smaller stack.
   */
  maxStackBytes?: number;
  /** The largest input one call may be given, as the IR runtimes measure it. Unlimited when left out. */
  maxInputSize?: number;
}

/** What a session is started with. */
export interface NxSessionOptions {
  /** The root entrypoint of the program's entry module: a function or a component. */
  root: string;
  /** The root's arguments as canonical JSON values, by name. */
  arguments?: Readonly<Record<string, unknown>>;
  /** The root environment values as canonical JSON values, by name. */
  environment?: Readonly<Record<string, unknown>>;
  /** The session's limits that differ from the defaults. */
  limits?: NxSessionLimits;
  /**
   * Keeps what `NxSession.undoFlush` needs: until the next flush, what the session held before
   * its last one. Off by default, since a session that never undoes then keeps nothing; with it,
   * a session holds its kept results twice between two flushes, and the whole old program after
   * a reload.
   */
  keepUndo?: boolean;
}

/** How `NxSession.reload` treats component state. */
export interface NxReloadOptions {
  /**
   * Starts every component instance over, whatever its state declaration: what an editor's
   * "restart" does without a new session.
   */
  resetAll?: boolean;
}

/** A component instance a reload report names. */
export interface NxReloadEntry {
  /** The component's name. */
  component: string;
  /** The identity of the module that declares it. */
  module: string;
  /**
   * Where the instance stood in the output before the reload, for a person to read: the
   * component instances that enclose it, outermost first, each with the keys of the keyed rows
   * it stands in and its position among its like, as `Page#0/TodoList["a"]#0`.
   */
  path: string;
}

/** What a reload did to the state of the component instances that held state. */
export interface NxReloadReport {
  /** Whether the reload was asked to reset all: every instance started over, and the lists are empty. */
  all: boolean;
  /**
   * The instances that started over because their state declaration changed, or a value of
   * their state no longer fits the new program.
   */
  changed: readonly NxReloadEntry[];
  /** The instances that started over because an instance above them did. */
  below: readonly NxReloadEntry[];
  /** The instances of the old output the new one has no place for. */
  unmatched: readonly NxReloadEntry[];
}

/** What `NxSession.reload` answers with. */
export interface NxSessionReloaded {
  /** The reset batch that builds the new program's output: apply it to an empty tree. */
  batch: Uint8Array;
  /** Which instances started over. Every other instance kept its state. */
  report: NxReloadReport;
}

/** An action a dispatch left for the host: no handler of the output took it. */
export interface NxSessionEffect {
  /** The component whose instance produced the action, or `null` for the root entrypoint. */
  component: string | null;
  /** The action as a canonical JSON value. */
  action: unknown;
}

/** Which item of a templated list to realize: see `NxSession.realizeItem`. */
export interface NxRealizeItemOptions {
  /** The list element's node id in the value stream. */
  node: number;
  /** The element's field that holds the template function. */
  template: string;
  /** The element's field that holds the items. */
  items: string;
  /** The item's position in the items field. */
  index: number;
  /** The parameter of the template's function type that takes the item. */
  item: string;
  /** The parameter that takes the item's index, when the host passes one. */
  indexParam?: string;
}

/** A realized item a flush emptied because its content failed. */
export interface NxSessionItemFailure {
  /** The realized item's id. */
  item: number;
  /** Why its content failed. */
  diagnostics: readonly NxDiagnostic[];
}

/** What a dispatch answers with. */
export interface NxSessionDispatched {
  /** The effects, in the order they were produced. */
  effects: readonly NxSessionEffect[];
  /** The handler tokens the session does not hold, which ran nothing. */
  stale: readonly number[];
}
