/**
 * The wire model of the NX value stream and its structural decoder. A batch is little-endian u32
 * cells: a seven-cell header, then the sections, each a list. `decodeBatch` checks structure only
 * (header, layout, op codes, value tags, operand shapes, no `none` where an id or count stands);
 * what a batch means against a session is the mirror's job.
 *
 * An op starts with an op word and a value with a tag cell. Both are packed cells: the low four bits
 * are the code (the op code or the value tag) and the high 28 bits an operand. Where the operand is a
 * u32 (a field, an id or a count), an operand of `ESCAPE` means it is the next cell instead, and an
 * encoder uses the escape exactly when the operand does not fit. A small int is a signed 28-bit
 * operand.
 */

export const MAGIC = 0x5343584e;
export const VERSION = 2;
export const NONE = 0xffffffff;
export const FLAG_RESET = 1;
export const HEADER_CELLS = 7;
/** The number of low bits of a packed cell that hold its code: an op code or a value tag. */
export const CODE_BITS = 4;
/** The mask of a packed cell's code. */
export const CODE_MASK = 0xf;
/** A packed cell's operand that says the operand is the next cell, which is then at least `ESCAPE`. */
export const ESCAPE = 0x0fffffff;
/** The least int a small int holds. */
export const SMALL_INT_MIN = -0x8000000;
/** The greatest int a small int holds. */
export const SMALL_INT_MAX = 0x7ffffff;

/** Value tags: the low four bits of a value's tag cell. Tags 14 and 15 are reserved. */
export const Tag = {
  absent: 0,
  empty: 1,
  bool: 2,
  int: 3,
  float: 4,
  string: 5,
  case: 6,
  node: 7,
  list: 8,
  record: 9,
  open: 10,
  handler: 11,
  function: 12,
  smallInt: 13
} as const;

/** Type kinds. */
export const TypeKind = {
  record: 0,
  union: 1,
  unionCase: 2,
  externalComponent: 3,
  authoredComponent: 4,
  element: 5,
  /** The reserved `$content` type of a deferred markup formula. */
  content: 6
} as const;

/** Value kinds of a field. */
export const ValueKind = {
  any: 0,
  bool: 1,
  int: 2,
  float: 3,
  string: 4,
  case: 5,
  node: 6,
  record: 7,
  handler: 8,
  function: 9
} as const;

/** Occurrences of a field. */
export const Occurrence = { one: 0, optional: 1, oneOrMore: 2, zeroOrMore: 3 } as const;

/** Element namespaces. */
export const Namespace = { html: 0, svg: 1, mathml: 2 } as const;

export const TYPE_FLAG_UPDATE = 1;
export const FIELD_FLAG_CONTENT = 1;

/**
 * Op codes: the low four bits of an op word. Codes 0, 14 and 15 are reserved. `dispatch` stands
 * only in a dispatch batch, so no code has two meanings.
 */
export const OpCode = {
  root: 1,
  create: 2,
  instance: 3,
  set: 4,
  setNamed: 5,
  listSplice: 6,
  listSet: 7,
  listMove: 8,
  free: 9,
  dispatch: 10,
  itemRealize: 11,
  itemIndex: 12,
  itemRelease: 13
} as const;

export const HoleKind = { value: 0, items: 1 } as const;

/** A value as decoded: string, type and node operands are ids. Ints are `bigint`. */
export type Value =
  | { readonly tag: "absent" }
  | { readonly tag: "empty" }
  | { readonly tag: "bool"; readonly value: boolean }
  | { readonly tag: "int"; readonly value: bigint }
  | { readonly tag: "float"; readonly value: number }
  | { readonly tag: "string"; readonly id: number }
  | { readonly tag: "case"; readonly type: number; readonly index: number }
  | { readonly tag: "node"; readonly id: number }
  | { readonly tag: "list"; readonly items: readonly Value[] }
  | { readonly tag: "record"; readonly type: number; readonly fields: readonly (readonly [number, Value])[] }
  | { readonly tag: "open"; readonly entries: readonly (readonly [number, Value])[] }
  | { readonly tag: "handler"; readonly token: number; readonly side: number; readonly action: number }
  | { readonly tag: "function"; readonly module: number; readonly name: number };

export interface Header {
  readonly reset: boolean;
  readonly direction: 0 | 1;
  readonly epoch: number;
  readonly sequence: number;
}

export interface FieldEntry {
  readonly name: number;
  readonly valueKind: number;
  readonly occurrence: number;
  readonly flags: number;
  readonly actionType: number | null;
}

