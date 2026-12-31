use crate::expand::grow_all_ways;
use crate::group::{is_covered, remove_subsets, sort_by_size, uniquify_names};
use crate::progress::Progress;
use crate::{Graph, Group, GroupParams};

/// Expand groups by adding nodes that meet the requirements in `params`.
///
/// Every way of expanding a group is kept, so the results overlap heavily; use
/// [`merge_groups`](crate::merge_groups) to combine them. Expanded groups are
/// named after the group they came from.
pub fn build_groups(graph: &Graph, groups: Vec<Group>, params: &GroupParams) -> Vec<Group> {
    log::debug!("Building groups...");
    let groups = sort_by_size(groups);
    let mut progress = Progress::new(groups.len());
    let mut built: Vec<Group> = Vec::new();
    for group in groups {
        log::debug!("Building group {} (size={})", group.name, group.len());
        if !is_covered(&built, &group.members) {
            let grown = sort_by_size(grow_all_ways(graph, &group, params));
            let results = if grown.is_empty() { vec![group] } else { grown };
            for result in results {
                if !is_covered(&built, &result.members) {
                    built.push(result);
                }
            }
        }
        progress.step();
    }
    progress.finish("Build");
    // A group may have been added before a larger one that contains it.
    uniquify_names(sort_by_size(remove_subsets(built)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{attach, graph_with_cliques, sorted};
    use std::path::Path;

    fn params() -> GroupParams {
        GroupParams::read(Path::new("testdata/test_params.txt")).unwrap()
    }

    #[test]
    fn dense_neighbors_are_added_and_other_groups_kept() {
        let (mut graph, groups) = graph_with_cliques(&[10, 4]);
        let eight = attach(&mut graph, "eight", &groups[0].members[..8]);
        let built = build_groups(&graph, groups.clone(), &params());
        assert_eq!(built.len(), 2);
        assert_eq!(built[0].name, "group0");
        assert!(built[0].members.contains(&eight));
        assert_eq!(built[1], groups[1]);
    }

    #[test]
    fn alternative_expansions_get_unique_names() {
        // Size 5 needs 4 links, and each of these two links to all 4 members
        // but not to the other, so they cannot both be added.
        let (mut graph, groups) = graph_with_cliques(&[4]);
        let a = attach(&mut graph, "a", &groups[0].members);
        let b = attach(&mut graph, "b", &groups[0].members);
        let strict = GroupParams::read(Path::new("testdata/2002_NCAAF-params.txt")).unwrap();
        let built = build_groups(&graph, groups, &strict);
        let names: Vec<_> = built.iter().map(|g| g.name.as_str()).collect();
        assert_eq!(names, ["group0", "group0-1"]);
        assert_eq!(sorted(built[0].members.clone()), [0, 1, 2, 3, a]);
        assert_eq!(sorted(built[1].members.clone()), [0, 1, 2, 3, b]);
    }
}
