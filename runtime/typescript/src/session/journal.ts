/**
 * What a session holds beside its live tree and writes in place: the stream tables, the handler
 * table, the marks of the next flush, and the journal that takes their writes back, as the Rust
 * session's `Journaled` (`tables.rs`) has them.
 *
 * <para>The live tree is restored after a failed call by putting back the tree the call started
 * from (`live.ts`). These tables are plain maps the session owns outright: a call writes them in
 * place and every write pushes one record onto the journal that says how to undo it. A call that
 * fails undoes back to where it started; a failed flush undoes back to the last successful flush;
 * a successful flush drops the journal. With `keepUndo` the journal keeps one more interval, the
 * records of the last flush interval, whose length is {@link Journaled.settled}.</para>
 *
 * <para>Every method that changes a table journals what it does, and the tables are private to
 * the class, so no write skips the journal.</para>
 */

import type { KeptInput } from "../environment.js";
import { tableWrite, wholeCopy } from "./probe.js";

declare const METERED: boolean | undefined;
const metered: boolean = typeof METERED === "undefined" ? true : METERED;

/** Whether a computation is to run in the flush under way: clean, to be checked, or to run. */
export const Mark = { clean: 0, check: 1, run: 2 } as const;

/** A computation: its slot and which of the slot's computations, as one number. */
export type CompRef = number;

const INDEX = 0x100000;

export function compRef(slot: number, index: number): CompRef {
  return slot * INDEX + index;
}

export function compSlot(at: CompRef): number {
  return Math.floor(at / INDEX);
}

export function compIndex(at: CompRef): number {
  return at % INDEX;
}

/**
 * The computations that read a cell, or that watch a slot: a list of exactly them while they are
 * few, and a set past a few (`live.ts`). Most cells have one to three readers (a row's item is read by
 * the holes of its row), and a set for each was most of what a row's cells held (the design's
 * *As built (part C3)* of add-typescript-session); a cell every row reads keeps a set.
 */
export type Refs = readonly CompRef[] | ReadonlySet<CompRef>;

export function refsCount(refs: Refs): number {
  return Array.isArray(refs) ? refs.length : (refs as ReadonlySet<CompRef>).size;
}

/** The computations of `refs`, ascending. */
export function refsSorted(refs: Refs): CompRef[] {
  const list = Array.isArray(refs) ? (refs as readonly CompRef[]).slice() : Array.from(refs as ReadonlySet<CompRef>);
  return list.length < 2 ? list : list.sort((left, right) => left - right);
}

/** What the marks read of a computation's record. */
export interface MarkedComp {
  readonly inputs: readonly KeptInput[];
  readonly overridden: boolean;
  readonly captured: boolean;
  readonly sources: readonly number[];
  readonly around: number;
}

/** What the marks read of the live tree. */
export interface MarkedTree {
  /** The slot whose computations a flush is running. */
  readonly running: number | undefined;
  /** Whether slot `id` is held. */
  holds(id: number): boolean;
  /** The parent of slot `id`, or `undefined` for the root and for a slot that is gone. */
  parentOf(id: number): number | undefined;
  compOf(at: CompRef): MarkedComp | undefined;
  /** How many computations the own part of slot `id` holds, numbered from 0. */
  computations(id: number): number;
  /** How many computations the levels of slot `id` hold, numbered from `LEVEL` (D10). */
  levelComputations(id: number): number;
  /** The watchers of a place: a slot's own part or one of its levels, as `live.ts`'s `At` numbers it. */
  watchersOf(source: number): Refs | undefined;
}

/** The first computation index of a slot's levels (`live.ts`'s `LEVEL`). */
const LEVEL = 0x80000;

/** A string the stream may hold: its id once sent, how many live values hold it, and whether a type or a template does. */
export interface SentString {
  readonly id: number | undefined;
  readonly count: number;
  readonly pinned: boolean;
}

/** A handler the output holds, and the token the last batch that wrote it gave it. */
export interface Held<T> {
  readonly handler: T;
  token: number | undefined;
}

interface ResetState {
  readonly strings: Map<string, SentString>;
  readonly nextString: number;
  readonly types: Map<number, number>;
  readonly typeKeys: number[];
  readonly templates: Map<string, number>;
  readonly noted: string[];
  readonly tokens: Map<number, number>;
  readonly nextToken: number;
}

