//! The node id allocator: ids are allocated and freed in runs, and a free run is reused only by a
//! run of its own length.

use std::cmp::{Ordering, Reverse};
use std::collections::{BinaryHeap, HashMap};

/// The start of a free run. Comparing two of them is counted in a test build, so a test can show
/// that an allocation does not scan the free runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Start(u32);

impl PartialOrd for Start {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Start {
    fn cmp(&self, other: &Self) -> Ordering {
        #[cfg(test)]
        COMPARISONS.with(|count| count.set(count.get() + 1));
        self.0.cmp(&other.0)
    }
}

#[cfg(test)]
thread_local! {
    static COMPARISONS: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

/// The free node ids of one session, kept as whole runs.
///
/// <para>A `CREATE` takes a run of one and an `INSTANCE` a run of its addressable tnodes. A run of
/// `n` takes the lowest-starting free run that was allocated as a run of exactly `n`, and the `n`
/// ids after the highest id ever allocated when there is none. A run is never split or joined with
/// another, so an allocation looks only at the heap of its own length.</para>
///
/// <para>A released run is free at once. A producer that frees ids "from the next batch" holds its
/// frees back and releases them when the batch is written.</para>
#[derive(Debug, Clone, Default)]
pub struct NodeRuns {
    free: HashMap<u32, BinaryHeap<Reverse<Start>>>,
    next_fresh: u32,
}

impl NodeRuns {
    /// An allocator with no id allocated.
    pub fn new() -> Self {
        Self::default()
    }

    /// Allocates a run of `length` ids and returns its first id, or `None` when the ids run out.
    pub fn allocate(&mut self, length: u32) -> Option<u32> {
        if length == 0 {
            return Some(self.next_fresh);
        }
        if let Some(heap) = self.free.get_mut(&length) {
            if let Some(Reverse(Start(base))) = heap.pop() {
                if heap.is_empty() {
                    self.free.remove(&length);
                }
                return Some(base);
            }
        }
        let base = self.next_fresh;
        self.next_fresh = base.checked_add(length)?;
        Some(base)
    }

    /// Frees the run of `length` ids at `base`, which must have been allocated as that run.
    pub fn release(&mut self, base: u32, length: u32) {
        if length == 0 {
            return;
        }
        debug_assert!(base + length <= self.next_fresh);
        self.free
            .entry(length)
            .or_default()
            .push(Reverse(Start(base)));
    }

    /// One more than the highest id ever allocated.
    pub fn next_fresh(&self) -> u32 {
        self.next_fresh
    }

    /// Forgets every run, as a reset does.
    pub fn clear(&mut self) {
        self.free.clear();
        self.next_fresh = 0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn comparisons() -> u64 {
        COMPARISONS.with(|count| count.get())
    }

    #[test]
    fn a_single_node_takes_the_lowest_free_id() {
        let mut runs = NodeRuns::new();
        for expected in 0..10 {
            assert_eq!(runs.allocate(1), Some(expected));
        }
        runs.release(7, 1);
        runs.release(4, 1);
        assert_eq!(runs.allocate(1), Some(4));
        assert_eq!(runs.allocate(1), Some(7));
        assert_eq!(runs.allocate(1), Some(10));
    }

    #[test]
    fn an_instance_reuses_a_freed_run_of_its_own_length() {
        let mut runs = NodeRuns::new();
        // Ids 0 to 40: singles 0 to 11, a run of three at 12, singles 15 to 40.
        for _ in 0..12 {
            runs.allocate(1);
        }
        assert_eq!(runs.allocate(3), Some(12));
        for _ in 15..41 {
            runs.allocate(1);
        }
        assert_eq!(runs.next_fresh(), 41);
        runs.release(12, 3);
        runs.release(20, 1);
        assert_eq!(runs.allocate(3), Some(12));
        assert_eq!(runs.allocate(4), Some(41));
        assert_eq!(runs.allocate(1), Some(20));
    }

    #[test]
    fn a_free_run_is_never_split_or_joined() {
        let mut runs = NodeRuns::new();
        assert_eq!(runs.allocate(3), Some(0));
        assert_eq!(runs.allocate(3), Some(3));
        runs.release(0, 3);
        runs.release(3, 3);
        // Six free ids in a row, and neither a run of six nor a run of one takes them.
        assert_eq!(runs.allocate(6), Some(6));
        assert_eq!(runs.allocate(1), Some(12));
        assert_eq!(runs.allocate(3), Some(0));
        assert_eq!(runs.allocate(3), Some(3));
    }

    #[test]
    fn allocation_does_not_scan_the_free_runs() {
        let mut runs = NodeRuns::new();
        let rows = 10_000u32;
        let bases: Vec<u32> = (0..rows).map(|_| runs.allocate(3).unwrap()).collect();
        for base in bases.iter().step_by(2) {
            runs.release(*base, 3);
        }
        let high = runs.next_fresh();

        // A run of four finds no free run of its own length, and compares none of the 5,000 free
        // runs of three.
        let before = comparisons();
        for index in 0..5_000 {
            assert_eq!(runs.allocate(4), Some(high + index * 4));
        }
        assert_eq!(comparisons() - before, 0);

        // A run of three takes the lowest free run, comparing at most a logarithm of them.
        let free = 5_000u32;
        let bound = 2 * u64::from(u32::BITS - free.leading_zeros());
        for expected in bases.iter().step_by(2) {
            let before = comparisons();
            assert_eq!(runs.allocate(3), Some(*expected));
            assert!(comparisons() - before <= bound);
        }
    }
}
