/**
 * The contract between an editor and the NX language service.
 *
 * Every query carries the documents it is asked against, so a service that implements this
 * contract keeps no state between queries. Positions count UTF-16 code units, the encoding every
 * browser editor and the Language Server Protocol default to. The answer shapes are exactly what
 * the NX language service serializes, with camelCase property names, so an in-process, worker or
 * HTTP implementation of {@link NxLanguageService} can hand results through without translation.
 */

// ---------------------------------------------------------------------------------------------
// Documents and positions
// ---------------------------------------------------------------------------------------------

/** One document in the set a query is asked against. */
export interface LanguageDocument {
  /**
   * The logical URI the document is addressed by, such as `nx://tenant/form.nx` or a `file:` URI.
   * Two documents in one query never share a URI.
   */
  uri: string;
  /** The document's complete source text as the editor holds it, unsaved edits included. */
  source: string;
  /**
   * The editor's version of this text. Echoed back in the answer so the client can discard an
   * answer that arrives after a newer version was sent.
   */
  version?: number;
  /**
   * The workspace identity the NX module resolves imports by, such as `tenant/form.nx`. Derived
   * from the URI when omitted.
   */
  identity?: string;
}

/** A zero-based position: a line, and an offset within it counted in UTF-16 code units. */
export interface TextPosition {
  line: number;
  /** Offset within the line in UTF-16 code units, the way `String.prototype.length` counts. */
  character: number;
}

/**
 * A range in a document, in editor positions and in UTF-8 byte offsets.
 *
 * The byte offsets index the document's UTF-8 text and are what the language service measured;
 * the positions are the same span in the editor's units.
 */
export interface EditorRange {
  start: TextPosition;
  end: TextPosition;
  startByte: number;
  endByte: number;
}

// ---------------------------------------------------------------------------------------------
// Queries
// ---------------------------------------------------------------------------------------------

/** What every query carries: the documents to analyze and which one the query is about. */
export interface LanguageQuery {
  /** The complete document set the answer is computed from. */
  documents: LanguageDocument[];
  /** The URI of the document the query is about; one of `documents`. */
  uri: string;
}

/** Hover at a position. */
export interface HoverRequest extends LanguageQuery {
  position: TextPosition;
}

/** Completions at a position. */
export interface CompletionsRequest extends LanguageQuery {
  position: TextPosition;
}

/** Diagnostics for the document set. */
export type DiagnosticsRequest = LanguageQuery;

/** Top-level symbols of one document. */
export type DocumentSymbolsRequest = LanguageQuery;

/**
 * Every piece of one document as a typed node, with the declarations the nodes refer to.
 *
 * Unstable: the answer's shape may change until a later release commits to it.
 */
export interface SourceTreeRequest extends LanguageQuery {
  /**
   * Resolve the visualizer declarations that apply to the document's program, and attach each
   * declaration's resolved visualizer to its entry in the answer's declaration table. Absent, the
   * answer carries no visualizers.
   */
  visualizers?: SourceTreeVisualizersOption;
  /**
   * List the named values the document can reach that fit a property or `let` of the answer, in
   * `suggestions`, and give each such property and `let` its `suggestionKey`. Absent or false, the
   * answer carries neither.
   */
  suggestions?: boolean;
}

/** Which visualizer declarations a source-tree request resolves. */
export interface SourceTreeVisualizersOption {
  /** Also list loaded visualizer targets not directly referenced by the document. */
  includeUnreferencedDeclarations?: boolean;
  /**
   * Further visualizer modules the host supplies, by module identity, applied after the program's
   * own visualizer declarations in the order named.
   */
  modules?: string[];
}

/**
 * A source edit: the text edits that make one change a reader asks for at one node of a
 * document's source tree.
 *
 * Unstable: the request's and the answer's shapes may change until a later release commits to
 * them.
 */