export interface TypeEntry {
  readonly id: number;
  readonly kind: number;
  readonly flags: number;
  readonly module: number | null;
  readonly name: number;
  readonly ns: number;
  readonly union: number | null;
  readonly case: number | null;
  readonly fields: readonly FieldEntry[];
  readonly cases: readonly number[];
}

export interface StaticEntry {
  readonly field: number;
  readonly position: number | null;
  readonly value: Value;
}

export interface Tnode {
  readonly type: number;
  readonly addressable: boolean;
  readonly parent: number | null;
  readonly field: number | null;
  readonly position: number | null;
  readonly statics: readonly StaticEntry[];
}

export interface Hole {
  readonly tnode: number;
  readonly field: number;
  readonly position: number | null;
  readonly kind: number;
}

export interface TemplateEntry {
  readonly id: number;
  readonly tnodes: readonly Tnode[];
  readonly holes: readonly Hole[];
}

export type Op =
  | { readonly op: "root"; readonly value: Value }
  | {
      readonly op: "create";
      readonly node: number;
      readonly type: number | null;
      readonly fields: readonly (readonly [number, Value])[];
    }
  | { readonly op: "instance"; readonly base: number; readonly template: number; readonly values: readonly Value[] }
  | { readonly op: "set"; readonly node: number; readonly field: number; readonly value: Value }
  | { readonly op: "setNamed"; readonly node: number; readonly name: number; readonly value: Value }
  | {
      readonly op: "listSplice";
      readonly node: number;
      readonly field: number;
      readonly position: number;
      readonly remove: number;
      readonly values: readonly Value[];
    }
  | {
      readonly op: "listSet";
      readonly node: number;
      readonly field: number;
      readonly position: number;
      readonly value: Value;
    }
  | {
      readonly op: "listMove";
      readonly node: number;
      readonly field: number;
      readonly from: number;
      readonly to: number;
    }
  | { readonly op: "free"; readonly node: number }
  /**
   * Places `value` as the content of realized item `item` of field `field` of element `node`: a
   * new id realizes the item, a realized one has its content replaced.
   */
  | {
      readonly op: "itemRealize";
      readonly node: number;
      readonly field: number;
      readonly item: number;
      readonly index: number;
      readonly value: Value;
    }
  | { readonly op: "itemIndex"; readonly item: number; readonly index: number }
  | { readonly op: "itemRelease"; readonly item: number };

/** Whether an op is one of the realized-item ops. */
export function isItemOp(op: Op): boolean {
  return op.op === "itemRealize" || op.op === "itemIndex" || op.op === "itemRelease";
}

export interface StringSection {
  /** `NONE` when there are no strings. */
  readonly firstId: number;
  readonly strings: readonly string[];
}

export interface Batch {
  readonly header: Header;
  readonly strings: StringSection;
  readonly types: readonly TypeEntry[];
  readonly templates: readonly TemplateEntry[];
  readonly ops: readonly Op[];
  readonly frees: readonly (readonly [number, number])[];
}

export interface Dispatch {
  readonly token: number;
  readonly value: Value;
}

export interface DispatchBatch {
  readonly header: Header;
  readonly strings: StringSection;
  readonly dispatches: readonly Dispatch[];
}

/** A batch that fails structural or semantic validation. */
export class StreamError extends Error {
  constructor(message: string) {
    super(message);
    this.name = "StreamError";
  }
}

const littleEndian = new Uint8Array(new Uint32Array([1]).buffer)[0] === 1;

/** The cells of a batch. Input that is not four-byte aligned is copied first. */
export function cellsOf(bytes: Uint8Array | ArrayBuffer): Uint32Array {
  const view = bytes instanceof Uint8Array ? bytes : new Uint8Array(bytes);
  if (view.byteLength % 4 !== 0) {
    throw new StreamError(`a batch is a whole number of cells; ${view.byteLength} bytes is not`);
  }
  if (!littleEndian) {
    const cells = new Uint32Array(view.byteLength / 4);
    const data = new DataView(view.buffer, view.byteOffset, view.byteLength);
    for (let i = 0; i < cells.length; i++) {
      cells[i] = data.getUint32(i * 4, true);
    }
    return cells;
  }
  if (view.byteOffset % 4 !== 0) {
    return new Uint32Array(view.slice().buffer);
  }
  return new Uint32Array(view.buffer, view.byteOffset, view.byteLength / 4);
}

