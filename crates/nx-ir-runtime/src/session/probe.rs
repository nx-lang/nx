//! Counters a test build keeps of what the reactive path must not do: hash a name, find a field
//! by comparing names, build a name-keyed map, or convert a value to or from `NxValue`. Each is counted where the runtime
//! does it, on the thread that does it. Outside a test build every function here is empty, so
//! the counting costs nothing.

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
