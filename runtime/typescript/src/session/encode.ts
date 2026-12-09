/**
 * The engine's side of the wire: values and ops with types and strings still symbolic, and the
 * encoder that gives them ids in order of first use, as the Rust session's `encode.rs` does.
 *
 * <para>The build writes symbolic ops as it creates nodes, since an element type gains fields
 * while values are typed and a type entry must list every field the batch uses. Encoding then
 * walks the ops once, in order, and numbers strings, types, templates and handler tokens as it
 * meets them, so the bytes are a function of the ops alone. The batch is written by
 * `@nx-lang/value-stream`'s writer.</para>
 */

import { encodeBatch, type Batch, type Op, type TemplateEntry, type TypeEntry, type Value as Wire } from "@nx-lang/value-stream";

import { fail } from "../image.js";
import type { StaticValue, StreamTemplate } from "./derive.js";
import { DECLARED_ANY, Schema, writesAsInt, type Declared } from "./schema.js";
import type { Tables } from "./tables.js";

/** A value of an op, with its types as schema keys and its strings as text. */
export type Sv =
  | { readonly tag: "absent" }
  | { readonly tag: "empty" }
  | { readonly tag: "bool"; readonly value: boolean }
  | { readonly tag: "int"; readonly value: bigint }
  | { readonly tag: "float"; readonly value: number }
  | { readonly tag: "string"; readonly value: string }
  | { readonly tag: "case"; readonly type: number; readonly index: number }
  | { readonly tag: "node"; readonly id: number }
  | { readonly tag: "list"; readonly items: readonly Sv[] }
  /** Its fields in ascending field order. */
  | { readonly tag: "record"; readonly type: number; readonly fields: readonly (readonly [number, Sv])[] }
  /** Its entries in the order of the names' code points. */
  | { readonly tag: "open"; readonly entries: readonly (readonly [string, Sv])[] }
  | { readonly tag: "handler"; readonly action: number; readonly handle: number }
  | { readonly tag: "function"; readonly module: string; readonly name: string };

export const SV_ABSENT: Sv = { tag: "absent" };
export const SV_EMPTY: Sv = { tag: "empty" };

/** An op of the first batch, symbolic. */
export type SOp =
  | { readonly op: "root"; readonly value: Sv }
  /** A data node of a declared type, with its fields by index, or an open record, with its entries by name. */
  | { readonly op: "create"; readonly node: number; readonly type: number; readonly fields: readonly (readonly [number, Sv])[] }
  | { readonly op: "createOpen"; readonly node: number; readonly named: readonly (readonly [string, Sv])[] }
  /** A template instance: `key` names the stream template, by module, template, node and namespace. */
  | { readonly op: "instance"; readonly base: number; readonly key: string; readonly template: StreamTemplate; readonly values: readonly Sv[] };

/** The name of the entry of an open record that holds the record's type name. */
export const TYPE_ENTRY = "$type";

const unencodable = (message: string): never => fail("nx-ir-templates", message);

/** Orders two names by their code points, which is the order of their UTF-8 bytes. */
function compareNames(left: string, right: string): number {
  const a = Array.from(left, (character) => character.codePointAt(0)!);
  const b = Array.from(right, (character) => character.codePointAt(0)!);
  const length = Math.min(a.length, b.length);
  for (let index = 0; index < length; index += 1) {
    if (a[index] !== b[index]) {
      return a[index]! - b[index]!;
    }
  }
  return a.length - b.length;
}

/** A number as an op writes it at a position whose declared item type is `hint`. */
export function numberValue(value: number, hint: Declared): Sv {
  return writesAsInt(value, hint) ? { tag: "int", value: BigInt(value) } : { tag: "float", value };
}

/** A static entry's value typed against the schema, as an op's value is. */
export function typeStatic(schema: Schema, value: StaticValue, hint: Declared): Sv {
  switch (value.tag) {
    case "bool":
      return value;
    case "int":
      return value;
    case "float":
      return numberValue(value.value, hint);
    case "string": {
      const found = schema.resolveCase(value.value, hint);
      return found === undefined ? value : { tag: "case", type: found[0], index: found[1] };
    }
    case "array":
      return value.items.length === 0 ? SV_EMPTY : { tag: "list", items: value.items.map((item) => typeStatic(schema, item, hint)) };
    case "record": {
      const key = schema.resolveType(value.typeName, hint);
      if (key === undefined) {
        const entries: [string, Sv][] = [[TYPE_ENTRY, { tag: "string", value: value.typeName }]];
        for (const [name, held] of value.properties) {
          entries.push([name, typeStatic(schema, held, DECLARED_ANY)]);
        }
        entries.sort((left, right) => compareNames(left[0], right[0]));
        return { tag: "open", entries };
      }
      const type = schema.get(key);
      const fields = value.properties.map(([name, held]): [number, Sv] => {
        const index = schema.fieldIndex(key, name);
        if (index === undefined) {
          return unencodable(`${type.name} has no field ${name}`);
        }
        return [index, typeStatic(schema, held, type.fields[index]!.declared)];
      });
      fields.sort((left, right) => left[0] - right[0]);
      return { tag: "record", type: key, fields };
    }
  }
}

class Encoder {
  readonly strings: string[] = [];
  readonly types: TypeEntry[] = [];
  readonly templates: TemplateEntry[] = [];
  readonly #inProgress = new Set<number>();