/** Splits batches written end to end by each header's cell count. */
export function splitBatches(bytes: Uint8Array): Uint8Array[] {
  const out: Uint8Array[] = [];
  let offset = 0;
  const data = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
  while (offset < bytes.byteLength) {
    if (bytes.byteLength - offset < HEADER_CELLS * 4) {
      throw new StreamError("a batch is shorter than its header");
    }
    const length = data.getUint32(offset + 24, true) * 4;
    if (length < HEADER_CELLS * 4 || offset + length > bytes.byteLength) {
      throw new StreamError(`a batch's cell count ${length / 4} is out of range`);
    }
    out.push(bytes.subarray(offset, offset + length));
    offset += length;
  }
  return out;
}

const decoder = new TextDecoder("utf-8", { ignoreBOM: true, fatal: true });
const floatView = new DataView(new ArrayBuffer(8));

/** The f64 a value's two cells hold. */
function floatOf(low: number, high: number): number {
  floatView.setUint32(0, low, true);
  floatView.setUint32(4, high, true);
  return floatView.getFloat64(0, true);
}

/** The 16 hex digits of a float's bits, with NaN canonical. */
export function floatHex(value: number): string {
  if (Number.isNaN(value)) {
    return "7ff8000000000000";
  }
  floatView.setFloat64(0, value, true);
  return floatView.getBigUint64(0, true).toString(16).padStart(16, "0");
}

/** The float whose bits are these 16 hex digits. */
export function floatFromHex(hex: string): number {
  floatView.setBigUint64(0, BigInt(`0x${hex}`), true);
  return floatView.getFloat64(0, true);
}

const enum Place {
  Field,
  Value,
  Nested,
  Item,
  Static,
  Dispatch
}

class Reader {
  pos = 0;
  constructor(readonly cells: Uint32Array) {}

  remaining(): number {
    return this.cells.length - this.pos;
  }

  cell(what: string): number {
    if (this.pos >= this.cells.length) {
      throw new StreamError(`the batch ends inside ${what}`);
    }
    return this.cells[this.pos++]!;
  }

  id(what: string): number {
    const cell = this.cell(what);
    if (cell === NONE) {
      throw new StreamError(`${what} is none at cell ${this.pos - 1}`);
    }
    return cell;
  }

  opt(what: string): number | null {
    const cell = this.cell(what);
    return cell === NONE ? null : cell;
  }

  count(what: string, minCells: number): number {
    const count = this.id(what);
    if (count * minCells > this.remaining()) {
      throw new StreamError(`${what} ${count} at cell ${this.pos - 1} runs past the batch`);
    }
    return count;
  }

  /**
   * A packed cell's u32 operand: the operand itself, or the next cell after the escape. The next
   * cell is an id or a count, so not `none`, and does not fit in the packed cell.
   */
  operand(operand: number, what: string): number {
    if (operand !== ESCAPE) {
      return operand;
    }
    const at = this.pos;
    const cell = this.id(what);
    if (cell < ESCAPE) {
      throw new StreamError(`${what} ${cell} at cell ${at} follows an escape but fits in the packed cell`);
    }
    return cell;
  }

  /** A packed cell's count operand, whose elements take at least `minCells` cells each. */
  operandCount(operand: number, what: string, minCells: number): number {
    const count = this.operand(operand, what);
    if (count * minCells > this.remaining()) {
      throw new StreamError(`${what} ${count} runs past the batch`);
    }
    return count;
  }

  flag(what: string): boolean {
    const cell = this.cell(what);
    if (cell > 1) {
      throw new StreamError(`${what} is ${cell}, not 0 or 1`);
    }
    return cell === 1;
  }
}

function readHeader(reader: Reader, direction: 0 | 1): Header {
  const magic = reader.cell("the header");
  if (magic !== MAGIC) {
    throw new StreamError(`bad magic 0x${magic.toString(16)}`);
  }
  const version = reader.cell("the header");
  if (version !== VERSION) {
    throw new StreamError(`unsupported version ${version}`);
  }
  const flags = reader.cell("the header");
  if ((flags & ~FLAG_RESET) !== 0) {
    throw new StreamError(`reserved flag bits are set: 0x${flags.toString(16)}`);
  }
  const dir = reader.cell("the header");
  if (dir > 1) {
    throw new StreamError(`unknown direction ${dir}`);
  }
  if (dir !== direction) {
    throw new StreamError(`expected a ${direction === 0 ? "producer" : "dispatch"} batch, got direction ${dir}`);
  }
  const epoch = reader.cell("the header");
  const sequence = reader.cell("the header");
  const count = reader.cell("the header");
  if (count !== reader.cells.length) {
    throw new StreamError(`the header's cell count is ${count}, the batch has ${reader.cells.length}`);
  }
  const reset = (flags & FLAG_RESET) !== 0;
  if (reset && sequence !== 0) {
    throw new StreamError(`a reset batch has sequence ${sequence}, not 0`);
  }
  return { reset, direction: dir as 0 | 1, epoch, sequence };
}

