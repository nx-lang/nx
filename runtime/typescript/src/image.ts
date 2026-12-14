/**
 * The image reader: validates an NX IR image's sections, offsets and indices, reads its tables in
 * place and prepares a module from it.
 */

import { nxStandardColorArities, nxStandardColorNames } from "./color.js";
import { nxStandardMathArities, nxStandardMathNames } from "./math.js";
import { type TemplatesSection, readTemplatesSection, validateTemplates } from "./templates.js";
import { NxIrLimit } from "./limits.js";
import { NominalShapeSkeleton } from "./link.js";
import { EvalContext } from "./evaluate.js";

export const NX_IR_SCHEMA_VERSION = 6;
export const NX_IR_RUNTIME_ABI = "nx-ir-runtime-v2";

export const NX_IR_REQUIRED_FEATURE_CONDITIONAL_PROPERTIES_V1 = "conditional-properties-v1";
export const NX_IR_REQUIRED_FEATURE_STANDARD_MATH_V1 = "standard-math-v1";

export const NX_IR_REQUIRED_FEATURE_UPDATE_RECORDS_V1 = "update-records-v1";
export const NX_IR_REQUIRED_FEATURE_PROPERTY_UNIONS_V1 = "property-unions-v1";
export const NX_IR_REQUIRED_FEATURE_UPDATE_INTRINSICS_V1 = "update-intrinsics-v1";
export const NX_IR_REQUIRED_FEATURE_ACTION_HANDLERS_V1 = "action-handlers-v1";
/** Function types, function references as values, and calls of function-typed values by name. */
export const NX_IR_REQUIRED_FEATURE_FUNCTION_VALUES_V1 = "function-values-v1";
/** The function reference type, `<function ... />: R`: the `anyFunction` type kind. */
export const NX_IR_REQUIRED_FEATURE_FUNCTION_REFERENCE_TYPE_V1 = "function-reference-type-v1";
/** Iteration over a range: the `forRange` node. Building a range needs no feature. */
export const NX_IR_REQUIRED_FEATURE_RANGES_V1 = "ranges-v1";
/**
 * A loop's key: the trailing node of a `for` or `forRange`. This runtime validates the key and walks
 * it as a child, and evaluates a loop only for its value, which the key does not change.
 */
export const NX_IR_REQUIRED_FEATURE_KEYS_V1 = "keys-v1";
/**
 * The presence operators — `exists`, `optionalMember` and `coalesce` nodes — and the `{}` match
 * pattern. A `seq` type alone needs no feature: it is a type kind, not a node.
 */
export const NX_IR_REQUIRED_FEATURE_OCCURRENCE_V1 = "occurrence-v1";
/**
 * Value constraints: the `constrained` type kind, the `check` node and the `interval` pattern.
 */
export const NX_IR_REQUIRED_FEATURE_CONSTRAINTS_V1 = "constraints-v1";
/**
 * Environment values: the `environment` and `provides` declaration kinds and the `envRead`,
 * `envProvide` and `envUpdate` nodes.
 */
export const NX_IR_REQUIRED_FEATURE_ENVIRONMENT_V1 = "environment-v1";
/**
 * Environment formulas: an override flagged as a formula, a bundle override in an `envProvide`,
 * and an `envUpdate` with a base.
 */
export const NX_IR_REQUIRED_FEATURE_ENVIRONMENT_V2 = "environment-v2";
/**
 * Action handlers that read the environment: a handler node with the environment flag, which
 * captures the overrides of the provides around it.
 */
export const NX_IR_REQUIRED_FEATURE_ENVIRONMENT_V3 = "environment-v3";
/**
 * Markup formulas: the `envContent` node, markup captured where it is written and run where its
 * value is placed.
 */
export const NX_IR_REQUIRED_FEATURE_ENVIRONMENT_V4 = "environment-v4";
/**
 * A record declaration's key fields: a trailing list of field indexes, the type's key clause. This
 * runtime validates the list and keys nothing by it.
 */
export const NX_IR_REQUIRED_FEATURE_RECORD_KEYS_V1 = "record-keys-v1";
/**
 * Template marks: a value or items hole's `extra` cell may set the *scalar* and *alias* marks of
 * `ir-templates`. This runtime checks them and gives them no effect.
 */
export const NX_IR_REQUIRED_FEATURE_TEMPLATE_MARKS_V1 = "template-marks-v1";
/** The cell of a `for` or `forRange` entry that holds its key, when it has one. */
const FOR_KEY_CELL = 7;
/** The bit a flagged list's count cell sets when each element is followed by a flag cell. */
export const NX_IR_FLAGGED = 0x8000_0000;

const knownFeatures = new Set([
  "standard-color-v2",
  NX_IR_REQUIRED_FEATURE_CONDITIONAL_PROPERTIES_V1,
  NX_IR_REQUIRED_FEATURE_STANDARD_MATH_V1,
  NX_IR_REQUIRED_FEATURE_UPDATE_RECORDS_V1,
  NX_IR_REQUIRED_FEATURE_PROPERTY_UNIONS_V1,
  NX_IR_REQUIRED_FEATURE_UPDATE_INTRINSICS_V1,
  NX_IR_REQUIRED_FEATURE_ACTION_HANDLERS_V1,
  NX_IR_REQUIRED_FEATURE_FUNCTION_VALUES_V1,
  NX_IR_REQUIRED_FEATURE_FUNCTION_REFERENCE_TYPE_V1,
  NX_IR_REQUIRED_FEATURE_RANGES_V1,
  NX_IR_REQUIRED_FEATURE_KEYS_V1,
  NX_IR_REQUIRED_FEATURE_OCCURRENCE_V1,
  NX_IR_REQUIRED_FEATURE_CONSTRAINTS_V1,
  NX_IR_REQUIRED_FEATURE_RECORD_KEYS_V1,
  NX_IR_REQUIRED_FEATURE_ENVIRONMENT_V1,
  NX_IR_REQUIRED_FEATURE_ENVIRONMENT_V2,
  NX_IR_REQUIRED_FEATURE_ENVIRONMENT_V3,
  NX_IR_REQUIRED_FEATURE_ENVIRONMENT_V4,
  NX_IR_REQUIRED_FEATURE_TEMPLATE_MARKS_V1,
]);

// ------------------------------------------------------------------------------------------------
// The image as the compiler writes it
// ------------------------------------------------------------------------------------------------

/** The cell value that spells an absent optional operand. */
export const NX_IR_NONE = 0xffffffff;

/** `NXIR`, read as a little-endian 32-bit integer. */
const magic = 0x5249584e;
const headerLength = 16;
const directoryEntryLength = 12;
const sectionKinds = {
  strings: 0,
  module: 1,
  types: 2,
  constants: 3,
  nodes: 4,
  declarations: 5,
  debug: 6,
  /** The templates section (`ir-templates`), which describes the node table's constructions. */
  templates: 7,
} as const;

/** The tables whose entries are cells. */
export type NxIrTable = "types" | "constants" | "nodes" | "declarations";
const tableSections: Record<NxIrTable, number> = {
  types: sectionKinds.types,
  constants: sectionKinds.constants,
  nodes: sectionKinds.nodes,
  declarations: sectionKinds.declarations,
};

export interface NxIrModuleEntry {
  readonly identity: string;
  readonly version: string;
  readonly fingerprint: string;
}

export interface CellTable {
  readonly count: number;
  /** `count + 1` cells. */
  readonly offsets: Uint32Array;
  readonly pool: Uint32Array;
}

const decoder = new TextDecoder();

/**
 * An opened image. The tables are typed-array views over the bytes the host handed in; a string is
 * decoded the first time it is named and remembered.
 *
 * <para>`open` establishes that every section, offset array and string range lies inside the image
 * and that the string blob is UTF-8. The table entries are checked against their layouts by the
 * reader that prepares the module; after that, every index an entry holds is in range.</para>
 */
export class NxIrImage {
  readonly schemaVersion: number;
  readonly runtimeAbi: string;
  readonly requiredFeatures: readonly string[];
  /** Slot `0` is the image's own module. */
  readonly modules: readonly NxIrModuleEntry[];
  readonly functionEntrypoints: Uint32Array;
  readonly componentEntrypoints: Uint32Array;
  readonly #stringOffsets: Uint32Array;
  readonly #stringBytes: Uint8Array;
  readonly #strings: (string | undefined)[];
  readonly #tables: Record<NxIrTable, CellTable>;
  /** The views {@link entry} made, by table and index. */
  readonly #views: Partial<Record<NxIrTable, (Uint32Array | undefined)[]>> = {};
  readonly #declarationSpans: Uint32Array | undefined;
  readonly #nodeSpans: Uint32Array | undefined;
  readonly #sourceBytes: Uint8Array | undefined;
  readonly #templates: TemplatesSection | undefined;
  #source: string | undefined;

  private constructor(
    schemaVersion: number,
    strings: { offsets: Uint32Array; bytes: Uint8Array },
    module: {
      runtimeAbi: string;
      requiredFeatures: readonly string[];
      modules: readonly NxIrModuleEntry[];
      functionEntrypoints: Uint32Array;
      componentEntrypoints: Uint32Array;
    },
    tables: Record<NxIrTable, CellTable>,
    debug: { declarationSpans: Uint32Array; nodeSpans: Uint32Array; sourceBytes: Uint8Array } | undefined,
    templates: TemplatesSection | undefined,
  ) {
    this.schemaVersion = schemaVersion;
    this.#stringOffsets = strings.offsets;
    this.#stringBytes = strings.bytes;
    this.#strings = new Array<string | undefined>(strings.offsets.length - 1);
    this.runtimeAbi = module.runtimeAbi;
    this.requiredFeatures = module.requiredFeatures;
    this.modules = module.modules;
    this.functionEntrypoints = module.functionEntrypoints;
    this.componentEntrypoints = module.componentEntrypoints;
    this.#tables = tables;
    this.#declarationSpans = debug?.declarationSpans;
    this.#nodeSpans = debug?.nodeSpans;
    this.#sourceBytes = debug?.sourceBytes;
    this.#templates = templates;
  }