export interface SourceEditRequest extends LanguageQuery {
  /** The key of the node to edit, as the document's source tree gives it. */
  key: string;
  /** The change. */
  edit: SourceEdit;
}

/** One change a reader asks for, aimed at one node. */
export type SourceEdit =
  /** Set a literal or a bare union case that is a whole value. */
  | { kind: "setValue"; value: SourceEditValue }
  /** Set a run of text content written on one line. */
  | { kind: "setText"; text: string }
  /**
   * Remove an attribute: Reset for a property with a default, Clear for an optional one. Or remove
   * an element that is an item of a list, with the comments directly above it.
   */
  | { kind: "remove" }
  /** Add a property an element does not write, as an attribute in the element's layout. */
  | { kind: "addProperty"; name: string; value: SourceEditValue }
  /**
   * Move an element that is an item of a list to another position in that list. `to` is the
   * position it takes once moved, counted as the list's keys count its items.
   */
  | { kind: "move"; to: number };

/** A value to write, by kind; the service decides its spelling. */
export type SourceEditValue =
  /** A string, its content unescaped. */
  | { kind: "string"; value: string }
  /** A typed hexadecimal color literal, including its hash. */
  | { kind: "color"; text: string }
  /** A number as the reader typed it, written as given when it is an NX numeric literal. */
  | { kind: "number"; text: string }
  | { kind: "boolean"; value: boolean }
  /** A union case, by name. */
  | { kind: "case"; name: string }
  /**
   * A name, such as `env.space.md` or `standardPalette.blue600`: written in braces at an attribute
   * or a `let`, where a bare name would read as a case, and bare inside braces or as a sequence item.
   */
  | { kind: "name"; name: string };

/** The queries this protocol defines. */
export const LANGUAGE_QUERIES = [
  "hover",
  "completions",
  "diagnostics",
  "documentSymbols",
  "sourceTree",
  "sourceEdit",
] as const;

/** A query name this protocol defines. */
export type LanguageQueryName = (typeof LANGUAGE_QUERIES)[number];

/**
 * Query names reserved for features the protocol does not define yet.
 *
 * An implementation that receives one answers with an {@link UnsupportedQueryError} rather than a
 * transport failure, so a client can tell "not yet" from "broken".
 */
export const RESERVED_LANGUAGE_QUERIES = [
  "definition",
  "references",
  "rename",
  "signatureHelp",
  "inlayHints",
  "semanticTokens",
] as const;

/** A reserved query name. */
export type ReservedLanguageQueryName = (typeof RESERVED_LANGUAGE_QUERIES)[number];

/** The request shape of each defined query. */
export interface LanguageQueryRequests {
  hover: HoverRequest;
  completions: CompletionsRequest;
  diagnostics: DiagnosticsRequest;
  documentSymbols: DocumentSymbolsRequest;
  sourceTree: SourceTreeRequest;
  sourceEdit: SourceEditRequest;
}

/** The answer shape of each defined query. */
export interface LanguageQueryAnswers {
  hover: Hover | null;
  completions: CompletionList;
  diagnostics: DiagnosticReport;
  documentSymbols: DocumentSymbol[];
  sourceTree: SourceTree;
  sourceEdit: SourceEditAnswer;
}

/** Returns whether `name` is a query this protocol defines. */
export function isLanguageQueryName(name: string): name is LanguageQueryName {
  return (LANGUAGE_QUERIES as readonly string[]).includes(name);
}

/** Returns whether `name` is reserved for a future query. */
export function isReservedLanguageQueryName(name: string): name is ReservedLanguageQueryName {
  return (RESERVED_LANGUAGE_QUERIES as readonly string[]).includes(name);
}

// ---------------------------------------------------------------------------------------------
// Answers
// ---------------------------------------------------------------------------------------------

/** Hover content for a position. The answer to a hover query is this or `null`. */
export interface Hover {
  uri: string;
  identity: string;
  version: number | null;
  /** The range the content applies to. */
  range: EditorRange;
  /** Markdown, with NX fragments in ```nx fences. */
  contents: string;
}