function isHighSurrogate(code: number): boolean {
  return code >= 0xd800 && code <= 0xdbff;
}

function isLowSurrogate(code: number): boolean {
  return code >= 0xdc00 && code <= 0xdfff;
}

/**
 * The new-strings section: one `TextDecoder` call for the whole blob, with `ignoreBOM` and `fatal`,
 * then a cut at each UTF-16 end offset.
 */
function readStrings(reader: Reader): StringSection {
  const firstId = reader.cell("the string section");
  const count = reader.count("the string count", 1);
  if (count === 0) {
    if (firstId !== NONE) {
      throw new StreamError("an empty string section's first id is not none");
    }
    return { firstId: NONE, strings: [] };
  }
  if (firstId === NONE) {
    throw new StreamError("a string section with strings has first id none");
  }
  if (firstId + count > NONE) {
    throw new StreamError("the string ids run past the id space");
  }
  const byteLength = reader.id("the string blob length");
  const endsAt = reader.pos;
  if (count > reader.remaining()) {
    throw new StreamError("the string end offsets run past the batch");
  }
  reader.pos += count;
  const blobCells = Math.ceil(byteLength / 4);
  if (blobCells > reader.remaining()) {
    throw new StreamError("the string blob runs past the batch");
  }
  const cells = reader.cells;
  const bytes = new Uint8Array(cells.buffer, cells.byteOffset + reader.pos * 4, blobCells * 4);
  for (let i = byteLength; i < blobCells * 4; i++) {
    if (bytes[i] !== 0) {
      throw new StreamError("the string blob's padding is not zero");
    }
  }
  reader.pos += blobCells;
  let text: string;
  try {
    text = decoder.decode(bytes.subarray(0, byteLength));
  } catch {
    throw new StreamError("the string blob is not valid UTF-8");
  }
  const last = cells[endsAt + count - 1]!;
  if (last !== text.length) {
    throw new StreamError(`the last string end offset is ${last}, the blob has ${text.length} UTF-16 units`);
  }
  const strings = new Array<string>(count);
  let start = 0;
  for (let i = 0; i < count; i++) {
    const end = cells[endsAt + i]!;
    if (end < start) {
      throw new StreamError("string end offsets decrease");
    }
    if (end > text.length) {
      throw new StreamError(`a string end offset is ${end}, past the blob's ${text.length} UTF-16 units`);
    }
    if (
      end > 0 &&
      end < text.length &&
      isHighSurrogate(text.charCodeAt(end - 1)) &&
      isLowSurrogate(text.charCodeAt(end))
    ) {
      throw new StreamError("a string end offset splits a surrogate pair");
    }
    strings[i] = text.substring(start, end);
    start = end;
  }
  return { firstId, strings };
}

const ABSENT: Value = { tag: "absent" };
const EMPTY: Value = { tag: "empty" };
const TRUE: Value = { tag: "bool", value: true };
const FALSE: Value = { tag: "bool", value: false };

function nested(place: Place): Place {
  return place === Place.Static || place === Place.Dispatch ? place : Place.Nested;
}

function noOperand(at: number, operand: number, what: string): void {
  if (operand !== 0) {
    throw new StreamError(`${what} at cell ${at} sets reserved bits: operand 0x${operand.toString(16)}`);
  }
}

