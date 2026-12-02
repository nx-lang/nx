/**
 * Dispatch batches from the host's side: the action values a host sends back, and their encoder,
 * which writes the same bytes as the Rust crate's.
 */

import { FLAG_RESET, MAGIC, NONE, OpCode, StreamError, VERSION } from "./wire.js";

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

/** A growable run of cells. */
export class CellWriter {
  cells = new Uint32Array(64);
  length = 0;

  push(cell: number): void {
    if (this.length === this.cells.length) {
      const grown = new Uint32Array(this.cells.length * 2);
      grown.set(this.cells);
      this.cells = grown;
    }
    this.cells[this.length++] = cell >>> 0;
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
    const blob = new TextEncoder().encode(strings.join(""));
    this.push(firstId);
    this.push(strings.length);
    this.push(blob.length);
    let end = 0;
    for (const s of strings) {
      end += s.length;
      this.push(end);
    }
    const padded = new Uint8Array(Math.ceil(blob.length / 4) * 4);
    padded.set(blob);
    const view = new DataView(padded.buffer);
    for (let i = 0; i < padded.length; i += 4) {
      this.push(view.getUint32(i, true));
    }
  }

  /** The batch's bytes, with the header's cell count filled in. */
  finish(): Uint8Array {
    this.cells[6] = this.length;
    const out = new Uint8Array(this.length * 4);
    const view = new DataView(out.buffer);
    for (let i = 0; i < this.length; i++) {
      view.setUint32(i * 4, this.cells[i]!, true);
    }
    return out;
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
      out.push(1);
      return;
    case "bool":
      out.push(2);
      out.push(value.value ? 1 : 0);
      return;
    case "int":
      out.push(3);
      out.pushU64(value.value);
      return;
    case "float":
      out.push(4);
      out.pushFloat(value.value);
      return;
    case "string":
      out.push(5);
      out.push(strings.id(value.value));
      return;
    case "case":
      out.push(6);
      out.push(value.type);
      out.push(value.index);
      return;
    case "list":
      if (value.items.length === 0) {
        out.push(1);
        return;
      }
      out.push(8);
      out.push(value.items.length);
      for (const item of value.items) {
        if (item.kind === "empty" || item.kind === "list") {
          throw new StreamError("a list item is never empty or a list");
        }
        writeValue(out, item, strings);
      }
      return;
    case "record": {
      const fields = [...value.fields].sort((a, b) => a[0] - b[0]);
      out.push(9);
      out.push(value.type);
      out.push(fields.length);
      for (const [field, v] of fields) {
        out.push(field);
        writeValue(out, v, strings);
      }
      return;
    }
    case "open": {
      const entries = [...value.entries].sort((a, b) => compareCodePoints(a[0], b[0]));
      out.push(10);
      out.push(entries.length);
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
    ops.push(OpCode.dispatch);
    ops.push(token);
    writeValue(ops, value, strings);
  }
  const out = new CellWriter();
  out.header(false, 1, input.epoch, input.sequence);
  out.strings(0, strings.list);
  for (let i = 0; i < ops.length; i++) {
    out.push(ops.cells[i]!);
  }
  return out.finish();
}
