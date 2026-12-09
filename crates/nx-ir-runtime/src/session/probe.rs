//! Counters a test build keeps of what the reactive path must not do: hash a name, find a field
//! by comparing names, build a name-keyed map, or convert a value to or from `NxValue`. Each is counted where the runtime
//! does it, on the thread that does it. Outside a test build every function here is empty, so
//! the counting costs nothing.
//!
//! <para>It also counts what a call copies of the session: entries of the id tables, pages of
//! the slot arena, the strings the free step of a batch visits, and the whole copies a call still
//! makes. These counts belong to this implementation, so they are no part of the metered report,
//! whose counts another runtime must reproduce.</para>

#[cfg(test)]
use std::cell::Cell;

/// What was counted on this thread since [`take`] was last called.
#[cfg(test)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) struct Counts {
    /// A declaration, a shape, a module or an environment value found by hashing its name.
    pub(crate) name_hashes: u64,
    /// A field found, or looked for, by comparing its name with the names of a record's
    /// fields one after another, anywhere but in a member read.
    pub(crate) name_scans: u64,
    /// A member read an expression wrote (`row.id`), which the evaluator answers by comparing
    /// the member's name with the names of the record's fields.
    pub(crate) member_reads: u64,
    /// A map keyed by field names built.
    pub(crate) name_maps: u64,
    /// A value converted to or from `NxValue`.
    pub(crate) conversions: u64,
}

#[cfg(test)]
thread_local! {
    static COUNTS: Cell<Counts> = const { Cell::new(Counts {
        name_hashes: 0,
        name_scans: 0,
        member_reads: 0,
        name_maps: 0,
        conversions: 0,
    }) };
}

#[cfg(test)]
fn count(change: impl FnOnce(&mut Counts)) {
    COUNTS.with(|counts| {
        let mut held = counts.get();
        change(&mut held);
        counts.set(held);
    });
}

/// The counts of this thread, which start again from zero.
#[cfg(test)]
pub(crate) fn take() -> Counts {
    COUNTS.with(Cell::take)
}

/// A name is hashed to find what it names.
#[inline(always)]
pub(crate) fn name_hash() {
    #[cfg(test)]
    count(|counts| counts.name_hashes += 1);
}

/// A field is looked for among a record's fields by its name.
#[inline(always)]
pub(crate) fn name_scan() {
    #[cfg(test)]
    count(|counts| counts.name_scans += 1);
}

/// The evaluator reads a member of a record by its name.
#[inline(always)]
pub(crate) fn member_read() {
    #[cfg(test)]
    count(|counts| counts.member_reads += 1);
}

/// A map keyed by field names is built.
#[inline(always)]
pub(crate) fn name_map() {
    #[cfg(test)]
    count(|counts| counts.name_maps += 1);
}

/// A value is converted to or from `NxValue`.
#[inline(always)]
pub(crate) fn conversion() {
    #[cfg(test)]
    count(|counts| counts.conversions += 1);
}

#[cfg(test)]
thread_local! {
    static PANIC: Cell<bool> = const { Cell::new(false) };
}

/// Makes the next engine call of a session on this thread panic, once, so a test can see what a
/// panic part way through a call leaves behind.
#[cfg(test)]
pub(crate) fn panic_next_call() {
    PANIC.with(|panic| panic.set(true));
}

/// Where an engine call of a session begins.
#[inline(always)]
pub(crate) fn panic_point() {
    #[cfg(test)]
    if PANIC.with(Cell::take) {
        panic!("a test asked this call to panic");
    }
}

#[cfg(test)]
thread_local! {
    static GUARDS: Cell<u64> = const { Cell::new(0) };
}

/// A guarded step of a flush or a realization begins: it keeps what it needs to put the tree
/// back, which costs in proportion to the pages of the tree.
#[inline(always)]
pub(crate) fn guard() {
    #[cfg(test)]
    GUARDS.with(|guards| guards.set(guards.get().saturating_add(1)));
}

/// The guarded steps of this thread, which start again from zero.
#[cfg(test)]
pub(crate) fn take_guards() -> u64 {
    GUARDS.with(Cell::take)
}

/// What a call copied of the session on this thread since [`take_copies`] was last called.
#[cfg(test)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) struct Copies {
    /// Entries of the stream tables and the handler table copied.
    pub(crate) table_entries: u64,
    /// Pages of the slot arena copied to be written.
    pub(crate) slot_pages: u64,
    /// Entries of the string table the free step of a batch visited.
    pub(crate) strings_visited: u64,
    /// Entries of the engine's caches copied for a call. Reported only: their size follows the
    /// program.
    pub(crate) cache_entries: u64,
    /// Whole copies of the kept-results store. Reported only.
    pub(crate) kept_stores: u64,
    /// Whole copies of the slot free list and of the free item ids. Reported only.
    pub(crate) free_lists: u64,
    /// Whole copies of the node id runs. Reported only.
    pub(crate) node_runs: u64,
}

