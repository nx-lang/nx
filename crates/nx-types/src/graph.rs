//! Groups in a graph of declarations that read each other.

/// The groups of nodes that all reach each other, each after the groups it reads. `reads` lists,
/// for each node, the nodes it reads. A node on no cycle is a group of its own, and the members of
/// a group are in ascending order.
///
/// <para>Tarjan's algorithm, with its own stack: a long chain of declarations must not overflow
/// the thread's.</para>
pub fn connected_groups(reads: &[Vec<usize>]) -> Vec<Vec<usize>> {
    const UNSEEN: usize = usize::MAX;
    let mut index = vec![UNSEEN; reads.len()];
    let mut low = vec![0; reads.len()];
    let mut on_stack = vec![false; reads.len()];
    let mut stack = Vec::new();
    let mut next = 0;
    let mut groups = Vec::new();
    for root in 0..reads.len() {
        if index[root] != UNSEEN {
            continue;
        }
        // Each entry is a node and how many of its reads have been followed.
        let mut walk = vec![(root, 0)];
        while let Some((node, followed)) = walk.last_mut() {
            let node = *node;
            if *followed == 0 {
                index[node] = next;
                low[node] = next;
                next += 1;
                stack.push(node);
                on_stack[node] = true;
            }
            if let Some(read) = reads[node].get(*followed).copied() {
                *followed += 1;
                if index[read] == UNSEEN {
                    walk.push((read, 0));
                } else if on_stack[read] {
                    low[node] = low[node].min(index[read]);
                }
                continue;
            }
            walk.pop();
            if let Some((reader, _)) = walk.last() {
                low[*reader] = low[*reader].min(low[node]);
            }
            if low[node] == index[node] {
                let start = stack
                    .iter()
                    .rposition(|on_stack| *on_stack == node)
                    .expect("a node stays on the stack until its group is found");
                let mut members = stack.split_off(start);
                for member in &members {
                    on_stack[*member] = false;
                }
                members.sort_unstable();
                groups.push(members);
            }
        }
    }
    groups
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_group_comes_after_the_ones_it_reads() {
        let reads = [vec![1, 4], vec![2], vec![1, 3], vec![], vec![4]];
        assert_eq!(
            connected_groups(&reads),
            [vec![3], vec![1, 2], vec![4], vec![0]]
        );
    }
}