/** One replacement in a document's text. */
export interface TextEdit {
  /** The range replaced, in the document as the request carried it. The ranges of one answer never overlap. */
  range: EditorRange;
  /** What replaces it. */
  newText: string;
}

/**
 * Why a source edit was not made: the document's tree holds no node with the key, the node is not
 * a target the edit takes, or the value cannot be spelled.
 */
export type SourceEditRefusal = "unknownNode" | "notEditable" | "invalidValue";

/**
 * The answer to a source edit query: the text edits that make the change, or none and why. Every
 * range is in the document as sent and no two overlap, so a host applies them together, as one
 * change. An edit that changes nothing answers no edits and no refusal.
 */
export interface SourceEditAnswer {
  edits: TextEdit[];
  refused?: SourceEditRefusal;
}

/** The kinds of completion item the language service produces. */
export type CompletionItemKind =
  | "Keyword"
  | "Type"
  | "Declaration"
  | "Component"
  | "Property"
  | "Member";

/** One completion candidate. */
export interface CompletionItem {
  label: string;
  kind: CompletionItemKind;
  detail: string | null;
  /**
   * The documentation of what the item names, as markdown rendered the way hover renders it.
   * Absent when it has none.
   */
  documentation?: string;
}

/** The answer to a completions query. */
export interface CompletionList {
  uri: string;
  identity: string;
  version: number | null;
  items: CompletionItem[];
}

/** Diagnostic severity. */
export type DiagnosticSeverity = "Error" | "Warning" | "Info" | "Hint";

/** A location a diagnostic refers to in some document of the set. */
export interface RelatedLocation {
  uri: string;
  identity: string;
  range: EditorRange;
  message: string | null;
}

/** One diagnostic positioned in a document. */
export interface EditorDiagnostic {
  range: EditorRange;
  severity: DiagnosticSeverity;
  code: string | null;
  message: string;
  related: RelatedLocation[];
}

/** The diagnostics of one document in the set. */
export interface DocumentDiagnostics {
  uri: string;
  identity: string;
  version: number | null;
  diagnostics: EditorDiagnostic[];
}

/** A label of a diagnostic that names a module identity rather than a document range. */
export interface WorkspaceDiagnosticLabel {
  identity: string;
  message: string | null;
}

/** A diagnostic not attributable to a document in the set. */
export interface WorkspaceDiagnostic {
  severity: DiagnosticSeverity;
  code: string | null;
  message: string;
  labels: WorkspaceDiagnosticLabel[];
}

/**
 * The answer to a diagnostics query: the diagnostics of every document in the set, and separately
 * those that belong to no document.
 */
export interface DiagnosticReport {
  documents: DocumentDiagnostics[];
  workspace: WorkspaceDiagnostic[];
}

/** The kinds of top-level symbol the language service reports. */
export type DocumentSymbolKind =
  | "Function"
  | "Value"
  | "TypeAlias"
  | "Record"
  | "Action"
  | "Union"
  | "Component"
  | "Element";

/** One top-level symbol of a document. */
export interface DocumentSymbol {
  name: string;
  kind: DocumentSymbolKind;
  /** The whole declaration. */
  range: EditorRange;
  /** The declared name. */
  selectionRange: EditorRange;
}

/**
 * What a source node is: a construct a reader recognizes rather than a grammar production.
 *
 * `keyClause` is a record's key clause, keyed `$key`, with a `reference` to each field it names,
 * keyed `$key[0]`, `$key[1]`; `spread` is a `...look` in a property list, keyed `$spread[0]`, with
 * its operand as its child and the properties it sets in `sets`, `maySet` and `overridden`; `binding` is a name a `for` binds, and a loop's written key is its
 * child in the slot `$key`; `matchArm` is an arm of an `is` expression or of a condition list;
 * `provide` is a `provide` block, its `env.` overrides as attributes; `units` is the `units` clause
 * of a type alias or a union case, keyed `$units`; `unparsed` is a region the parser could not read.
 */
