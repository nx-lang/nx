/**
 * Stream templates derived from IR templates, by the rule of the `value-stream` capability, as
 * `nx-value-stream`'s `templates.rs` derives them.
 *
 * <para>The input is a template of a module's templates section. Each of its template nodes is
 * resolved against the module and the schema: what it constructs, its static entries read as
 * values, and its holes. Authored components become holes, since hosts see rendered output, and
 * their content subtrees become templates of their own. Spreads become one value hole per field
 * they can set, defaults become value holes, and a field with several sources gets one value
 * hole. Inline records fold into their parent's field. Each namespace context of an IR template
 * is its own stream template.</para>
 */
import { type NxPreparedModule } from "../image.js";
import { Schema } from "./schema.js";
/** Bit 30 of a component field reference: the field is a handler, indexing the emit list. */
export declare const HANDLER_FIELD = 1073741824;
/** The kinds of an IR template hole. */
export declare const IrHoleKind: {
    readonly value: 0;
    readonly items: 1;
    readonly default: 2;
    readonly spread: 3;
};
/** The kinds of a stream template hole. */
export declare const StreamHoleKind: {
    readonly value: 0;
    readonly items: 1;
};
/** A template node of the templates section. */
export interface IrTnode {
    readonly node: number;
    readonly shape: number;
    /** `NONE` for the root. */
    readonly parent: number;
    readonly field: number;
    readonly position: number;
    readonly staticStart: number;
    readonly staticCount: number;
    readonly holeStart: number;
    readonly holeCount: number;
}
export interface IrStatic {
    readonly field: number;
    readonly position: number;
    readonly node: number;
}
export interface IrHole {
    readonly kind: number;
    readonly tnode: number;
    readonly field: number;
    readonly position: number;
    /** The hole's expression, or `NONE`. */
    readonly node: number;
    readonly extra: number;
}
/** A template of a module's templates section, read out of its cells. */
export interface IrTemplate {
    readonly declaration: number;
    readonly case: number;
    readonly handler: number;
    readonly root: number;
    readonly nodes: readonly IrTnode[];
    readonly statics: readonly IrStatic[];
    readonly holes: readonly IrHole[];
    readonly spreadFields: readonly (readonly number[])[];
}
/** Reads template `index` of a module's templates section, which preparing the module validated. */
export declare function readIrTemplate(module: NxPreparedModule, index: number): IrTemplate;
/**
 * A static entry's literal as the field's value. An int is a `bigint`, exact beyond 2^53; a number
 * at a `float32` field is rounded to the nearest `float32`.
 */
export type StaticValue = {
    readonly tag: "bool";
    readonly value: boolean;
} | {
    readonly tag: "int";
    readonly value: bigint;
} | {
    readonly tag: "float";
    readonly value: number;
} | {
    readonly tag: "string";
    readonly value: string;
} | {
    readonly tag: "array";
    readonly items: readonly StaticValue[];
}
/** An inline record with no holes: its properties by name, in the order of the names' UTF-8 bytes. */
 | {
    readonly tag: "record";
    readonly typeName: string;
    readonly properties: readonly (readonly [string, StaticValue])[];
};
/** Where a stream hole's value comes from, for the engine that fills it. */
export type HoleSource = 
/** An IR value, items or default hole: the IR template's node and its index in the template's hole list. */
{
    readonly kind: "hole";
    readonly tnode: number;
    readonly hole: number;
}
/** One field of a spread hole, absent when no bag set it. */
 | {
    readonly kind: "spreadField";
    readonly tnode: number;
    readonly hole: number;
    readonly field: number;
}
/** A static entry overridden by another source of the same field. */
 | {
    readonly kind: "static";
    readonly tnode: number;
    readonly field: number;
}
/** Several sources of one field, computed in evaluation order. */
 | {
    readonly kind: "merged";
    readonly sources: readonly HoleSource[];
}
/** The rendered output of an authored component. */
 | {
    readonly kind: "component";
    readonly tnode: number;
}
/** A whole inline record that holds a hole. */
 | {
    readonly kind: "inlineRecord";
    readonly tnode: number;
};
export interface StreamTnode {
    readonly type: number;
    addressable: boolean;
    readonly parent: number | undefined;
    readonly field: number | undefined;
    readonly position: number | undefined;
    /** `[field, position, value]`, sorted by field and then position, no position first. */
    readonly statics: [number, number | undefined, StaticValue][];
    /** The IR template's node it came from. */
    readonly irTnode: number;
}
export interface StreamHole {
    readonly tnode: number;
    readonly field: number;
    readonly position: number | undefined;
    readonly kind: number;
    readonly source: HoleSource;
}
/** A stream template, before the encoder gives it an id. */
export interface StreamTemplate {
    readonly ns: number;
    readonly tnodes: StreamTnode[];
    readonly holes: StreamHole[];
}
/** What an IR template derives to in one namespace context. */
export type Derivation = {
    readonly kind: "template";
    readonly template: StreamTemplate;
}
/** All its nodes are inline records: the value is sent inline. */
 | {
    readonly kind: "inline";
}
/** Its root is an authored component: the component's body templates go in its place. */
 | {
    readonly kind: "componentBody";
    readonly component: number;
};
/** A derivation, with the templates of the authored components' content subtrees. */
export interface Derived {
    readonly root: Derivation;
    /** `[the IR template's node at the subtree's root, its derivation]`. */
    readonly content: [number, Derived][];
}
/**
 * Derives the stream templates of template `template` of `module` in the namespace context `ns`.
 * The schema must hold the module's types and shapes; a derivation adds the element types it
 * meets, and the fields of an element type its nodes name.
 */
export declare function derive(schema: Schema, module: NxPreparedModule, shapes: readonly [string, string[]][], template: IrTemplate, ns: number): Derived;
/** Whether a field's occurrence admits more than one item. */
export declare function occursMany(occurrence: number): boolean;