function readValue(reader: Reader, place: Place, depth: number): Value {
  if (depth > 512) {
    throw new StreamError("values nest deeper than 512");
  }
  const at = reader.pos;
  const cell = reader.cell("a value");
  const tag = cell & CODE_MASK;
  const operand = cell >>> CODE_BITS;
  let value: Value;
  switch (tag) {
    case Tag.absent:
      noOperand(at, operand, "absent");
      if (place !== Place.Field) {
        throw new StreamError(`absent at cell ${at}, where only a field's value may be absent`);
      }
      return ABSENT;
    case Tag.empty:
      noOperand(at, operand, "empty");
      value = EMPTY;
      break;
    case Tag.bool:
      if (operand > 1) {
        throw new StreamError(`a bool at cell ${at} is ${operand}, not 0 or 1`);
      }
      value = operand === 1 ? TRUE : FALSE;
      break;
    case Tag.smallInt:
      value = { tag: "int", value: BigInt((cell | 0) >> CODE_BITS) };
      break;
    case Tag.int: {
      noOperand(at, operand, "an int");
      const low = reader.cell("an int");
      const high = reader.cell("an int");
      const int = BigInt.asIntN(64, (BigInt(high) << 32n) | BigInt(low));
      if (int >= BigInt(SMALL_INT_MIN) && int <= BigInt(SMALL_INT_MAX)) {
        throw new StreamError(`an int at cell ${at} is ${int}, which is sent as a small int`);
      }
      value = { tag: "int", value: int };
      break;
    }
    case Tag.float: {
      noOperand(at, operand, "a float");
      const low = reader.cell("a float");
      const high = reader.cell("a float");
      const float = floatOf(low, high);
      if (Number.isNaN(float) && (low !== 0 || high !== 0x7ff80000)) {
        throw new StreamError(`a NaN at cell ${at} is not canonical`);
      }
      value = { tag: "float", value: float };
      break;
    }
    case Tag.string:
      value = { tag: "string", id: reader.operand(operand, "a string id") };
      break;
    case Tag.case: {
      const index = reader.operand(operand, "a case index");
      value = { tag: "case", type: reader.id("a case's type"), index };
      break;
    }
    case Tag.node:
      if (place === Place.Static || place === Place.Dispatch) {
        throw new StreamError(`a node at cell ${at} where nodes are not allowed`);
      }
      value = { tag: "node", id: reader.operand(operand, "a node id") };
      break;
    case Tag.list: {
      const count = reader.operandCount(operand, "a list count", 1);
      if (count === 0) {
        throw new StreamError(`a list at cell ${at} has no items; the empty value is tag 1`);
      }
      const itemPlace = place === Place.Static || place === Place.Dispatch ? place : Place.Item;
      const items = new Array<Value>(count);
      for (let i = 0; i < count; i++) {
        const item = readValue(reader, itemPlace, depth + 1);
        // Everywhere, statics and dispatch values included, a list item is never empty or a list.
        if (item.tag === "empty" || item.tag === "list") {
          throw new StreamError(`a list item in the list at cell ${at} is empty or a list`);
        }
        items[i] = item;
      }
      value = { tag: "list", items };
      break;
    }
    case Tag.record: {
      const count = reader.operandCount(operand, "a record's field count", 2);
      const type = reader.id("a record's type");
      const fields = new Array<readonly [number, Value]>(count);
      let last = -1;
      for (let i = 0; i < count; i++) {
        const field = reader.id("a record field");
        if (field <= last) {
          throw new StreamError(`a record's fields at cell ${at} are not ascending`);
        }
        last = field;
        fields[i] = [field, readValue(reader, nested(place), depth + 1)];
      }
      value = { tag: "record", type, fields };
      break;
    }
    case Tag.open: {
      const count = reader.operandCount(operand, "an open record's entry count", 2);
      const entries = new Array<readonly [number, Value]>(count);
      for (let i = 0; i < count; i++) {
        const name = reader.id("an open record name");
        entries[i] = [name, readValue(reader, nested(place), depth + 1)];
      }
      value = { tag: "open", entries };
      break;
    }
    case Tag.handler: {
      if (place === Place.Static || place === Place.Dispatch) {
        throw new StreamError(`a handler at cell ${at} where handlers are not allowed`);
      }
      const token = reader.operand(operand, "a handler token");
      const side = reader.cell("a handler side");
      if (side > 1) {
        throw new StreamError(`a handler side is ${side}, not 0 or 1`);
      }
      value = { tag: "handler", token, side, action: reader.id("a handler's action type") };
      break;
    }
    case Tag.function: {
      if (place === Place.Dispatch) {
        throw new StreamError(`a function at cell ${at} in a dispatch value`);
      }
      const module = reader.operand(operand, "a function's module");
      value = { tag: "function", module, name: reader.id("a function's name") };
      break;
    }
    default:
      throw new StreamError(`unknown value tag ${tag} at cell ${at}`);
  }
  if (place === Place.Item && (value.tag === "empty" || value.tag === "list")) {
    throw new StreamError(`a list item at cell ${at} is empty or a list`);
  }
  return value;
}