export type SourceRole =
  | "import"
  | "declaration"
  | "parameter"
  | "stateField"
  | "field"
  | "unionCase"
  | "emit"
  | "keyClause"
  | "units"
  | "typeReference"
  | "element"
  | "attribute"
  | "spread"
  | "text"
  | "embed"
  | "literal"
  | "empty"
  | "case"
  | "reference"
  | "member"
  | "operator"
  | "call"
  | "sequence"
  | "condition"
  | "match"
  | "matchArm"
  | "loop"
  | "binding"
  | "provide"
  | "comment"
  | "docComment"
  | "unparsed";

/** A variation of a construct that matters to a renderer and not to its role. */
export type SourceFlag =
  | "braced"
  | "parenthesized"
  | "positional"
  | "content"
  | "handler"
  | "stateUpdate"
  | "inherited"
  | "optional"
  | "raw"
  | "abstract"
  | "external"
  | "implicit"
  | "export"
  | "private"
  | "visualizer";

/**
 * One piece of the source. Every token of the document belongs to exactly one node, the smallest
 * whose range holds it.
 */
export interface SourceNode {
  role: SourceRole;
  /** The range the construct covers, children included. */
  range: EditorRange;
  /** The index of the enclosing node in `nodes`; absent for a top-level node. */
  parent?: number;
  /**
   * The node's path within the document, such as `roleQuestion.value.choices[2].label`: stable
   * under edits elsewhere, and unique within the tree. Compare keys for equality; do not split
   * them, since a segment written from the source, such as an arm's pattern, may hold a dot. The
   * tree's structure is in `parent`.
   */
  key: string;
  /** The name the construct declares or names: a declaration's, an attribute's, a tag, a case. */
  name?: string;
  /** What the construct says as written: a literal, an operator's token, a type, a text run, a comment. */
  value?: string;
  /** The suffix of a number written with one, `px` in `16px`; `value` holds the literal whole. */
  suffix?: string;
  /**
   * What one of the suffix is worth in the type it is written at, `1000` for the `s` of a type with
   * `units { ms  s=1000 }`, or at a union, in the field of the case the suffix selects. Absent when
   * the suffix means nothing there.
   */
  factor?: number;
  /**
   * The implicit case a literal is read as, `Length.px` for `120` where a `Length` is expected. Its
   * suffix is read at the case's field, so `declaration` may name another union, that of the field.
   */
  implicitCase?: SourceImplicitCase;
  /**
   * The number type with units that is expected of an attribute's value, or of the items of its list,
   * where no declaration that the tree refers to lists the property: at `env.radius.md`, in an
   * `env.Update` and in the braces of a `with`.
   */
  place?: SourcePlace;
  /** A statically known canonical color, formatted for a host swatch. */
  color?: string;
  /** Validation failure for a statically recognized color constructor. */
  colorError?: string;
  /** Whether `color` is outside sRGB, so an sRGB screen shows it differently than written. */
  colorOutsideSrgb?: boolean;
  /** The text type of a typed body, as `markdown` in `<Note:markdown>`. */
  textType?: string;
  /** The construct's type spelled in NX, wherever the type checker gave it one. */
  type?: string;
  /** The index in `declarations` of what the construct refers to; for a declaration, its own entry. */
  declaration?: number;
  /** The properties a spread always sets, in the order of its operand's fields. */
  sets?: string[];
  /**
   * The properties a spread sets for some values of its operand: those an update record holds, or all
   * of them when the operand may be empty.
   */
  maySet?: string[];
  /** The properties a spread would always set, had a later entry of the element not set them. */
  overridden?: string[];
  flags?: SourceFlag[];
}

