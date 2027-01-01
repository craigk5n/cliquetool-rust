//! Growing cliques that all include the same node.

use crate::{Graph, NodeId};

const WORD_BITS: usize = u64::BITS as usize;
const NO_POSITION: u32 = u32::MAX;

/// The most neighbors to store rows for, as they take memory in proportion to
/// the square of this. At this limit, they take 32 MB for each thread.
const MAX_STORED: usize = 16 * 1024;

/// The links between the neighbors of one node, stored as bits. This makes it
/// quick to grow cliques that include the node, as adding a node to a clique
/// only removes candidates.
///
/// It can be moved from node to node, which saves allocating memory again.
pub(crate) struct Neighborhood<'a> {
    graph: &'a Graph,
    center: Option<NodeId>,
    /// The neighbors of `center`. A "position" is a place in this list.
    neighbors: &'a [NodeId],
    /// The position of each node in the graph, or `NO_POSITION`.
    positions: Vec<u32>,
    /// The number of words in a row.
    words: usize,
    /// The most neighbors to store rows for.
    max_stored: usize,
    /// A row of bits for each neighbor, for the neighbors it links to. If there
    /// are too many to store, this is space for one, filled in when needed.
    rows: Vec<u64>,
    /// The neighbors that link to every node in the current clique.
    candidates: Vec<u64>,
}

impl<'a> Neighborhood<'a> {
    pub fn new(graph: &'a Graph) -> Self {
        Self {
            graph,
            center: None,
            neighbors: &[],
            positions: vec![NO_POSITION; graph.len()],
            words: 0,
            max_stored: MAX_STORED,
            rows: Vec::new(),
            candidates: Vec::new(),
        }
    }

    /// Start from a clique, which must not be empty.
    pub fn start(&mut self, clique: &[NodeId]) {
        self.move_to(clique[0]);
        self.candidates.clear();
        self.candidates.resize(self.words, u64::MAX);
        if let Some(last) = self.candidates.last_mut() {
            // There are no bits for positions after the last.
            *last >>= self.words * WORD_BITS - self.neighbors.len();
        }
        for &id in &clique[1..] {
            self.require_link(self.positions[id] as usize);
        }
    }

    /// Add the best candidate to the current clique. Returns false if there is
    /// none. This makes the same choice as [`add_all_best`].
    ///
    /// [`add_all_best`]: crate::expand::add_all_best
    pub fn add_best(&mut self, clique: &mut Vec<NodeId>) -> bool {
        let Some(position) = self.best_position() else {
            return false;
        };
        clique.push(self.neighbors[position]);
        self.require_link(position);
        true
    }

    fn move_to(&mut self, center: NodeId) {
        if self.center == Some(center) {
            return;
        }
        for &id in self.neighbors {
            self.positions[id] = NO_POSITION;
        }
        self.center = Some(center);
        self.neighbors = self.graph.links(center);
        for (position, &id) in self.neighbors.iter().enumerate() {
            self.positions[id] = u32::try_from(position).expect("too many links");
        }
        self.words = self.neighbors.len().div_ceil(WORD_BITS);
        self.rows.clear();
        if self.is_stored() {
            self.rows.resize(self.neighbors.len() * self.words, 0);
            for position in 0..self.neighbors.len() {
                self.fill_row(position, position * self.words);
            }
        } else {
            self.rows.resize(self.words, 0);
        }
    }

    fn is_stored(&self) -> bool {
        self.neighbors.len() <= self.max_stored
    }

    /// Set the bits for the neighbor at `position` in the row of zeros that
    /// starts at `start`.
    fn fill_row(&mut self, position: usize, start: usize) {
        let row = &mut self.rows[start..][..self.words];
        for &linked in self.graph.links(self.neighbors[position]) {
            let position = self.positions[linked];
            if position != NO_POSITION {
                let position = position as usize;
                row[position / WORD_BITS] |= 1 << (position % WORD_BITS);
            }
        }
    }

    /// The number of candidates that the neighbor at `position` links to.
    fn count_linked_candidates(&self, position: usize) -> usize {
        if self.is_stored() {
            let row = &self.rows[position * self.words..][..self.words];
            let count: u32 = row
                .iter()
                .zip(&self.candidates)
                .map(|(linked, candidates)| (linked & candidates).count_ones())
                .sum();
            return count as usize;
        }
        self.graph
            .links(self.neighbors[position])
            .iter()
            .filter(|&&linked| self.is_candidate(linked))
            .count()
    }

    fn is_candidate(&self, id: NodeId) -> bool {
        let position = self.positions[id];
        position != NO_POSITION
            && self.candidates[position as usize / WORD_BITS] >> (position as usize % WORD_BITS) & 1
                == 1
    }

    /// Rule out candidates that do not link to the neighbor at `position`.
    fn require_link(&mut self, position: usize) {
        let start = if self.is_stored() {
            position * self.words
        } else {
            self.rows.fill(0);
            self.fill_row(position, 0);
            0
        };
        let row = &self.rows[start..][..self.words];
        for (candidates, linked) in self.candidates.iter_mut().zip(row) {
            *candidates &= linked;
        }
    }

    /// The candidate that links to the most others. Of those tied, the one with
    /// the fewest links overall, then the first.
    fn best_position(&self) -> Option<usize> {
        let mut best: Option<(usize, usize, usize)> = None;
        for (i, &word) in self.candidates.iter().enumerate() {
            let mut bits = word;
            while bits != 0 {
                let position = i * WORD_BITS + bits.trailing_zeros() as usize;
                bits &= bits - 1;
                let links = self.count_linked_candidates(position);
                if best.is_some_and(|(_, most, _)| links < most) {
                    continue;
                }
                let overall = self.graph.links(self.neighbors[position]).len();
                if best.is_none_or(|(_, most, fewest)| links > most || overall < fewest) {
                    best = Some((position, links, overall));
                }
            }
        }
        best.map(|(position, ..)| position)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::expand::add_all_best;
    use crate::test_support::random_graph;

    #[test]
    fn grows_the_same_cliques_as_counting_links_each_time() {
        let mut state = 2;
        // Some of these have more neighbors than there are bits in a word.
        for (size, percent) in [(20, 40), (64, 100), (100, 75), (150, 50)] {
            let graph = random_graph(size, percent, &mut state);
            for max_stored in [0, size / 2, MAX_STORED] {
                let mut neighborhood = Neighborhood::new(&graph);
                neighborhood.max_stored = max_stored;
                for id in graph.node_ids().step_by(7) {
                    for &linked in graph.links(id) {
                        let mut clique = vec![id, linked];
                        neighborhood.start(&clique);
                        while neighborhood.add_best(&mut clique) {}
                        assert_eq!(clique, add_all_best(&graph, vec![id, linked]));
                    }
                }
            }
        }
    }

    #[test]
    fn a_node_with_many_links_does_not_use_much_memory() {
        let mut graph = Graph::default();
        let hub = graph.add_node("hub");
        for i in 0..=MAX_STORED {
            let id = graph.add_node(&format!("node{i}"));
            graph.add_link(hub, id);
        }
        let mut neighborhood = Neighborhood::new(&graph);
        let mut clique = vec![hub];
        neighborhood.start(&clique);
        assert!(neighborhood.add_best(&mut clique) && !neighborhood.add_best(&mut clique));
        assert_eq!(clique, [hub, graph.links(hub)[0]]);
        assert!(neighborhood.rows.len() <= MAX_STORED);
    }
}
