/**
 * The lean live tree (`add-lean-live-tree`), as the Rust session's `lean.rs` builds it:
 * constructions held directly at a block position, value entries for the holes the compiler marked
 * scalar, and the props of an expanded placement that are aliases of the cell their hole reads.
 *
 * <para>A construction alone at a block position (a row body that is one `tr`, a component's body
 * that is one element) is the position's content: its template instance or component instance is
 * the parent's child, with no leaf between. The leaf's computation, which made the fragment and
 * watched the provide scopes around the position, is kept on the held slot, so what follows a
 * change of those scopes is what the leaf's run did.</para>
 *
 * <para>A value entry is a hole's computation kept in its template instance, which writes the op
 * the block or leaf it stands for would have written: one `SET` of a value hole's field, including
 * when an `if` inside it changes branch, and one `LIST_SET` of an items hole's position.</para>
 */
import { NxFragment } from "../evaluate.js";
import type { NxCanonicalValue } from "../host.js";
import { type PreparedDeclaration } from "../image.js";
import { type Sv } from "./commit.js";
import { type Engine, type PropHoles, type StreamInfo } from "./engine.js";
import { type Census, type Live, type At, type CellRef, type Ctx, type Id, type LevelSlot } from "./live.js";
import { type Spec } from "./place.js";
/**
 * Builds block position `spec` under `parent`, which names its content: the construction held there
 * directly, or a block. The parent names the content before what it holds is built, so that content
 * reads the environment of the position. A level's body position is built into the level's
 * reserved slot, as the next level or the slot's own part (D10).
 */
export declare function buildPosition(engine: Engine, parent: At, spec: Spec, fill: (engine: Engine, id: Id) => void, level?: LevelSlot): Id;
/** Makes `at`, a level or an own part just made under `owner`, the content held directly at the position the engine is building under `owner`, when it is building one. */
export declare function adopt(engine: Engine, at: At, owner: Id): void;
/**
 * Runs again the computation of held position `at`, a level or an own part, marked because a
 * provide scope around its position changed: the new fragment's around and stamps are carried to
 * it, as the leaf's run carried them to the instance it kept.
 */
export declare function rerunHeld(engine: Engine, at: At): void;
/**
 * The fragment held at position `at`, a level or an own part: the one its held record keeps, or the
 * one its `Made` gives again ({@link plainHeld}), with call depth 0 and no deferred node, as every
 * held construction's fragment has.
 */
export declare function heldValue(live: Live, at: At): NxCanonicalValue | undefined;
/**
 * For each prop of the component placed as `id`, the cell the prop reads as an alias: for an
 * expanded placement, a prop whose one hole the compiler marked an alias reads the cell its hole's
 * node reads. A component that declares state has none. `undefined` when no prop is an alias.
 */
export declare function aliasesOf(engine: Engine, id: At, declaration: PreparedDeclaration, holes: PropHoles, fragment: Pick<NxFragment, "linked">): (CellRef | undefined)[] | undefined;
/** Builds the value entry of stream hole `hole` of template instance `id`. */
export declare function buildEntry(engine: Engine, id: Id, info: StreamInfo, hole: number, ctx: Ctx): void;
/**
 * Runs value entry `entry` of instance `id` again, and writes what changed: the ops the if block or
 * leaf it stands for would have written.
 */
export declare function rerunEntry(engine: Engine, id: Id, info: StreamInfo, entry: number): void;
/** The whole value of stream hole `hole` of `instance` when it is a value entry, as an `INSTANCE` or a `SET` writes it. */
export declare function entryValue(engine: Engine, instance: Id, hole: number): Sv | undefined;
/** What the tree holds, by kind: what the scripts of `add-lean-live-tree` check, as the Rust session's `census` counts it. For tests and tools. */
export declare function censusOf(live: Live): Census;
