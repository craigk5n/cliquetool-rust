//! Groups found so far, and a quick way to tell if a clique is part of one.

use std::ops::Range;

use crate::group::contains_all;
use crate::{Graph, Group, NodeId};

/// Groups, and an index of which ones each node is in.
pub(crate) struct KnownGroups {
    groups: Vec<Group>,
    /// Positions in `groups` for each node, in ascending order.
    groups_of: Vec<Vec<usize>>,
}

impl KnownGroups {
    pub fn new(graph: &Graph, groups: Vec<Group>) -> Self {
        let mut known = Self {
            groups: Vec::with_capacity(groups.len()),
            groups_of: vec![Vec::new(); graph.len()],
        };
        for group in groups {
            known.push(group);
        }
        known
    }

    pub fn len(&self) -> usize {
        self.groups.len()
    }

    pub fn push(&mut self, group: Group) {
        for &id in &group.members {
            self.groups_of[id].push(self.groups.len());
        }
        self.groups.push(group);
    }

    /// Is `members` equal to, or a subset of, any group at these positions?
    pub fn covers(&self, positions: Range<usize>, members: &[NodeId]) -> bool {
        // Any such group is listed for every member, so use the shortest list.
        let shortest = members
            .iter()
            .map(|&id| &self.groups_of[id])
            .min_by_key(|groups| groups.len());
        let Some(shortest) = shortest else {
            return !positions.is_empty();
        };
        shortest
            .iter()
            .rev()
            .skip_while(|&&position| position >= positions.end)
            .take_while(|&&position| position >= positions.start)
            .any(|&position| contains_all(&self.groups[position].members, members))
    }

    pub fn into_groups(self) -> Vec<Group> {
        self.groups
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::group::is_covered;
    use crate::test_support::random_graph;

    #[test]
    fn finds_the_same_as_checking_every_group() {
        let graph = random_graph(12, 0, &mut 1);
        let mut state = 9u32;
        let mut random_members = || -> Vec<NodeId> {
            state = state.wrapping_mul(1_103_515_245).wrapping_add(12345);
            graph
                .node_ids()
                .filter(|id| state >> (id + 16) & 1 == 1)
                .collect()
        };
        let groups: Vec<Group> = (0..30).map(|_| Group::new("", random_members())).collect();
        let known = KnownGroups::new(&graph, groups.clone());
        for _ in 0..200 {
            let members: Vec<NodeId> = random_members().into_iter().take(3).collect();
            for range in [0..30, 0..10, 10..30, 30..30] {
                assert_eq!(
                    known.covers(range.clone(), &members),
                    is_covered(&groups[range], &members)
                );
            }
        }
    }
}
