/**
 * Helpers that build batches for the DOM tests and read the golden streams. The DOM tests use every
 * helper here. `packages/change-stream/test/support.ts` holds the same helpers for the core's tests:
 * change the goldens' layout or file naming in both.
 */

import { readFileSync } from "node:fs";
import {
  encodeBatch,
  FIELD_FLAG_CONTENT,
  Occurrence,
  TypeKind,
  ValueKind,
  type Batch,
  type FieldEntry,
  type Op,
  type TemplateEntry,
  type TypeEntry,
  type Value
} from "@nx-lang/change-stream";

/** The golden streams' directory. */
export const goldensDir = new URL("../../../../specs/change-stream/", import.meta.url);

export function readJson(url: URL): Record<string, unknown> {
  return JSON.parse(readFileSync(url, "utf8")) as Record<string, unknown>;
}

/** A golden's file name: `/` as `__` and `::` as `--`. */
export function goldenFile(name: string): string {
  return `${name.replaceAll("/", "__").replaceAll("::", "--")}.nxcs`;
}

export interface FieldSpec {
  readonly name: string;
  readonly kind?: number;
  readonly occurrence?: number;
  readonly content?: boolean;
  readonly action?: number;
}

/** Builds a session's batches, giving strings ids in order of first use. */
export class Session {
  private readonly ids = new Map<string, number>();
  private pending: string[] = [];
  private firstPending = 0;
  private sequence = 0;

  /** A session whose reset batch has epoch `epoch`. */
  constructor(readonly epoch = 0) {}

  str(s: string): number {
    let id = this.ids.get(s);
    if (id === undefined) {
      id = this.ids.size;
      this.ids.set(s, id);
      this.pending.push(s);
    }
    return id;
  }

  string(s: string): Value {
    return { tag: "string", id: this.str(s) };
  }

  type(id: number, kind: number, name: string, fields: readonly FieldSpec[], ns = 0): TypeEntry {
    const entries: FieldEntry[] = fields.map((f) => ({
      name: this.str(f.name),
      valueKind: f.kind ?? (f.content ? ValueKind.any : ValueKind.string),
      occurrence: f.occurrence ?? (f.content ? Occurrence.zeroOrMore : Occurrence.optional),
      flags: f.content ? FIELD_FLAG_CONTENT : 0,
      actionType: f.action ?? null
    }));
    const module = kind === TypeKind.element ? null : this.str("main.nx");
    return {
      id,
      kind,
      flags: 0,
      module,
      name: this.str(name),
      ns,
      union: null,
      case: null,
      fields: entries,
      cases: []
    };
  }

  element(id: number, tag: string, fields: readonly FieldSpec[], ns = 0): TypeEntry {
    return this.type(id, TypeKind.element, tag, fields, ns);
  }

  batch(parts: {
    reset?: boolean;
    types?: readonly TypeEntry[];
    templates?: readonly TemplateEntry[];
    ops?: readonly Op[];
  }): Uint8Array {
    const reset = parts.reset ?? false;
    const batch: Batch = {
      header: { reset, direction: 0, epoch: this.epoch, sequence: this.sequence++ },
      strings: { firstId: this.pending.length === 0 ? 0xffffffff : this.firstPending, strings: this.pending },
      types: parts.types ?? [],
      templates: parts.templates ?? [],
      ops: parts.ops ?? [],
      frees: []
    };
    this.firstPending = this.ids.size;
    this.pending = [];
    return encodeBatch(batch);
  }
}

export const node = (id: number): Value => ({ tag: "node", id });
export const list = (...items: Value[]): Value => ({ tag: "list", items });
export const bool = (value: boolean): Value => ({ tag: "bool", value });
export const int = (value: bigint): Value => ({ tag: "int", value });
export const float = (value: number): Value => ({ tag: "float", value });