  /**
   * Opens an image, reporting what is wrong with it as diagnostics. A view whose byte offset is
   * not a multiple of four is copied first, since the tables are read as 32-bit cells.
   */
  static open(input: Uint8Array | ArrayBuffer, diagnostics: NxIrDiagnostic[]): NxIrImage | undefined {
    const bytes = alignedBytes(input);
    const fail = (message: string): undefined => {
      diagnostics.push(diagnostic("nx-ir-malformed", `NX IR image is malformed: ${message}.`));
      return undefined;
    };
    if (bytes.byteLength < headerLength) {
      if (bytes.byteLength < 4 || cellAt(bytes, 0) !== magic) {
        diagnostics.push(diagnostic("nx-ir-format", "The input is not an NX IR image."));
        return undefined;
      }
      return fail("the header is cut short");
    }
    if (cellAt(bytes, 0) !== magic) {
      diagnostics.push(diagnostic("nx-ir-format", "The input is not an NX IR image."));
      return undefined;
    }
    const schemaVersion = cellAt(bytes, 4);
    if (schemaVersion !== NX_IR_SCHEMA_VERSION) {
      diagnostics.push(
        diagnostic(
          "nx-ir-schema-version",
          `NX IR schema version ${schemaVersion} is not supported; this runtime reads schema version ${NX_IR_SCHEMA_VERSION}.`,
        ),
      );
      return undefined;
    }
    const total = cellAt(bytes, 8);
    if (total !== bytes.byteLength) {
      return fail(`the header says the image is ${total} bytes but ${bytes.byteLength} were given`);
    }
    const directoryCount = cellAt(bytes, 12);
    const directoryEnd = headerLength + directoryCount * directoryEntryLength;
    if (directoryEnd > bytes.byteLength) {
      return fail(`the directory of ${directoryCount} entries does not fit the image`);
    }
    const sections = new Map<number, Uint8Array>();
    for (let entry = 0; entry < directoryCount; entry += 1) {
      const at = headerLength + entry * directoryEntryLength;
      const kind = cellAt(bytes, at);
      const offset = cellAt(bytes, at + 4);
      const length = cellAt(bytes, at + 8);
      if (offset % 4 !== 0 || length % 4 !== 0) {
        return fail(`section ${kind} is not four-byte aligned`);
      }
      if (offset < directoryEnd || offset + length > bytes.byteLength) {
        return fail(`section ${kind} lies outside the image`);
      }
      if (kind > sectionKinds.templates) {
        // A kind this reader does not know: skipped, so a section can be added without a schema
        // change.
        continue;
      }
      if (sections.has(kind)) {
        return fail(`section ${kind} is listed twice`);
      }
      sections.set(kind, bytes.subarray(offset, offset + length));
    }
    for (const kind of [sectionKinds.strings, sectionKinds.module, ...Object.values(tableSections)]) {
      if (!sections.has(kind)) {
        return fail(`section ${kind} is missing`);
      }
    }

    const strings = readStrings(sections.get(sectionKinds.strings)!, fail);
    if (strings === undefined) {
      return undefined;
    }
    const stringCount = strings.offsets.length - 1;
    const tables = {} as Record<NxIrTable, CellTable>;
    for (const table of Object.keys(tableSections) as NxIrTable[]) {
      const cells = readTable(sections.get(tableSections[table])!, table, fail);
      if (cells === undefined) {
        return undefined;
      }
      tables[table] = cells;
    }
    const module = readModule(sections.get(sectionKinds.module)!, stringCount, tables.declarations.count, fail);
    if (module === undefined) {
      return undefined;
    }
    const stringAt = (index: number): string => {
      const start = strings.offsets[index]!;
      return decoder.decode(strings.bytes.subarray(start, strings.offsets[index + 1]!));
    };
    const debugSection = sections.get(sectionKinds.debug);
    const debug =
      debugSection === undefined
        ? undefined
        : readDebug(debugSection, tables.declarations.count, tables.nodes.count, fail);
    if (debugSection !== undefined && debug === undefined) {
      return undefined;
    }
    const templatesSection = sections.get(sectionKinds.templates);
    const templates = templatesSection === undefined ? undefined : readTemplatesSection(cellsOf(templatesSection));
    if (typeof templates === "string") {
      diagnostics.push(templatesDiagnostic(templates));
      return undefined;
    }
    return new NxIrImage(
      schemaVersion,
      strings,
      {
        runtimeAbi: stringAt(module.runtimeAbi),
        requiredFeatures: Array.from(module.features, stringAt),
        modules: Array.from({ length: module.modules.length / 4 }, (_, slot) => ({
          identity: stringAt(module.modules[slot * 4]!),
          version: stringAt(module.modules[slot * 4 + 1]!),
          fingerprint: (
            BigInt(module.modules[slot * 4 + 2]!) |
            (BigInt(module.modules[slot * 4 + 3]!) << 32n)
          ).toString(),
        })),
        functionEntrypoints: module.functionEntrypoints,
        componentEntrypoints: module.componentEntrypoints,
      },
      tables,
      debug,
      templates,
    );
  }

  /** The number of strings in the string table. */
  get stringCount(): number {
    return this.#strings.length;
  }