/** The kinds of declaration a source tree's declaration table describes. */
export type SourceDeclarationKind =
  | "record"
  | "action"
  | "union"
  | "alias"
  | "component"
  | "function"
  | "value";

/** One unit a type or a union case declares: a suffix a number may take there. */
export interface SourceUnit {
  /** The suffix, such as `px` or `%`. */
  name: string;
  /** What one of it is worth: `1000` for `s=1000`, and `1` where none is written. */
  factor: number;
}

/** One property of a declaration, or one field of a union case or of a component's state. */
export interface SourceProperty {
  name: string;
  /** The declared type spelled in NX. */
  type: string;
  /** The source text of the default, when the property has one. */
  default?: string;
  /** The doc comment, rendered as hover renders it. */
  doc?: string;
  /** `optional`, `content` and `inherited`, where they apply. */
  flags?: SourceFlag[];
  /**
   * The bounds of the property's constraint, or of its items' for a sequence or an optional value,
   * when its type is constrained directly or through aliases.
   */
  bounds?: SourceBounds;
  /**
   * The units of the property's type, or of its items', declared directly or through aliases.
   */
  units?: SourceUnit[];
  /** Present and `true` only where those units are optional, so that a plain number may be written. */
  unitsOptional?: true;
  /**
   * The key of the suggestions that fit the property; present only when the request asked for
   * `suggestions` and the property's type has one.
   */
  suggestionKey?: string;
  /** Which value sets the property where its record or union case is written by position, from 0. */
  position?: number;
}

/**
 * The bounds a value constraint puts on a number. An end is absent when it is open, and an
 * integer's exclusive end arrives as the inclusive one next to it.
 */
export interface SourceBounds {
  /** The low end. */
  min?: number;
  /** The high end. */
  max?: number;
  /** Present, and `true`, when the value must be greater than `min`. */
  minExclusive?: boolean;
  /** Present, and `true`, when the value must be less than `max`. */
  maxExclusive?: boolean;
}

/** One case of a union. */
export interface SourceCase {
  name: string;
  doc?: string;
  properties?: SourceProperty[];
  /** The units whose numbers select the case, each worth its factor in the case's number field. */
  units?: SourceUnit[];
  /**
   * For the union's implicit case, the field a plain value fills, which may be inherited. The
   * suffixes its type takes are read at the union too, unless one of the cases lists them.
   */
  implicit?: SourceProperty;
  /** Present, and `true`, for a case declared with `( )`, which `rotate(45)` constructs by position. */
  positional?: true;
}

/** The number type with units that a value is expected to have. */
export interface SourcePlace {
  /** The type spelled in NX. */
  type: string;
  /** The bounds of the type's constraint, when it has one. */
  bounds?: SourceBounds;
  units: SourceUnit[];
  /** Present and `true` only where those units are optional, so that a plain number may be written. */
  unitsOptional?: true;
}

/** The implicit case a plain value is read as. */
export interface SourceImplicitCase {
  /** The case's name. */
  name: string;
  /** The index in `declarations` of the case's union. */
  declaration?: number;
}

/** One declaration a source node refers to, from this module or any other. */
export interface SourceDeclaration {
  /** The identity of the declaring module. */
  module: string;
  name: string;
  kind: SourceDeclarationKind;
  /** The whole declaration, when the queried document declares it. */
  range?: EditorRange;
  /** The doc comment, rendered as hover renders it. */
  doc?: string;
  /** Properties in declaration order, inherited ones first. */
  properties?: SourceProperty[];
  /** A component's state fields. */
  state?: SourceProperty[];
  /** Present, and `true`, for a record or an action declared with `( )`, as `Point(1, 2)` constructs. */
  positional?: true;
  /** The indices in `declarations` of the declaration's bases, nearest first. */
  bases?: number[];
  /** A union's cases. */
  cases?: SourceCase[];
  /** The type an alias names, or a value's type, spelled in NX. */
  type?: string;
  /** The range of a value declaration's value, when the queried document declares it. */
  valueRange?: EditorRange;
  /** The bounds of an alias's or a value's constraint, when its type is constrained. */
  bounds?: SourceBounds;
  /** The units of an alias or of a value's type, declared directly or through aliases. */
  units?: SourceUnit[];
  /** Present and `true` only where those units are optional, so that a plain number may be written. */
  unitsOptional?: true;
  /**
   * How a viewer presents the declaration, resolved from every visualizer declaration that applies
   * to it; present only when the request asked for `visualizers`.
   */
  visualizer?: SourceVisualizer;
  /**
   * For a parameterless `let` the queried document declares, the key of the suggestions that fit
   * its value; present only when the request asked for `suggestions`.
   */
  suggestionKey?: string;
}

