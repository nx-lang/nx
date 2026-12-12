/**
 * The templates section (`ir-templates`): its reader, and the rules the reader checks before the
 * runtime answers any question about an image.
 *
 * <para>The section describes the node table and replaces none of it. A template is a tree of
 * construction nodes; each property entry and content item of a template node is a child template
 * node, a static entry or a hole, and each field the construction leaves out that has a default is
 * a static entry or a default hole. `docs/nx-ir-format.md` documents the layout. This file is the
 * TypeScript form of the reader in `crates/nx-ir/src/templates.rs`, check for check and message for
 * message, so the two refuse the same images with the same words.</para>
 *
 * <para>The checks read the image's cells in place: a node's kind, reference, property and content
 * lists, a declaration's field list and the template's own cells. Nothing is decoded into a model,
 * a name is compared as its bytes, and each declaration a construction targets is read once. Every
 * check is linear in the cells it reads, or `n log n` where entries are matched by node, so an
 * image a stranger supplies cannot make opening it quadratic.</para>
 */
import { ImageModule, type LinkedImages } from "./construct.js";
import { type CellTable, type NxIrImage } from "./image.js";
/** The kinds of a hole. */
export declare const holeKinds: {
    /** A hole that fills one field. */
    readonly value: 0;
    /** A hole that puts zero or more items into a content list. */
    readonly items: 1;
    /** A hole that computes the default of a field the construction leaves out. */
    readonly default: 2;
    /** A hole that applies a `$spread` binding bag. */
    readonly spread: 3;
};
/** Bit 0 of a value or items hole's `extra` cell, the *scalar* mark (`template-marks-v1`). */
export declare const SCALAR = 1;
/** Bit 1 of a value hole's `extra` cell, the *alias* mark (`template-marks-v1`). */
export declare const ALIAS = 2;
/**
 * The templates section: the shape table, then the template table, each an offset array over a
 * pool of cells.
 */
export interface TemplatesSection {
    readonly shapes: CellTable;
    readonly templates: CellTable;
    /**
     * The templates that hold a node of a linked declaration, which are the ones linking checks
     * again. Set when the section is validated.
     */
    linked: readonly number[];
    /**
     * The templates with a hole marked alias, whose marks linking confirms. Set when the section is
     * validated.
     */
    aliased: readonly number[];
}
/**
 * Reads the two offset arrays of the section, or returns what is wrong with them as a message.
 * Entries are checked by {@link validateTemplates}.
 */
export declare function readTemplatesSection(cells: Uint32Array): TemplatesSection | string;
/**
 * Checks the section of `image` against the image, as `ir-templates` requires, and returns what is
 * wrong with it as a message, or `undefined` for a section that is well formed. The image's tables
 * must have been checked against their layouts first.
 */
export declare function validateTemplates(image: NxIrImage): string | undefined;
/** A template whose assumptions about a linked declaration do not hold. */
export interface LinkedTemplateError {
    /** The template's index in the section, when the failure is in one. */
    readonly template: number | undefined;
    /** The declaration the template node that failed constructs, when the failure is in one. */
    readonly declaration: string | undefined;
    readonly message: string;
}
/**
 * Checks what the templates of `module` assume about the declarations of the modules it links,
 * which `linked` finds by slot: the field references into them, the constness of their union
 * cases, whether a literal is a field's value at its type, their content fields, their defaults
 * and their emits. These are the reader's own checks, made again for the templates that hold a
 * node of a linked declaration, with the resolver's answers for the linked modules.
 */
export declare function checkLinkedTemplates(module: ImageModule, linked: LinkedImages): LinkedTemplateError | undefined;
