//! Finding every clique, using the Bron-Kerbosch algorithm.

use crate::group::{rename_groups, sort_by_size};
use crate::progress::Progress;
use crate::{Graph, Group, NodeId};

/// Find every clique of at least `min_size` nodes that is not part of a larger
/// one, largest first. A clique has at least two nodes.
///
/// This is fast for sparse graphs. The number of cliques can grow
/// exponentially with the number of links though, so a dense graph may take
/// too long or need too much memory; [`find_cliques`](crate::find_cliques) may
/// cope better.
pub fn find_all_cliques(graph: &Graph, min_size: usize) -> Vec<Group> {
    log::info!("Finding all complete groups...");
    let order = fewest_links_first(graph);
    let mut position = vec![0; graph.len()];
    for (i, &id) in order.iter().enumerate() {
        position[id] = i;
    }

    let mut search = Search {
        graph,
        min_size: min_size.max(2),
        clique: Vec::new(),
        found: Vec::new(),
    };
    let mut progress = Progress::new(order.len());
    for &id in &order {
        // Each clique is found from whichever member comes first in the order.
        let (later, earlier) = graph
            .links(id)
            .iter()
            .partition(|&&linked| position[linked] > position[id]);
        search.clique.push(id);
        search.extend(later, earlier);
        search.clique.pop();
        progress.step();
    }
    progress.finish("Find");
    log::debug!("Found {} groups", search.found.len());
    rename_groups(sort_by_size(search.found), "cliquetoolDense")
}

/// Order nodes by repeatedly taking the one with the fewest links to those not
/// yet taken. This leaves few later nodes to try for each, even for hubs.
fn fewest_links_first(graph: &Graph) -> Vec<NodeId> {
    let mut remaining: Vec<usize> = graph.node_ids().map(|id| graph.links(id).len()).collect();
    let most = remaining.iter().copied().max().unwrap_or(0);
    // Nodes by number of remaining links. A node is added again each time its
    // number drops, so it can also be in higher buckets that are out of date.
    let mut buckets: Vec<Vec<NodeId>> = vec![Vec::new(); most + 1];
    for id in graph.node_ids() {
        buckets[remaining[id]].push(id);
    }
    let mut taken = vec![false; graph.len()];
    let mut order = Vec::with_capacity(graph.len());
    let mut fewest = 0;
    while fewest < buckets.len() {
        let Some(id) = buckets[fewest].pop() else {
            fewest += 1;
            continue;
        };
        if taken[id] {
            continue;
        }
        taken[id] = true;
        order.push(id);
        for &linked in graph.links(id) {
            if !taken[linked] {
                remaining[linked] -= 1;
                buckets[remaining[linked]].push(linked);
            }
        }
        fewest = fewest.saturating_sub(1);
    }
    order
}

struct Search<'a> {
    graph: &'a Graph,
    min_size: usize,
    /// The clique being grown.
    clique: Vec<NodeId>,
    found: Vec<Group>,
}

impl Search<'_> {
    /// Find every way of growing the current clique.
    ///
    /// `untried` and `tried` are the nodes that link to all of it. Cliques that
    /// include a node in `tried` have already been found.
    fn extend(&mut self, mut untried: Vec<NodeId>, mut tried: Vec<NodeId>) {
        if self.clique.len() + untried.len() < self.min_size {
            return;
        }
        // A clique without the pivot or any node it is not linked to could
        // still have the pivot added, so only those need to be tried.
        let Some(pivot) = self.most_linked(&untried, &tried) else {
            // Cliques are named once all are found and sorted.
            self.found.push(Group::new("", self.clique.clone()));
            return;
        };
        let to_try: Vec<NodeId> = untried
            .iter()
            .copied()
            .filter(|&id| !self.graph.are_linked(pivot, id))
            .collect();
        for id in to_try {
            let (next_untried, next_tried) = (self.linked(id, &untried), self.linked(id, &tried));
            self.clique.push(id);
            self.extend(next_untried, next_tried);
            self.clique.pop();
            untried.retain(|&other| other != id);
            tried.push(id);
        }
    }

    /// The node that links to the most of `untried`, or `None` if there are no
    /// nodes. Stops early at one that links to all it can, which saves a lot of
    /// time in large cliques.
    fn most_linked(&self, untried: &[NodeId], tried: &[NodeId]) -> Option<NodeId> {
        let mut best = None;
        let mut most = 0;
        for (i, &id) in untried.iter().chain(tried).enumerate() {
            let links = self.graph.links_into(id, untried);
            if best.is_none() || links > most {
                (best, most) = (Some(id), links);
            }
            let is_untried = i < untried.len();
            if links + usize::from(is_untried) == untried.len() {
                break;
            }
        }
        best
    }

    /// The nodes among `ids` that link to `id`.
    fn linked(&self, id: NodeId, ids: &[NodeId]) -> Vec<NodeId> {
        ids.iter()
            .copied()
            .filter(|&other| self.graph.are_linked(id, other))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::*;
    use crate::test_support::{attach, graph_with_cliques, sorted};

    /// Check every subset of the nodes, for comparison.
    fn cliques_by_brute_force(graph: &Graph, min_size: usize) -> BTreeSet<Vec<NodeId>> {
        (0u32..1 << graph.len())
            .map(|bits| {
                graph
                    .node_ids()
                    .filter(|id| bits >> id & 1 == 1)
                    .collect::<Vec<_>>()
            })
            .filter(|ids| {
                ids.len() >= min_size
                    && graph.node_ids().all(|id| {
                        let links = graph.links_into(id, ids);
                        if ids.contains(&id) {
                            links == ids.len() - 1
                        } else {
                            links < ids.len()
                        }
                    })
            })
            .collect()
    }

    /// A graph with roughly `percent` of the possible links.
    fn random_graph(size: usize, percent: u32, state: &mut u32) -> Graph {
        let mut graph = Graph::new();
        for i in 0..size {
            graph.add_node(&i.to_string());
        }
        for a in 0..size {
            for b in 0..a {
                *state = state.wrapping_mul(1_103_515_245).wrapping_add(12345);
                if (*state >> 16) % 100 < percent {
                    graph.add_link(a, b);
                }
            }
        }
        graph
    }

    #[test]
    fn finds_the_same_cliques_as_brute_force() {
        let mut state = 1;
        for percent in [10, 30, 50, 70, 90, 100] {
            for size in 2..=10 {
                let graph = random_graph(size, percent, &mut state);
                for min_size in 2..=4 {
                    let found = find_all_cliques(&graph, min_size);
                    let sets: BTreeSet<_> =
                        found.iter().map(|g| sorted(g.members.clone())).collect();
                    assert_eq!(sets.len(), found.len(), "a clique was repeated");
                    assert_eq!(sets, cliques_by_brute_force(&graph, min_size));
                }
            }
        }
    }

    #[test]
    fn cliques_are_named_largest_first() {
        let (graph, _) = graph_with_cliques(&[4, 7, 2]);
        let found = find_all_cliques(&graph, 3);
        assert_eq!(found.iter().map(Group::len).collect::<Vec<_>>(), [7, 4]);
        assert_eq!(found[0].name, "cliquetoolDense00000");
    }

    #[test]
    fn a_node_without_links_is_not_a_clique() {
        let (mut graph, _) = graph_with_cliques(&[2]);
        attach(&mut graph, "alone", &[]);
        assert_eq!(find_all_cliques(&graph, 0).len(), 1);
    }

    #[test]
    fn an_empty_graph_has_no_cliques() {
        assert!(find_all_cliques(&Graph::new(), 3).is_empty());
    }
}