type Entry<T> =
  | { readonly k: "string"; readonly text: string; readonly old: SentString | undefined }
  | { readonly k: "nextString"; readonly old: number }
  | { readonly k: "noted" }
  | { readonly k: "checked"; readonly noted: string[] }
  | { readonly k: "type"; readonly key: number }
  | { readonly k: "template"; readonly key: string }
  | { readonly k: "hold"; readonly handle: number; readonly reused: boolean }
  | { readonly k: "release"; readonly handle: number; readonly held: Held<T> }
  /** `old` is `null` when the handle held nothing, and the token it had otherwise. */
  | { readonly k: "sent"; readonly handle: number; readonly token: number; readonly old: number | undefined | null }
  | { readonly k: "freed"; readonly count: number }
  | { readonly k: "reset"; readonly old: ResetState }
  | { readonly k: "marked"; readonly id: number }
  | { readonly k: "unmarked"; readonly id: number }
  | { readonly k: "below"; readonly id: number }
  | { readonly k: "notBelow"; readonly id: number }
  | { readonly k: "comp"; readonly at: CompRef; readonly old: number | undefined }
  | { readonly k: "deferred"; readonly ats: readonly CompRef[] }
  | { readonly k: "undeferred"; readonly at: CompRef }
  | { readonly k: "charged"; readonly old: ReadonlySet<CompRef> };

/** Whether a record's inputs may depend on one of `keys`; with no keys, on anything of the environment. */
export function readsAny(inputs: readonly KeptInput[], keys: ReadonlySet<string> | undefined): boolean {
  if (keys === undefined) {
    return inputs.length > 0;
  }
  return inputs.some((input) => {
    switch (input.kind) {
      case "edge":
      case "around":
      case "place":
        return true;
      case "root":
        return keys.has(input.key) || input.edges.length > 0;
      case "unchecked":
        return keys.has(input.key);
      case "override":
        return keys.has(input.key) || input.lookup.some((read) => keys.has(read));
    }
  });
}

/**
 * The stream tables, the handler table and the marks, with the journal of their writes. `T` is a
 * handler as the engine holds it.
 */
export class Journaled<T = unknown> {
  // The stream tables.
  #strings = new Map<string, SentString>();
  #nextString = 0;
  #types = new Map<number, number>();
  #typeKeys: number[] = [];
  #templates = new Map<string, number>();
  /** The strings that may be unheld: checked, and freed if so, when the next batch is written. */
  #noted: string[] = [];
  // The handler table.
  #held: (Held<T> | undefined)[] = [];
  #free: number[] = [];
  #released: number[] = [];
  #tokens = new Map<number, number>();
  #nextToken = 0;
  // The marks.
  #marked = new Set<number>();
  #below = new Set<number>();
  #comps = new Map<CompRef, number>();
  /**
   * The slots that may hold a marked computation of their own part (an index below `LEVEL`): every
   * slot that does is here, and a flush takes a slot out once it has run its own part
   * ({@link Journaled.ownRan}). A slot not here has its own part skipped by the flush that runs its
   * levels, so a level's write that defers every reader below it costs no look at each of them.
   */
  #ownMarked = new Set<number>();
  /**
   * The computations a write reached whose value it did not change ({@link Journaled.defer}): each
   * is owed the run the mark would have given it, which the flush charges without making it.
   */
  #deferred = new Set<CompRef>();
  // The journal.
  #records: Entry<T>[] = [];
  #settled = 0;

  // -------------------------------------------------------------------------------- the journal

  /** Where the journal stands: a call that fails undoes back to the position it started at. */
  get position(): number {
    return this.#records.length;
  }

  /** How many of the first records are of the last flush interval, kept for `undoFlush`. */
  get settled(): number {
    return this.#settled;
  }

  /** After a successful flush: with `keep` the records since the flush before become the kept interval, and without it the journal is dropped. */
  settle(keep: boolean): void {
    if (keep) {
      this.#records.splice(0, this.#settled);
      this.#settled = this.#records.length;
    } else {
      this.clear();
    }
  }

  clear(): void {
    this.#records = [];
    this.#settled = 0;
  }

  /** Undoes every write since the last successful flush. */
  undoAll(): void {
    this.#undoRecords(this.#settled);
  }

