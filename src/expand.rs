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
    let mut found = if min_links == members.len() {
        linked_to_all(graph, members)
    } else {
        count_links(graph, members)
    };
    found.retain(|c| c.group_links >= min_links);
    found.sort_by_key(|c| (Reverse(c.group_links), graph.links(c.id).len()));
    found
}

/// The nodes that link to every member. Each links to the first one, so those
/// are the only ones to try.
fn linked_to_all(graph: &Graph, members: &[NodeId]) -> Vec<Candidate> {
    let Some((&first, rest)) = members.split_first() else {
        return Vec::new();
    };
    graph
        .links(first)
        .iter()
        .filter(|&&id| rest.iter().all(|&member| graph.are_linked(member, id)))
        .map(|&id| Candidate {
            id,
            group_links: members.len(),
        })
        .collect()
}

/// The nodes outside the group that link to any member, in the order found.
fn count_links(graph: &Graph, members: &[NodeId]) -> Vec<Candidate> {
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

/// Add the best candidate to a clique, if there is one.
#[cfg(test)]
pub(crate) fn add_best(graph: &Graph, mut clique: Vec<NodeId>) -> Vec<NodeId> {
    clique.extend(best_candidate(graph, &clique));
    clique
}

/// Grow a clique by repeatedly adding the best candidate until none is left.
pub(crate) fn add_all_best(graph: &Graph, mut clique: Vec<NodeId>) -> Vec<NodeId> {
    while let Some(best) = best_candidate(graph, &clique) {
        clique.push(best);
    }
    clique
}

fn best_candidate(graph: &Graph, clique: &[NodeId]) -> Option<NodeId> {
    ranked_candidates(graph, clique, clique.len())
        .first()
        .copied()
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
    fn cliques_grow_until_complete() {
        let (graph, _) = graph_with_cliques(&[6]);
        assert_eq!(add_best(&graph, vec![0, 1]).len(), 3);
        let clique = add_all_best(&graph, vec![0, 1]);
        assert_eq!(clique.len(), 6);
        assert_eq!(add_best(&graph, clique.clone()), clique);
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
