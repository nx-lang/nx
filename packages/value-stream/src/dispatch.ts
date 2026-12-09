/**
 * Dispatch batches from the host's side: the action values a host sends back, and their encoder,
 * which writes the same bytes as the Rust crate's.
 */

import {
  CODE_BITS,
  ESCAPE,
  FLAG_RESET,
  MAGIC,
  NONE,
  OpCode,
  SMALL_INT_MAX,
  SMALL_INT_MIN,
  StreamError,
  Tag,
  VERSION
} from "./wire.js";

/**
 * An action value as a host builds it: strings inline, types by the session's wire ids. It holds no
 * nodes, handlers or functions.
 */
export type DispatchValue =
  | { readonly kind: "empty" }
  | { readonly kind: "bool"; readonly value: boolean }
  | { readonly kind: "int"; readonly value: bigint }
  | { readonly kind: "float"; readonly value: number }
  | { readonly kind: "string"; readonly value: string }
  | { readonly kind: "case"; readonly type: number; readonly index: number }
  | { readonly kind: "list"; readonly items: readonly DispatchValue[] }
  | { readonly kind: "record"; readonly type: number; readonly fields: readonly (readonly [number, DispatchValue])[] }
  | { readonly kind: "open"; readonly entries: readonly (readonly [string, DispatchValue])[] };

export interface DispatchInput {
  readonly epoch: number;
  readonly sequence: number;
  readonly dispatches: readonly { readonly token: number; readonly value: DispatchValue }[];
}

/** Compares two strings by code point, which is the order of their UTF-8 bytes. */
export function compareCodePoints(a: string, b: string): number {
  const length = Math.min(a.length, b.length);
  for (let i = 0; i < length; ) {
    const x = a.codePointAt(i)!;
    const y = b.codePointAt(i)!;
    if (x !== y) {
      return x < y ? -1 : 1;
    }
    i += x > 0xffff ? 2 : 1;
  }
  return a.length === b.length ? 0 : a.length < b.length ? -1 : 1;
}

const floatView = new DataView(new ArrayBuffer(8));
const littleEndian = new Uint8Array(new Uint32Array([1]).buffer)[0] === 1;
const encoder = new TextEncoder();

/**
 * Cells that finished writers gave back, for the next writers to take. Allocating a typed array
 * outside the engine's heap costs more than writing a small batch into one, so a writer starts
 * with the cells of one before it where it can.
 */
const spares: Uint32Array[] = [];
/** The most spare runs kept, and the longest run that is kept: 4 MiB of cells. */
const SPARES_MAX = 4;
const SPARE_CELLS_MAX = 1 << 20;
const NO_CELLS = new Uint32Array(0);

/**
 * A growable run of cells. A writer that has finished, or was released, holds no cells and writes
 * nothing more.
 */
export class CellWriter {
  cells: Uint32Array = spares.pop() ?? new Uint32Array(1024);
  length = 0;

  /** Makes room for `least` cells in all, keeping the cells written. */
  private grow(least: number): void {
    let size = Math.max(64, this.cells.length * 2);
    while (size < least) {
      size *= 2;
    }
    const grown = new Uint32Array(size);
    grown.set(this.cells.subarray(0, this.length));
    this.cells = grown;
  }

  push(cell: number): void {
    if (this.length === this.cells.length) {
      this.grow(this.length + 1);
    }
    this.cells[this.length++] = cell;
  }

  /** A packed cell: `code` and `operand`, or `code`, the escape and `operand` when it does not fit. */
  packed(code: number, operand: number): void {
    if (operand < ESCAPE) {
      this.push(code | (operand << CODE_BITS));
    } else {
      this.push(code | (ESCAPE << CODE_BITS));
      this.push(operand);
    }
  }

  /** An int: a small int when it fits in 28 bits, and otherwise the int tag and its i64. */
  pushInt(value: bigint): void {
    if (value >= BigInt(SMALL_INT_MIN) && value <= BigInt(SMALL_INT_MAX)) {
      this.push(Tag.smallInt | (Number(value) << CODE_BITS));
      return;
    }
    this.push(Tag.int);
    this.pushU64(value);
  }

  pushU64(value: bigint): void {
    const bits = BigInt.asUintN(64, value);
    this.push(Number(bits & 0xffffffffn));
    this.push(Number(bits >> 32n));
  }

  /** A float's bits, low cell first, with NaN canonical. */
  pushFloat(value: number): void {
    if (Number.isNaN(value)) {
      this.push(0);
      this.push(0x7ff80000);
      return;
    }
    floatView.setFloat64(0, value, true);
    this.push(floatView.getUint32(0, true));
    this.push(floatView.getUint32(4, true));
  }

  /** The header, with the cell count left to `finish`. */
  header(reset: boolean, direction: 0 | 1, epoch: number, sequence: number): void {
    this.push(MAGIC);
    this.push(VERSION);
    this.push(reset ? FLAG_RESET : 0);
    this.push(direction);
    this.push(epoch);
    this.push(sequence);
    this.push(0);
  }