function readType(reader: Reader): TypeEntry {
  const id = reader.id("a type id");
  const kind = reader.cell("a type kind");
  if (kind > TypeKind.content) {
    throw new StreamError(`type ${id} has unknown kind ${kind}`);
  }
  const flags = reader.cell("a type's flags");
  if ((flags & ~TYPE_FLAG_UPDATE) !== 0) {
    throw new StreamError(`type ${id} sets reserved flag bits`);
  }
  const module = reader.opt("a type's module");
  const name = reader.id("a type's name");
  const ns = reader.cell("a type's namespace");
  if (ns > Namespace.mathml || (kind !== TypeKind.element && ns !== Namespace.html)) {
    throw new StreamError(`type ${id} has namespace ${ns}`);
  }
  if ((kind === TypeKind.element || kind === TypeKind.content) !== (module === null)) {
    throw new StreamError(
      `type ${id}: an element or the content type has module none, and every other kind has a module`
    );
  }
  const union = reader.opt("a type's union");
  const kase = reader.opt("a type's case");
  if ((kind === TypeKind.unionCase) !== (union !== null && kase !== null) || (union === null) !== (kase === null)) {
    throw new StreamError(`type ${id}: union and case are present exactly on a union-case type`);
  }
  const count = reader.count("a type's field count", 5);
  const fields = new Array<FieldEntry>(count);
  for (let i = 0; i < count; i++) {
    const fieldName = reader.id("a field name");
    const valueKind = reader.cell("a field's value kind");
    if (valueKind > ValueKind.function) {
      throw new StreamError(`type ${id} has a field of unknown value kind ${valueKind}`);
    }
    const occurrence = reader.cell("a field's occurrence");
    if (occurrence > Occurrence.zeroOrMore) {
      throw new StreamError(`type ${id} has a field of unknown occurrence ${occurrence}`);
    }
    const fieldFlags = reader.cell("a field's flags");
    if ((fieldFlags & ~FIELD_FLAG_CONTENT) !== 0) {
      throw new StreamError(`type ${id} has a field with reserved flag bits set`);
    }
    const actionType = reader.opt("a field's action type");
    if ((actionType !== null) !== (valueKind === ValueKind.handler)) {
      throw new StreamError(`type ${id}: a field names an action type exactly when it is a handler field`);
    }
    fields[i] = { name: fieldName, valueKind, occurrence, flags: fieldFlags, actionType };
  }
  const caseCount = reader.count("a type's case count", 1);
  if (caseCount > 0 && kind !== TypeKind.union) {
    throw new StreamError(`type ${id} lists cases but is not a union`);
  }
  const cases = new Array<number>(caseCount);
  for (let i = 0; i < caseCount; i++) {
    cases[i] = reader.id("a case name");
  }
  return { id, kind, flags, module, name, ns, union, case: kase, fields, cases };
}

function positionKey(position: number | null): number {
  return position === null ? -1 : position;
}

function readTemplate(reader: Reader): TemplateEntry {
  const id = reader.id("a template id");
  const count = reader.count("a template's tnode count", 6);
  if (count === 0) {
    throw new StreamError(`template ${id} has no tnodes`);
  }
  const tnodes = new Array<Tnode>(count);
  for (let index = 0; index < count; index++) {
    const type = reader.id("a tnode's type");
    const addressable = reader.flag("a tnode's addressable flag");
    const parent = reader.opt("a tnode's parent");
    const field = reader.opt("a tnode's field");
    const position = reader.opt("a tnode's position");
    if (index === 0) {
      if (parent !== null || field !== null || position !== null) {
        throw new StreamError(`template ${id}'s root has a parent, field or position`);
      }
    } else if (parent === null || parent >= index || field === null) {
      throw new StreamError(`template ${id}: tnode ${index} needs an earlier parent and a field`);
    }
    const staticCount = reader.count("a tnode's static count", 3);
    const statics = new Array<StaticEntry>(staticCount);
    for (let i = 0; i < staticCount; i++) {
      const staticField = reader.id("a static's field");
      const staticPosition = reader.opt("a static's position");
      statics[i] = { field: staticField, position: staticPosition, value: readValue(reader, Place.Static, 0) };
      if (i > 0) {
        const previous = statics[i - 1]!;
        if (
          previous.field > staticField ||
          (previous.field === staticField && positionKey(previous.position) >= positionKey(staticPosition))
        ) {
          throw new StreamError(`template ${id}: tnode ${index}'s statics are not sorted`);
        }
      }
    }
    tnodes[index] = { type, addressable, parent, field, position, statics };
  }
  const holeCount = reader.count("a template's hole count", 4);
  const holes = new Array<Hole>(holeCount);
  for (let i = 0; i < holeCount; i++) {
    const tnode = reader.id("a hole's tnode");
    if (tnode >= count) {
      throw new StreamError(`template ${id}: a hole names tnode ${tnode}, out of range`);
    }
    const field = reader.id("a hole's field");
    const position = reader.opt("a hole's position");
    const kind = reader.cell("a hole's kind");
    if (kind === HoleKind.value && position !== null) {
      throw new StreamError(`template ${id}: a value hole has a position`);
    }
    if (kind === HoleKind.items && position === null) {
      throw new StreamError(`template ${id}: an items hole has no position`);
    }
    if (kind > HoleKind.items) {
      throw new StreamError(`template ${id}: unknown hole kind ${kind}`);
    }
    holes[i] = { tnode, field, position, kind };
    if (i > 0) {
      const p = holes[i - 1]!;
      const before =
        p.tnode < tnode ||
        (p.tnode === tnode &&
          (p.field < field || (p.field === field && positionKey(p.position) < positionKey(position))));
      if (!before) {
        throw new StreamError(`template ${id}: holes are not sorted`);
      }
    }
  }
  for (let index = 0; index < count; index++) {
    const holds = holes.some((h) => h.tnode === index);
    if (tnodes[index]!.addressable !== (index === 0 || holds)) {
      throw new StreamError(
        `template ${id}: tnode ${index} is addressable exactly when it is the root or holds a hole`
      );
    }
  }
  return { id, tnodes, holes };
}

