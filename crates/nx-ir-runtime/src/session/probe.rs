//! Counters a test build keeps of what the reactive path must not do: hash a name, build a
//! name-keyed map, or convert a value to or from `NxValue`. Each is counted where the runtime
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
    /// A map keyed by field names built.
    pub(crate) name_maps: u64,
    /// A value converted to or from `NxValue`.
    pub(crate) conversions: u64,
}

#[cfg(test)]
thread_local! {
    static COUNTS: Cell<Counts> = const { Cell::new(Counts { name_hashes: 0, name_maps: 0, conversions: 0 }) };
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
