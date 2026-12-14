/**
 * The construction resolver: what a construction node of a module constructs, and how its fields
 * are addressed (`ir-templates`, "One helper says what a node constructs").
 *
 * <para>This is the TypeScript form of `crates/nx-ir/src/construct.rs`, written over an image's
 * cells. The rules are here once: which nodes are constructions, which union cases are constant,
 * how a property name becomes a field or handler reference, which field is the content field and
 * whether it admits many items, which fields have a default, and whether a literal is a field's
 * value at its type. The templates reader asks them of one image, and linking asks them again with
 * the modules the image links.</para>
 *
 * <para>Names are compared as the bytes the image holds, never decoded: {@link Names} gives each
 * distinct byte string one number, across every image of a check, so a name of one module can be
 * looked up in another.</para>
 */
import { type NxIrImage } from "./image.js";
/** Bit 30 of a field reference on a component node: the reference indexes the emit list. */
export declare const HANDLER_FIELD = 1073741824;
/** Bit 31 of a field reference, which is never set; `0xFFFFFFFF` stays `none`. */
export declare const RESERVED_FIELD_BIT = 2147483648;
/**
 * The names of a check, each distinct byte string numbered once.
 *
 * <para>A name is hashed and compared as bytes, so two images that spell a name alike give it the
 * same number and nothing is decoded. A string is read the first time a check names it.</para>
 */
export declare class Names {
    #private;
    /** The tag of a `$spread` binding bag, which is an element node and no construction. */
    readonly bindings: number;
    /** The property name of a spread. */
    readonly spread: number;
    /** The name of an element's content. */
    readonly content: number;
    readonly boolean: number;
    readonly string: number;
    readonly object: number;
    readonly int: number;
    readonly int32: number;
    readonly int64: number;
    readonly float32: number;
    readonly float64: number;
    /**
     * The number of the name the bytes of `bytes` from `start` to `end` spell. A view of the bytes
     * is kept, so they must not change.
     */
    intern(bytes: Uint8Array, start: number, end: number): number;
    /** The name `name` without its leading `on`, or `-1` when it does not begin with `on`. */
    withoutOn(name: number): number;
    /** The name as text, for a message. Bytes that are not UTF-8 read as U+FFFD. */
    text(name: number): string;
}
/**
 * A construction-shaped node's head: its kind and what it names. A source may hand out one object
 * for every node, so a head is read before the source is asked for another.
 */
