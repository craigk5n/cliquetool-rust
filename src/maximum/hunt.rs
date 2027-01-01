//! Hunting for as large a clique as possible, for as long as there is time.
//!
//! Unlike the search in `find_largest_clique`, this never tries to prove that there
//! is none larger.

use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use super::bits::Matrix;
use super::sample::{sample, Unlinked};
use super::{Deadline, LargestClique, Parts, MAX_SAMPLED};
use crate::Graph;

/// How many nodes to look at when first sampling a part, for each pair of nodes
/// in it. This doubles each time that every part has been sampled.
const PART_WORK: u64 = 16;
const MAX_DOUBLINGS: u64 = 20;

/// Look for as large a clique as possible until `time` is up, or until one is as
/// large as the number of links allows.
///
/// For large graphs that are hard to search in full, this can find a larger one
/// than `find_largest_clique` would in the same time. Each `seed` gives a
/// different search, so it is worth trying again with another. The result also
/// depends on the number of threads and their speed.
pub fn hunt_for_clique(graph: &Graph, time: Duration, seed: u64) -> LargestClique {
    let deadline = Deadline::new(Some(time));
    let parts = Parts::new(graph);
    let grown = parts.grow_simply(&deadline);
    let found = Hunt::new(&parts, grown, &deadline).run(seed);
    let is_proven = found.len() >= parts.highest_most();
    parts.largest_clique(&found, is_proven)
}

/// What the threads share.
struct Hunt<'a> {
    parts: &'a Parts<'a>,
    deadline: &'a Deadline,
    start: Instant,
    /// No clique can be larger than this.
    enough: usize,
    /// The size of `best`, which can be checked without waiting for it.
    size: AtomicUsize,
    best: Mutex<Vec<usize>>,
}

impl<'a> Hunt<'a> {
    fn new(parts: &'a Parts, best: Vec<usize>, deadline: &'a Deadline) -> Self {
        let hunt = Self {
            parts,
            deadline,
            start: Instant::now(),
            enough: parts.highest_most(),
            size: AtomicUsize::new(best.len()),
            best: Mutex::new(Vec::new()),
        };
        hunt.log(&best);
        *hunt.lock_best() = best;
        hunt
    }

    fn run(self, seed: u64) -> Vec<usize> {
        let size = self.size();
        if let Some(first) = self.parts.first_needed(size) {
            if self.parts.order.len() - first > MAX_SAMPLED {
                self.sample_each_part(seed);
            } else if let Some(matrix) = self.parts.matrix_to_sample(size) {
                self.sample_together(&matrix, seed);
            }
        }
        self.best
            .into_inner()
            .unwrap_or_else(PoisonError::into_inner)
    }

    /// Sample every node that is needed at once, on each thread.
    fn sample_together(&self, matrix: &Matrix, seed: u64) {
        let unlinked = Unlinked::new(matrix);
        rayon::broadcast(|thread| {
            let seed = mix_seed(seed, thread.index() as u64);
            sample(
                &unlinked,
                seed,
                u64::MAX,
                self.enough,
                || self.should_stop(),
                |clique| {
                    self.record(clique.iter().map(|&i| matrix.parts[i as usize]).collect());
                },
            );
        });
    }

    /// Sample one part at a time, over and over. Every clique is in one of them,
    /// so this reaches all of a graph that is too large to sample at once.
    fn sample_each_part(&self, seed: u64) {
        let sorted = self.parts.largest_first();
        let next = AtomicU64::new(0);
        rayon::broadcast(|_| {
            let mut numbers = vec![0; self.parts.order.len()];
            while !self.should_stop() {
                let index = next.fetch_add(1, Ordering::Relaxed);
                let part = sorted[(index % sorted.len() as u64) as usize];
                let round = index / sorted.len() as u64;
                if self.parts.most(part) > self.size() {
                    self.sample_part(part, round, mix_seed(seed, index), &mut numbers);
                }
            }
        });
    }

    fn sample_part(&self, part: usize, round: u64, seed: u64, numbers: &mut [u32]) {
        let later = &self.parts.later;
        let matrix = Matrix::new(later, later[part].clone(), numbers);
        let work = (PART_WORK * (matrix.len() as u64).pow(2))
            .saturating_mul(1 << round.min(MAX_DOUBLINGS));
        sample(
            &Unlinked::new(&matrix),
            seed,
            work,
            matrix.len(),
            || self.should_stop(),
            |clique| {
                // The node that the part is for links to all of them.
                let others = clique.iter().map(|&i| matrix.parts[i as usize]);
                self.record(others.chain([part]).collect());
            },
        );
    }

    fn size(&self) -> usize {
        self.size.load(Ordering::Relaxed)
    }

    fn should_stop(&self) -> bool {
        self.size() >= self.enough || self.deadline.has_passed()
    }

    fn lock_best(&self) -> MutexGuard<'_, Vec<usize>> {
        self.best.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Keep a clique if it is the largest so far.
    fn record(&self, clique: Vec<usize>) {
        if clique.len() <= self.size() {
            return;
        }
        let mut best = self.lock_best();
        if clique.len() > best.len() {
            self.size.store(clique.len(), Ordering::Relaxed);
            self.log(&clique);
            *best = clique;
        }
    }

    fn log(&self, clique: &[usize]) {
        let seconds = self.start.elapsed().as_secs_f64();
        log::info!(
            "Found a clique of {} nodes after {seconds:.1} s",
            clique.len()
        );
        // With this, nothing is lost if the program is stopped early. Names can have
        // spaces and commas in them.
        log::debug!("Its nodes are:\t{}", self.parts.names(clique).join("\t"));
    }
}

