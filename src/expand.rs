//! Growing a group by adding the nodes that link to it.

use std::cmp::Reverse;
use std::collections::{HashMap, HashSet};

use crate::group::is_covered;
use crate::{Graph, Group, GroupParams, NodeId};

/// A node outside a group, and how many of the group's members it links to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Candidate {
    pub id: NodeId,
    pub group_links: usize,
}

/// Nodes outside the group with at least `min_links` links into it.
///
/// Those with the most links come first; of those, the ones with the fewest
/// links overall, since more of their links are to this group.
pub(crate) fn candidates(graph: &Graph, members: &[NodeId], min_links: usize) -> Vec<Candidate> {
    let member_set: HashSet<NodeId> = members.iter().copied().collect();
    let mut positions: HashMap<NodeId, usize> = HashMap::new();
    let mut found: Vec<Candidate> = Vec::new();
    for &member in members {
        for &id in graph.links(member) {
            if member_set.contains(&id) {
                continue;
            }
            let position = *positions.entry(id).or_insert_with(|| {
                found.push(Candidate { id, group_links: 0 });
                found.len() - 1
            });
            found[position].group_links += 1;
        }
    }
    found.retain(|c| c.group_links >= min_links);
    found.sort_by_key(|c| (Reverse(c.group_links), graph.links(c.id).len()));
    found
}

/// Like [`candidates`], but those tied for the most links are ordered by how
/// many of each other they link to. Adding a well-connected one first leaves
/// more of the others eligible.
fn ranked_candidates(graph: &Graph, members: &[NodeId], min_links: usize) -> Vec<NodeId> {
    let found = candidates(graph, members, min_links);
    let most = found.first().map_or(0, |c| c.group_links);
    let mut ids: Vec<NodeId> = found.iter().map(|c| c.id).collect();
    let tied = found.iter().take_while(|c| c.group_links == most).count();
    let tied_ids = ids[..tied].to_vec();
    ids[..tied].sort_by_cached_key(|&id| Reverse(graph.links_into(id, &tied_ids)));
    ids
}

/// Grow a clique by repeatedly adding the best candidate until none is left.
///
/// Returns `None` once the clique is found to be part of a known group. This
/// check keeps the search fast, but means some cliques can be missed.
pub(crate) fn grow_clique(
    graph: &Graph,
    seed: Vec<NodeId>,
    known: &[Group],
) -> Option<Vec<NodeId>> {
    let mut clique = seed;
    let mut grew = false;
    while let Some(&best) = ranked_candidates(graph, &clique, clique.len()).first() {
        clique.push(best);
        grew = true;
        if is_covered(known, &clique) {
            return None;
        }
    }
    (grew || !is_covered(known, &clique)).then_some(clique)
}

/// Every way of growing a group, following each eligible candidate in turn
/// until no more can be added. Empty if the group cannot grow.
pub(crate) fn grow_all_ways(graph: &Graph, group: &Group, params: &GroupParams) -> Vec<Group> {
    let mut found = Vec::new();
    grow_into(graph, group, params, &mut found);
    found
}

/// Returns false if the group has no eligible candidates.
fn grow_into(graph: &Graph, group: &Group, params: &GroupParams, found: &mut Vec<Group>) -> bool {
    let min_links = params.min_links(group.len() + 1);
    let next = ranked_candidates(graph, &group.members, min_links);
    for &id in &next {
        let members: Vec<NodeId> = group.members.iter().copied().chain([id]).collect();
        if is_covered(found, &members) {
            continue;
        }
        let larger = Group::new(group.name.as_str(), members);
        if !grow_into(graph, &larger, params, found) {
            found.push(larger);
        }
    }
    !next.is_empty()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{attach, graph_with_cliques};
    use std::path::Path;

    fn ids(found: &[Candidate]) -> Vec<NodeId> {
        found.iter().map(|c| c.id).collect()
    }

    #[test]
    fn candidates_need_enough_links_and_best_come_first() {
        let (mut graph, groups) = graph_with_cliques(&[10, 10]);
        let members = &groups[0].members;
        assert!(candidates(&graph, members, 1).is_empty());

        let five = attach(&mut graph, "five", &members[..5]);
        assert!(candidates(&graph, members, 6).is_empty());
        assert_eq!(ids(&candidates(&graph, members, 5)), [five]);

        let seven = attach(&mut graph, "seven", &members[..7]);
        assert_eq!(ids(&candidates(&graph, members, 6)), [seven]);
        assert_eq!(ids(&candidates(&graph, members, 5)), [seven, five]);
        assert_eq!(candidates(&graph, members, 5)[0].group_links, 7);
    }

    #[test]
    fn ties_prefer_fewer_links_overall() {
        let (mut graph, groups) = graph_with_cliques(&[4, 3]);
        let mut targets = groups[0].members[..2].to_vec();
        targets.extend(&groups[1].members);
        let busy = attach(&mut graph, "busy", &targets);
        let focused = attach(&mut graph, "focused", &groups[0].members[..2]);
        assert_eq!(
            ids(&candidates(&graph, &groups[0].members, 2)),
            [focused, busy]
        );
    }

    #[test]
    fn mutually_linked_candidates_rank_first() {
        let (mut graph, groups) = graph_with_cliques(&[3]);
        let members = &groups[0].members;
        let loner = attach(&mut graph, "loner", members);
        let a = attach(&mut graph, "a", members);
        let b = attach(&mut graph, "b", members);
        graph.add_link(a, b);
        assert_eq!(ranked_candidates(&graph, members, 3), [a, b, loner]);
    }

    #[test]
    fn cliques_grow_until_complete_or_known() {
        let (graph, groups) = graph_with_cliques(&[6]);
        let clique = grow_clique(&graph, vec![0, 1], &[]).unwrap();
        assert_eq!(clique.len(), 6);
        assert_eq!(grow_clique(&graph, vec![0, 1], &groups), None);
    }

    #[test]
    fn groups_grow_to_include_dense_neighbors_only() {
        let (mut graph, groups) = graph_with_cliques(&[10, 10]);
        attach(&mut graph, "five", &groups[0].members[..5]);
        let eight = attach(&mut graph, "eight", &groups[0].members[..8]);
        let params = GroupParams::read(Path::new("testdata/test_params.txt")).unwrap();
        let grown = grow_all_ways(&graph, &groups[0], &params);
        assert_eq!(grown.len(), 1);
        assert_eq!(grown[0].len(), 11);
        assert!(grown[0].members.contains(&eight));
        assert!(grow_all_ways(&graph, &groups[1], &params).is_empty());
    }
}