export interface NodeHead {
    /** One of `nodeKinds.record`, `component`, `element` and `unionCase`. */
    kind: number;
    /** The module slot of a record, component or union case; unused for an element. */
    slot: number;
    /** The declaration's name, or an element's tag. */
    name: number;
    /** A union case's case name, or `-1`. */
    case: number;
}
/** What a field's item type is, as far as a literal's eligibility needs it. */
export declare enum ItemKind {
    /** A primitive, or a constrained primitive's base. */
    Primitive = 0,
    /** A nominal type; whether it is a union is the declaration's to say. */
    Nominal = 1,
    Other = 2
}
/** Where a left-out field's default comes from. */
export declare enum FieldDefault {
    None = 0,
    /** A default node of the module being resolved. */
    Local = 1,
    /** A linked declaration's, which a runtime resolves in the declaring module. */
    Linked = 2
}
/** One field or prop of a declaration: its name, its type's occurrence and item, and its default. */
export interface FieldFacts {
    readonly name: number;
    readonly many: boolean;
    readonly empty: boolean;
    readonly item: ItemKind;
    /** A primitive item's name, or `-1`. */
    readonly primitive: number;
    /** Whether a nominal item is a union the source sees. */
    readonly union: boolean;
    readonly default: FieldDefault;
    /** The default's node when it is {@link FieldDefault.Local}. */
    readonly defaultNode: number;
    readonly content: boolean;
}
/** One case of a union. */
export interface CaseFacts {
    readonly name: number;
    readonly constant: boolean;
    readonly fields: readonly FieldFacts[];
}
/** A declaration, as a module describes it. */
export type DeclarationFacts = {
    readonly kind: "record";
    readonly fields: readonly FieldFacts[];
    readonly update: boolean;
} | {
    readonly kind: "component";
    readonly props: readonly FieldFacts[];
    readonly emits: readonly number[];
} | {
    readonly kind: "union";
    readonly cases: readonly CaseFacts[];
}
/** Any other declaration: no construction names it. */
 | {
    readonly kind: "other";
};
/** What the resolver asks of a module. */
export interface ConstructionSource {
    readonly names: Names;
    /** The head of node `node` when its kind is `record`, `component`, `element` or `unionCase`. */
    nodeHead(node: number): NodeHead | undefined;
    /**
     * The declaration `name` of the module in `slot` (`0` is the module itself), or `undefined` when
     * the module does not declare it or the source cannot see that module.
     */
    declaration(slot: number, name: number): DeclarationFacts | undefined;
    /** Whether the source can see the module in `slot`. A reader that holds one image cannot see the modules it links. */
    sees(slot: number): boolean;
}
/** The fields a construction addresses: a record's or a union case's fields, or a component's props and emits. */
export declare class Constructed {
    #private;
    readonly names: Names;
    readonly fields: readonly FieldFacts[];
    /** A component's emit names, in emit order; `undefined` for a record or union case. */
    readonly emits: readonly number[] | undefined;
    /** Whether the record is an update record. */
    readonly update: boolean;
    /** Whether the union case is constant: it has no fields and is no construction. */
    readonly constant: boolean;
    /** Whether the declaration is of a linked module. */
    readonly linked: boolean;
    /** The content field, or `-1`. */
    readonly contentField: number;
    /** Whether the content field admits many items. */
    readonly contentMany: boolean;
    /** The fields with a declared default, in field order. */
    readonly defaulted: readonly number[];
    /** The construction as a target. */
    readonly target: Target;
    constructor(names: Names, fields: readonly FieldFacts[], 
    /** A component's emit names, in emit order; `undefined` for a record or union case. */
    emits: readonly number[] | undefined, 
    /** Whether the record is an update record. */
    update: boolean, 
    /** Whether the union case is constant: it has no fields and is no construction. */
    constant: boolean, 
    /** Whether the declaration is of a linked module. */
    linked: boolean);
    /**
     * The field reference a property name addresses: a handler reference, bit 30 over the emit's
     * index, when a component's property is `on` followed by one of its emits, and the field's index
     * otherwise.
     */
    reference(name: number): number | undefined;
    /** Whether a field reference is inside the declaration's lists. */
    holds(reference: number): boolean;
    /** The field a plain reference names. */
    field(reference: number): FieldFacts | undefined;
}
/** What a construction node builds. */
export type Target = 
/** An element: its tag. Its fields are addressed through the module's shape for the tag. */
{
    readonly kind: "element";
    readonly tag: number;
}
/** A record, a union case with fields or a component. */
 | {
    readonly kind: "declared";
    readonly declared: Constructed;
}
/** A declaration of a module the source cannot see. */
 | {
    readonly kind: "unseen";
};
/** Whether a node is a construction. */
export declare enum NodeClass {
    NotConstruction = 0,
    Construction = 1,
    /** A `unionCase` node of a union the source cannot see, whose constness only the linked declaration knows. */
    Unseen = 2
}
/** Why a construction node does not resolve. */
export declare enum Unresolved {
    /** The node is of no construction kind. */
    NotConstruction = 0,
    /** No module the source sees declares what the node names. */
    Undeclared = 1,
    /** The declaration is not of the kind the node constructs, or has no such case. */
    WrongKind = 2
}
/** The resolver over one module. It reads each declaration once. */
export declare class Resolver {
    #private;
    readonly source: ConstructionSource;
    constructor(source: ConstructionSource);
    /**
     * Whether `node` is a construction: a `record` or `component` node, an `element` node that is no
     * binding bag, or a `unionCase` node of a case that is not constant.
     */
    classify(node: number): NodeClass;
    /** Whether a `unionCase` node names a constant case of a union the source sees. */
    isConstantCase(node: number): boolean;
    /** What construction node `node` builds, or why it does not resolve. */
    target(node: number): Target | Unresolved;
}
/** A literal node, as a static entry's eligibility needs it. */
export type Literal = {
    readonly kind: "bool" | "string" | "bigint" | "emptyArray";
}
/** An `int` constant. Its value is exact as a `bigint`; `wide` is the value as a float64. */
 | {
    readonly kind: "int";
    readonly value: bigint;
    readonly wide: number;
} | {
    readonly kind: "float";
    readonly value: number;
}
/** A constant union case. */
 | {
    readonly kind: "case";
};
/**
 * Whether a literal's value at the field's type is the literal itself, or at a `float32` the
 * literal rounded to the nearest `float32`, so a consumer can use it without normalizing it.
 *
 * <para>A constrained field is its base here: a literal bound to it was checked when the program
 * compiled and has no `check` node. A `float32` field takes any number literal except an integral
 * value that is not exactly a `float32`, which normalization refuses rather than rounds.</para>
 */
export declare function literalIsValue(names: Names, literal: Literal, field: FieldFacts): boolean;
/**
 * Whether a number is a value normalization at a `float32` field accepts: one that is not an
 * integral value inexact as a `float32`.
 */
export declare function isFloat32Value(wide: number): boolean;
/** One image, with its declarations indexed by name on first use. */
export declare class ImageModule {
    #private;
    readonly image: NxIrImage;
    readonly names: Names;
    constructor(image: NxIrImage, names: Names);
    /** The name string `index` spells. A string outside the table is the empty name. */
    name(index: number): number;
    /** The index of the declaration named `name`, the first of that name. */
    declarationIndex(name: number): number | undefined;
}
/** The modules an image links, by slot, for a source that can see them. */
export type LinkedImages = (module: ImageModule, slot: number) => ImageModule | undefined;
/** A counted field list at `at`: its fields, four cells each, and the cell after them. */
export declare function fieldCells(cells: Uint32Array, at: number): {
    fields: Uint32Array;
    end: number;
} | undefined;
/** A module as its image's cells describe it, and the modules it links when the caller has them. */
export declare class ImageSource implements ConstructionSource {
    #private;
    readonly module: ImageModule;
    readonly linked?: LinkedImages | undefined;
    readonly names: Names;
    /** A source that sees the image alone, or with `linked` the modules it finds for the image's slots. */
    constructor(module: ImageModule, linked?: LinkedImages | undefined);
    /** The module in `slot` of `module`'s own table, which is where a type of one of its declarations names a nominal. */
    moduleFrom(module: ImageModule, slot: number): ImageModule | undefined;
    nodeHead(node: number): NodeHead | undefined;
    sees(slot: number): boolean;
    declaration(slot: number, name: number): DeclarationFacts | undefined;
}
