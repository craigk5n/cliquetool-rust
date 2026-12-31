use crate::group::remove_subsets;
use crate::{Graph, Group, GroupParams};

/// Remove members that link to too few of the others, then drop groups smaller
/// than `min_size` and groups contained in another.
pub fn prune_groups(
    graph: &Graph,
    groups: Vec<Group>,
    params: &GroupParams,
    min_size: usize,
) -> Vec<Group> {
    log::debug!("Pruning groups...");
    let pruned: Vec<Group> = groups
        .into_iter()
        .filter(|group| group.len() >= min_size)
        .map(|group| prune_group(graph, group, params))
        .filter(|group| group.len() >= min_size)
        .collect();
    remove_subsets(pruned)
}

/// Members are removed one at a time, since each removal changes both the link
/// counts of the rest and how many links are required.
fn prune_group(graph: &Graph, group: Group, params: &GroupParams) -> Group {
    let mut members = group.members;
    loop {
        let min_links = params.min_links(members.len());
        let Some(position) = members
            .iter()
            .position(|&id| graph.links_into(id, &members) < min_links)
        else {
            return Group::new(group.name, members);
        };
        let id = members.remove(position);
        log::debug!("Pruned {} from group {}", graph.name(id), group.name);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{attach, graph_with_cliques};
    use std::path::Path;

    fn params() -> GroupParams {
        GroupParams::read(Path::new("testdata/test_params.txt")).unwrap()
    }

    #[test]
    fn weakly_linked_members_are_removed_from_every_group() {
        let (mut graph, groups) = graph_with_cliques(&[8, 8, 8]);
        let with_weak_members: Vec<Group> = groups
            .iter()
            .map(|g| {
                let weak = attach(&mut graph, &format!("weak-{}", g.name), &g.members[..2]);
                let members = g.members.iter().copied().chain([weak]).collect();
                Group::new(g.name.clone(), members)
            })
            .collect();
        assert_eq!(
            prune_groups(&graph, with_weak_members, &params(), 3),
            groups
        );
    }

    #[test]
    fn small_groups_are_dropped_without_skipping_others() {
        let (graph, groups) = graph_with_cliques(&[3, 3, 5, 3, 5]);
        let pruned = prune_groups(&graph, groups.clone(), &params(), 4);
        assert_eq!(pruned, [groups[2].clone(), groups[4].clone()]);
    }

    #[test]
    fn groups_that_become_identical_leave_one() {
        let (mut graph, groups) = graph_with_cliques(&[8]);
        let x = attach(&mut graph, "x", &[0]);
        let y = attach(&mut graph, "y", &[1]);
        let with = |name: &str, extra| {
            Group::new(
                name,
                groups[0].members.iter().copied().chain([extra]).collect(),
            )
        };
        let pruned = prune_groups(&graph, vec![with("x", x), with("y", y)], &params(), 3);
        assert_eq!(pruned, [Group::new("x", groups[0].members.clone())]);
    }

    #[test]
    fn a_group_with_no_links_is_dropped() {
        let mut graph = Graph::new();
        let ids = (0..5).map(|i| graph.add_node(&i.to_string())).collect();
        let pruned = prune_groups(&graph, vec![Group::new("g", ids)], &params(), 3);
        assert!(pruned.is_empty());
    }
}