  constructor(readonly schema: Schema, readonly sent: Tables) {}

  string(text: string): number {
    const next = this.sent.nextString;
    const id = this.sent.stringId(text);
    if (id === next) {
      this.strings.push(text);
    }
    return id;
  }

  /**
   * The wire id of a type, given on its first use. A type gets its id after the types its entry
   * names: its union, then the action type of each field in field order. The entry's strings then
   * get theirs: the module, the name, each field's name and each case.
   */
  type(key: number): number {
    const sent = this.sent.typeId(key);
    if (sent !== undefined) {
      return sent;
    }
    const type = this.schema.get(key);
    if (this.#inProgress.has(key)) {
      return unencodable(`type ${type.name} names itself through its union or an action type`);
    }
    this.#inProgress.add(key);
    if (type.union !== undefined) {
      this.type(type.union);
    }
    for (const field of type.fields) {
      if (field.action !== undefined) {
        this.type(field.action);
      }
    }
    const id = this.sent.addType(key);
    const named = (other: number): number =>
      this.sent.typeId(other) ?? unencodable(`type ${this.schema.get(other).name} is named before it was sent`);
    const module = type.module === undefined ? null : this.string(type.module);
    const name = this.string(type.name);
    const fields = type.fields.map((field) => ({
      name: this.string(field.name),
      valueKind: field.valueKind,
      occurrence: field.occurrence,
      flags: field.content ? 1 : 0,
      actionType: field.action === undefined ? null : named(field.action),
    }));
    const cases = type.cases.map((entry) => this.string(entry));
    this.types.push({
      id, kind: type.kind, flags: type.update ? 1 : 0, module, name, ns: type.ns,
      union: type.union === undefined ? null : named(type.union), case: type.case ?? null, fields, cases,
    });
    this.#inProgress.delete(key);
    return id;
  }

  value(value: Sv): Wire {
    switch (value.tag) {
      case "absent":
      case "empty":
      case "bool":
      case "int":
      case "float":
        return value;
      case "string":
        return { tag: "string", id: this.string(value.value) };
      case "case":
        return { tag: "case", type: this.type(value.type), index: value.index };
      case "node":
        return value;
      case "list":
        return { tag: "list", items: value.items.map((item) => this.value(item)) };
      case "record": {
        const type = this.type(value.type);
        return { tag: "record", type, fields: this.fields(value.fields) };
      }
      case "open":
        return { tag: "open", entries: this.named(value.entries) };
      case "handler": {
        const token = this.sent.sendHandler(value.handle);
        return { tag: "handler", token, side: 0, action: this.type(value.action) };
      }
      case "function": {
        const module = this.string(value.module);
        return { tag: "function", module, name: this.string(value.name) };
      }
    }
  }

  fields(fields: readonly (readonly [number, Sv])[]): [number, Wire][] {
    return fields.map(([index, value]) => [index, this.value(value)]);
  }

  named(entries: readonly (readonly [string, Sv])[]): [number, Wire][] {
    return entries.map(([name, value]) => {
      const id = this.string(name);
      return [id, this.value(value)];
    });
  }

  /** The id of a stream template, given on its first instantiation, after the types and strings its entry names. */
  template(key: string, template: StreamTemplate): number {
    const sent = this.sent.templateId(key);
    if (sent !== undefined) {
      return sent;
    }
    const tnodes = template.tnodes.map((tnode) => {
      const type = this.type(tnode.type);
      const statics = tnode.statics.map(([field, position, value]) => ({
        field,
        position: position ?? null,
        value: this.value(typeStatic(this.schema, value, this.schema.get(tnode.type).fields[field]?.declared ?? DECLARED_ANY)),
      }));
      return {
        type, addressable: tnode.addressable, parent: tnode.parent ?? null, field: tnode.field ?? null,
        position: tnode.position ?? null, statics,
      };
    });
    const holes = template.holes.map((hole) => ({ tnode: hole.tnode, field: hole.field, position: hole.position ?? null, kind: hole.kind }));
    const id = this.sent.addTemplate(key);
    this.templates.push({ id, tnodes, holes });
    return id;
  }

  op(op: SOp): Op {
    switch (op.op) {
      case "root":
        return { op: "root", value: this.value(op.value) };
      case "create": {
        const type = this.type(op.type);
        return { op: "create", node: op.node, type, fields: this.fields(op.fields) };
      }
      case "createOpen":
        return { op: "create", node: op.node, type: null, fields: this.named(op.named) };
      case "instance": {
        const template = this.template(op.key, op.template);
        return { op: "instance", base: op.base, template, values: op.values.map((value) => this.value(value)) };
      }
    }
  }
}

/**
 * Encodes the ops of a first build as one producer batch: sequence `0` of epoch `0`, with the
 * strings, types and templates the ops use, each numbered in order of first use.
 */
export function encode(schema: Schema, sent: Tables, ops: readonly SOp[]): Uint8Array {
  const firstId = sent.nextString;
  const encoder = new Encoder(schema, sent);
  const encoded = ops.map((op) => encoder.op(op));
  const batch: Batch = {
    header: { reset: false, direction: 0, epoch: 0, sequence: 0 },
    strings: { firstId, strings: encoder.strings },
    types: encoder.types,
    templates: encoder.templates,
    ops: encoded,
    frees: [],
  };
  return encodeBatch(batch);
}