  /** Undoes both segments: back to the flush before the last successful one. */
  undoFlush(): void {
    this.#undoRecords(0);
    this.#settled = 0;
  }

  /** Undoes back to `position`, where a call started. */
  undoTo(position: number): void {
    this.#undoRecords(Math.max(position, this.#settled));
  }

  #push(record: Entry<T>): void {
    this.#records.push(record);
    // After the record is kept, so a fault here leaves a journal that undoes the write.
    tableWrite();
  }

  // ------------------------------------------------------------------------------------ strings

  get nextString(): number {
    return this.#nextString;
  }

  /** Counts one more live value that holds `text`. */
  holdString(text: string): void {
    const old = this.#strings.get(text);
    this.#strings.set(text, old === undefined ? { id: undefined, count: 1, pinned: false } : { ...old, count: old.count + 1 });
    this.#push({ k: "string", text, old });
  }

  /** Counts one live value fewer that holds `text`. One no value holds is noted, to be freed by the next batch. */
  releaseString(text: string): void {
    const old = this.#strings.get(text);
    if (old === undefined || old.count === 0) {
      return;
    }
    const count = old.count - 1;
    this.#strings.set(text, { ...old, count });
    this.#push({ k: "string", text, old });
    if (count === 0 && !old.pinned) {
      this.#note(text);
    }
  }

  #note(text: string): void {
    this.#noted.push(text);
    this.#push({ k: "noted" });
  }

  /**
   * The id of a string as a batch writes it, and whether this call gave it: a string not sent yet
   * takes the next id. With `pinning` a type or a template names it, and it is never freed.
   */
  stringId(text: string, pinning: boolean): readonly [number, boolean] {
    const next = this.#nextString;
    const old = this.#strings.get(text);
    if (old !== undefined) {
      const id = old.id ?? next;
      const pinned = old.pinned || pinning;
      if (id !== old.id || pinned !== old.pinned) {
        this.#strings.set(text, { id, count: old.count, pinned });
        this.#push({ k: "string", text, old });
      }
      if (old.id !== undefined) {
        return [old.id, false];
      }
    } else {
      this.#strings.set(text, { id: next, count: 0, pinned: pinning });
      this.#push({ k: "string", text, old: undefined });
      if (!pinning) {
        // Sent with no count and no pin: unheld unless a value takes it.
        this.#note(text);
      }
    }
    this.#nextString = next + 1;
    this.#push({ k: "nextString", old: next });
    return [next, true];
  }

  /** Forgets every noted string no value holds, and returns the ids of those that were sent, ascending. */
  freeStrings(): number[] {
    if (this.#noted.length === 0) {
      return [];
    }
    const freed: number[] = [];
    // The list stays in the tables while its strings are removed, and is taken by a record only
    // after: a fault at any write here leaves a journal that gives back all of it.
    for (const text of this.#noted) {
      const old = this.#strings.get(text);
      if (old === undefined || old.count !== 0 || old.pinned) {
        continue;
      }
      this.#strings.delete(text);
      if (old.id !== undefined) {
        freed.push(old.id);
      }
      this.#push({ k: "string", text, old });
    }
    const noted = this.#noted;
    this.#noted = [];
    this.#push({ k: "checked", noted });
    return freed.sort((left, right) => left - right);
  }

  // ---------------------------------------------------------------------- types and templates

  typeId(key: number): number | undefined {
    return this.#types.get(key);
  }

  /** The schema key of each stream type, by its wire id. */
  get typeKeys(): readonly number[] {
    return this.#typeKeys;
  }

  /** Gives a type the next wire id. */
  addType(key: number): number {
    const id = this.#types.size;
    this.#types.set(key, id);
    this.#typeKeys.push(key);
    this.#push({ k: "type", key });
    return id;
  }

  templateId(key: string): number | undefined {
    return this.#templates.get(key);
  }

  /** Gives a template the next id, in order of first instantiation. */
  addTemplate(key: string): number {
    const id = this.#templates.size;
    this.#templates.set(key, id);
    this.#push({ k: "template", key });
    return id;
  }

  // ----------------------------------------------------------------------------------- handlers

  /** The handler a token names, if the output holds it. */
  handler(token: number): T | undefined {
    const handle = this.#tokens.get(token);
    return handle === undefined ? undefined : this.#held[handle]?.handler;
  }

  /** The token the last batch gave the handler a handle names. */
  tokenOf(handle: number): number | undefined {
    return this.#held[handle]?.token;
  }

  /** Holds a handler the output places, and returns its handle. A handle is internal: no batch carries one. */
  hold(handler: T): number {
    const held: Held<T> = { handler, token: undefined };
    const reused = this.#free.pop();
    let handle: number;
    if (reused !== undefined) {
      this.#held[reused] = held;
      handle = reused;
    } else {
      handle = this.#held.length;
      this.#held.push(held);
    }
    this.#push({ k: "hold", handle, reused: reused !== undefined });
    return handle;
  }

  /** Lets go of a handler no live value holds: its token is retired. The handle is free once the batch is written. */
  release(handle: number): void {
    const held = this.#held[handle];
    if (held === undefined) {
      return;
    }
    this.#held[handle] = undefined;
    if (held.token !== undefined) {
      this.#tokens.delete(held.token);
    }
    this.#released.push(handle);
    this.#push({ k: "release", handle, held });
  }

  /**
   * The token of a handler value as a batch writes it: the next token, each time the value is
   * written, so tokens follow the order of the batch's ops.
   */
  sendHandler(handle: number): number {
    const token = this.#nextToken;
    this.#nextToken = token + 1;
    const held = this.#held[handle];
    let old: number | undefined | null = null;
    if (held !== undefined) {
      old = held.token;
      if (old !== undefined) {
        this.#tokens.delete(old);
      }
      held.token = token;
      this.#tokens.set(token, handle);
    }
    this.#push({ k: "sent", handle, token, old });
    return token;
  }

  /** Frees the handles released since the last batch: no op of a later batch names one. */
  freeReleased(): void {
    const count = this.#released.length;
    if (count === 0) {
      return;
    }
    this.#free.push(...this.#released);
    this.#released = [];
    this.#push({ k: "freed", count });
  }

  /** How many tokens and handles the table holds. */
  get handlerSizes(): readonly [number, number] {
    return [this.#tokens.size, this.#held.length];
  }

  // -------------------------------------------------------------------------------------- reset

  /** Forgets every id the stream gave: strings, types, templates and tokens start again from `0`. Held handlers stay held. */
  reset(): void {
    const old: ResetState = {
      strings: this.#strings, nextString: this.#nextString, types: this.#types, typeKeys: this.#typeKeys, templates: this.#templates,
      noted: this.#noted, tokens: this.#tokens, nextToken: this.#nextToken,
    };
    this.#strings = new Map();
    this.#nextString = 0;
    this.#types = new Map();
    this.#typeKeys = [];
    this.#templates = new Map();
    this.#noted = [];
    this.#tokens = new Map();
    this.#nextToken = 0;
    for (const held of this.#held) {
      if (held !== undefined) {
        held.token = undefined;
      }
    }
    this.#push({ k: "reset", old });
  }

  // -------------------------------------------------------------------------------------- marks

  isMarked(id: number): boolean {
    return this.#marked.has(id);
  }

  isBelow(id: number): boolean {
    return this.#below.has(id);
  }

  markOf(at: CompRef): number {
    return this.#comps.get(at) ?? Mark.clean;
  }

  /** Whether a computation of slot `id` is marked. */
  holdsMark(live: MarkedTree, id: number): boolean {
    if (this.#comps.size === 0) {
      return false;
    }
    const levels = live.levelComputations(id);
    for (let index = LEVEL; index < LEVEL + levels; index += 1) {
      if (this.markOf(compRef(id, index)) !== Mark.clean) {
        return true;
      }
    }
    if (!this.#ownMarked.has(id)) {
      return false;
    }
    const count = live.computations(id);
    for (let index = 0; index < count; index += 1) {
      if (this.markOf(compRef(id, index)) !== Mark.clean) {
        return true;
      }
    }
    return false;
  }

  /** Whether the own part of slot `id` may hold a marked computation. */
  ownMayHoldMark(id: number): boolean {
    return this.#ownMarked.has(id);
  }

  /** Notes that a flush ran the own part of slot `id` and left none of its computations marked. */
  ownRan(id: number): void {
    this.#ownMarked.delete(id);
  }

  get marksEmpty(): boolean {
    return this.#marked.size === 0 && this.#below.size === 0 && this.#comps.size === 0 && this.#deferred.size === 0;
  }

  // ---------------------------------------------------------------------------- deferred runs

  /** How many computations are owed a run no flush has charged yet. */
  get deferredCount(): number {
    return this.#deferred.size;
  }

  isDeferred(at: CompRef): boolean {
    return this.#deferred.size > 0 && this.#deferred.has(at);
  }

  /**
   * Notes computations a write reached that would run to the value they hold: none is marked, so
   * the flush visits none, and each is owed one run. A computation marked later is marked to run
   * and owed nothing ({@link mark}), and one whose slot is freed is owed nothing either.
   */
  defer(ats: readonly CompRef[]): void {
    const added: CompRef[] = [];
    for (const at of ats) {
      if (!this.#deferred.has(at)) {
        this.#deferred.add(at);
        added.push(at);
      }
    }
    if (added.length > 0) {
      this.#push({ k: "deferred", ats: added });
    }
  }

  #undefer(at: CompRef): boolean {
    if (this.#deferred.size === 0 || !this.#deferred.delete(at)) {
      return false;
    }
    this.#push({ k: "undeferred", at });
    return true;
  }

  /** Takes the computations owed a run, ascending: the flush charges each and they are owed nothing. */
  takeDeferred(): CompRef[] {
    const old = this.#deferred;
    if (old.size === 0) {
      return [];
    }
    this.#deferred = new Set();
    this.#push({ k: "charged", old });
    return [...old].sort((left, right) => left - right);
  }

  /** Marks every computation owed a run to run, as the write that reached it would have. */
  markDeferred(live: MarkedTree): void {
    for (const at of this.takeDeferred()) {
      this.mark(live, at, Mark.run);
    }
  }

  #setMarked(id: number): void {
    if (!this.#marked.has(id)) {
      this.#marked.add(id);
      this.#push({ k: "marked", id });
    }
  }

  /** Clears the mark of slot `id`, and returns whether it was marked. */
  clearMarked(id: number): boolean {
    const was = this.#marked.delete(id);
    if (was) {
      this.#push({ k: "unmarked", id });
    }
    return was;
  }

  #setBelow(id: number): boolean {
    if (this.#below.has(id)) {
      return false;
    }
    this.#below.add(id);
    this.#push({ k: "below", id });
    return true;
  }

  clearBelow(id: number): void {
    if (this.#below.delete(id)) {
      this.#push({ k: "notBelow", id });
    }
  }

  /** Clears the mark of a computation, and returns the mark it had. */
  clearMark(at: CompRef): number {
    if (this.#comps.size === 0) {
      return Mark.clean;
    }
    const old = this.#comps.get(at);
    if (old === undefined) {
      return Mark.clean;
    }
    this.#comps.delete(at);
    this.#push({ k: "comp", at, old });
    return old;
  }

  /** Marks a computation, and its slot for the flush to visit. A mark never lowers the one it has. */
  mark(live: MarkedTree, at: CompRef, mark: number): void {
    // A computation owed a run was reached by a write that marks to run.
    if (this.#undefer(at)) {
      mark = Mark.run;
    }
    if (live.compOf(at) === undefined || this.markOf(at) >= mark) {
      return;
    }
    const old = this.#comps.get(at);
    this.#comps.set(at, mark);
    this.#push({ k: "comp", at, old });
    const slot = compSlot(at);
    // An index from `LEVEL` is the own part's on a slot that holds no levels (review RF84).
    if (compIndex(at) < LEVEL || live.levelComputations(slot) === 0) {
      this.#ownMarked.add(slot);
    }
    // A mark one computation of a slot puts on another while the flush runs the slot is taken
    // before the slot is left, so it does not mark the slot again.
    if (live.running === slot) {
      return;
    }
    this.markSlot(live, slot);
  }

  /** Marks slot `id` for the next flush to visit, and notes every slot above it. */
  markSlot(live: MarkedTree, id: number): void {
    if (!live.holds(id)) {
      return;
    }
    this.#setMarked(id);
    let above = live.parentOf(id);
    while (above !== undefined && live.holds(above)) {
      // A slot that is noted already has every slot above it noted.
      if (!this.#setBelow(above)) {
        break;
      }
      above = live.parentOf(above);
    }
  }

  /**
   * Marks the computations whose environment takes entries from `source`, a slot or a level: with `environment`
   * the ones that read a value of `keys` (every reader with no keys) have their records checked,
   * and one that read through an override of its place runs; with `around` what captured the
   * entries runs.
   */
  markWatchers(live: MarkedTree, source: number, environment: boolean, keys: ReadonlySet<string> | undefined, around: boolean): void {
    const watchers = live.watchersOf(source);
    if (watchers === undefined || refsCount(watchers) === 0) {
      return;
    }
    // The marks are set in ascending order, though no order of the flush follows from it.
    for (const watcher of refsSorted(watchers)) {
      const comp = live.compOf(watcher);
      if (comp === undefined) {
        continue;
      }
      const captures = around && comp.captured && comp.sources.slice(0, comp.around).includes(source);
      let mark: number;
      if (captures || (environment && comp.overridden)) {
        mark = Mark.run;
      } else if (environment && readsAny(comp.inputs, keys)) {
        mark = Mark.check;
      } else {
        continue;
      }
      this.mark(live, watcher, mark);
    }
  }

  /** Clears every mark of slot `id`, which is being freed, while it still says how many computations it has. */
  clearSlot(live: MarkedTree, id: number): void {
    if (this.marksEmpty) {
      return;
    }
    const levels = live.levelComputations(id);
    for (let index = LEVEL; index < LEVEL + levels; index += 1) {
      this.clearMark(compRef(id, index));
      this.#undefer(compRef(id, index));
    }
    const count = live.computations(id);
    for (let index = 0; index < count; index += 1) {
      this.clearMark(compRef(id, index));
      this.#undefer(compRef(id, index));
    }
    this.clearMarked(id);
    this.clearBelow(id);
  }

  // --------------------------------------------------------------------------------------- undo

  #undoRecords(position: number): void {
    while (this.#records.length > position) {
      this.#undo(this.#records.pop()!);
    }
  }

  #undo(record: Entry<T>): void {
    switch (record.k) {
      case "marked":
        this.#marked.delete(record.id);
        return;
      case "unmarked":
        this.#marked.add(record.id);
        return;
      case "below":
        this.#below.delete(record.id);
        return;
      case "notBelow":
        this.#below.add(record.id);
        return;
      case "comp":
        if (record.old === undefined) {
          this.#comps.delete(record.at);
        } else {
          this.#comps.set(record.at, record.old);
          // The set is a superset, so a mark put back adds its slot whatever its index: one of
          // `LEVEL` or more is the own part's on a slot that holds no levels (review RF84).
          this.#ownMarked.add(compSlot(record.at));
        }
        return;
      case "deferred":
        for (const at of record.ats) {
          this.#deferred.delete(at);
        }
        return;
      case "undeferred":
        this.#deferred.add(record.at);
        return;
      case "charged":
        // A copy: the record may be held by a copy of the session too (`internals.clone`).
        this.#deferred = new Set(record.old);
        return;
      case "string":
        if (record.old === undefined) {
          this.#strings.delete(record.text);
        } else {
          this.#strings.set(record.text, record.old);
        }
        return;
      case "nextString":
        this.#nextString = record.old;
        return;
      case "noted":
        this.#noted.pop();
        return;
      case "checked":
        this.#noted = record.noted;
        return;
      case "type":
        this.#types.delete(record.key);
        this.#typeKeys.pop();
        return;
      case "template":
        this.#templates.delete(record.key);
        return;
      case "hold":
        if (record.reused) {
          this.#held[record.handle] = undefined;
          this.#free.push(record.handle);
        } else {
          this.#held.pop();
        }
        return;
      case "release":
        this.#released.pop();
        if (record.held.token !== undefined) {
          this.#tokens.set(record.held.token, record.handle);
        }
        this.#held[record.handle] = record.held;
        return;
      case "sent": {
        this.#nextToken = record.token;
        if (record.old !== null) {
          this.#tokens.delete(record.token);
          if (record.old !== undefined) {
            this.#tokens.set(record.old, record.handle);
          }
          const held = this.#held[record.handle];
          if (held !== undefined) {
            held.token = record.old;
          }
        }
        return;
      }
      case "freed":
        this.#released = this.#free.splice(this.#free.length - record.count);
        return;
      case "reset": {
        const old = record.old;
        // Every handler held at the reset is held again by now, and the old token map names the
        // handle of each token.
        for (const [token, handle] of old.tokens) {
          const held = this.#held[handle];
          if (held !== undefined) {
            held.token = token;
          }
        }
        this.#strings = old.strings;
        this.#nextString = old.nextString;
        this.#types = old.types;
        this.#typeKeys = old.typeKeys;
        this.#templates = old.templates;
        this.#noted = old.noted;
        this.#tokens = old.tokens;
        this.#nextToken = old.nextToken;
      }
    }
  }

  // ----------------------------------------------------------------------------- the metered build

  /**
   * @internal What a test reads of the tables, and nothing in the guarded build: `dump`, the tables
   * in a canonical form for a comparison of two sessions, in which `handler` names a handler; and
   * `clone`, a copy that shares nothing a later write changes, the tables and the journal whole,
   * as a copy of a session copies them.
   */
  static readonly internals = metered
    ? {
      dump<T>(tables: Journaled<T>, handler: (held: T) => unknown): unknown {
        const sorted = <K extends string | number, V>(map: Map<K, V>): [K, V][] =>
          [...map].sort((left, right) => (left[0] < right[0] ? -1 : left[0] > right[0] ? 1 : 0));
        return {
          strings: sorted(tables.#strings).map(([text, sent]) => [text, sent.id ?? null, sent.count, sent.pinned]),
          nextString: tables.#nextString,
          types: tables.#typeKeys,
          templates: sorted(tables.#templates),
          noted: tables.#noted,
          held: tables.#held.map((held) => (held === undefined ? null : [handler(held.handler), held.token ?? null])),
          free: tables.#free,
          released: tables.#released,
          tokens: sorted(tables.#tokens),
          nextToken: tables.#nextToken,
          marked: [...tables.#marked].sort((left, right) => left - right),
          below: [...tables.#below].sort((left, right) => left - right),
          comps: [...tables.#comps].sort((left, right) => left[0] - right[0]),
          deferred: [...tables.#deferred].sort((left, right) => left - right),
          journal: [tables.#records.length, tables.#settled],
        };
      },
      clone<T>(tables: Journaled<T>): Journaled<T> {
        wholeCopy();
        const copy = new Journaled<T>();
        copy.#strings = new Map(tables.#strings);
        copy.#nextString = tables.#nextString;
        copy.#types = new Map(tables.#types);
        copy.#typeKeys = [...tables.#typeKeys];
        copy.#templates = new Map(tables.#templates);
        copy.#noted = [...tables.#noted];
        copy.#held = tables.#held.map((held) => (held === undefined ? undefined : { ...held }));
        copy.#free = [...tables.#free];
        copy.#released = [...tables.#released];
        copy.#tokens = new Map(tables.#tokens);
        copy.#nextToken = tables.#nextToken;
        copy.#marked = new Set(tables.#marked);
        copy.#below = new Set(tables.#below);
        copy.#comps = new Map(tables.#comps);
        copy.#ownMarked = new Set(tables.#ownMarked);
        copy.#deferred = new Set(tables.#deferred);
        copy.#records = tables.#records.map(copiedRecord);
        copy.#settled = tables.#settled;
        return copy;
      },
    }
    : undefined;
}

/**
 * A journal record as a copy made by the test `clone` holds it: a record whose undo installs or
 * changes an object of the tables gets its own, so that the session and its copy share nothing a
 * later write changes (RF91, RF93).
 */
function copiedRecord<T>(record: Entry<T>): Entry<T> {
  switch (record.k) {
    case "release":
      return { ...record, held: { ...record.held } };
    case "checked":
      return { ...record, noted: [...record.noted] };
    case "reset": {
      const old = record.old;
      return {
        ...record,
        old: {
          ...old,
          strings: new Map(old.strings),
          types: new Map(old.types),
          typeKeys: [...old.typeKeys],
          templates: new Map(old.templates),
          noted: [...old.noted],
          tokens: new Map(old.tokens),
        },
      };
    }
    default:
      return record;
  }
}