/// Make a seed for one thread that is unrelated to any other, and is not 0
/// (splitmix64).
fn mix_seed(seed: u64, thread: u64) -> u64 {
    let mut mixed = seed.wrapping_add((thread + 1).wrapping_mul(0x9e37_79b9_7f4a_7c15));
    mixed = (mixed ^ (mixed >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    mixed = (mixed ^ (mixed >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    (mixed ^ (mixed >> 31)).max(1)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::find_largest_clique;
    use crate::test_support::{graph_with_cliques, random_graph, with_threads};
    use crate::NodeId;

    const LONG: Duration = Duration::from_secs(600);

    fn is_clique(graph: &Graph, ids: &[usize]) -> bool {
        ids.iter()
            .all(|&a| ids.iter().all(|&b| a == b || graph.are_linked(a, b)))
    }

    #[test]
    fn finds_the_largest_in_small_graphs() {
        let mut state = 11;
        for percent in [30, 60, 85] {
            let graph = random_graph(70, percent, &mut state);
            let expected = find_largest_clique(&graph, None).members.len();
            for threads in [1, 3] {
                let time = Duration::from_millis(100);
                let hunted = with_threads(threads, || hunt_for_clique(&graph, time, 0));
                assert_eq!(hunted.members.len(), expected, "{percent}");
                assert!(is_clique(&graph, &hunted.members));
            }
        }
    }

    /// It would run out of time otherwise, which the test would notice.
    #[test]
    fn stops_once_nothing_larger_is_possible() {
        let start = Instant::now();
        assert!(hunt_for_clique(&Graph::new(), LONG, 1).members.is_empty());
        let (graph, _) = graph_with_cliques(&[4, 90, 30]);
        let hunted = hunt_for_clique(&graph, LONG, 1);
        assert!(hunted.is_proven && hunted.members.len() == 90);
        assert!(start.elapsed() < LONG / 2);
    }

    /// No thread could find enough by itself here, so each must notice that there
    /// is already enough.
    #[test]
    fn every_thread_stops_when_there_is_enough() {
        let start = Instant::now();
        let graph = random_graph(60, 50, &mut 13);
        let parts = Parts::new(&graph);
        let deadline = Deadline::new(Some(LONG));
        let hunt = || Hunt::new(&parts, vec![0], &deadline);
        let matrix = parts.matrix_to_sample(1).unwrap();
        with_threads(4, || {
            let (together, each) = (hunt(), hunt());
            together.size.store(parts.highest_most(), Ordering::Relaxed);
            each.size.store(parts.highest_most(), Ordering::Relaxed);
            together.sample_together(&matrix, 1);
            each.sample_each_part(1);
        });
        assert!(start.elapsed() < LONG / 2);
    }

    #[test]
    fn sampling_each_part_finds_the_largest() {
        let mut state = 14;
        for percent in [30, 60, 85] {
            let graph = random_graph(70, percent, &mut state);
            let expected = find_largest_clique(&graph, None).members.len();
            let parts = Parts::new(&graph);
            let deadline = Deadline::new(Some(Duration::from_millis(200)));
            let hunt = Hunt::new(&parts, vec![0], &deadline);
            with_threads(3, || hunt.sample_each_part(2));
            let best = hunt.lock_best().clone();
            assert_eq!(best.len(), expected, "{percent}");
            assert!(is_clique(
                &graph,
                &parts.largest_clique(&best, false).members
            ));
        }
    }

    /// The clique is among the nodes with the fewest links, so it is not in the
    /// part of the graph that could be sampled at once.
    #[test]
    fn a_clique_is_found_anywhere_in_a_large_graph() {
        let (mut graph, groups) = graph_with_cliques(&[12]);
        let core: Vec<NodeId> = (0..MAX_SAMPLED + 100)
            .map(|i| graph.add_node(&format!("core{i}")))
            .collect();
        // Only odd and even nodes are linked, so there are no triangles.
        for i in 0..core.len() {
            for offset in (1..16).step_by(2) {
                graph.add_link(core[i], core[(i + offset) % core.len()]);
            }
        }
        // These mislead the simple way to grow a clique.
        for (i, &member) in groups[0].members.iter().enumerate() {
            graph.add_link(member, core[i * 50]);
        }
        let parts = Parts::new(&graph);
        assert!(parts.grow_simply(&Deadline::new(None)).len() < 12);
        let hunted = hunt_for_clique(&graph, Duration::from_secs(3), 1);
        assert_eq!(hunted.members, groups[0].members);
    }

    #[test]
    fn running_out_of_time_still_gives_a_clique() {
        let graph = random_graph(300, 90, &mut 12);
        let hunted = hunt_for_clique(&graph, Duration::from_millis(1), 3);
        assert!(!hunted.is_proven);
        assert!(hunted.members.len() > 2 && is_clique(&graph, &hunted.members));
    }

    #[test]
    fn seeds_are_different_and_never_zero() {
        let mut seeds: Vec<u64> = (0..50)
            .flat_map(|seed| (0..8).map(move |thread| mix_seed(seed, thread)))
            .collect();
        // This would be 0 without the check for it.
        seeds.push(mix_seed(0x9e37_79b9_7f4a_7c15_u64.wrapping_neg(), 0));
        assert!(!seeds.contains(&0));
        seeds.sort_unstable();
        seeds.dedup();
        assert_eq!(seeds.len(), 401);
    }
}
