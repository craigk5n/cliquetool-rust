//! Helpers shared by unit tests.

use crate::{Graph, Group, NodeId};

/// A graph of separate cliques of the given sizes, and a group for each.
pub fn graph_with_cliques(sizes: &[usize]) -> (Graph, Vec<Group>) {
    let mut graph = Graph::new();
    let groups = sizes
        .iter()
        .enumerate()
        .map(|(c, &size)| {
            let ids: Vec<NodeId> = (0..size)
                .map(|i| graph.add_node(&format!("group{c}node{i:03}")))
                .collect();
            link_all(&mut graph, &ids);
            Group::new(format!("group{c}"), ids)
        })
        .collect();
    (graph, groups)
}

pub fn link_all(graph: &mut Graph, ids: &[NodeId]) {
    for (i, &a) in ids.iter().enumerate() {
        for &b in &ids[i + 1..] {
            graph.add_link(a, b);
        }
    }
}

/// Add a node linked to the given nodes.
pub fn attach(graph: &mut Graph, name: &str, targets: &[NodeId]) -> NodeId {
    let id = graph.add_node(name);
    for &target in targets {
        graph.add_link(id, target);
    }
    id
}

pub fn sorted(mut ids: Vec<NodeId>) -> Vec<NodeId> {
    ids.sort_unstable();
    ids
}