#[cfg(test)]
thread_local! {
    static COPIES: Cell<Copies> = const { Cell::new(Copies {
        table_entries: 0,
        slot_pages: 0,
        strings_visited: 0,
        cache_entries: 0,
        kept_stores: 0,
        free_lists: 0,
        node_runs: 0,
    }) };
}

#[cfg(test)]
fn copy(change: impl FnOnce(&mut Copies)) {
    COPIES.with(|copies| {
        let mut held = copies.get();
        change(&mut held);
        copies.set(held);
    });
}

/// The copies of this thread, which start again from zero.
#[cfg(test)]
pub(crate) fn take_copies() -> Copies {
    COPIES.with(Cell::take)
}

/// `entries` entries of an id table are copied.
#[inline(always)]
pub(crate) fn table_copy(_entries: usize) {
    #[cfg(test)]
    copy(|copies| copies.table_entries += _entries as u64);
}

/// A page of the slot arena is copied to be written. Only the test build asks whether a page is
/// shared before it writes one.
#[cfg(test)]
pub(crate) fn slot_page_copy() {
    copy(|copies| copies.slot_pages += 1);
}

/// The free step of a batch visits `entries` entries of the string table.
#[inline(always)]
pub(crate) fn strings_visited(_entries: usize) {
    #[cfg(test)]
    copy(|copies| copies.strings_visited += _entries as u64);
}

/// `entries` entries of the engine's caches are copied for a call.
#[inline(always)]
pub(crate) fn cache_copy(_entries: usize) {
    #[cfg(test)]
    copy(|copies| copies.cache_entries += _entries as u64);
}

/// The kept-results store is copied whole.
#[inline(always)]
pub(crate) fn kept_copy() {
    #[cfg(test)]
    copy(|copies| copies.kept_stores += 1);
}

/// A free list is copied whole.
#[inline(always)]
pub(crate) fn free_list_copy() {
    #[cfg(test)]
    copy(|copies| copies.free_lists += 1);
}

/// The node id runs are copied whole.
#[inline(always)]
pub(crate) fn node_runs_copy() {
    #[cfg(test)]
    copy(|copies| copies.node_runs += 1);
}

#[cfg(test)]
thread_local! {
    /// The journaled writes of the call under way, and the write a test asked to panic at.
    static WRITES: Cell<u64> = const { Cell::new(0) };
    static PANIC_AT: Cell<Option<u64>> = const { Cell::new(None) };
}

/// A call opens its guard on the session's tables: its journaled writes are counted from here.
#[inline(always)]
pub(crate) fn journal_call() {
    #[cfg(test)]
    WRITES.with(|writes| writes.set(0));
}

/// A write to the session's tables or marks was made and journaled.
#[inline(always)]
pub(crate) fn journal_write() {
    #[cfg(test)]
    {
        let count = WRITES.with(|writes| {
            let count = writes.get().saturating_add(1);
            writes.set(count);
            count
        });
        if PANIC_AT.with(Cell::get) == Some(count) {
            PANIC_AT.with(|at| at.set(None));
            panic!("a test asked this call to panic after {count} journaled writes");
        }
    }
}

/// How many journaled writes the last call on this thread made.
#[cfg(test)]
pub(crate) fn writes() -> u64 {
    WRITES.with(Cell::get)
}

/// Makes the next call of a session on this thread panic on its `n`th journaled write, so a
/// test can see what a panic after writes to the tables leaves behind. A call with fewer writes
/// does not panic; [`panic_never`] takes the request back.
#[cfg(test)]
pub(crate) fn panic_after_writes(n: u64) {
    PANIC_AT.with(|at| at.set(Some(n)));
}

/// Takes back a request of [`panic_after_writes`] that no call reached.
#[cfg(test)]
pub(crate) fn panic_never() {
    PANIC_AT.with(|at| at.set(None));
}

#[cfg(test)]
thread_local! {
    /// The highest live-node and live-item counts reached on this thread.
    static PEAKS: Cell<(u64, u64)> = const { Cell::new((0, 0)) };
}

/// The live counts rose to `nodes` and `items`: the highest of each is kept.
#[inline(always)]
pub(crate) fn live(_nodes: u64, _items: u64) {
    #[cfg(test)]
    PEAKS.with(|peaks| {
        let (nodes, items) = peaks.get();
        peaks.set((nodes.max(_nodes), items.max(_items)));
    });
}

/// The highest live-node and live-item counts reached on this thread since the last take.
#[cfg(test)]
pub(crate) fn take_peaks() -> (u64, u64) {
    PEAKS.with(Cell::take)
}
