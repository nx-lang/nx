/**
 * `encodeBatch`: writes a producer batch from its decoded form, byte-identical to the Rust encoder.
 * Tests and the rows benchmark use it to build streams; a decoded batch encodes back to its bytes.
 */

import { CellWriter } from "./dispatch.js";
import { CODE_BITS, NONE, OpCode, Tag, type Batch, type Value } from "./wire.js";

function opt(out: CellWriter, value: number | null): void {
  out.push(value === null ? NONE : value);
}

/** Writes a value's cells. */
export function writeValue(out: CellWriter, value: Value): void {
  switch (value.tag) {
    case "absent":
      out.push(Tag.absent);
      return;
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
      out.packed(Tag.string, value.id);
      return;
    case "case":
      out.packed(Tag.case, value.index);
      out.push(value.type);
      return;
    case "node":
      out.packed(Tag.node, value.id);
      return;
    case "list":
      out.packed(Tag.list, value.items.length);
      for (const item of value.items) {
        writeValue(out, item);
      }
      return;
    case "record":
      out.packed(Tag.record, value.fields.length);
      out.push(value.type);
      for (const [field, v] of value.fields) {
        out.push(field);
        writeValue(out, v);
      }
      return;
    case "open":
      out.packed(Tag.open, value.entries.length);
      for (const [name, v] of value.entries) {
        out.push(name);
        writeValue(out, v);
      }
      return;
    case "handler":
      out.packed(Tag.handler, value.token);
      out.push(value.side);
      out.push(value.action);
      return;
    case "function":
      out.packed(Tag.function, value.module);
      out.push(value.name);
      return;
  }
}

/** Encodes a producer batch. Its operands are written as given, without validation. */
export function encodeBatch(batch: Batch): Uint8Array {
  const out = new CellWriter();
  const { header } = batch;
  out.header(header.reset, header.direction, header.epoch, header.sequence);
  out.strings(batch.strings.firstId, batch.strings.strings);
  out.push(batch.types.length);
  for (const t of batch.types) {
    out.push(t.id);
    out.push(t.kind);
    out.push(t.flags);
    opt(out, t.module);
    out.push(t.name);
    out.push(t.ns);
    opt(out, t.union);
    opt(out, t.case);
    out.push(t.fields.length);
    for (const f of t.fields) {
      out.push(f.name);
      out.push(f.valueKind);
      out.push(f.occurrence);
      out.push(f.flags);
      opt(out, f.actionType);
    }
    out.push(t.cases.length);
    for (const c of t.cases) {
      out.push(c);
    }
  }
  out.push(batch.templates.length);
  for (const tpl of batch.templates) {
    out.push(tpl.id);
    out.push(tpl.tnodes.length);
    for (const tnode of tpl.tnodes) {
      out.push(tnode.type);
      out.push(tnode.addressable ? 1 : 0);
      opt(out, tnode.parent);
      opt(out, tnode.field);
      opt(out, tnode.position);
      out.push(tnode.statics.length);
      for (const s of tnode.statics) {
        out.push(s.field);
        opt(out, s.position);
        writeValue(out, s.value);
      }
    }
    out.push(tpl.holes.length);
    for (const hole of tpl.holes) {
      out.push(hole.tnode);
      out.push(hole.field);
      opt(out, hole.position);
      out.push(hole.kind);
    }
  }
  out.push(batch.ops.length);
  for (const op of batch.ops) {
    switch (op.op) {
      case "root":
        out.push(OpCode.root);
        writeValue(out, op.value);
        break;
      case "create":
        out.packed(OpCode.create, op.fields.length);
        out.push(op.node);
        opt(out, op.type);
        for (const [field, v] of op.fields) {
          out.push(field);
          writeValue(out, v);
        }
        break;
      case "instance":
        out.packed(OpCode.instance, op.template);
        out.push(op.base);
        out.push(op.values.length);
        for (const v of op.values) {
          writeValue(out, v);
        }
        break;
      case "set":
        out.packed(OpCode.set, op.field);
        out.push(op.node);
        writeValue(out, op.value);
        break;
      case "setNamed":
        out.packed(OpCode.setNamed, op.name);
        out.push(op.node);
        writeValue(out, op.value);
        break;
      case "listSplice":
        out.packed(OpCode.listSplice, op.field);
        out.push(op.node);
        out.push(op.position);
        out.push(op.remove);
        out.push(op.values.length);
        for (const v of op.values) {
          writeValue(out, v);
        }
        break;
      case "listSet":
        out.packed(OpCode.listSet, op.field);
        out.push(op.node);
        out.push(op.position);
        writeValue(out, op.value);
        break;
      case "listMove":
        out.packed(OpCode.listMove, op.field);
        out.push(op.node);
        out.push(op.from);
        out.push(op.to);
        break;
      case "free":
        out.packed(OpCode.free, op.node);
        break;
      case "itemRealize":
        out.packed(OpCode.itemRealize, op.field);
        out.push(op.node);
        out.push(op.item);
        out.push(op.index);
        writeValue(out, op.value);
        break;
      case "itemIndex":
        out.push(OpCode.itemIndex);
        out.push(op.item);
        out.push(op.index);
        break;
      case "itemRelease":
        out.push(OpCode.itemRelease);
        out.push(op.item);
        break;
    }
  }
  out.push(batch.frees.length);
  for (const [first, count] of batch.frees) {
    out.push(first);
    out.push(count);
  }
  return out.finish();
}
