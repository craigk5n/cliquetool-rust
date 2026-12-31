use crate::expand::candidates;
use crate::group::{rename_groups, sort_by_size};
use crate::grow::grow_cliques;
use crate::progress::Progress;
use crate::{Graph, Group, NodeId};

/// How many times to search for cliques.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Passes {
    /// Stop after this many passes, or sooner if one finds nothing new.
    AtMost(u32),
    /// Continue until a pass finds nothing new, then recheck everything once.
    UntilDone,
}

/// Find most of the cliques in a graph, largest first.
///
/// `min_size` rules out nodes with too few links; smaller cliques found along
/// the way are still returned. This is not an exhaustive search. A clique can
/// be missed when all its members belong to other cliques; extra passes look
/// for those.
///
/// The search uses all processors, but the result is always the same.
pub fn find_cliques(graph: &Graph, min_size: usize, passes: Passes) -> Vec<Group> {
    log::info!("Finding complete groups...");
    let first_pass = search_all_links(graph, min_size);
    let found = search_for_missed(graph, first_pass, passes);
    log::debug!(
        "Found {} groups of size {min_size} or larger",
        found.iter().filter(|g| g.len() >= min_size).count()
    );
    rename_groups(sort_by_size(found), "cliquetoolDense")
}

/// Grow a clique from every link of every node that could be in a clique of
/// `min_size`.
fn search_all_links(graph: &Graph, min_size: usize) -> Vec<Group> {
    // Each member of a clique of size n has at least n-1 links.
    let nodes: Vec<NodeId> = graph
        .node_ids()
        .filter(|&id| graph.links(id).len() + 1 >= min_size)
        .collect();
    let links_of = |&id: &NodeId| graph.links(id).iter().map(|&to| vec![id, to]).collect();
    // A lone link is only of interest if pairs were asked for.
    let keep = |clique: &[NodeId]| clique.len() > 2 || min_size <= 2;
    let progress = Progress::new(nodes.len());
    let found = grow_cliques(graph, &nodes, links_of, keep, Vec::new(), &progress);
    progress.finish("Find");
    found
}

fn search_for_missed(graph: &Graph, first_pass: Vec<Group>, passes: Passes) -> Vec<Group> {
    let first_pass_count = first_pass.len();
    let mut found = first_pass;
    let mut start = 0;
    let mut pass = 2;
    while match passes {
        Passes::AtMost(limit) => pass <= limit,
        Passes::UntilDone => true,
    } {
        let before = found.len();
        found = recheck_groups(graph, found, start, pass);
        if found.len() == before {
            break;
        }
        start = before;
        pass += 1;
    }
    // Later cliques may have made groups that were skipped earlier eligible.
    if passes == Passes::UntilDone && found.len() != first_pass_count {
        found = recheck_groups(graph, found, 0, pass + 1);
    }
    found
}

/// Look for missed cliques near the groups from `start` onwards.
///
/// Only groups whose members all belong to other groups too are checked, as
/// those are where a clique can be missed.
fn recheck_groups(graph: &Graph, groups: Vec<Group>, start: usize, pass: u32) -> Vec<Group> {
    log::info!("Searching for missed complete groups (pass {pass})...");
    let mut memberships = vec![0usize; graph.len()];
    for &id in groups.iter().flat_map(|g| &g.members) {
        memberships[id] += 1;
    }
    let to_check: Vec<Vec<NodeId>> = groups[start..]
        .iter()
        .filter(|g| g.members.iter().all(|&id| memberships[id] >= 2))
        .map(|g| g.members.clone())
        .collect();
    log::debug!("{} groups to recheck", to_check.len());

    let before = groups.len();
    let progress = Progress::new(to_check.len());
    let swaps = |members: &Vec<NodeId>| with_one_swapped(graph, members);
    let found = grow_cliques(graph, &to_check, swaps, |_| true, groups, &progress);
    progress.finish("Recheck");
    log::debug!(
        "Found {} missing groups on pass {pass}",
        found.len() - before
    );
    found
}