  /** String `index`, decoded on first use. The index must be inside the table. */
  string(index: number): string {
    let value = this.#strings[index];
    if (value === undefined) {
      const start = this.#stringOffsets[index]!;
      value = decoder.decode(this.#stringBytes.subarray(start, this.#stringOffsets[index + 1]!));
      this.#strings[index] = value;
    }
    return value;
  }

  /**
   * The string table as the image holds it, for the runtime's own readers: string `index` is the
   * bytes of `bytes` from `offsets[index]` to `offsets[index + 1]`, in UTF-8.
   */
  get stringTable(): { readonly offsets: Uint32Array; readonly bytes: Uint8Array } {
    return { offsets: this.#stringOffsets, bytes: this.#stringBytes };
  }

  /** The number of entries in `table`. */
  entryCount(table: NxIrTable): number {
    return this.#tables[table].count;
  }

  /** Entry `index` of `table`, kind cell first, as a view over the pool. The index must be inside the table. */
  entry(table: NxIrTable, index: number): Uint32Array {
    const { offsets, pool, count } = this.#tables[table];
    if (!(index >= 0 && index < count)) {
      return pool.subarray(offsets[index]!, offsets[index + 1]!);
    }
    // A view is made once for an entry and kept: the evaluator reads an entry at every visit of
    // its node, and a typed-array view is an allocation each time it is made.
    const views = (this.#views[table] ??= new Array<Uint32Array | undefined>(count));
    return (views[index] ??= pool.subarray(offsets[index]!, offsets[index + 1]!));
  }

  /**
   * The offsets and the pool of `table`, for the runtime's own readers of it: entry `index` is the
   * cells of the pool from `offsets[index]` to `offsets[index + 1]`.
   */
  cells(table: NxIrTable): CellTable {
    return this.#tables[table];
  }

  /** Whether the image carries the templates section. */
  get hasTemplates(): boolean {
    return this.#templates !== undefined;
  }

  /**
   * The templates section's two tables, for the runtime's own reader of them; `undefined` without
   * the section. Preparing the module checks every entry.
   */
  get templatesSection(): TemplatesSection | undefined {
    return this.#templates;
  }

  /** The number of templates, or `0` without the section. */
  get templateCount(): number {
    return this.#templates?.templates.count ?? 0;
  }

  /**
   * Template `index`, its cells read in place: `declaration, case, handler, root`, then the
   * counted lists of template nodes (nine cells each), static entries (three), holes (six) and
   * spread field lists. `undefined` past the table's end or without the section.
   */
  template(index: number): Uint32Array | undefined {
    const table = this.#templates?.templates;
    if (table === undefined || index >= table.count) {
      return undefined;
    }
    return table.pool.subarray(table.offsets[index]!, table.offsets[index + 1]!);
  }

  /**
   * The template whose root is node `root`, found by binary search over the templates, which are
   * sorted by root.
   */
  templateForRoot(root: number): number | undefined {
    const table = this.#templates?.templates;
    if (table === undefined) {
      return undefined;
    }
    let low = 0;
    let high = table.count;
    while (low < high) {
      const middle = (low + high) >>> 1;
      const at = table.pool[table.offsets[middle]! + 3];
      if (at === undefined) {
        return undefined;
      }
      if (at === root) {
        return middle;
      }
      if (at < root) {
        low = middle + 1;
      } else {
        high = middle;
      }
    }
    return undefined;
  }

  /** Whether the image carries its debug section. */
  get hasDebug(): boolean {
    return this.#sourceBytes !== undefined;
  }

  /** The module's source text, when the debug section is present. */
  get source(): string | undefined {
    if (this.#source === undefined && this.#sourceBytes !== undefined) {
      this.#source = decoder.decode(this.#sourceBytes);
    }
    return this.#source;
  }

  /** The byte span of declaration `index` in the source, when the debug section records one. */
  declarationSpan(index: number): readonly [number, number] | undefined {
    return spanAt(this.#declarationSpans, index);
  }

  /** The byte span of node `index` in the source, when the debug section records one. */
  nodeSpan(index: number): readonly [number, number] | undefined {
    return spanAt(this.#nodeSpans, index);
  }
}

/** The diagnostic of a templates section that does not describe the node table as the format requires. */
function templatesDiagnostic(message: string): NxIrDiagnostic {
  return diagnostic("nx-ir-templates", `NX IR image's templates section is malformed: ${message}.`);
}

function alignedBytes(input: Uint8Array | ArrayBuffer): Uint8Array {
  if (input instanceof ArrayBuffer) {
    return new Uint8Array(input);
  }
  if (input.byteOffset % 4 === 0) {
    return input;
  }
  return input.slice();
}

function cellAt(bytes: Uint8Array, offset: number): number {
  return (bytes[offset]! | (bytes[offset + 1]! << 8) | (bytes[offset + 2]! << 16) | (bytes[offset + 3]! << 24)) >>> 0;
}

function cellsOf(bytes: Uint8Array, start = 0, end = bytes.byteLength): Uint32Array {
  return new Uint32Array(bytes.buffer, bytes.byteOffset + start, (end - start) / 4);
}

function spanAt(spans: Uint32Array | undefined, index: number): readonly [number, number] | undefined {
  if (spans === undefined) {
    return undefined;
  }
  const start = spans[index * 2];
  const end = spans[index * 2 + 1];
  if (start === undefined || end === undefined || start === NX_IR_NONE || end === NX_IR_NONE) {
    return undefined;
  }
  return [start, end];
}

type Fail = (message: string) => undefined;

/** Reads `count` and the `count + 1` offsets heading an offset-array section, and returns the cells after them. */
function readOffsets(bytes: Uint8Array, what: string, fail: Fail): { offsets: Uint32Array; restStart: number } | undefined {
  if (bytes.byteLength < 4) {
    return fail(`the ${what} section is empty`);
  }
  const count = cellAt(bytes, 0);
  const restStart = 4 + (count + 1) * 4;
  if (restStart > bytes.byteLength) {
    return fail(`the ${what} offsets do not fit their section`);
  }
  const offsets = cellsOf(bytes, 4, restStart);
  if (offsets[0] !== 0) {
    return fail(`the ${what} offsets do not start at zero`);
  }
  for (let index = 1; index < offsets.length; index += 1) {
    if (offsets[index]! < offsets[index - 1]!) {
      return fail(`the ${what} offsets decrease`);
    }
  }
  return { offsets, restStart };
}

function readStrings(bytes: Uint8Array, fail: Fail): { offsets: Uint32Array; bytes: Uint8Array } | undefined {
  const head = readOffsets(bytes, "string", fail);
  if (head === undefined) {
    return undefined;
  }
  const blobLength = head.offsets[head.offsets.length - 1]!;
  const padded = Math.ceil(blobLength / 4) * 4;
  if (head.restStart + padded !== bytes.byteLength) {
    return fail(`the string blob is ${blobLength} bytes but its section leaves ${bytes.byteLength - head.restStart} for it`);
  }
  const blob = bytes.subarray(head.restStart, head.restStart + blobLength);
  try {
    new TextDecoder("utf-8", { fatal: true }).decode(blob);
  } catch {
    return fail("the string blob is not UTF-8");
  }
  for (const offset of head.offsets) {
    // A continuation byte is 0b10xxxxxx; an offset on one is inside a character.
    if (offset < blobLength && (blob[offset]! & 0xc0) === 0x80) {
      return fail(`string offset ${offset} is inside a character`);
    }
  }
  return { offsets: head.offsets, bytes: blob };
}

function readTable(bytes: Uint8Array, table: NxIrTable, fail: Fail): CellTable | undefined {
  const head = readOffsets(bytes, table, fail);
  if (head === undefined) {
    return undefined;
  }
  const pool = cellsOf(bytes, head.restStart);
  const end = head.offsets[head.offsets.length - 1]!;
  if (end !== pool.length) {
    return fail(`the ${table} pool is ${pool.length} cells but its offsets end at ${end}`);
  }
  return { count: head.offsets.length - 1, offsets: head.offsets, pool };
}

function readModule(
  bytes: Uint8Array,
  stringCount: number,
  declarationCount: number,
  fail: Fail,
):
  | {
      runtimeAbi: number;
      features: Uint32Array;
      modules: Uint32Array;
      functionEntrypoints: Uint32Array;
      componentEntrypoints: Uint32Array;
    }
  | undefined {
  const cells = cellsOf(bytes);
  let position = 0;
  const next = (): number | undefined => cells[position++];
  const check = (what: string, index: number | undefined, count: number): boolean => {
    if (index === undefined || index >= count) {
      fail(`${what} index ${String(index)} is out of range (the table has ${count})`);
      return false;
    }
    return true;
  };
  const list = (what: string, count: number): Uint32Array | undefined => {
    const length = next();
    if (length === undefined || position + length > cells.length) {
      return fail(`the ${what} list does not fit the module section`);
    }
    const items = cells.subarray(position, position + length);
    position += length;
    for (const item of items) {
      if (!check(what, item, count)) {
        return undefined;
      }
    }
    return items;
  };
  const runtimeAbi = next();
  if (!check("runtime ABI string", runtimeAbi, stringCount)) {
    return undefined;
  }
  const features = list("required feature string", stringCount);
  if (features === undefined) {
    return undefined;
  }
  const moduleCount = next();
  if (moduleCount === undefined || moduleCount === 0) {
    return fail("the module table is empty");
  }
  if (position + moduleCount * 4 > cells.length) {
    return fail("the module table does not fit the module section");
  }
  const modules = cells.subarray(position, position + moduleCount * 4);
  position += moduleCount * 4;
  for (let slot = 0; slot < moduleCount; slot += 1) {
    if (
      !check("module identity string", modules[slot * 4], stringCount) ||
      !check("module version string", modules[slot * 4 + 1], stringCount)
    ) {
      return undefined;
    }
  }
  const functionEntrypoints = list("function entrypoint declaration", declarationCount);
  const componentEntrypoints = functionEntrypoints === undefined ? undefined : list("component entrypoint declaration", declarationCount);
  if (functionEntrypoints === undefined || componentEntrypoints === undefined) {
    return undefined;
  }
  if (position !== cells.length) {
    return fail("the module section has cells after the entrypoints");
  }
  return { runtimeAbi: runtimeAbi!, features, modules, functionEntrypoints, componentEntrypoints };
}

function readDebug(
  bytes: Uint8Array,
  declarationCount: number,
  nodeCount: number,
  fail: Fail,
): { declarationSpans: Uint32Array; nodeSpans: Uint32Array; sourceBytes: Uint8Array } | undefined {
  const cells = cellsOf(bytes);
  let position = 0;
  const spans = (what: string, expected: number): Uint32Array | undefined => {
    const count = cells[position++];
    if (count !== expected) {
      return fail(`the debug section has ${String(count)} ${what} spans for ${expected} ${what}s`);
    }
    if (position + count * 2 > cells.length) {
      return fail(`the ${what} spans do not fit the debug section`);
    }
    const items = cells.subarray(position, position + count * 2);
    position += count * 2;
    return items;
  };
  const declarationSpans = spans("declaration", declarationCount);
  const nodeSpans = declarationSpans === undefined ? undefined : spans("node", nodeCount);
  if (declarationSpans === undefined || nodeSpans === undefined) {
    return undefined;
  }
  const sourceLength = cells[position++];
  const sourceStart = position * 4;
  if (sourceLength === undefined || sourceStart + Math.ceil(sourceLength / 4) * 4 !== bytes.byteLength) {
    return fail("the source does not fit the debug section");
  }
  const sourceBytes = bytes.subarray(sourceStart, sourceStart + sourceLength);
  try {
    new TextDecoder("utf-8", { fatal: true }).decode(sourceBytes);
  } catch {
    return fail("the source is not UTF-8");
  }
  return { declarationSpans, nodeSpans, sourceBytes };
}

/**
 * The kind numbers of schema 5, as `docs/nx-ir-format.md` assigns them. Kind `0`, the `null`
 * node, was retired with schema 5: the language has no null value, so a reader reports the kind
 * as malformed rather than evaluating it.
 */
export const nodeKinds = {
  bool: 1,
  string: 2,
  number: 3,
  slot: 4,
  reference: 5,
  binary: 6,
  unary: 7,
  call: 8,
  intrinsic: 9,
  standardMath: 26,
  standardColor: 27,
  if: 10,
  ifIs: 11,
  array: 12,
  for: 13,
  member: 14,
  record: 15,
  unionCase: 16,
  element: 17,
  component: 18,
  actionHandler: 19,
  text: 20,
  namedCall: 21,
  forRange: 22,
  /** `x?`: `[23, operand]`, true when the operand holds at least one item. */
  exists: 23,
  /** `x?.m`: `[24, receiver, str]`, the empty value when the receiver is empty and `x.m` otherwise. */
  optionalMember: 24,
  /** `x ?? y`: `[25, left, right]`, the left operand when it holds an item and the right one otherwise. */
  coalesce: 25,
  /** `[28, operand, type, site]`: the operand's value once every item of it lies in the type's interval. */
  check: 28,
  /** `[29, type]`: a pattern-list entry that matches a scrutinee in the type's interval. */
  interval: 29,
  /** `env.name`: `[30, ref]`, the environment value the reference names at the read. */
  envRead: 30,
  /** `provide overrides { body }`: `[31, overrides, body]`. */
  envProvide: 31,
  /** `<env.Update … />`: `[32, overrides, base?]`, the base's entries and the overrides as one bundle value. */
  envUpdate: 32,
  /** A markup formula: `[33, body]`, the `element` or `component` body run where its value is placed. */
  envContent: 33,
} as const;

/** The primitive types a `text` node can name: the ones with a canonical text form. */
const textTypes = ["int", "int32", "int64", "float32", "float64", "boolean"] as const;
export type TextType = (typeof textTypes)[number];

/**
 * The type kinds. `2` (`array`) and `3` (`nullable`) were retired with schema 5, replaced by
 * `seq`, and stay assigned so no later kind reuses them; a reader reports either as malformed.
 */
export const typeKinds = { primitive: 0, nominal: 1, function: 4, seq: 5, anyFunction: 6, constrained: 7 } as const;
/** The bits of a `constrained` type's flags cell: the low end is excluded; the high end is. */
const constrainedFlags = { lowExclusive: 1, highExclusive: 2 } as const;
/** The primitive types a `constrained` type may narrow. */
const numericTypes = ["int", "int32", "int64", "float32", "float64"] as const;
/**
 * The bits of a `seq` type's occurrence cell: whether the type admits no value and whether it
 * admits more than one. `?` is `1`, `+` is `2` and `*` is `3`; exactly one is never a `seq`.
 */
export const occurrenceFlags = { empty: 1, many: 2 } as const;
/** The bits of a function type parameter's flags cell: takes body content; is optional (`p?:T`). */
const functionParamFlags = { content: 1, optional: 2 } as const;
/**
 * The bits of a function declaration's result flags: the result type, declared or inferred, is a
 * standalone `T?`, so an entry call returns an empty result to the host as `null`.
 */
const functionResultFlags = { optional: 1 } as const;
export const constantKinds = { int: 0, bigint: 1, float: 2 } as const;
export const declarationKinds = {
  function: 0,
  value: 1,
  record: 2,
  component: 3,
  union: 4,
  typeAlias: 5,
  /** `env.name`: `[6, name, default, type]`. */
  environment: 6,
  /** The entry module's top-level provides: `[7, "$provides", provides]`. */
  provides: 7,
} as const;
export const binaryOperators = [
  "add",
  "sub",
  "mul",
  "div",
  "idiv",
  "mod",
  "imod",
  "concat",
  "eq",
  "ne",
  "lt",
  "le",
  "gt",
  "ge",
  "and",
  "or",
  "fadd32",
  "fsub32",
  "fmul32",
  "fdiv32",
] as const;
export const unaryOperators = ["neg", "not"] as const;
export const intrinsicNames = ["apply", "merge", "diff", "changed"] as const;
const fieldFlags = { content: 1, required: 2 } as const;
export const componentFlags = { abstract: 1, external: 2 } as const;

// ------------------------------------------------------------------------------------------------
// Values and diagnostics
// ------------------------------------------------------------------------------------------------

export type NxDiagnosticSeverity = "error" | "warning" | "info" | "hint";

export interface NxIrSourceSpan {
  /** The identity of the module whose source the span indexes. */
  readonly identity: string;
  readonly start: number;
  readonly end: number;
}

export interface NxIrDiagnostic {
  readonly severity: NxDiagnosticSeverity;
  readonly code: string;
  readonly message: string;
  /** The span of the expression, when the artifact carries a debug section. */
  readonly source?: NxIrSourceSpan;
  /** The declaration the expression belongs to, as `identity::name`, when it is known. */
  readonly declaration?: string;
  /**
   * The limit that was reached. Every `nx-ir-resource-limit` diagnostic carries one, and no other
   * does, so a host tells an exhausted budget from runaway recursion without reading the message.
   */
  readonly limit?: NxIrLimit;
  /** What else the host should know: the inputs a session discarded when a flush failed, by name. */
  readonly note?: string;
  /**
   * The parameter whose argument the failure is in, by its declared name. It is present when
   * `callFunction` or `evaluateFunction` refuses a value the host passed for one parameter (a
   * value that does not fit the parameter's type, at any depth, or a `Function` record in it that
   * names no function) and when a required parameter was given nothing. Nothing else carries it:
   * not a failure a default raises, a resource limit, a failure in the function's body or result,
   * or a failure of another entry point.
   */
  readonly argument?: string;
}

export type NxResult<T> =
  | { readonly ok: true; readonly value: T }
  | { readonly ok: false; readonly diagnostics: readonly NxIrDiagnostic[] };

export class NxIrRuntimeError extends Error {
  public readonly diagnostics: readonly NxIrDiagnostic[];

  public constructor(diagnostics: readonly NxIrDiagnostic[]) {
    super(diagnostics.map((diagnostic) => diagnostic.message).join("; "));
    this.name = "NxIrRuntimeError";
    this.diagnostics = diagnostics;
  }
}

// ------------------------------------------------------------------------------------------------
// The prepared module
// ------------------------------------------------------------------------------------------------

/**
 * A type as the image spells it. A `seq` carries an occurrence over an exactly-one item type:
 * `?` is `mayBeEmpty` alone, `+` is `mayBeMany` alone and `*` is both. An item type is never a
 * `seq`, so an exactly-one type is any of the other three.
 */
export type PreparedType =
  | { readonly kind: "primitive"; readonly name: string }
  | { readonly kind: "nominal"; readonly slot: number; readonly name: string }
  | { readonly kind: "seq"; readonly item: PreparedType; readonly mayBeEmpty: boolean; readonly mayBeMany: boolean }
  | { readonly kind: "function"; readonly params: readonly PreparedParam[]; readonly result: PreparedType }
  /** A function type whose parameters are not stated, `<function ... />: R`. */
  | { readonly kind: "anyFunction"; readonly result: PreparedType }
  /** A numeric primitive narrowed to an interval. Everywhere but a check it behaves as its base. */
  | { readonly kind: "constrained"; readonly base: string; readonly interval: Interval };

/** The values a constrained type admits, compared at its base. An `undefined` end is open. */
export interface Interval {
  readonly low?: number;
  readonly high?: number;
  readonly lowExclusive: boolean;
  readonly highExclusive: boolean;
  /** Whether the base is an integer type, which is how the bounds are spelled. */
  readonly integer: boolean;
  /** Whether the base is `float32`, whose bounds are spelled with the shortest `float32` digits. */
  readonly float32: boolean;
}

/** Whether `value` lies in the interval. `NaN` lies in none. */
export function intervalAdmits(interval: Interval, value: number): boolean {
  if (Number.isNaN(value)) {
    return false;
  }
  const { low, high } = interval;
  const above = low === undefined || (interval.lowExclusive ? value > low : value >= low);
  const below = high === undefined || (interval.highExclusive ? value < high : value <= high);
  return above && below;
}

/** A number at the interval's base: a `float32` in its shortest digits, `0.1`, not `0.10000000149011612`. */
export function intervalNumberText(interval: Interval, value: number): string {
  return interval.float32 ? float32Text(value) : String(value);
}

/** The interval as a constraint spells it: `1..=10`, `0.0..1.0`, `>= 0`, `> 0.0 && <= 1.0`. */
export function intervalText(interval: Interval): string {
  const bound = (value: number): string => {
    if (interval.integer) {
      return String(value);
    }
    const text = intervalNumberText(interval, value);
    return /[.eNI]/.test(text) ? text : `${text}.0`;
  };
  const { low, high } = interval;
  if (low !== undefined && high !== undefined) {
    if (!interval.lowExclusive) {
      return `${bound(low)}${interval.highExclusive ? ".." : "..="}${bound(high)}`;
    }
    return `> ${bound(low)} && ${interval.highExclusive ? "<" : "<="} ${bound(high)}`;
  }
  if (low !== undefined) {
    return `${interval.lowExclusive ? ">" : ">="} ${bound(low)}`;
  }
  if (high !== undefined) {
    return `${interval.highExclusive ? "<" : "<="} ${bound(high)}`;
  }
  return "any value";
}

/** A number constant of the image, or `undefined` for any other constant. */
function numberConstant(image: NxIrImage, index: number): number | undefined {
  const constant = image.entry("constants", index);
  switch (constant[0]) {
    case constantKinds.int:
      return (constant[2]! | 0) * 4294967296 + constant[1]!;
    case constantKinds.float:
      float64Cells[littleEndian ? 0 : 1] = constant[1]!;
      float64Cells[littleEndian ? 1 : 0] = constant[2]!;
      return float64View[0]!;
    default:
      return undefined;
  }
}

/** The interval of a `constrained` type entry, read from a validated image. */
export function constrainedInterval(image: NxIrImage, typeIndex: number): Interval {
  const entry = image.entry("types", typeIndex);
  const base = image.string(image.entry("types", entry[1]!)[1]!);
  const end = (cell: number): number | undefined => (cell === NX_IR_NONE ? undefined : numberConstant(image, cell));
  const low = end(entry[2]!);
  const high = end(entry[3]!);
  return {
    ...(low === undefined ? {} : { low }),
    ...(high === undefined ? {} : { high }),
    lowExclusive: (entry[4]! & constrainedFlags.lowExclusive) !== 0,
    highExclusive: (entry[4]! & constrainedFlags.highExclusive) !== 0,
    integer: base === "int" || base === "int32" || base === "int64",
    float32: base === "float32",
  };
}

/** Whether a site of this type admits the empty value: a `?` or `*` occurrence. */
export function admitsEmpty(ty: PreparedType): boolean {
  return ty.kind === "seq" && ty.mayBeEmpty;
}

/** Whether a site of this type holds an array: a `+` or `*` occurrence. */
export function admitsMany(ty: PreparedType): boolean {
  return ty.kind === "seq" && ty.mayBeMany;
}

/** The top type, which holds any value — a sequence included, opaquely. */
export function isObjectType(ty: PreparedType): boolean {
  return ty.kind === "primitive" && ty.name === "object";
}

export interface NxIrReference {
  readonly slot: number;
  readonly name: string;
}

export interface PreparedField {
  readonly name: string;
  readonly ty: PreparedType;
  /** Node index of the default, or `-1`. */
  readonly default: number;
  readonly isContent: boolean;
  readonly isRequired: boolean;
}

export interface PreparedParam {
  readonly name: string;
  /** The parameter's read type: `T?` for one declared `p?:T`. */
  readonly ty: PreparedType;
  readonly isContent: boolean;
  /** Whether the parameter carries the `?` mark, so a call may leave it out. */
  readonly isOptional: boolean;
}

/** A parameter of a function declaration, which, unlike one of a function type, may have a default. */
export interface PreparedDeclaredParam extends PreparedParam {
  /**
   * The node the function evaluates for the parameter when a call leaves it out, reading the
   * parameters before it through their slots, or `-1` when it has no default.
   */
  readonly default: number;
}

export interface PreparedUnionCase {
  readonly name: string;
  readonly fields: readonly PreparedField[];
  readonly isConstant: boolean;
}

/** One action a component emits: the local name a parent binds as `on<Name>`, and its record. */
export interface PreparedEmit {
  readonly name: string;
  readonly action: NxIrReference;
}

export type PreparedDeclarationKind =
  | {
      readonly tag: "function";
      readonly params: readonly PreparedDeclaredParam[];
      readonly body: number;
      /** The declared result type the body's value is normalized to, when the source declares one. */
      readonly result: PreparedType | undefined;
      /** The result type, declared or inferred, is a standalone `T?`. */
      readonly isOptionalResult: boolean;
    }
  | {
      readonly tag: "value";
      readonly value: number;
      /** The declared type the value is normalized to, when the source declares one. */
      readonly ty: PreparedType | undefined;
    }
  | {
      readonly tag: "record";
      readonly fields: readonly PreparedField[];
      readonly bases: readonly NxIrReference[];
      readonly isAbstract: boolean;
      readonly updateTarget: NxIrReference | undefined;
      /** The indexes of the fields of the type's key clause, its own or inherited, in written order; empty without one. */
      readonly keyFields: readonly number[];
    }
  | {
      readonly tag: "component";
      readonly props: readonly PreparedField[];
      readonly state: readonly PreparedField[];
      /** Node index of the body, or `-1`. */
      readonly body: number;
      readonly isAbstract: boolean;
      readonly isExternal: boolean;
      /** The effective emits, inherited included, in declaration order. */
      readonly emits: readonly PreparedEmit[];
      /**
       * The component's `<Component>.State` record, when the image emits it. A handler result
       * whose update target is this record patches the component's state.
       */
      readonly stateRecord: NxIrReference | undefined;
    }
  | {
      readonly tag: "union";
      readonly cases: readonly PreparedUnionCase[];
      readonly bases: readonly NxIrReference[];
      readonly propertyTarget: NxIrReference | undefined;
    }
  | { readonly tag: "typeAlias" }
  | {
      readonly tag: "environment";
      /** Node index of the default, evaluated at a read that reaches it unless the call reuses an earlier result. */
      readonly default: number;
      readonly ty: PreparedType;
    }
  | { readonly tag: "provides"; readonly provides: readonly PreparedProvide[] };

/**
 * One top-level provide of a module: `provide env.name.path = value` with a target, and
 * `provide env with bundle` without one.
 */
export interface PreparedProvide {
  readonly target: NxIrReference | undefined;
  readonly path: readonly string[];
  /** Node index of the value. */
  readonly value: number;
}

export interface PreparedDeclaration {
  readonly index: number;
  readonly name: string;
  readonly module: NxPreparedModule;
  readonly kind: PreparedDeclarationKind;
}

/**
 * One artifact, validated and indexed. Linking never copies it, so a host prepares a large module
 * once and links any number of programs against it.
 */
export interface NxPreparedModule {
  readonly identity: string;
  readonly version: string;
  readonly fingerprint: string;
  /** The opened image the module is read from. */
  readonly artifact: NxIrImage;
  readonly declarations: readonly PreparedDeclaration[];
  readonly declarationsByName: ReadonlyMap<string, PreparedDeclaration>;
  readonly functionEntrypoints: ReadonlyMap<string, PreparedDeclaration>;
  readonly componentEntrypoints: ReadonlyMap<string, PreparedDeclaration>;
  /** The declaration names this module references in each other module of its table, by slot. */
  readonly externalReferences: ReadonlyMap<number, ReadonlySet<string>>;
  /**
   * Every constructible nominal shape this module declares, keyed by the `$type` a value of it
   * carries. Built once here rather than per link, so preparing a catalog is what costs and
   * linking a snippet against it does not.
   */
  readonly nominalShapeSkeletons: ReadonlyMap<string, readonly NominalShapeSkeleton[]>;
}

// ------------------------------------------------------------------------------------------------
// Preparation
// ------------------------------------------------------------------------------------------------

export function prepareNxIrModule(input: Uint8Array | ArrayBuffer): NxPreparedModule {
  const result = tryPrepareNxIrModule(input);
  if (!result.ok) {
    throw new NxIrRuntimeError(result.diagnostics);
  }
  return result.value;
}

/**
 * Opens and validates an image and indexes its module. A view whose byte offset is not a multiple
 * of four is copied first; an `ArrayBuffer` or a fresh `Uint8Array` is read in place.
 */
export function tryPrepareNxIrModule(input: Uint8Array | ArrayBuffer): NxResult<NxPreparedModule> {
  const diagnostics: NxIrDiagnostic[] = [];
  const image = NxIrImage.open(input, diagnostics);
  if (image === undefined) {
    return { ok: false, diagnostics };
  }

  if (image.runtimeAbi !== NX_IR_RUNTIME_ABI) {
    diagnostics.push(
      diagnostic(
        "nx-ir-runtime-abi",
        `NX IR runtime ABI '${image.runtimeAbi}' is not supported; this runtime implements '${NX_IR_RUNTIME_ABI}'.`,
      ),
    );
  }
  for (const feature of image.requiredFeatures) {
    if (!knownFeatures.has(feature)) {
      diagnostics.push(diagnostic("nx-ir-required-feature", `Unsupported NX IR required feature '${feature}'.`));
    }
  }
  if (diagnostics.length > 0) {
    return { ok: false, diagnostics };
  }

  const reader = new TableReader(image, diagnostics);
  reader.validate();
  if (diagnostics.length > 0) {
    return { ok: false, diagnostics };
  }
  // The templates section describes the tables, so it is checked once they are known to be sound.
  const malformedTemplates = validateTemplates(image);
  if (malformedTemplates !== undefined) {
    return { ok: false, diagnostics: [templatesDiagnostic(malformedTemplates)] };
  }

  const own = image.modules[0]!;
  const declarations: PreparedDeclaration[] = [];
  const declarationsByName = new Map<string, PreparedDeclaration>();
  const module: NxPreparedModule = {
    identity: own.identity,
    version: own.version,
    fingerprint: own.fingerprint,
    artifact: image,
    declarations,
    declarationsByName,
    functionEntrypoints: new Map<string, PreparedDeclaration>(),
    componentEntrypoints: new Map<string, PreparedDeclaration>(),
    externalReferences: reader.externalReferences,
    nominalShapeSkeletons: new Map<string, NominalShapeSkeleton[]>(),
  };
  for (let index = 0; index < image.entryCount("declarations"); index += 1) {
    const declaration = reader.declaration(index, module);
    declarations.push(declaration);
    if (declarationsByName.has(declaration.name)) {
      diagnostics.push(
        diagnostic("nx-ir-duplicate-declaration", `Module '${own.identity}' declares '${declaration.name}' twice.`),
      );
    }
    declarationsByName.set(declaration.name, declaration);
  }
  for (const [slot, names] of reader.localReferences) {
    if (slot !== 0) {
      continue;
    }
    for (const name of names) {
      if (!declarationsByName.has(name)) {
        diagnostics.push(
          diagnostic("nx-ir-reference", `Module '${own.identity}' references its own declaration '${name}', which it does not declare.`),
        );
      }
    }
  }
  const entrypoints = (indices: Uint32Array, tag: string, target: Map<string, PreparedDeclaration>): void => {
    for (const index of indices) {
      const declaration = declarations[index];
      if (declaration === undefined || declaration.kind.tag !== tag) {
        diagnostics.push(diagnostic("nx-ir-entrypoint", `${tag} entrypoint ${index} is invalid.`));
        continue;
      }
      target.set(declaration.name, declaration);
    }
  };
  entrypoints(image.functionEntrypoints, "function", module.functionEntrypoints as Map<string, PreparedDeclaration>);
  entrypoints(image.componentEntrypoints, "component", module.componentEntrypoints as Map<string, PreparedDeclaration>);
  indexNominalShapes(declarations, module.nominalShapeSkeletons as Map<string, NominalShapeSkeleton[]>);

  if (diagnostics.length > 0) {
    return { ok: false, diagnostics };
  }
  return { ok: true, value: module };
}

/**
 * Indexes every nominal shape a module declares by the `$type` its values carry.
 *
 * An abstract record is indexed too, even though nothing may be an instance of one: a value that
 * names one is a value to reject, and rejecting it by name reads better than reporting it as a type
 * the program does not have. A union contributes one entry per non-constant case, under
 * `Union.case`; a constant case is a bare string with no schema to normalize.
 */
function indexNominalShapes(
  declarations: readonly PreparedDeclaration[],
  target: Map<string, NominalShapeSkeleton[]>,
): void {
  const add = (skeleton: NominalShapeSkeleton): void => {
    const existing = target.get(skeleton.discriminator);
    if (existing === undefined) {
      target.set(skeleton.discriminator, [skeleton]);
    } else {
      existing.push(skeleton);
    }
  };
  for (const declaration of declarations) {
    const kind = declaration.kind;
    if (kind.tag === "record") {
      add({
        discriminator: declaration.name,
        declarationName: declaration.name,
        fields: kind.fields,
        bases: kind.bases,
        isAbstract: kind.isAbstract,
      });
    } else if (kind.tag === "union") {
      for (const unionCase of kind.cases) {
        if (unionCase.isConstant) {
          continue;
        }
        add({
          discriminator: `${declaration.name}.${unionCase.name}`,
          declarationName: declaration.name,
          fields: unionCase.fields,
          bases: kind.bases,
          isAbstract: false,
        });
      }
    }
  }
}

// ------------------------------------------------------------------------------------------------
// Entry layouts
// ------------------------------------------------------------------------------------------------

/**
 * One operand of a table entry and how it is written as cells. These are the rules of the format:
 * every layout `docs/nx-ir-format.md` gives is a sequence of these.
 */
export type Op =
  | "int"
  | "binary"
  | "unary"
  | "intrinsic"
  | "standardColor"
  | "standardMath"
  | "str"
  | "textType"
  | "type"
  | "itemType"
  | "occurrence"
  | "const"
  | "optConst"
  | "node"
  | "optNode"
  | "optType"
  | "optSlot"
  | "propertyName"
  | "optStr"
  | "ref"
  | "optRef"
  | "i64"
  | "f64"
  | { readonly list: readonly Op[] }
  /** A list whose count cell may set {@link NX_IR_FLAGGED}: then each element is followed by a flag cell. */
  | { readonly flaggedList: readonly Op[] }
  /** Operands an entry may end without: present when the entry has cells left. Only last in a layout. */
  | { readonly trailing: readonly Op[] };

const NODES: readonly Op[] = ["node"];
const OPT_NODES: readonly Op[] = ["optNode"];
const STRS: readonly Op[] = ["str"];
const REFS: readonly Op[] = ["ref"];
const PROPERTY: readonly Op[] = ["propertyName", "node"];
const FIELD: readonly Op[] = ["str", "type", "optNode", "int"];
const PARAM: readonly Op[] = ["str", "type", "int"];
const DECLARED_PARAM: readonly Op[] = ["str", "type", "optNode", "int"];
const ARM: readonly Op[] = [{ list: NODES }, "node"];
const UNION_CASE: readonly Op[] = ["str", { list: FIELD }, "int"];
const EMIT: readonly Op[] = ["str", "ref"];
/** An override: the environment value, absent for a bundle, the field path and the value. */
const OVERRIDE: readonly Op[] = ["optRef", { list: STRS }, "node"];
const PROVIDE: readonly Op[] = ["optRef", { list: STRS }, "node"];

/**
 * The operands after the kind cell, by table and kind number. A hole is a kind number that is
 * assigned but retired — the `array` and `nullable` types and the `null` node of schema 4 — so an
 * entry of that kind is reported as malformed rather than laid out.
 */
export const layouts: Record<NxIrTable, readonly (readonly Op[] | undefined)[]> = {
  types: [
    ["str"],
    ["ref"],
    undefined,
    undefined,
    ["type", { list: PARAM }],
    ["itemType", "occurrence"],
    ["type"],
    ["type", "optConst", "optConst", "int"],
  ],
  constants: [["i64"], ["str"], ["f64"]],
  nodes: [
    undefined,
    ["int"],
    ["str"],
    ["const"],
    ["int", "str"],
    ["ref"],
    ["binary", "node", "node"],
    ["unary", "node"],
    ["node", { list: OPT_NODES }],
    ["intrinsic", { list: NODES }, { list: STRS }],
    ["node", "node", "optNode"],
    ["node", { list: ARM }, "optNode"],
    [{ list: NODES }],
    // A loop's key, behind `keys-v1`, is left out when the loop has none.
    ["int", "str", "optSlot", "optStr", "node", "node", { trailing: NODES }],
    ["node", "str"],
    ["ref", { list: PROPERTY }, { list: NODES }],
    ["ref", "str", { list: PROPERTY }, { list: NODES }],
    ["int", "str", { list: PROPERTY }, { list: NODES }],
    ["ref", { list: PROPERTY }, { list: NODES }],
    // The environment flag is left out for a handler whose body reads no environment.
    ["ref", "str", "ref", "int", "optRef", "node", { trailing: ["int"] }],
    ["node", "textType"],
    ["node", { list: PROPERTY }],
    // A range loop has a `for`'s layout; only what its iterable evaluates to differs.
    ["int", "str", "optSlot", "optStr", "node", "node", { trailing: NODES }],
    ["node"],
    ["node", "str"],
    ["node", "node"],
    ["standardMath", { list: NODES }],
    ["standardColor", { list: NODES }],
    ["node", "type", "str"],
    ["type"],
    ["ref"],
    [{ flaggedList: OVERRIDE }, "node"],
    // An `envUpdate`'s base, the bundle whose entries come first, is left out when there is none.
    [{ flaggedList: OVERRIDE }, { trailing: NODES }],
    ["node"],
  ],
  declarations: [
    ["str", { list: DECLARED_PARAM }, "node", "optType", "int"],
    ["str", "node", "optType"],
    // A record's key fields, behind `record-keys-v1`, are left out when the type has no key clause.
    ["str", { list: FIELD }, { list: REFS }, "int", "optRef", { trailing: [{ list: ["int"] }] }],
    ["str", { list: FIELD }, { list: FIELD }, "optNode", "int", { list: EMIT }, "optRef"],
    ["str", { list: UNION_CASE }, { list: REFS }, "optRef"],
    ["str"],
    ["str", "node", "type"],
    ["str", { list: PROVIDE }],
  ],
};

/** A position in one entry's cells. */
export class Cursor {
  readonly cells: Uint32Array;
  position = 0;

  constructor(cells: Uint32Array) {
    this.cells = cells;
  }

  /** The next cell. After validation every read is inside the entry. */
  next(): number {
    return this.cells[this.position++]!;
  }

  get finished(): boolean {
    return this.position === this.cells.length;
  }
}

/**
 * Checks every entry of every table against its layout, reporting each malformed entry as a
 * diagnostic, and then decodes declarations from cells the check has passed.
 */
class TableReader {
  readonly externalReferences = new Map<number, Set<string>>();
  readonly localReferences = new Map<number, Set<string>>();
  readonly #image: NxIrImage;
  readonly #diagnostics: NxIrDiagnostic[];
  /** Whether an entry that uses environment values has been checked against the feature list. */
  #environmentFeature = false;
  readonly #types = new Map<number, PreparedType>();

  constructor(image: NxIrImage, diagnostics: NxIrDiagnostic[]) {
    this.#image = image;
    this.#diagnostics = diagnostics;
  }

  #fail(message: string): false {
    this.#diagnostics.push(diagnostic("nx-ir-malformed", message));
    return false;
  }

  /**
   * Checks a record declaration's trailing key fields: listed behind `record-keys-v1`, not empty,
   * each index a field of the declaration, none twice. The entry's layout has been checked.
   */
  #validateRecordKeys(entry: Uint32Array, what: string): void {
    const fields = entry[2]!;
    const basesAt = 3 + fields * 4;
    // The bases, the abstract flag and the update target's two cells.
    const keysAt = basesAt + 4 + entry[basesAt]! * 2;
    if (keysAt >= entry.length) {
      return;
    }
    if (!this.#image.requiredFeatures.includes(NX_IR_REQUIRED_FEATURE_RECORD_KEYS_V1)) {
      this.#fail(`${what} has key fields, which requires the feature '${NX_IR_REQUIRED_FEATURE_RECORD_KEYS_V1}' the module does not list.`);
    }
    const keys = entry.subarray(keysAt + 1, keysAt + 1 + entry[keysAt]!);
    if (keys.length === 0) {
      this.#fail(`${what} has an empty key-field list.`);
    }
    keys.forEach((index, at) => {
      if (index >= fields) {
        this.#fail(`${what} names key field ${index}, which is not one of its ${fields} fields.`);
      } else if (keys.indexOf(index) !== at) {
        this.#fail(`${what} names key field ${index} twice.`);
      }
    });
  }

  /** Validates every table. Afterwards every index any entry holds is inside the table it names. */
  validate(): void {
    for (const table of Object.keys(layouts) as NxIrTable[]) {
      for (let index = 0; index < this.#image.entryCount(table); index += 1) {
        this.#validateEntry(table, index);
      }
    }
    if (this.#diagnostics.length === 0) {
      this.#validateIntervalPlacement();
    }
  }

  /** A module whose entries use environment values lists `environment-v1`. */
  #validateEnvironmentFeature(table: NxIrTable, kind: number): void {
    const environmental =
      table === "nodes"
        ? kind === nodeKinds.envRead || kind === nodeKinds.envProvide || kind === nodeKinds.envUpdate
        : table === "declarations" && (kind === declarationKinds.environment || kind === declarationKinds.provides);
    if (environmental && !this.#environmentFeature) {
      this.#environmentFeature = true;
      if (!this.#image.requiredFeatures.includes(NX_IR_REQUIRED_FEATURE_ENVIRONMENT_V1)) {
        this.#fail(
          `the module uses environment values, which requires the feature '${NX_IR_REQUIRED_FEATURE_ENVIRONMENT_V1}' the module does not list.`,
        );
      }
    }
  }

  /** A formula, a bundle in an `envProvide` or an `envUpdate` with a base needs `environment-v2`. */
  #validateEnvironmentFormulaFeature(entry: Uint32Array, kind: number, what: string): void {
    if (this.#image.requiredFeatures.includes(NX_IR_REQUIRED_FEATURE_ENVIRONMENT_V2)) {
      return;
    }
    const count = entry[1]!;
    let uses = (count & NX_IR_FLAGGED) !== 0;
    let position = 2;
    for (let index = 0; index < count && !uses; index += 1) {
      uses = entry[position] === NX_IR_NONE;
      position += 3 + entry[position + 2]! + 1;
    }
    uses ||= kind === nodeKinds.envUpdate && entry.length > position;
    if (uses) {
      this.#fail(
        `${what} holds a formula, a bundle in a provide or a bundle built on another, which requires the feature '${NX_IR_REQUIRED_FEATURE_ENVIRONMENT_V2}' the module does not list.`,
      );
    }
  }

  #validateEntry(table: NxIrTable, index: number): void {
    const what = `${table.replace(/s$/, "")} ${index}`;
    const entry = this.#image.entry(table, index);
    if (entry.length === 0) {
      this.#fail(`${what} is empty.`);
      return;
    }
    const cursor = new Cursor(entry);
    const kind = cursor.next();
    const layout = layouts[table][kind];
    if (layout === undefined) {
      const retired =
        (table === "types" && (kind === 2 || kind === 3)) || (table === "nodes" && kind === 0)
          ? ` (retired with schema 5)`
          : "";
      this.#fail(`Unknown ${table.replace(/s$/, "")} kind ${kind}${retired} at ${what}.`);
      return;
    }
    // A node's children precede it, and a type's inner type precedes it, so a reader that walks
    // by index never needs to look ahead and no entry can reach itself.
    const bounds = {
      nodes: table === "nodes" ? index : this.#image.entryCount("nodes"),
      types: table === "types" ? index : this.#image.entryCount("types"),
    };
    if (!this.#validateSeq(cursor, layout, bounds, what)) {
      return;
    }
    if (!cursor.finished) {
      this.#fail(`${what} has ${cursor.cells.length - cursor.position} cell(s) more than its layout.`);
      return;
    }
    this.#validateEnvironmentFeature(table, kind);
    if (table === "nodes" && (kind === nodeKinds.envProvide || kind === nodeKinds.envUpdate)) {
      this.#validateEnvironmentFormulaFeature(entry, kind, what);
    }
    // A handler's cells: the kind, the component (2), the emit, the action (2), the slot, the
    // owner (2) and the body; the environment flag is the cell after them.
    if (table === "nodes" && kind === nodeKinds.actionHandler && entry.length > 10) {
      if (entry[10] !== 1) {
        this.#fail(`${what} has an environment flag that is not 1.`);
      } else if (!this.#image.requiredFeatures.includes(NX_IR_REQUIRED_FEATURE_ENVIRONMENT_V3)) {
        this.#fail(
          `${what} is an action handler that reads the environment, which requires the feature '${NX_IR_REQUIRED_FEATURE_ENVIRONMENT_V3}' the module does not list.`,
        );
      }
    }
    if (table === "nodes" && kind === nodeKinds.envContent) {
      const body = this.#image.entry("nodes", entry[1]!)[0];
      if (body !== nodeKinds.element && body !== nodeKinds.component) {
        this.#fail(`${what} is an envContent node whose body is not an element or component node.`);
      } else if (!this.#image.requiredFeatures.includes(NX_IR_REQUIRED_FEATURE_ENVIRONMENT_V4)) {
        this.#fail(
          `${what} holds a markup formula, which requires the feature '${NX_IR_REQUIRED_FEATURE_ENVIRONMENT_V4}' the module does not list.`,
        );
      }
    }
    if (table === "types" && kind === typeKinds.constrained) {
      this.#validateConstrained(entry, what);
    }
    if (table === "nodes" && (kind === nodeKinds.check || kind === nodeKinds.interval)) {
      const ty = entry[kind === nodeKinds.check ? 2 : 1]!;
      if (this.#image.entry("types", ty)[0] !== typeKinds.constrained) {
        this.#fail(`${what} names a type that is not a constrained type.`);
      }
    }
    if (table === "declarations" && kind === declarationKinds.record) {
      this.#validateRecordKeys(entry, what);
    }
    if (table === "nodes") {
      this.#validateOccurrenceFeature(entry, kind, what);
      if (kind === nodeKinds.standardColor) {
        if (!this.#image.requiredFeatures.includes("standard-color-v2")) this.#fail(`${what} requires standard-color-v2.`);
        if (entry[2] !== nxStandardColorArities[entry[1]!]) this.#fail(`${what} has wrong color arity.`);
      }
      if ((kind === nodeKinds.for || kind === nodeKinds.forRange) && entry.length > FOR_KEY_CELL) {
        if (!this.#image.requiredFeatures.includes(NX_IR_REQUIRED_FEATURE_KEYS_V1)) {
          this.#fail(`${what} has a key, which requires keys-v1.`);
        }
      }
      if (kind === nodeKinds.standardMath) {
        if (!this.#image.requiredFeatures.includes(NX_IR_REQUIRED_FEATURE_STANDARD_MATH_V1)) {
          this.#fail(`${what} requires standard-math-v1.`);
        }
        if (entry[2] !== nxStandardMathArities[entry[1]!]) this.#fail(`${what} has wrong standard math arity.`);
      }
    }
  }

  /** A `constrained` type narrows a numeric primitive, and its bounds are number constants. */
  #validateConstrained(entry: Uint32Array, what: string): void {
    const base = this.#image.entry("types", entry[1]!);
    if (base[0] !== typeKinds.primitive || !(numericTypes as readonly string[]).includes(this.#image.string(base[1]!))) {
      this.#fail(`${what} constrains a type that is not a numeric primitive.`);
      return;
    }
    for (const cell of [entry[2]!, entry[3]!]) {
      if (cell !== NX_IR_NONE && numberConstant(this.#image, cell) === undefined) {
        this.#fail(`${what} has a bound that is not a number.`);
        return;
      }
    }
  }

  /** An `interval` node appears only in an `ifIs` arm's pattern list. */
  #validateIntervalPlacement(): void {
    const patterns = new Set<number>();
    const intervals: number[] = [];
    for (let index = 0; index < this.#image.entryCount("nodes"); index += 1) {
      const entry = this.#image.entry("nodes", index);
      if (entry[0] === nodeKinds.interval) {
        intervals.push(index);
      } else if (entry[0] === nodeKinds.ifIs) {
        const arms = entry[2]!;
        let position = 3;
        for (let arm = 0; arm < arms; arm += 1) {
          const count = entry[position]!;
          for (let pattern = position + 1; pattern < position + 1 + count; pattern += 1) {
            patterns.add(entry[pattern]!);
          }
          position += count + 2;
        }
      }
    }
    for (const index of intervals) {
      if (!patterns.has(index)) {
        this.#fail(`node ${index} is an 'interval' node outside an 'ifIs' pattern list.`);
      }
    }
  }

  /**
   * The presence operators and the `{}` pattern are nodes a runtime that predates them has never
   * seen, so a module that carries one lists `occurrence-v1`; one that carries one without listing
   * it is malformed, and says which feature it should have named.
   */
  #validateOccurrenceFeature(entry: Uint32Array, kind: number, what: string): void {
    if (this.#image.requiredFeatures.includes(NX_IR_REQUIRED_FEATURE_OCCURRENCE_V1)) {
      return;
    }
    const operator =
      kind === nodeKinds.exists ? "exists" : kind === nodeKinds.optionalMember ? "optionalMember" : kind === nodeKinds.coalesce ? "coalesce" : undefined;
    if (operator !== undefined) {
      this.#fail(`${what} is an '${operator}' node, which requires the feature '${NX_IR_REQUIRED_FEATURE_OCCURRENCE_V1}' the module does not list.`);
      return;
    }
    if (kind !== nodeKinds.ifIs) {
      return;
    }
    // `[11, node, [[[node...], node]...], node?]`: each arm's patterns, looking for an empty
    // `array` node, which is the `{}` pattern.
    const arms = entry[2]!;
    let position = 3;
    for (let arm = 0; arm < arms; arm += 1) {
      const patterns = entry[position]!;
      for (let pattern = position + 1; pattern < position + 1 + patterns; pattern += 1) {
        const node = this.#image.entry("nodes", entry[pattern]!);
        if (node.length === 2 && node[0] === nodeKinds.array && node[1] === 0) {
          this.#fail(`${what} matches the '{}' pattern, which requires the feature '${NX_IR_REQUIRED_FEATURE_OCCURRENCE_V1}' the module does not list.`);
          return;
        }
      }
      position += patterns + 2;
    }
  }

  #validateSeq(cursor: Cursor, ops: readonly Op[], bounds: { nodes: number; types: number }, what: string): boolean {
    for (const op of ops) {
      if (!this.#validateOp(cursor, op, bounds, what)) {
        return false;
      }
    }
    return true;
  }

  #validateOp(cursor: Cursor, op: Op, bounds: { nodes: number; types: number }, what: string): boolean {
    if (typeof op === "object" && "trailing" in op) {
      return cursor.finished || this.#validateSeq(cursor, op.trailing, bounds, what);
    }
    const cell = cursor.cells[cursor.position++];
    if (cell === undefined) {
      return this.#fail(`${what} ends before its layout does.`);
    }
    const inRange = (name: string, index: number, count: number): boolean =>
      index < count ? true : this.#fail(`${what} ${name} index ${index} is out of range.`);
    if (typeof op === "object" && "flaggedList" in op) {
      const flagged = (cell & NX_IR_FLAGGED) !== 0;
      const count = cell & ~NX_IR_FLAGGED;
      for (let element = 0; element < count; element += 1) {
        if (!this.#validateSeq(cursor, op.flaggedList, bounds, what)) {
          return false;
        }
        if (flagged && cursor.cells[cursor.position++] === undefined) {
          return this.#fail(`${what} ends before its layout does.`);
        }
      }
      return true;
    }
    if (typeof op === "object" && "list" in op) {
      for (let element = 0; element < cell; element += 1) {
        if (!this.#validateSeq(cursor, op.list, bounds, what)) {
          return false;
        }
      }
      return true;
    }
    if (typeof op === "object") {
      return this.#fail(`${what} has a layout this reader does not know.`);
    }
    switch (op) {
      case "int":
      case "optSlot":
        return true;
      case "binary":
        return binaryOperators[cell] !== undefined || this.#fail(`${what} uses unknown binary operator ${cell}.`);
      case "unary":
        return unaryOperators[cell] !== undefined || this.#fail(`${what} uses unknown unary operator ${cell}.`);
      case "standardColor":
        return nxStandardColorNames[cell] !== undefined || this.#fail(`${what} uses unknown standard color operation ${cell}.`);
      case "standardMath":
        return nxStandardMathNames[cell] !== undefined || this.#fail(`${what} uses unknown standard math operation ${cell}.`);
      case "intrinsic":
        return intrinsicNames[cell] !== undefined || this.#fail(`${what} uses unknown intrinsic ${cell}.`);
      case "str":
        return inRange("string", cell, this.#image.stringCount);
      case "textType": {
        if (!inRange("string", cell, this.#image.stringCount)) {
          return false;
        }
        const name = this.#image.string(cell);
        return (
          (textTypes as readonly string[]).includes(name) ||
          this.#fail(`${what} names '${name}', which is not a primitive type with a text form.`)
        );
      }
      case "propertyName":
        if (!inRange("string", cell, this.#image.stringCount)) return false;
        return this.#image.string(cell) !== "$spread"
          || this.#image.requiredFeatures.includes(NX_IR_REQUIRED_FEATURE_CONDITIONAL_PROPERTIES_V1)
          || this.#fail(`${what} property spread requires feature 'conditional-properties-v1'.`);
      case "optStr":
        return cell === NX_IR_NONE || inRange("string", cell, this.#image.stringCount);
      case "type":
        return inRange("type", cell, bounds.types);
      case "itemType": {
        // A `seq` type's item is an exactly-one type: no suffixed type is an item type.
        if (!inRange("type", cell, bounds.types)) {
          return false;
        }
        return (
          this.#image.entry("types", cell)[0] !== typeKinds.seq ||
          this.#fail(`${what} is a seq type whose item type ${cell} is itself a seq type.`)
        );
      }
      case "occurrence":
        return (
          (cell >= 1 && cell <= (occurrenceFlags.empty | occurrenceFlags.many)) ||
          this.#fail(`${what} carries the occurrence cell ${cell}, which spells no suffix.`)
        );
      case "const":
        return inRange("constant", cell, this.#image.entryCount("constants"));
      case "optConst":
        return cell === NX_IR_NONE || inRange("constant", cell, this.#image.entryCount("constants"));
      case "node":
        return inRange("node", cell, bounds.nodes);
      case "optNode":
        return cell === NX_IR_NONE || inRange("node", cell, bounds.nodes);
      case "optType":
        return cell === NX_IR_NONE || inRange("type", cell, bounds.types);
      case "ref":
      case "optRef": {
        const name = cursor.cells[cursor.position++];
        if (name === undefined) {
          return this.#fail(`${what} ends before its layout does.`);
        }
        if (op === "optRef" && cell === NX_IR_NONE) {
          return true;
        }
        if (!inRange("module slot", cell, this.#image.modules.length) || !inRange("string", name, this.#image.stringCount)) {
          return false;
        }
        this.#reference(cell, this.#image.string(name));
        return true;
      }
      case "i64":
      case "f64":
        if (cursor.cells[cursor.position++] === undefined) {
          return this.#fail(`${what} ends before its layout does.`);
        }
        return true;
    }
  }

  #reference(slot: number, name: string): NxIrReference {
    const table = slot === 0 ? this.localReferences : this.externalReferences;
    let names = table.get(slot);
    if (names === undefined) {
      names = new Set();
      table.set(slot, names);
    }
    names.add(name);
    return { slot, name };
  }

  #ref(cursor: Cursor): NxIrReference {
    const slot = cursor.next();
    return { slot, name: this.#image.string(cursor.next()) };
  }

  #optRef(cursor: Cursor): NxIrReference | undefined {
    const slot = cursor.next();
    const name = cursor.next();
    return slot === NX_IR_NONE ? undefined : { slot, name: this.#image.string(name) };
  }

  #list<T>(cursor: Cursor, element: () => T): T[] {
    const count = cursor.next();
    const output: T[] = [];
    for (let index = 0; index < count; index += 1) {
      output.push(element());
    }
    return output;
  }

  #optNode(cursor: Cursor): number {
    const cell = cursor.next();
    return cell === NX_IR_NONE ? -1 : cell;
  }

  #optType(cursor: Cursor): PreparedType | undefined {
    const cell = cursor.next();
    return cell === NX_IR_NONE ? undefined : this.type(cell);
  }

  type(index: number): PreparedType {
    const cached = this.#types.get(index);
    if (cached !== undefined) {
      return cached;
    }
    const entry = this.#image.entry("types", index);
    let prepared: PreparedType;
    switch (entry[0]) {
      case typeKinds.primitive:
        prepared = { kind: "primitive", name: this.#image.string(entry[1]!) };
        break;
      case typeKinds.nominal:
        prepared = { kind: "nominal", slot: entry[1]!, name: this.#image.string(entry[2]!) };
        break;
      case typeKinds.seq: {
        const occurrence = entry[2]!;
        prepared = {
          kind: "seq",
          item: this.type(entry[1]!),
          mayBeEmpty: (occurrence & occurrenceFlags.empty) !== 0,
          mayBeMany: (occurrence & occurrenceFlags.many) !== 0,
        };
        break;
      }
      case typeKinds.function: {
        const result = this.type(entry[1]!);
        const params: PreparedParam[] = [];
        const count = entry[2]!;
        for (let position = 3; position < 3 + count * 3; position += 3) {
          params.push({
            name: this.#image.string(entry[position]!),
            ty: this.type(entry[position + 1]!),
            isContent: (entry[position + 2]! & functionParamFlags.content) !== 0,
            isOptional: (entry[position + 2]! & functionParamFlags.optional) !== 0,
          });
        }
        prepared = { kind: "function", params, result };
        break;
      }
      case typeKinds.anyFunction:
        prepared = { kind: "anyFunction", result: this.type(entry[1]!) };
        break;
      case typeKinds.constrained:
        prepared = {
          kind: "constrained",
          base: this.#image.string(this.#image.entry("types", entry[1]!)[1]!),
          interval: constrainedInterval(this.#image, index),
        };
        break;
      default:
        // Every kind the validator admits is handled above.
        fail("nx-ir-malformed", `Unknown type kind ${String(entry[0])} at type ${index}.`);
    }
    this.#types.set(index, prepared);
    return prepared;
  }

  #fields(cursor: Cursor): PreparedField[] {
    return this.#list(cursor, () => {
      const name = this.#image.string(cursor.next());
      const ty = this.type(cursor.next());
      const defaultNode = this.#optNode(cursor);
      const flags = cursor.next();
      return {
        name,
        ty,
        default: defaultNode,
        isContent: (flags & fieldFlags.content) !== 0,
        isRequired: (flags & fieldFlags.required) !== 0,
      };
    });
  }

  /** Decodes a validated declaration. */
  declaration(index: number, module: NxPreparedModule): PreparedDeclaration {
    const cursor = new Cursor(this.#image.entry("declarations", index));
    const kind = cursor.next();
    const name = this.#image.string(cursor.next());
    let prepared: PreparedDeclarationKind;
    switch (kind) {
      case declarationKinds.function: {
        const params = this.#list(cursor, (): PreparedDeclaredParam => {
          const paramName = this.#image.string(cursor.next());
          const ty = this.type(cursor.next());
          const defaultNode = this.#optNode(cursor);
          const flags = cursor.next();
          return {
            name: paramName,
            ty,
            isContent: (flags & functionParamFlags.content) !== 0,
            isOptional: (flags & functionParamFlags.optional) !== 0,
            default: defaultNode,
          };
        });
        const body = cursor.next();
        const result = this.#optType(cursor);
        const isOptionalResult = (cursor.next() & functionResultFlags.optional) !== 0;
        prepared = { tag: "function", params, body, result, isOptionalResult };
        break;
      }
      case declarationKinds.value: {
        const value = cursor.next();
        prepared = { tag: "value", value, ty: this.#optType(cursor) };
        break;
      }
      case declarationKinds.record: {
        const fields = this.#fields(cursor);
        const bases = this.#list(cursor, () => this.#ref(cursor));
        const isAbstract = cursor.next() !== 0;
        const updateTarget = this.#optRef(cursor);
        // The key fields were validated with the entry: a session matches its realized items by them.
        const keyFields = cursor.finished ? [] : this.#list(cursor, () => cursor.next());
        prepared = { tag: "record", fields, bases, isAbstract, updateTarget, keyFields };
        break;
      }
      case declarationKinds.component: {
        const props = this.#fields(cursor);
        const state = this.#fields(cursor);
        const body = this.#optNode(cursor);
        const flags = cursor.next();
        const emits = this.#list(cursor, (): PreparedEmit => {
          const emitName = this.#image.string(cursor.next());
          return { name: emitName, action: this.#ref(cursor) };
        });
        const stateRecord = this.#optRef(cursor);
        prepared = {
          tag: "component",
          props,
          state,
          body,
          isAbstract: (flags & componentFlags.abstract) !== 0,
          isExternal: (flags & componentFlags.external) !== 0,
          emits,
          stateRecord,
        };
        break;
      }
      case declarationKinds.union: {
        const cases = this.#list(cursor, (): PreparedUnionCase => {
          const caseName = this.#image.string(cursor.next());
          const fields = this.#fields(cursor);
          return { name: caseName, fields, isConstant: cursor.next() !== 0 };
        });
        const bases = this.#list(cursor, () => this.#ref(cursor));
        const propertyTarget = this.#optRef(cursor);
        prepared = { tag: "union", cases, bases, propertyTarget };
        break;
      }
      case declarationKinds.environment: {
        const defaultNode = cursor.next();
        prepared = { tag: "environment", default: defaultNode, ty: this.type(cursor.next()) };
        break;
      }
      case declarationKinds.provides: {
        const provides = this.#list(cursor, (): PreparedProvide => {
          const target = this.#optRef(cursor);
          const path = this.#list(cursor, () => this.#image.string(cursor.next()));
          return { target, path, value: cursor.next() };
        });
        prepared = { tag: "provides", provides };
        break;
      }
      default:
        prepared = { tag: "typeAlias" };
        break;
    }
    return { index, name, module, kind: prepared };
  }
}

