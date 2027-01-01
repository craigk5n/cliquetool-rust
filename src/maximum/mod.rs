//! Finding the largest clique.

mod bits;
mod hunt;
mod prove;
mod sample;

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use rayon::prelude::*;

use self::bits::Matrix;
pub use self::hunt::hunt_for_clique;
use self::prove::Search;
use self::sample::{sample, Unlinked};
use crate::exact::fewest_links_first;
use crate::progress::Progress;
use crate::{Graph, NodeId};

/// Sampling needs memory for the square of this. At this limit, it is 32 MB.
const MAX_SAMPLED: usize = 16 * 1024;
/// Each has a different seed, and they are shared between the threads.
const SAMPLES: u64 = 8;
/// How many nodes each sample looks at, for each pair of nodes that could be in
/// the largest part. Small parts can be searched in full quickly anyway.
const SAMPLE_WORK: u64 = 128;

/// The largest clique found in a graph.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LargestClique {
    /// The nodes in it, in order.
    pub members: Vec<NodeId>,
    /// There is none larger. This is false if time ran out before that was
    /// certain.
    pub is_proven: bool,
}

/// When to give up.
struct Deadline {
    end: Option<Instant>,
    /// Something has given up.
    was_used: AtomicBool,
}

impl Deadline {
    fn new(time_limit: Option<Duration>) -> Self {
        Self {
            // A limit too long to represent is the same as none.
            end: time_limit.and_then(|limit| Instant::now().checked_add(limit)),
            was_used: AtomicBool::new(false),
        }
    }

    /// Whatever calls this must give up if it returns true.
    fn has_passed(&self) -> bool {
        let has_passed = self.end.is_some_and(|end| Instant::now() >= end);
        if has_passed {
            self.was_used.store(true, Ordering::Relaxed);
        }
        has_passed
    }

    fn was_used(&self) -> bool {
        self.was_used.load(Ordering::Relaxed)
    }
}

/// Find the largest clique, or one of them if there are several.
///
/// For some graphs this takes longer than anyone could wait, so a time limit can
/// be given. Without one, the result is always the same, whatever the number of
/// threads.
pub fn find_largest_clique(graph: &Graph, time_limit: Option<Duration>) -> LargestClique {
    let deadline = Deadline::new(time_limit);
    let parts = Parts::new(graph);
    let sampled = parts.sample(&deadline);
    log::info!("Found a clique of {} nodes", sampled.len());
    let found = parts.improve(sampled, &deadline);
    let is_proven = !deadline.was_used() || found.len() >= parts.highest_most();
    parts.largest_clique(&found, is_proven)
}

/// A graph split into a part for each node: the later nodes that it links to, in
/// an order that keeps the parts small. Every clique is in the part for its
/// first node.
///
/// Here, cliques are kept as the numbers of the parts for their nodes.
struct Parts<'a> {
    graph: &'a Graph,
    /// The node for each part.
    order: Vec<NodeId>,
    /// The later nodes that each links to, as the numbers of their parts, highest
    /// first. Using these avoids going through every link of a hub repeatedly.
    later: Vec<Vec<usize>>,
}

impl<'a> Parts<'a> {
    fn new(graph: &'a Graph) -> Self {
        let order = fewest_links_first(graph);
        let mut position = vec![0; graph.len()];
        for (i, &id) in order.iter().enumerate() {
            position[id] = i;
        }
        let mut later = vec![Vec::new(); graph.len()];
        for (i, &id) in order.iter().enumerate().rev() {
            for &linked in graph.links(id) {
                if position[linked] < i {
                    later[position[linked]].push(i);
                }
            }
        }
        Self {
            graph,
            order,
            later,
        }
    }

    /// The size of the largest clique that could be in a part.
    fn most(&self, part: usize) -> usize {
        1 + self.later[part].len()
    }

    fn highest_most(&self) -> usize {
        (0..self.order.len())
            .map(|part| self.most(part))
            .max()
            .unwrap_or(0)
    }

    fn names(&self, parts: &[usize]) -> Vec<&str> {
        let name = |&part: &usize| self.graph.name(self.order[part]);
        parts.iter().map(name).collect()
    }

