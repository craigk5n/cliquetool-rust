use std::collections::{HashMap, HashSet};
use std::hash::{BuildHasherDefault, Hasher};

/// Index of a node within its [`Graph`].
pub type NodeId = usize;

/// A hash for node ids that is much faster than the standard one, which is
/// designed to resist input chosen to make it slow. Ids are not chosen by the
/// input; they are numbered from 0.
#[derive(Debug, Clone, Default)]
struct IdHasher(u64);

impl Hasher for IdHasher {
    fn write(&mut self, bytes: &[u8]) {
        for &byte in bytes {
            self.write_usize(usize::from(byte));
        }
    }

    fn write_usize(&mut self, id: usize) {
        // Any large odd number with no pattern to its bits will do.
        self.0 = (self.0 ^ id as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15);
    }

    fn finish(&self) -> u64 {
        // Hash tables use the lowest bits most, but the highest are the best.
        self.0.rotate_left(32)
    }
}

#[derive(Debug, Clone)]
struct Node {
    name: String,
    /// Linked nodes in the order the links were added.
    links: Vec<NodeId>,
    /// Same contents as `links`, for constant-time lookups.
    link_set: HashSet<NodeId, BuildHasherDefault<IdHasher>>,
}

/// An undirected graph of named nodes.
///
/// Methods taking a [`NodeId`] panic if the id did not come from this graph.
#[derive(Debug, Clone, Default)]
pub struct Graph {
    nodes: Vec<Node>,
    ids_by_name: HashMap<String, NodeId>,
}

impl Graph {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn len(&self) -> usize {
        self.nodes.len()
    }

    pub fn is_empty(&self) -> bool {
        self.nodes.is_empty()
    }

    pub fn node_ids(&self) -> std::ops::Range<NodeId> {
        0..self.nodes.len()
    }

    /// Return the id of the node with this name, creating it if needed.
    pub fn add_node(&mut self, name: &str) -> NodeId {
        if let Some(id) = self.id_of(name) {
            return id;
        }
        let id = self.nodes.len();
        self.nodes.push(Node {
            name: name.to_owned(),
            links: Vec::new(),
            link_set: HashSet::default(),
        });
        self.ids_by_name.insert(name.to_owned(), id);
        id
    }

    /// Link two nodes. Returns false if they were already linked, or if both
    /// ids are the same node (self-links carry no meaning in a clique).
    pub fn add_link(&mut self, a: NodeId, b: NodeId) -> bool {
        if a == b || !self.nodes[a].link_set.insert(b) {
            return false;
        }
        self.nodes[b].link_set.insert(a);
        self.nodes[a].links.push(b);
        self.nodes[b].links.push(a);
        true
    }

    pub fn id_of(&self, name: &str) -> Option<NodeId> {
        self.ids_by_name.get(name).copied()
    }

    pub fn name(&self, id: NodeId) -> &str {
        &self.nodes[id].name
    }

    pub fn links(&self, id: NodeId) -> &[NodeId] {
        &self.nodes[id].links
    }

    pub fn are_linked(&self, a: NodeId, b: NodeId) -> bool {
        self.nodes[a].link_set.contains(&b)
    }

    /// How many of `members` this node links to.
    pub fn links_into(&self, id: NodeId, members: &[NodeId]) -> usize {
        members.iter().filter(|&&m| self.are_linked(id, m)).count()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adding_an_existing_name_returns_the_same_node() {
        let mut graph = Graph::new();
        let a = graph.add_node("a");
        let b = graph.add_node("b");
        assert_eq!((a, b), (0, 1));
        assert_eq!(graph.add_node("a"), a);
        assert_eq!(graph.len(), 2);
        assert_eq!(graph.name(b), "b");
        assert_eq!(graph.id_of("missing"), None);
    }

    #[test]
    fn links_are_symmetric_and_unique() {
        let mut graph = Graph::new();
        let a = graph.add_node("a");
        let b = graph.add_node("b");
        assert!(graph.add_link(a, b));
        assert!(!graph.add_link(b, a));
        assert!(graph.are_linked(a, b) && graph.are_linked(b, a));
        assert_eq!(graph.links(a), [b]);
        assert_eq!(graph.links(b), [a]);
    }

    #[test]
    fn self_links_are_ignored() {
        let mut graph = Graph::new();
        let a = graph.add_node("a");
        assert!(!graph.add_link(a, a));
        assert!(graph.links(a).is_empty());
    }
}
