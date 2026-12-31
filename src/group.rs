use std::cmp::Reverse;
use std::collections::HashSet;

use crate::{Graph, NodeId};

/// A named set of nodes. Members are unique.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Group {
    pub name: String,
    pub members: Vec<NodeId>,
}

impl Group {
    pub fn new(name: impl Into<String>, members: Vec<NodeId>) -> Self {
        Self {
            name: name.into(),
            members,
        }
    }

    pub fn len(&self) -> usize {
        self.members.len()
    }

    pub fn is_empty(&self) -> bool {
        self.members.is_empty()
    }

    pub fn shared_with(&self, other: &Group) -> usize {
        self.members
            .iter()
            .filter(|id| other.members.contains(id))
            .count()
    }

    /// Links between members, counted once from each end.
    pub fn internal_links(&self, graph: &Graph) -> usize {
        self.members
            .iter()
            .map(|&id| graph.links_into(id, &self.members))
            .sum()
    }
}

/// Does `superset` contain every node of `subset`?
pub(crate) fn contains_all(superset: &[NodeId], subset: &[NodeId]) -> bool {
    superset.len() >= subset.len() && subset.iter().all(|id| superset.contains(id))
}

/// Is `members` equal to, or a subset of, any of `groups`? Searches backwards,
/// since a new group usually resembles the most recently added ones.
pub(crate) fn is_covered(groups: &[Group], members: &[NodeId]) -> bool {
    groups
        .iter()
        .rev()
        .any(|group| contains_all(&group.members, members))
}

/// Sort groups so the largest come first. Groups of equal size keep their order.
pub fn sort_by_size(mut groups: Vec<Group>) -> Vec<Group> {
    groups.sort_by_key(|group| Reverse(group.len()));
    groups
}

/// Name each group with `prefix` and its position, starting from 00000.
pub fn rename_groups(groups: Vec<Group>, prefix: &str) -> Vec<Group> {
    groups
        .into_iter()
        .enumerate()
        .map(|(i, group)| Group::new(format!("{prefix}{i:05}"), group.members))
        .collect()
}

/// Remove every group whose members all belong to another group. Of several
/// identical groups, the first is kept.
pub fn remove_subsets(groups: Vec<Group>) -> Vec<Group> {
    let redundant: Vec<bool> = groups
        .iter()
        .enumerate()
        .map(|(i, group)| {
            groups.iter().enumerate().any(|(j, other)| {
                i != j
                    && contains_all(&other.members, &group.members)
                    && (other.len() > group.len() || j < i)
            })
        })
        .collect();
    let before = groups.len();
    let kept: Vec<Group> = groups
        .into_iter()
        .zip(redundant)
        .filter_map(|(group, redundant)| (!redundant).then_some(group))
        .collect();
    log::debug!("Removed subsets: {before} -> {} groups", kept.len());
    kept
}

/// Make names unique by adding `-1`, `-2`, ... to repeated ones.
pub(crate) fn uniquify_names(groups: Vec<Group>) -> Vec<Group> {
    let mut reserved: HashSet<String> = groups.iter().map(|g| g.name.clone()).collect();
    let mut seen = HashSet::new();
    groups
        .into_iter()
        .map(|group| {
            if seen.insert(group.name.clone()) {
                return group;
            }
            let name = (1..)
                .map(|n| format!("{}-{n}", group.name))
                .find(|name| !reserved.contains(name))
                .expect("an unused suffix always exists");
            reserved.insert(name.clone());
            seen.insert(name.clone());
            Group::new(name, group.members)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::graph_with_cliques;

    fn names(groups: &[Group]) -> Vec<&str> {
        groups.iter().map(|g| g.name.as_str()).collect()
    }

    #[test]
    fn sorting_puts_largest_first_and_is_stable() {
        let sorted = sort_by_size(vec![
            Group::new("small", vec![1]),
            Group::new("big1", vec![1, 2]),
            Group::new("big2", vec![3, 4]),
        ]);
        assert_eq!(names(&sorted), ["big1", "big2", "small"]);
    }

    #[test]
    fn renaming_numbers_from_zero() {
        let groups = vec![Group::new("x", vec![1]), Group::new("y", vec![2])];
        assert_eq!(
            names(&rename_groups(groups, "testing")),
            ["testing00000", "testing00001"]
        );
    }

    #[test]
    fn shared_members_are_counted() {
        let a = Group::new("a", vec![1, 2, 3]);
        assert_eq!(a.shared_with(&Group::new("b", vec![4, 5])), 0);
        assert_eq!(a.shared_with(&Group::new("b", vec![3, 1, 9])), 2);
    }

    #[test]
    fn subsets_are_removed() {
        let groups = remove_subsets(vec![
            Group::new("sub", vec![2, 1]),
            Group::new("super", vec![1, 2, 3]),
            Group::new("other", vec![3, 4]),
        ]);
        assert_eq!(names(&groups), ["super", "other"]);
    }

    #[test]
    fn one_of_several_identical_groups_is_kept() {
        let groups = remove_subsets(vec![
            Group::new("first", vec![1, 2]),
            Group::new("second", vec![2, 1]),
            Group::new("third", vec![1, 2]),
        ]);
        assert_eq!(names(&groups), ["first"]);
    }

    #[test]
    fn repeated_names_get_unused_suffixes() {
        let groups = ["a", "a", "a-1", "a"].map(|n| Group::new(n, vec![]));
        assert_eq!(
            names(&uniquify_names(groups.into())),
            ["a", "a-2", "a-1", "a-3"]
        );
    }

    #[test]
    fn internal_links_count_both_ends() {
        let (graph, groups) = graph_with_cliques(&[10]);
        assert_eq!(groups[0].internal_links(&graph), 90);
    }
}