export const float64Cells = new Uint32Array(2);
export const float64View = new Float64Array(float64Cells.buffer);
export const littleEndian = new Uint8Array(float64Cells.buffer)[0] === 0 && (() => {
  float64Cells[0] = 1;
  const little = new Uint8Array(float64Cells.buffer)[0] === 1;
  float64Cells[0] = 0;
  return little;
})();


/**
 * The canonical text form of a `float32`, which the runtime carries as the `number` it widens to.
 *
 * `String(value)` prints that widening's digits, `0.10000000149011612` for the `float32` nearest
 * `0.1`. This prints the shortest digits that round-trip to the same `float32`, `0.1`, in the same
 * ECMAScript layout every other number prints in. A `float32` needs at most nine significant
 * digits, so the search ends there.
 */
export function float32Text(value: number): string {
  const target = Math.fround(value);
  if (!Number.isFinite(target) || target === 0) {
    return String(target);
  }
  for (let precision = 1; precision <= 9; precision += 1) {
    const candidate = Number(target.toPrecision(precision));
    if (Math.fround(candidate) === target) {
      return String(candidate);
    }
  }
  return String(target);
}

/**
 * Raises a runtime diagnostic. With a context, the diagnostic names the declaration the node
 * belongs to, and its span when the artifact carries a debug section.
 */
export function fail(code: string, message: string, context?: EvalContext, nodeIndex?: number): never {
  throw new NxIrRuntimeError([diagnostic(code, message, context, nodeIndex)]);
}

/** Raises an `nx-ir-resource-limit` diagnostic that carries the limit reached. */
export function failLimit(limit: NxIrLimit, message: string, context?: EvalContext, nodeIndex?: number): never {
  throw new NxIrRuntimeError([{ ...diagnostic("nx-ir-resource-limit", message, context, nodeIndex), limit }]);
}

export function diagnostic(code: string, message: string, context?: EvalContext, nodeIndex?: number): NxIrDiagnostic {
  const output: { -readonly [K in keyof NxIrDiagnostic]: NxIrDiagnostic[K] } = { severity: "error", code, message };
  if (context !== undefined) {
    const identity = context.linked.module.identity;
    output.declaration = `${identity}::${context.declaration.name}`;
    const span = nodeIndex === undefined ? undefined : context.linked.module.artifact.nodeSpan(nodeIndex);
    if (span !== undefined) {
      output.source = { identity, start: span[0], end: span[1] };
    }
  }
  return output;
}