    fn largest_clique(&self, parts: &[usize], is_proven: bool) -> LargestClique {
        let mut members: Vec<NodeId> = parts.iter().map(|&part| self.order[part]).collect();
        members.sort_unstable();
        LargestClique { members, is_proven }
    }

    fn are_linked(&self, a: usize, b: usize) -> bool {
        self.graph.are_linked(self.order[a], self.order[b])
    }

    /// Every part, starting with those that could have the largest cliques.
    fn largest_first(&self) -> Vec<usize> {
        let mut parts: Vec<usize> = (0..self.order.len()).collect();
        parts.sort_by_key(|&part| std::cmp::Reverse(self.most(part)));
        parts
    }

    /// The first node that could be in a clique of more than `size`. Anything
    /// before it is not needed to find one.
    fn first_needed(&self, size: usize) -> Option<usize> {
        (0..self.order.len()).find(|&part| self.most(part) > size)
    }

    /// Grow a clique from each node by adding the last one that links to it all.
    /// This is fast, and is often enough for sparse graphs.
    fn grow_simply(&self, deadline: &Deadline) -> Vec<usize> {
        let mut best = Vec::new();
        for part in self.largest_first() {
            // There must be something to return, even if time is already up.
            let must_stop = !best.is_empty() && deadline.has_passed();
            if self.most(part) <= best.len() || must_stop {
                break;
            }
            let mut clique = vec![part];
            for &other in &self.later[part] {
                // Everything in the part links to the first.
                if clique[1..]
                    .iter()
                    .all(|&member| self.are_linked(other, member))
                {
                    clique.push(other);
                }
            }
            if clique.len() > best.len() {
                best = clique;
            }
        }
        best
    }

    /// The nodes that could be in a clique of more than `size`, or the last of
    /// them if there are too many to sample. Returns None if there are none.
    fn matrix_to_sample(&self, size: usize) -> Option<Matrix> {
        let first = self.first_needed(size)?;
        let first = first.max(self.order.len().saturating_sub(MAX_SAMPLED));
        let parts = (first..self.order.len()).collect();
        Some(Matrix::new(
            &self.later,
            parts,
            &mut vec![0; self.order.len()],
        ))
    }

    fn sample(&self, deadline: &Deadline) -> Vec<usize> {
        let grown = self.grow_simply(deadline);
        let enough = self.highest_most();
        let Some(matrix) = self.matrix_to_sample(grown.len()) else {
            return grown;
        };
        let unlinked = Unlinked::new(&matrix);
        let max_work = SAMPLE_WORK * (enough as u64).pow(2);
        let samples: Vec<Vec<u32>> = (1..=SAMPLES)
            .into_par_iter()
            .map(|seed| {
                let should_stop = || deadline.has_passed();
                sample(&unlinked, seed, max_work, enough, should_stop, |_| {})
            })
            .collect();
        let mut best = grown;
        for sample in samples {
            if sample.len() > best.len() {
                best = sample.iter().map(|&i| matrix.parts[i as usize]).collect();
            }
        }
        best
    }

    /// Look for a clique larger than `best` in every part. Returns the largest.
    fn improve(&self, best: Vec<usize>, deadline: &Deadline) -> Vec<usize> {
        let mut best = best;
        let mut first = 0;
        // Use the earliest part with a larger clique, even if another thread
        // finds one in a later part sooner, then continue from there. This keeps
        // the result the same.
        while let Some((part, clique)) = self.find_larger(first, best.len(), deadline) {
            best = clique;
            log::info!("Found a clique of {} nodes", best.len());
            first = part + 1;
        }
        best
    }

