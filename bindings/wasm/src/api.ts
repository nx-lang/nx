// Everything both entry points expose. Only `createNxHost` differs between them, because only the
// WASI provider differs.

export { abiVersion } from "./abi.js";
export {
  NxDisposedResourceError,
  NxEvaluationError,
  NxHostCrashedError,
  NxWasmError
} from "./errors.js";
export { createLanguageService, type NxLanguageServiceOptions } from "./language.js";
export { compileNxModule, type NxModuleSource } from "./module.js";
export type {
  NxHost,
  NxLanguageSnapshot,
  NxLibraryRegistry,
  NxProgramArtifact,
  NxProgramBuildContext,
  NxSession,
  SourceTreeOptions
} from "./host.js";
export type { SnapshotLanguageService, SnapshotLike } from "@nx-lang/language-core";
export type {
  NxDeclarationName,
  NxDeclarationRef,
  NxDiagnostic,
  NxDiagnosticLabel,
  NxFormatValueOptions,
  NxFunctionSchema,
  NxFunctionSchemaOptions,
  NxGeneratedNxIr,
  NxIrEmitOptions,
  NxBuildContextOptions,
  NxIrMetadata,
  NxJsonSchema,
  NxJsonSchemaValue,
  NxLanguageDocumentInput,
  NxLibraryInput,
  NxLibraryModuleInput,
  NxLanguageSnapshotOptions,
  NxParameterSchema,
  NxRealizeItemOptions,
  NxReloadEntry,
  NxReloadOptions,
  NxReloadReport,
  NxSchemaDirection,
  NxSessionDispatched,
  NxSessionEffect,
  NxSessionItemFailure,
  NxSessionLimits,
  NxSessionOptions,
  NxSessionReloaded,
  NxSeverity,
  NxSourceBuildOptions,
  NxTextSpan,
  NxTypeSchema,
  NxTypeSchemaOptions,
  NxValueNode,
  NxValueRole,
  NxValueText,
  NxWorkspaceBuildOptions,
  NxWorkspaceModuleInput,
  NxWorkspaceValidateOptions
} from "./types.js";
export type {
  CompletionItem,
  CompletionItemKind,
  CompletionList,
  DiagnosticReport,
  DiagnosticSeverity,
  DocumentDiagnostics,
  DocumentSymbol,
  DocumentSymbolKind,
  EditorDiagnostic,
  EditorRange,
  Hover,
  RelatedLocation,
  SourceBounds,
  SourceCase,
  SourceChoice,
  SourceDeclaration,
  SourceDeclarationKind,
  SourceEdit,
  SourceEditAnswer,
  SourceEditRefusal,
  SourceEditValue,
  SourceEditorHints,
  SourceFlag,
  SourceNode,
  SourceProperty,
  SourceRole,
  SourceTree,
  SourceUnit,
  TextEdit,
  TextPosition,
  WorkspaceDiagnostic,
  WorkspaceDiagnosticLabel
} from "@nx-lang/language-protocol";

export type * from "./graphics.js";