/**
 * A declaration's resolved visualizer. A record, an action, a component or an element function has
 * its title, id and icon, and every property once, those its visualizer names first; an
 * alias of a primitive type its format.
 */
export interface SourceVisualizer {
  /** The property whose value is the element's title. */
  title?: string;
  /** The property whose value identifies the element. */
  id?: string;
  /** Where the element's id reads: right after its name, or last on its line. */
  idPosition?: "start" | "end";
  /** The name of the Lucide icon that marks the element where it starts. */
  icon?: string;
  /**
   * The name the element's kind reads by, set by a visualizer declaration of that kind itself; a
   * kind does not inherit its base's. Absent, a viewer writes the kind's name in words.
   */
  label?: string;
  /**
   * Whether an element value reads its set properties on its field's line: `true` whenever each
   * property is one simple value on a line, `false` never. Absent, a viewer decides by the value's
   * size.
   */
  inline?: boolean;
  /**
   * Whether an element starts collapsed to its line: `true` for an item of a list read one at a
   * time, which opens while it is selected. Absent, an element starts open.
   */
  collapsed?: boolean;
  /** Requested rendered presentation; the host decides whether its implementation is available. */
  preview?: { renderer: string };
  /** Every property, those the visualizer names first. */
  properties?: SourcePropertyVisualizer[];
  /** How an alias's string values are shown. */
  format?: SourceValueFormat;
  /** How an alias's values are edited: its resolved editor hints that fit its type. */
  editor?: SourceEditorHints;
  /** The cases of a union a `CaseVisualizer` gives a description, in the union's case order. */
  cases?: SourceCaseVisualizer[];
}

/** How one case of a union reads. */
export interface SourceCaseVisualizer {
  /** The case's name. */
  name: string;
  /** A few words that say what the case means where its name does not, such as `"round mark"`. */
  description: string;
}

/**
 * The editor hints that apply to a value, each present only when set. A hint changes how a viewer
 * edits the value, never what the value is.
 */
export interface SourceEditorHints {
  /** The editor asked for. */
  kind?: SourceValueEditor;
  /** The smallest number the editor offers. */
  min?: number;
  /** The largest number the editor offers. */
  max?: number;
  /** How far one step moves a number. */
  step?: number;
  /** Present, and `true`, when a string's field takes line breaks. */
  multiline?: boolean;
  /** Text shown in an empty field, never written. */
  placeholder?: string;
  /**
   * The values offered to pick, in order: suggestions, never restrictions. Each value is a number
   * for a number property and a string for a string property.
   */
  choices?: SourceChoice[];
}

/** A value a viewer offers to pick. Picking it writes the value, never the label. */
export interface SourceChoice {
  /** The value, typed as a `setValue` edit carries it. */
  value: SourceEditValue;
  /** The name the choice reads by, such as `"lg"`. */
  label?: string;
}

/** The editor a hint asks for: a number field, or a list of a union's cases. */
export type SourceValueEditor = "field" | "dropdown";

/** How a string value is shown. A format changes how the value looks, never what it is. */
export type SourceValueFormat = "id" | "color";

