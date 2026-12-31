use std::collections::HashSet;

use crate::group::{is_covered, remove_subsets, sort_by_size, uniquify_names};
use crate::progress::Progress;
use crate::{Group, NodeId};

/// Merge groups that share at least 60% of their members by default.
pub const DEFAULT_MERGE_RATIO: f64 = 0.6;

/// Merge groups that overlap.
///
/// Two groups are merged when the number of members they share, divided by the
/// size of the larger one, is at least `min_ratio`. A merged group can go on
/// to absorb more groups, and one group can be merged into several others.
pub fn merge_groups(groups: Vec<Group>, min_ratio: f64) -> Vec<Group> {
    log::debug!("Merging groups with {:.2}% overlap...", 100.0 * min_ratio);
    let originals = sort_by_size(groups);
    let mut progress = Progress::new(originals.len());
    let mut absorbed: HashSet<usize> = HashSet::new();
    let mut merged: Vec<Group> = Vec::new();
    for start in 0..originals.len() {
        if !absorbed.contains(&start) {
            let (group, used) = absorb_overlapping(&originals, start, min_ratio);
            absorbed.extend(used);
            if !is_covered(&merged, &group.members) {
                merged.push(group);
            }
        }
        progress.step();
    }
    progress.finish("Merge");
    log::debug!("Merged {} groups into {}", originals.len(), merged.len());
    uniquify_names(sort_by_size(remove_subsets(merged)))
}

/// Merge the group at `start` with the group that overlaps it most, and repeat
/// with the result until nothing overlaps enough. Also returns the positions
/// of the groups that were used.
fn absorb_overlapping(groups: &[Group], start: usize, min_ratio: f64) -> (Group, HashSet<usize>) {
    let mut current = groups[start].clone();
    let mut used = HashSet::from([start]);
    while let Some(best) = most_overlapping(groups, &current, &used, min_ratio) {
        log::debug!("Merging {} into {}", groups[best].name, current.name);
        current = merge_pair(&current, &groups[best]);
        used.insert(best);
    }
    (current, used)
}

/// The unused group with the largest fraction of its members in `current`, or
/// the most members if tied, among those that overlap enough.
fn most_overlapping(
    groups: &[Group],
    current: &Group,
    used: &HashSet<usize>,
    min_ratio: f64,
) -> Option<usize> {
    let mut best: Option<(usize, f64, usize)> = None;
    for (i, other) in groups.iter().enumerate() {
        if used.contains(&i) || other.is_empty() {
            continue;
        }
        let shared = other.shared_with(current);
        if (shared as f64 / current.len().max(other.len()) as f64) < min_ratio {
            continue;
        }
        let fraction = shared as f64 / other.len() as f64;
        if best.is_none_or(|(_, f, s)| fraction > f || (fraction == f && shared > s)) {
            best = Some((i, fraction, shared));
        }
    }
    best.map(|(i, ..)| i)
}

/// Combine two groups, using the name of the larger one.
fn merge_pair(a: &Group, b: &Group) -> Group {
    let name = if b.len() > a.len() { &b.name } else { &a.name };
    let mut members: Vec<NodeId> = a.members.iter().chain(&b.members).copied().collect();
    members.sort_unstable();
    members.dedup();
    Group::new(name.as_str(), members)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn group(name: &str, members: impl IntoIterator<Item = NodeId>) -> Group {
        Group::new(name, members.into_iter().collect())
    }

    #[test]
    fn overlapping_groups_merge_under_the_larger_name() {
        let groups = vec![group("small", 2..10), group("large", 0..9)];
        let merged = merge_groups(groups, 0.7);
        assert_eq!(merged, [group("large", 0..10)]);
    }

    #[test]
    fn overlap_below_the_ratio_is_not_merged() {
        // 5 of 10 shared
        let groups = vec![group("a", 0..10), group("b", 5..15)];
        assert_eq!(merge_groups(groups.clone(), 0.6), groups);
        assert_eq!(merge_groups(groups, 0.5).len(), 1);
    }

    #[test]
    fn a_ratio_met_exactly_is_enough() {
        let groups = vec![group("a", 0..10), group("b", 3..13)];
        assert_eq!(merge_groups(groups, 0.7).len(), 1);
    }

    #[test]
    fn merging_continues_with_the_merged_group() {
        // c overlaps a too little, but overlaps a+b enough.
        let groups = vec![group("a", 0..10), group("b", 2..12), group("c", 4..13)];
        assert_eq!(merge_groups(groups, 0.65), [group("a", 0..13)]);
    }

    #[test]
    fn unrelated_groups_are_kept() {
        let groups = vec![group("a", 0..5), group("b", 10..14)];
        assert_eq!(merge_groups(groups.clone(), 0.1), groups);
        assert!(merge_groups(Vec::new(), 0.6).is_empty());
    }
}