  /** A string section: first id, count, byte length, UTF-16 end offsets and the padded blob. */
  strings(firstId: number, strings: readonly string[]): void {
    if (strings.length === 0) {
      this.push(NONE);
      this.push(0);
      return;
    }
    // One encoding of the strings joined, as a reader decodes them: a surrogate pair split
    // between two strings is one code point of the blob.
    const text = strings.join("");
    this.push(firstId);
    this.push(strings.length);
    const lengthAt = this.length;
    this.push(0);
    let end = 0;
    for (const s of strings) {
      end += s.length;
      this.push(end);
    }
    if (!littleEndian) {
      const blob = encoder.encode(text);
      this.cells[lengthAt] = blob.length;
      const padded = new Uint8Array(Math.ceil(blob.length / 4) * 4);
      padded.set(blob);
      const view = new DataView(padded.buffer);
      for (let i = 0; i < padded.length; i += 4) {
        this.push(view.getUint32(i, true));
      }
      return;
    }
    // The cells in memory are the batch's bytes, so the blob is encoded where it goes. A UTF-16
    // unit is at most three bytes of UTF-8.
    const most = Math.ceil((text.length * 3) / 4);
    if (this.length + most > this.cells.length) {
      this.grow(this.length + most);
    }
    const start = this.length * 4;
    const bytes = new Uint8Array(this.cells.buffer, this.cells.byteOffset, this.cells.byteLength);
    const { written } = encoder.encodeInto(text, bytes.subarray(start));
    const blobCells = Math.ceil(written / 4);
    // The cells may have held another batch: the padding is written, not assumed.
    for (let i = start + written; i < start + blobCells * 4; i++) {
      bytes[i] = 0;
    }
    this.cells[lengthAt] = written;
    this.length += blobCells;
  }

  /** The batch's bytes, with the header's cell count filled in. The writer is done with. */
  finish(): Uint8Array {
    this.cells[6] = this.length;
    let out: Uint8Array;
    if (littleEndian) {
      out = new Uint8Array(this.cells.buffer, this.cells.byteOffset, this.length * 4).slice();
    } else {
      out = new Uint8Array(this.length * 4);
      const view = new DataView(out.buffer);
      for (let i = 0; i < this.length; i++) {
        view.setUint32(i * 4, this.cells[i]!, true);
      }
    }
    this.release();
    return out;
  }

  /** Gives the cells back for another writer to take. The writer is done with. */
  release(): void {
    const cells = this.cells;
    this.cells = NO_CELLS;
    if (cells.length > 0 && cells.length <= SPARE_CELLS_MAX && spares.length < SPARES_MAX) {
      spares.push(cells);
    }
  }
}

class LocalStrings {
  readonly list: string[] = [];
  private readonly ids = new Map<string, number>();

  id(s: string): number {
    let id = this.ids.get(s);
    if (id === undefined) {
      id = this.list.length;
      this.ids.set(s, id);
      this.list.push(s);
    }
    return id;
  }
}

function writeValue(out: CellWriter, value: DispatchValue, strings: LocalStrings): void {
  switch (value.kind) {
    case "empty":
      out.push(Tag.empty);
      return;
    case "bool":
      out.push(Tag.bool | (value.value ? 1 << CODE_BITS : 0));
      return;
    case "int":
      out.pushInt(value.value);
      return;
    case "float":
      out.push(Tag.float);
      out.pushFloat(value.value);
      return;
    case "string":
      out.packed(Tag.string, strings.id(value.value));
      return;
    case "case":
      out.packed(Tag.case, value.index);
      out.push(value.type);
      return;
    case "list":
      if (value.items.length === 0) {
        out.push(Tag.empty);
        return;
      }
      out.packed(Tag.list, value.items.length);
      for (const item of value.items) {
        if (item.kind === "empty" || item.kind === "list") {
          throw new StreamError("a list item is never empty or a list");
        }
        writeValue(out, item, strings);
      }
      return;
    case "record": {
      const fields = [...value.fields].sort((a, b) => a[0] - b[0]);
      out.packed(Tag.record, fields.length);
      out.push(value.type);
      for (const [field, v] of fields) {
        out.push(field);
        writeValue(out, v, strings);
      }
      return;
    }
    case "open": {
      const entries = [...value.entries].sort((a, b) => compareCodePoints(a[0], b[0]));
      out.packed(Tag.open, entries.length);
      for (const [name, v] of entries) {
        out.push(strings.id(name));
        writeValue(out, v, strings);
      }
      return;
    }
  }
}

/**
 * Encodes a dispatch batch. Its string ids are local to the batch, from `0` in order of first use,
 * so the strings are collected while the ops are written and the section is put in front after.
 */
export function encodeDispatch(input: DispatchInput): Uint8Array {
  const strings = new LocalStrings();
  const ops = new CellWriter();
  ops.push(input.dispatches.length);
  for (const { token, value } of input.dispatches) {
    ops.packed(OpCode.dispatch, token);
    writeValue(ops, value, strings);
  }
  const out = new CellWriter();
  out.header(false, 1, input.epoch, input.sequence);
  out.strings(0, strings.list);
  for (let i = 0; i < ops.length; i++) {
    out.push(ops.cells[i]!);
  }
  ops.release();
  return out.finish();
}
