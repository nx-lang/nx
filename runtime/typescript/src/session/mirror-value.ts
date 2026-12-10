/**
 * The stage 1 reading of a render: the first batch applied to a host mirror, and the mirror's
 * root read in the runtime's canonical host form.
 *
 * <para>`renderOnce` builds its value with the value sink (`value-sink.ts`) and reads no batch.
 * This reading is kept for the package's tests, which compare the two for every render-once
 * record, and is part of the metered build alone.</para>
 */

import {
  FIELD_FLAG_CONTENT, HostMirror, Occurrence, TYPE_FLAG_UPDATE, TypeKind, type MType, type MValue,
} from "@nx-lang/value-stream";

import type { NxCanonicalValue } from "../host.js";
import { fail } from "../image.js";

/** The value a host mirror reads from the first batch `batch`. */
export function mirrorValue(batch: Uint8Array): NxCanonicalValue {
  const mirror = new HostMirror();
  try {
    mirror.apply(batch);
  } catch (error) {
    fail("nx-ir-templates", `The rendered output is not a value stream: ${error instanceof Error ? error.message : String(error)}.`);
  }
  return mirror.root === null ? [] : read(mirror, mirror.root);
}


/**
 * Sets an own enumerable property, as `JSON.parse` does. A plain assignment to `__proto__` would
 * set the prototype and drop the field, so that one name is defined; every other is assigned,
 * which on an object literal is the same property and costs a tenth of defining it.
 */
function setOwn(target: Record<string, NxCanonicalValue>, name: string, value: NxCanonicalValue): void {
  if (name === "__proto__") {
    Object.defineProperty(target, name, { value, enumerable: true, writable: true, configurable: true });
  } else {
    target[name] = value;
  }
}

function read(mirror: HostMirror, value: MValue): NxCanonicalValue {
  switch (value.k) {
    case "empty":
      return [];
    case "bool":
      return value.v;
    case "int":
      return Number(value.v);
    case "float":
      return value.v;
    case "string":
      return value.v;
    case "case":
      return mirror.types[value.type]!.cases[value.index]!;
    case "node": {
      const node = mirror.node(value.key)!;
      if (node.type === null) {
        return readOpen(mirror, node.named.entries());
      }
      // A node's fields are read in field order, whatever order the batch set them in.
      const type = mirror.types[node.type]!;
      const out: Record<string, NxCanonicalValue> = { $type: type.name };
      const fields = node.fields;
      if (fields.size === 1) {
        for (const [field, held] of fields) {
          readField(mirror, out, type, field, held);
        }
        return out;
      }
      const indices = Array.from(fields.keys()).sort(ascending);
      for (let at = 0; at < indices.length; at += 1) {
        readField(mirror, out, type, indices[at]!, fields.get(indices[at]!)!);
      }
      return out;
    }
    case "list":
      return readItems(mirror, value.items);
    case "record": {
      const type = mirror.types[value.type]!;
      const out: Record<string, NxCanonicalValue> = { $type: type.name };
      for (const [field, held] of value.fields) {
        readField(mirror, out, type, field, held);
      }
      return out;
    }
    case "open":
      return readOpen(mirror, value.entries);
    case "handler":
      return { $type: "ActionHandler", action: mirror.types[value.action]!.name, token: String(value.token) };
    case "function":
      return { $type: "Function", module: value.module, name: value.name };
  }
}

const ascending = (left: number, right: number): number => left - right;

function readItems(mirror: HostMirror, items: readonly MValue[]): NxCanonicalValue[] {
  const out = new Array<NxCanonicalValue>(items.length);
  for (let at = 0; at < items.length; at += 1) {
    out[at] = read(mirror, items[at]!);
  }
  return out;
}

/** Reads one field of a record into `out`, shaped as the mirror's own reads shape it. */
function readField(mirror: HostMirror, out: Record<string, NxCanonicalValue>, type: MType, field: number, value: MValue): void {
  const declared = type.fields[field]!;
  const content = (declared.flags & FIELD_FLAG_CONTENT) !== 0;
  if (value.k === "empty") {
    if ((type.flags & TYPE_FLAG_UPDATE) !== 0) {
      setOwn(out, declared.name, null);
      return;
    }
    if (content) {
      return;
    }
  }
  if (value.k === "list") {
    const single = (type.kind === TypeKind.element && content)
      || declared.occurrence === Occurrence.one || declared.occurrence === Occurrence.optional;
    setOwn(out, declared.name, single && value.items.length === 1 ? read(mirror, value.items[0]!) : readItems(mirror, value.items));
    return;
  }
  setOwn(out, declared.name, read(mirror, value));
}

function readOpen(mirror: HostMirror, entries: Iterable<readonly [string, MValue]>): NxCanonicalValue {
  const out: Record<string, NxCanonicalValue> = {};
  for (const [name, value] of entries) {
    setOwn(out, name, read(mirror, value));
  }
  return out;
}