/** How one property of a declaration reads. */
export interface SourcePropertyVisualizer {
  name: string;
  /** The name a viewer shows for the property. Without it, a viewer derives one from `name`. */
  label?: string;
  /**
   * How the property's string value is shown: from its property visualizer, or else from the
   * visualizer of the alias its type names.
   */
  format?: SourceValueFormat;
  /**
   * How the property's value is edited: its resolved editor hints that fit its type, each from its
   * property visualizer, or else from the visualizer of the alias its type names.
   */
  editor?: SourceEditorHints;
}

/**
 * The answer to a source tree query: the document's nodes in order of start offset, each parent
 * before its children, and the declarations they refer to.
 *
 * Unstable: the shape may change until a later release commits to it.
 */
export interface SourceTree {
  uri: string;
  identity: string;
  version: number | null;
  nodes: SourceNode[];
  declarations: SourceDeclaration[];
  /** The host visualizer modules the request named that the analyzed documents do not include. */
  missingVisualizerModules?: string[];
  /**
   * The named values the document can reach that fit a `suggestionKey` of the answer, in group
   * order; present only when the request asked for `suggestions`.
   */
  suggestions?: SourceSuggestion[];
}

/** One named value a document can reach, with the key of the properties it fits. */
export interface SourceSuggestion {
  /** The value as the document would write it: `env.space.md`, `d.standardPalette.blue600`. */
  name: string;
  /** The suggestion key of the properties it fits. */
  key: string;
  /**
   * Present, and `true`, when it fits as a plain value: `key` is a union's, which reads it as its
   * implicit case.
   */
  implicit?: boolean;
  /** Where it comes from. */
  group: SourceSuggestionGroup;
  /**
   * For a parameter or state field, the index in `declarations` of the top-level declaration whose
   * body may use it.
   */
  scope?: number;
  /** Its type, spelled in NX. */
  type: string;
  /** The index in `declarations` of the declaration it starts from. */
  declaration: number;
  /** The doc comment of the field or declaration it names. */
  doc?: string;
  /** Its value at the defaults, when that is found without running the program. */
  preview?: SourcePreview;
  /** The indices in `declarations` of the top-level declarations inside which it is not offered. */
  self?: number[];
}

/** The group a suggestion belongs to: its kind, in listing order, and its label. */
export interface SourceSuggestionGroup {
  kind: "environment" | "declaration" | "document" | "peer" | "import";
  /** `Environment`, a declaration's name, `This file`, a file's path or an import's path. */
  label: string;
}

/** A value found without running the program. */
export interface SourcePreview {
  kind: "string" | "number" | "boolean" | "case" | "color";
  /**
   * A string's text, a number as written, `true` or `false`, a case's name, or a color's swatch
   * text, as a source node's `color` carries it.
   */
  value: string;
  /** Present, and `true`, for a color outside sRGB. */
  outsideSrgb?: boolean;
  /**
   * For a color inside sRGB, the hex literal that writes it: `#rrggbb`, with two more digits when
   * it is not opaque.
   */
  hex?: string;
  /**
   * For a color outside sRGB, the hex of its nearest sRGB color, mapped as `toGamut` maps it, for a
   * list to read beside its swatch. It is not the color, so nothing writes it.
   */
  nearestHex?: string;
  /** Present, and `true`, for a color outside Display P3 too. */
  outsideP3?: boolean;
}

// ---------------------------------------------------------------------------------------------
// Service interface
// ---------------------------------------------------------------------------------------------

/**
 * One method per defined query.
 *
 * Editor integrations depend on this interface alone. Cancelling `signal` before an answer arrives
 * rejects the promise with an abort error (see {@link isAbortError}) and the promise never resolves
 * afterwards.
 */