/// Swap out each member in turn for every other node that links to all the
/// rest. Each result might lead to a new clique.
fn with_one_swapped(graph: &Graph, members: &[NodeId]) -> Vec<Vec<NodeId>> {
    let mut swapped = Vec::new();
    for &removed in members {
        let rest: Vec<NodeId> = members
            .iter()
            .copied()
            .filter(|&id| id != removed)
            .collect();
        for candidate in candidates(graph, &rest, rest.len()) {
            if candidate.id != removed {
                swapped.push(rest.iter().copied().chain([candidate.id]).collect());
            }
        }
    }
    swapped
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::expand::add_best;
    use crate::group::contains_all;
    use crate::test_support::{graph_with_cliques, link_all, random_graph, sorted, with_threads};

    fn member_sets(groups: &[Group]) -> Vec<Vec<NodeId>> {
        groups.iter().map(|g| sorted(g.members.clone())).collect()
    }

    #[test]
    fn finds_separate_cliques_largest_first() {
        let (graph, groups) = graph_with_cliques(&[4, 7]);
        let found = find_cliques(&graph, 3, Passes::AtMost(1));
        assert_eq!(
            member_sets(&found),
            [groups[1].members.clone(), groups[0].members.clone()]
        );
        assert_eq!(found[0].name, "cliquetoolDense00000");
    }

    #[test]
    fn finds_an_isolated_clique_of_exactly_the_minimum_size() {
        let (graph, _) = graph_with_cliques(&[3]);
        assert_eq!(find_cliques(&graph, 3, Passes::AtMost(1)).len(), 1);
        assert!(find_cliques(&graph, 4, Passes::AtMost(1)).is_empty());
    }

    #[test]
    fn pairs_are_found_only_on_request() {
        let (graph, _) = graph_with_cliques(&[2]);
        assert_eq!(find_cliques(&graph, 2, Passes::AtMost(1)).len(), 1);
        assert!(find_cliques(&graph, 1, Passes::AtMost(1)).len() == 1);
        assert!(find_cliques(&graph, 3, Passes::AtMost(1)).is_empty());
    }

    #[test]
    fn finds_overlapping_cliques() {
        let mut graph = Graph::new();
        for i in 0..7 {
            graph.add_node(&i.to_string());
        }
        link_all(&mut graph, &[0, 1, 2, 3]);
        link_all(&mut graph, &[2, 3, 4, 5, 6]);
        let found = find_cliques(&graph, 3, Passes::UntilDone);
        assert_eq!(member_sets(&found), [vec![2, 3, 4, 5, 6], vec![0, 1, 2, 3]]);
    }

    #[test]
    fn rechecking_finds_a_clique_hidden_by_others() {
        // The middle triangle 0-1-2 shares each of its links with an outer one.
        let mut graph = Graph::new();
        for i in 0..6 {
            graph.add_node(&i.to_string());
        }
        for triangle in [[0, 1, 2], [0, 1, 3], [1, 2, 4], [0, 2, 5]] {
            link_all(&mut graph, &triangle);
        }
        link_all(&mut graph, &[3, 4]);
        link_all(&mut graph, &[4, 5]);
        link_all(&mut graph, &[3, 5]);
        let outer = [
            [0, 1, 3],
            [1, 2, 4],
            [0, 2, 5],
            [1, 3, 4],
            [2, 4, 5],
            [0, 3, 5],
        ]
        .map(|t| Group::new("", t.to_vec()))
        .to_vec();
        let found = search_for_missed(&graph, outer, Passes::UntilDone);
        assert!(member_sets(&found).contains(&vec![0, 1, 2]));
        assert!(member_sets(&found).contains(&vec![3, 4, 5]));
        assert_eq!(found.len(), 8);
    }

    #[test]
    fn an_empty_graph_has_no_cliques() {
        assert!(find_cliques(&Graph::new(), 3, Passes::UntilDone).is_empty());
    }

    /// Finds cliques in the plainest way, one at a time.
    fn find_one_at_a_time(graph: &Graph, min_size: usize, passes: u32) -> Vec<Group> {
        fn grow(graph: &Graph, start: Vec<NodeId>, found: &mut Vec<Group>, smallest: usize) {
            let mut clique = start;
            let is_known =
                |clique: &[NodeId]| found.iter().any(|g| contains_all(&g.members, clique));
            while let Some(best) = candidates_in_order(graph, &clique) {
                clique.push(best);
                if is_known(&clique) {
                    return;
                }
            }
            if clique.len() >= smallest && !is_known(&clique) {
                found.push(Group::new("", clique));
            }
        }
        let mut found = Vec::new();
        for id in graph.node_ids() {
            if graph.links(id).len() + 1 >= min_size {
                for &linked in graph.links(id) {
                    grow(graph, vec![id, linked], &mut found, min_size.min(3));
                }
            }
        }
        let mut start = 0;
        for _ in 1..passes {
            let groups = found.clone();
            let in_others = |id| groups.iter().filter(|g| g.members.contains(id)).count() > 1;
            for group in &groups[start..] {
                if group.members.iter().all(in_others) {
                    for swapped in with_one_swapped(graph, &group.members) {
                        grow(graph, swapped, &mut found, 0);
                    }
                }
            }
            start = groups.len();
        }
        rename_groups(sort_by_size(found), "cliquetoolDense")
    }

    fn candidates_in_order(graph: &Graph, clique: &[NodeId]) -> Option<NodeId> {
        let grown = add_best(graph, clique.to_vec());
        grown.get(clique.len()).copied()
    }

    #[test]
    fn any_number_of_threads_finds_the_same_as_one_at_a_time() {
        let mut state = 3;
        for (size, percent) in [(12, 50), (40, 15), (40, 40), (60, 25), (30, 80)] {
            for min_size in [0, 1, 2, 3, 5] {
                let graph = random_graph(size, percent, &mut state);
                for passes in 1..=3 {
                    let expected = find_one_at_a_time(&graph, min_size, passes);
                    for threads in [1, 2, 3, 8] {
                        let found = with_threads(threads, || {
                            find_cliques(&graph, min_size, Passes::AtMost(passes))
                        });
                        assert_eq!(found, expected, "{size} nodes, {threads} threads");
                    }
                }
            }
        }
    }
}
