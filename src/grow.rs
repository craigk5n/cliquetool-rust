//! Growing cliques from many starting points, using several threads.

use rayon::prelude::*;

use crate::expand::{add_all_best, add_best};
use crate::group::is_covered;
use crate::progress::Progress;
use crate::{Graph, Group, NodeId};

/// How many items to give each thread at a time. Threads do not see what the
/// others find until all are done, so more would mean more repeated work.
const ITEMS_PER_THREAD: usize = 4;

/// Limits the repeated work if there are far more threads than processors.
const MAX_BATCH_SIZE: usize = 256;

/// Grow a clique from each of the starting points that `starts` gives for each
/// item, adding those that pass `keep` to `known`. Once a clique is found to
/// be part of a known group, it is dropped. This keeps the search fast, but
/// means some cliques can be missed.
///
/// The result is the same as growing them one at a time in order, whatever the
/// number of threads. This is possible because known groups affect only
/// whether a clique is dropped, not how it grows. A clique that is part of a
/// known group was already part of it after its first step, so that is the
/// only time to check.
pub(crate) fn grow_cliques<T: Sync>(
    graph: &Graph,
    items: &[T],
    starts: impl Fn(&T) -> Vec<Vec<NodeId>> + Sync,
    keep: impl Fn(&[NodeId]) -> bool + Sync,
    known: Vec<Group>,
    progress: &Progress,
) -> Vec<Group> {
    let threads = rayon::current_num_threads();
    let batch_size = if threads == 1 {
        1
    } else {
        (threads * ITEMS_PER_THREAD).min(MAX_BATCH_SIZE)
    };
    let mut known = known;
    for batch in items.chunks(batch_size) {
        let attempts: Vec<Vec<Attempt>> = batch
            .par_iter()
            .with_max_len(1)
            .map(|item| {
                let attempts = try_starts(graph, starts(item), &keep, &known);
                progress.step();
                attempts
            })
            .collect();
        accept(graph, attempts.into_iter().flatten(), &keep, &mut known);
    }
    known
}

/// A starting point that is not part of a group known before its batch.
struct Attempt {
    first_step: Vec<NodeId>,
    /// What it grew into. `None` if it is part of a clique found from the same
    /// item, in which case it has not been checked against the known groups.
    clique: Option<Vec<NodeId>>,
}

fn try_starts(
    graph: &Graph,
    starts: Vec<Vec<NodeId>>,
    keep: impl Fn(&[NodeId]) -> bool,
    known: &[Group],
) -> Vec<Attempt> {
    let mut found: Vec<Group> = Vec::new();
    let mut attempts = Vec::new();
    for start in starts {
        let first_step = add_best(graph, start);
        let clique = if is_covered(&found, &first_step) {
            None
        } else if is_covered(known, &first_step) {
            continue;
        } else {
            let clique = add_all_best(graph, first_step.clone());
            if !keep(&clique) {
                continue;
            }
            found.push(unnamed(clique.clone()));
            Some(clique)
        };
        attempts.push(Attempt { first_step, clique });
    }
    attempts
}

/// Add the cliques from a batch to `known`, except those that turn out to be
/// part of a group added before them.
fn accept(
    graph: &Graph,
    attempts: impl Iterator<Item = Attempt>,
    keep: impl Fn(&[NodeId]) -> bool,
    known: &mut Vec<Group>,
) {
    let already_checked = known.len();
    for Attempt { first_step, clique } in attempts {
        if is_covered(&known[already_checked..], &first_step) {
            continue;
        }
        let clique = match clique {
            Some(clique) => clique,
            // The clique that this was part of has been dropped.
            None if is_covered(&known[..already_checked], &first_step) => continue,
            None => add_all_best(graph, first_step),
        };
        if keep(&clique) {
            known.push(unnamed(clique));
        }
    }
}

/// Cliques are named once all are found and sorted.
fn unnamed(members: Vec<NodeId>) -> Group {
    Group::new("", members)
}