export interface NxLanguageService {
  hover(request: HoverRequest, signal?: AbortSignal): Promise<Hover | null>;
  completions(request: CompletionsRequest, signal?: AbortSignal): Promise<CompletionList>;
  diagnostics(request: DiagnosticsRequest, signal?: AbortSignal): Promise<DiagnosticReport>;
  documentSymbols(request: DocumentSymbolsRequest, signal?: AbortSignal): Promise<DocumentSymbol[]>;
  /** Unstable: the answer's shape may change until a later release commits to it. */
  sourceTree(request: SourceTreeRequest, signal?: AbortSignal): Promise<SourceTree>;
  /** Unstable: the request's and the answer's shapes may change until a later release commits to them. */
  sourceEdit(request: SourceEditRequest, signal?: AbortSignal): Promise<SourceEditAnswer>;
}

// ---------------------------------------------------------------------------------------------
// Errors
// ---------------------------------------------------------------------------------------------

/** The error codes an implementation answers with when it cannot answer a query. */
export type LanguageServiceErrorCode =
  | "unsupported-query"
  | "unknown-query"
  | "method-not-allowed"
  | "invalid-request"
  | "payload-too-large"
  | "internal-error";

/** The JSON body an HTTP implementation answers a failed query with. */
export interface LanguageServiceErrorBody {
  error: {
    code: LanguageServiceErrorCode;
    message: string;
    /** The query name, when the failure is about which query was asked. */
    query?: string;
  };
}

/** Returns whether `value` has the shape of {@link LanguageServiceErrorBody}. */
export function isLanguageServiceErrorBody(value: unknown): value is LanguageServiceErrorBody {
  if (typeof value !== "object" || value === null) {
    return false;
  }
  const error = (value as { error?: unknown }).error;
  return (
    typeof error === "object" &&
    error !== null &&
    typeof (error as { code?: unknown }).code === "string" &&
    typeof (error as { message?: unknown }).message === "string"
  );
}

/** A query the implementation recognizes but does not support: a reserved name, or a defined one it opted out of. */
export class UnsupportedQueryError extends Error {
  override readonly name = "UnsupportedQueryError";
  readonly query: string;

  constructor(query: string, message = `The language service does not support the '${query}' query.`) {
    super(message);
    this.query = query;
  }
}

/** A non-success HTTP answer, with the status and the start of the body for the log. */
export class LanguageServiceHttpError extends Error {
  override readonly name = "LanguageServiceHttpError";
  readonly status: number;
  readonly url: string;
  readonly bodyExcerpt: string;
  /** The error code from the JSON body, when the body was one. */
  readonly code: LanguageServiceErrorCode | undefined;

  constructor(options: { status: number; url: string; bodyExcerpt: string; code?: LanguageServiceErrorCode }) {
    super(
      `Language service request to ${options.url} failed with status ${options.status}` +
        (options.bodyExcerpt ? `: ${options.bodyExcerpt}` : ""),
    );
    this.status = options.status;
    this.url = options.url;
    this.bodyExcerpt = options.bodyExcerpt;
    this.code = options.code;
  }
}

/** A query that did not answer within the client's timeout. The underlying request was aborted. */
export class LanguageServiceTimeoutError extends Error {
  override readonly name = "LanguageServiceTimeoutError";
  readonly timeoutMs: number;
  readonly url: string;

  constructor(options: { timeoutMs: number; url: string }) {
    super(`Language service request to ${options.url} timed out after ${options.timeoutMs} ms.`);
    this.timeoutMs = options.timeoutMs;
    this.url = options.url;
  }
}

/**
 * Returns whether `error` is the rejection a cancelled signal produces.
 *
 * `fetch` rejects with a `DOMException` named `AbortError`; an in-process implementation may throw
 * `signal.reason`, which is the same when the caller used `AbortController.abort()` without a
 * reason.
 */
export function isAbortError(error: unknown): boolean {
  return (
    typeof error === "object" &&
    error !== null &&
    (error as { name?: unknown }).name === "AbortError"
  );
}