    /// Find the largest clique in the first part, from `first`, that has one of
    /// more than `size` nodes.
    fn find_larger(
        &self,
        first: usize,
        size: usize,
        deadline: &Deadline,
    ) -> Option<(usize, Vec<usize>)> {
        let parts: Vec<usize> = (first..self.order.len())
            .filter(|&part| self.most(part) > size)
            .collect();
        let progress = Progress::new(parts.len());
        let next = AtomicUsize::new(0);
        let earliest = AtomicUsize::new(usize::MAX);
        let found = rayon::broadcast(|_| {
            let mut search = Search::default();
            let mut numbers = vec![0; self.order.len()];
            let mut found = Vec::new();
            while let Some(&part) = parts.get(next.fetch_add(1, Ordering::Relaxed)) {
                let should_stop =
                    || earliest.load(Ordering::Relaxed) < part || deadline.has_passed();
                if should_stop() {
                    break;
                }
                let matrix = Matrix::new(&self.later, self.later[part].clone(), &mut numbers);
                // The node that the part is for is always in the clique too.
                if let Some(clique) = search.run(&matrix, size - 1, should_stop) {
                    earliest.fetch_min(part, Ordering::Relaxed);
                    let others = clique.iter().map(|&i| matrix.parts[i as usize]);
                    found.push((part, others.chain([part]).collect()));
                }
                progress.step();
            }
            found
        });
        progress.finish("Search");
        found.into_iter().flatten().min_by_key(|(part, _)| *part)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{attach, graph_with_cliques, random_graph, with_threads};
    use crate::{find_all_cliques, Graph};

    fn is_clique(graph: &Graph, ids: &[NodeId]) -> bool {
        ids.iter()
            .all(|&a| ids.iter().all(|&b| a == b || graph.are_linked(a, b)))
    }

    #[test]
    fn finds_one_as_large_as_finding_every_clique() {
        let mut state = 5;
        for size in [3, 12, 40, 70] {
            for percent in [5, 30, 60, 75] {
                let graph = random_graph(size, percent, &mut state);
                let largest = find_largest_clique(&graph, None);
                let expected = find_all_cliques(&graph, 2).first().map_or(1, |c| c.len());
                assert_eq!(largest.members.len(), expected, "{size} {percent}");
                assert!(largest.is_proven && is_clique(&graph, &largest.members));
            }
        }
    }

    /// Without the other steps, which usually find the answer first.
    #[test]
    fn improving_any_clique_gives_the_largest_with_any_number_of_threads() {
        let mut state = 6;
        for percent in [30, 60, 85] {
            let graph = random_graph(66, percent, &mut state);
            let size = find_largest_clique(&graph, None).members.len();
            let parts = Parts::new(&graph);
            let improve = || parts.improve(vec![0], &Deadline::new(None));
            let expected = with_threads(1, improve);
            assert_eq!(expected.len(), size);
            let ids: Vec<NodeId> = expected.iter().map(|&part| parts.order[part]).collect();
            assert!(is_clique(&graph, &ids));
            for threads in [2, 5] {
                assert_eq!(with_threads(threads, improve), expected);
            }
        }
    }

    #[test]
    fn a_simple_graph_is_handled() {
        assert!(find_largest_clique(&Graph::new(), None).members.is_empty());
        let (mut graph, _) = graph_with_cliques(&[1]);
        assert_eq!(find_largest_clique(&graph, None).members, [0]);
        attach(&mut graph, "other", &[0]);
        assert_eq!(find_largest_clique(&graph, None).members, [0, 1]);
        // Large enough to overflow the stack if each node needed some.
        let (graph, _) = graph_with_cliques(&[4, 1500, 30]);
        assert_eq!(find_largest_clique(&graph, None).members.len(), 1500);
    }

    #[test]
    fn running_out_of_time_still_gives_a_clique() {
        let graph = random_graph(200, 90, &mut 7);
        let largest = find_largest_clique(&graph, Some(Duration::from_millis(1)));
        assert!(!largest.is_proven);
        assert!(largest.members.len() > 2 && is_clique(&graph, &largest.members));
    }

    /// Every step takes a long time for this, so each must watch the time.
    #[test]
    fn a_time_limit_is_kept_for_a_large_dense_graph() {
        let graph = random_graph(1000, 99, &mut 9);
        let start = Instant::now();
        let largest = find_largest_clique(&graph, Some(Duration::from_millis(1)));
        // This would be far longer without any limit.
        assert!(start.elapsed() < Duration::from_secs(20));
        assert!(is_clique(&graph, &largest.members));
    }

    #[test]
    fn a_hub_is_handled() {
        let (mut graph, groups) = graph_with_cliques(&[4; 500]);
        let everything: Vec<NodeId> = groups
            .iter()
            .flat_map(|group| group.members.iter().copied())
            .collect();
        attach(&mut graph, "hub", &everything);
        assert_eq!(find_largest_clique(&graph, None).members.len(), 5);
    }
}
