/**
 * The sink contract: what receives a call's ops once the call has succeeded, in place of a byte
 * batch (add-typescript-session D4).
 *
 * <para>A session started with a sink writes no bytes. Each call that writes ops (the start, a
 * flush, a reset) commits first (`commit.ts`), which numbers its types, templates and handler
 * tokens, makes the encoder's checks, and counts and frees strings as the byte path does, so that
 * a call takes a sequence number here exactly when its batch would; then the op log is replayed here,
 * one call of the sink for each op, in the op log's order, passing the op log's own objects. A
 * sink that throws leaves its output part-applied and breaks the session until `reset`.</para>
 */
/**
 * Replays the op log of a committed call to `sink`: the definitions the commit made, each before
 * the op that first uses it, and the ops in order. Nothing is allocated for an op.
 */
export function replay(sink, tables, committed, ops, header) {
    const tokens = committed.tokens;
    sink.begin({
        epoch: header.epoch,
        sequence: header.sequence,
        reset: header.reset,
        typeId: (key) => tables.typeId(key),
        token: (handle) => tokens.get(handle),
    });
    const defs = committed.defs;
    let next = 0;
    for (let at = 0; at < ops.length; at += 1) {
        while (next < defs.length && defs[next].at <= at) {
            const def = defs[next];
            next += 1;
            if (def.type !== undefined) {
                sink.type(def.type.id, def.type);
            }
            else if (def.template !== undefined) {
                sink.template(def.template.id, def.template);
            }
        }
        const op = ops[at];
        switch (op.op) {
            case "root":
                sink.root(op.value);
                break;
            case "create":
                sink.create(op.node, tables.typeId(op.type), op.fields);
                break;
            case "createOpen":
                sink.createOpen(op.node, op.named);
                break;
            case "instance":
                sink.instance(op.base, tables.templateId(op.key), op.values);
                break;
            case "set":
                sink.set(op.node, op.field, op.value);
                break;
            case "listSplice":
                sink.listSplice(op.node, op.field, op.position, op.remove, op.values);
                break;
            case "listSet":
                sink.listSet(op.node, op.field, op.position, op.value);
                break;
            case "listMove":
                sink.listMove(op.node, op.field, op.from, op.to);
                break;
            case "itemRealize":
                sink.itemRealize(op.item, op.node, op.field, op.index, op.value);
                break;
            case "itemIndex":
                sink.itemIndex(op.item, op.index);
                break;
            case "itemRelease":
                sink.itemRelease(op.item);
                break;
            case "free":
                sink.free(op.node);
                break;
        }
    }
    return sink.end();
}