function readOp(reader: Reader): Op {
  const at = reader.pos;
  const word = reader.cell("an op");
  const code = word & CODE_MASK;
  const operand = word >>> CODE_BITS;
  switch (code) {
    case OpCode.root:
      noOperand(at, operand, "ROOT");
      return { op: "root", value: readValue(reader, Place.Value, 0) };
    case OpCode.create: {
      const count = reader.operandCount(operand, "CREATE's field count", 2);
      const node = reader.id("CREATE's node");
      const type = reader.opt("CREATE's type");
      const fields = new Array<readonly [number, Value]>(count);
      for (let i = 0; i < count; i++) {
        const field = reader.id("a CREATE field");
        if (type !== null && i > 0 && field <= fields[i - 1]![0]) {
          throw new StreamError(`CREATE at cell ${at}: fields are not ascending`);
        }
        fields[i] = [field, readValue(reader, Place.Value, 0)];
      }
      return { op: "create", node, type, fields };
    }
    case OpCode.instance: {
      const template = reader.operand(operand, "INSTANCE's template");
      const base = reader.id("INSTANCE's base");
      const count = reader.count("INSTANCE's hole count", 1);
      const values = new Array<Value>(count);
      for (let i = 0; i < count; i++) {
        values[i] = readValue(reader, Place.Field, 0);
      }
      return { op: "instance", base, template, values };
    }
    case OpCode.set: {
      const field = reader.operand(operand, "SET's field");
      return { op: "set", node: reader.id("SET's node"), field, value: readValue(reader, Place.Field, 0) };
    }
    case OpCode.setNamed: {
      const name = reader.operand(operand, "SET_NAMED's name");
      return { op: "setNamed", node: reader.id("SET_NAMED's node"), name, value: readValue(reader, Place.Field, 0) };
    }
    case OpCode.listSplice: {
      const field = reader.operand(operand, "LIST_SPLICE's field");
      const node = reader.id("LIST_SPLICE's node");
      const position = reader.id("LIST_SPLICE's position");
      const remove = reader.id("LIST_SPLICE's remove count");
      const count = reader.count("LIST_SPLICE's insert count", 1);
      const values = new Array<Value>(count);
      for (let i = 0; i < count; i++) {
        values[i] = readValue(reader, Place.Item, 0);
      }
      return { op: "listSplice", node, field, position, remove, values };
    }
    case OpCode.listSet: {
      const field = reader.operand(operand, "LIST_SET's field");
      return {
        op: "listSet",
        node: reader.id("LIST_SET's node"),
        field,
        position: reader.id("LIST_SET's position"),
        value: readValue(reader, Place.Item, 0)
      };
    }
    case OpCode.listMove: {
      const field = reader.operand(operand, "LIST_MOVE's field");
      return {
        op: "listMove",
        node: reader.id("LIST_MOVE's node"),
        field,
        from: reader.id("LIST_MOVE's from"),
        to: reader.id("LIST_MOVE's to")
      };
    }
    case OpCode.free:
      return { op: "free", node: reader.operand(operand, "FREE's node") };
    case OpCode.itemRealize: {
      const field = reader.operand(operand, "ITEM_REALIZE's field");
      return {
        op: "itemRealize",
        node: reader.id("ITEM_REALIZE's node"),
        field,
        item: reader.id("ITEM_REALIZE's item"),
        index: reader.id("ITEM_REALIZE's index"),
        value: readValue(reader, Place.Value, 0)
      };
    }
    case OpCode.itemIndex:
      noOperand(at, operand, "ITEM_INDEX");
      return { op: "itemIndex", item: reader.id("ITEM_INDEX's item"), index: reader.id("ITEM_INDEX's index") };
    case OpCode.itemRelease:
      noOperand(at, operand, "ITEM_RELEASE");
      return { op: "itemRelease", item: reader.id("ITEM_RELEASE's item") };
    default:
      throw new StreamError(`unknown op code ${code} at cell ${at}`);
  }
}

/** The realized-item ops by their wire names. */
export const ITEM_OP_NAMES = { itemRealize: "ITEM_REALIZE", itemIndex: "ITEM_INDEX", itemRelease: "ITEM_RELEASE" } as const;

/** Decodes a producer batch, validating its structure. */
export function decodeBatch(bytes: Uint8Array | ArrayBuffer): Batch {
  const reader = new Reader(cellsOf(bytes));
  const header = readHeader(reader, 0);
  const strings = readStrings(reader);
  const typeCount = reader.count("the type count", 10);
  const types = new Array<TypeEntry>(typeCount);
  for (let i = 0; i < typeCount; i++) {
    types[i] = readType(reader);
  }
  const templateCount = reader.count("the template count", 3);
  const templates = new Array<TemplateEntry>(templateCount);
  for (let i = 0; i < templateCount; i++) {
    templates[i] = readTemplate(reader);
  }
  const opCount = reader.count("the op count", 1);
  const ops = new Array<Op>(opCount);
  for (let i = 0; i < opCount; i++) {
    const op = readOp(reader);
    if (header.reset && isItemOp(op)) {
      throw new StreamError(`a reset batch holds ${ITEM_OP_NAMES[op.op as keyof typeof ITEM_OP_NAMES]}`);
    }
    ops[i] = op;
  }
  const freeCount = reader.count("the free count", 2);
  const frees = new Array<readonly [number, number]>(freeCount);
  for (let i = 0; i < freeCount; i++) {
    const first = reader.id("a freed range's first id");
    const count = reader.id("a freed range's count");
    if (count === 0 || first + count > NONE) {
      throw new StreamError(`the freed range (${first}, ${count}) is empty or out of range`);
    }
    frees[i] = [first, count];
  }
  if (reader.remaining() !== 0) {
    throw new StreamError(`${reader.remaining()} cells follow the free section`);
  }
  return { header, strings, types, templates, ops, frees };
}

function stringsWithin(value: Value, count: number): boolean {
  switch (value.tag) {
    case "string":
      return value.id < count;
    case "list":
      return value.items.every((v) => stringsWithin(v, count));
    case "record":
      return value.fields.every(([, v]) => stringsWithin(v, count));
    case "open":
      return value.entries.every(([name, v]) => name < count && stringsWithin(v, count));
    default:
      return true;
  }
}

/** Decodes a dispatch batch, validating its structure. */
export function decodeDispatch(bytes: Uint8Array | ArrayBuffer): DispatchBatch {
  const reader = new Reader(cellsOf(bytes));
  const header = readHeader(reader, 1);
  if (header.reset) {
    throw new StreamError("a dispatch batch cannot reset the session");
  }
  const strings = readStrings(reader);
  if (strings.strings.length > 0 && strings.firstId !== 0) {
    throw new StreamError("a dispatch batch's string ids start at 0");
  }
  const count = reader.count("the dispatch count", 2);
  const dispatches = new Array<Dispatch>(count);
  for (let i = 0; i < count; i++) {
    const at = reader.pos;
    const word = reader.cell("a dispatch op");
    const code = word & CODE_MASK;
    if (code !== OpCode.dispatch) {
      throw new StreamError(`op code ${code} at cell ${at} in a dispatch batch`);
    }
    const token = reader.operand(word >>> CODE_BITS, "a dispatch token");
    const value = readValue(reader, Place.Dispatch, 0);
    if (!stringsWithin(value, strings.strings.length)) {
      throw new StreamError(`a dispatch value at cell ${at} names a string outside the batch`);
    }
    dispatches[i] = { token, value };
  }
  if (reader.remaining() !== 0) {
    throw new StreamError(`${reader.remaining()} cells follow the dispatch ops`);
  }
  return { header, strings, dispatches };
}
