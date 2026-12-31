//! The part of the report covering a single group.

use super::document::{column, Align::*, Block, Column};
use super::{percent, possible_links, ratio};
use crate::expand::{candidates, Candidate};
use crate::{Graph, Group};

/// Candidates linked to this percentage of a group are always worth showing.
const NOTABLE_PERCENT: f64 = 50.0;
/// Show at least this many candidates, however few links they have.
const MIN_CANDIDATES_SHOWN: usize = 5;
const MAX_CANDIDATES_SHOWN: usize = 10;
/// Groups sharing fewer members than this are not listed as related.
const MIN_SHARED_MEMBERS: usize = 3;
const MAX_RELATED_SHOWN: usize = 10;
/// A related group with this percentage of its members shared is a concern.
const OVERLAP_CONCERN_PERCENT: f64 = 80.0;

const UNLINKED_MEMBER_CONCERN: usize = 100;
const SUBSET_CONCERN: usize = 100;

/// Includes the two characters of any mark before the name.
const NAME_LENGTH: usize = 20;

pub struct GroupReport {
    pub blocks: Vec<Block>,
    pub size: usize,
    /// Higher when the group is more likely to have the wrong members.
    pub concern: usize,
}

pub fn describe(
    graph: &Graph,
    groups: &[Group],
    index: usize,
    memberships: &[usize],
) -> GroupReport {
    let group = &groups[index];
    let (candidate_blocks, candidate_concern) = describe_candidates(graph, group, memberships);
    let (related_blocks, related_concern) = describe_related(groups, index);

    let mut blocks = vec![
        Block::Heading(2, format!("Summary For Group: {}", group.name)),
        member_table(graph, group, memberships),
    ];
    blocks.extend(candidate_blocks);
    blocks.extend(related_blocks);
    let member_concern = if fewest_links(graph, group) == 0 {
        UNLINKED_MEMBER_CONCERN
    } else {
        0
    };
    GroupReport {
        blocks,
        size: group.len(),
        concern: member_concern.max(candidate_concern) + related_concern,
    }
}

fn node_columns() -> Vec<Column> {
    vec![
        column("NodeID", Left, 25).cut_to(NAME_LENGTH),
        column("Group Links", Right, 14),
        column("Grp/Total Lnks", Right, 16),
        column("No. Groups", Right, 10),
    ]
}

/// The number of group links of the member that has the fewest.
fn fewest_links(graph: &Graph, group: &Group) -> usize {
    group
        .members
        .iter()
        .map(|&id| graph.links_into(id, &group.members))
        .min()
        .unwrap_or(0)
}

fn member_table(graph: &Graph, group: &Group, memberships: &[usize]) -> Block {
    let mut rows = Vec::with_capacity(group.len() + 1);
    let mut external_total = 0.0;
    for &id in &group.members {
        let links = graph.links_into(id, &group.members);
        let all_links = graph.links(id).len();
        external_total += percent(links, all_links);
        rows.push(vec![
            graph.name(id).to_owned(),
            ratio(links, group.len() - 1),
            ratio(links, all_links),
            memberships[id].to_string(),
        ]);
    }
    let average = external_total / group.len().max(1) as f64;
    rows.push(vec![
        "TOTALS".into(),
        ratio(group.internal_links(graph), possible_links(group.len())),
        format!("AVE {average:6.2}%"),
        "-".into(),
    ]);
    Block::Table {
        columns: node_columns(),
        rows,
    }
}

/// Nodes that may have been left out of the group by mistake.
///
/// They are marked `!` if they link to at least as many members as some member
/// does, and to a higher percentage than the group average. They are marked
/// `+` if only the first is true, or they link to half of the group.
fn describe_candidates(graph: &Graph, group: &Group, memberships: &[usize]) -> (Vec<Block>, usize) {
    let found = candidates(graph, &group.members, 1);
    if found.is_empty() {
        let text = "No other possible group nodes found";
        return (vec![Block::Heading(3, text.into())], 0);
    }
    let fewest = fewest_links(graph, group);
    let group_percent = percent(group.internal_links(graph), possible_links(group.len()));
    let percent_of_group = |c: &Candidate| percent(c.group_links, group.len());

    // Sorted by links, so those worth showing are all at the front.
    let notable = found
        .iter()
        .take_while(|c| percent_of_group(c) >= NOTABLE_PERCENT)
        .count();
    let worth_showing = notable.max(MIN_CANDIDATES_SHOWN).min(found.len());

    let mut rows = Vec::new();
    let mut concern = 0;
    for candidate in &found[..worth_showing.min(MAX_CANDIDATES_SHOWN)] {
        let &Candidate { id, group_links } = candidate;
        let node_percent = percent_of_group(candidate);
        let mark = if group_links >= fewest && node_percent >= group_percent {
            concern = concern.max(group_links - fewest);
            "! "
        } else if group_links >= fewest || node_percent >= NOTABLE_PERCENT {
            "+ "
        } else {
            ""
        };
        rows.push(vec![
            format!("{mark}{}", graph.name(id)),
            ratio(group_links, group.len()),
            ratio(group_links, graph.links(id).len()),
            memberships[id].to_string(),
        ]);
    }
    let mut blocks = vec![
        Block::Heading(3, "Potential group nodes not included".into()),
        Block::Table {
            columns: node_columns(),
            rows,
        },
    ];
    if worth_showing > MAX_CANDIDATES_SHOWN {
        blocks.push(more(worth_showing - MAX_CANDIDATES_SHOWN));
    }
    (blocks, concern)
}

/// Other groups that contain this one or share several members with it.
fn describe_related(groups: &[Group], index: usize) -> (Vec<Block>, usize) {
    let group = &groups[index];
    let mut related: Vec<(&Group, usize)> = groups
        .iter()
        .enumerate()
        .filter(|&(i, _)| i != index)
        .map(|(_, other)| (other, group.shared_with(other)))
        .filter(|&(_, shared)| shared >= MIN_SHARED_MEMBERS)
        .collect();
    if related.is_empty() {
        return (vec![Block::Text("No related groups".into())], 0);
    }
    related.sort_by(|(a, shared_a), (b, shared_b)| {
        percent(*shared_b, b.len())
            .total_cmp(&percent(*shared_a, a.len()))
            .then(shared_b.cmp(shared_a))
    });

    let concern = related
        .iter()
        .map(|&(other, shared)| {
            let subset = shared == group.len() || shared == other.len();
            let overlaps = percent(shared, other.len()) >= OVERLAP_CONCERN_PERCENT;
            usize::from(subset) * SUBSET_CONCERN + usize::from(overlaps)
        })
        .sum();

    let (supersets, others): (Vec<_>, Vec<_>) = related
        .into_iter()
        .partition(|&(_, shared)| shared == group.len());
    let mut blocks = related_table("This group is a subset of:", &supersets);
    blocks.extend(related_table("Related groups (3+ common nodes):", &others));
    (blocks, concern)
}

/// Groups that are entirely contained in this one are marked `=`.
fn related_table(title: &str, related: &[(&Group, usize)]) -> Vec<Block> {
    if related.is_empty() {
        return Vec::new();
    }
    let rows = related
        .iter()
        .take(MAX_RELATED_SHOWN)
        .map(|&(other, shared)| {
            let mark = if shared == other.len() { "= " } else { "" };
            let share = percent(shared, other.len());
            vec![
                format!("{mark}{shared}/{} ({share:5.2}%)", other.len()),
                other.name.clone(),
            ]
        })
        .collect();
    let mut blocks = vec![
        Block::Heading(3, title.into()),
        Block::Table {
            columns: vec![column("Shared/Total", Right, 25), column("Group", Left, 14)],
            rows,
        },
    ];
    if related.len() > MAX_RELATED_SHOWN {
        blocks.push(more(related.len() - MAX_RELATED_SHOWN));
    }
    blocks
}

fn more(count: usize) -> Block {
    Block::Text(format!("[{count} more...]"))
}

#[cfg(test)]
mod tests {
    use super::super::{count_memberships, render, Format, Order};
    use super::*;
    use crate::test_support::{attach, graph_with_cliques};

    fn report(graph: &Graph, groups: &[Group], index: usize) -> GroupReport {
        describe(graph, groups, index, &count_memberships(graph, groups))
    }

    fn text(graph: &Graph, groups: &[Group], order: Order) -> String {
        render(graph, groups, Format::Markdown, order)
    }

    #[test]
    fn related_groups_and_supersets_are_listed() {
        let (graph, mut groups) = graph_with_cliques(&[6]);
        groups.push(Group::new("inner", groups[0].members[..4].to_vec()));
        let markdown = text(&graph, &groups, Order::Size);
        assert!(markdown.contains("### Related groups (3+ common nodes):"));
        assert!(markdown.contains("= 4/4 (100.00%) |          inner |"));
        assert!(markdown.contains("### This group is a subset of:"));
        assert!(markdown.contains("4/6 (66.67%) |         group0 |"));
        // 100 for being a subset, and 1 for leaving out well-linked nodes.
        assert_eq!(report(&graph, &groups, 1).concern, 101);
    }

    #[test]
    fn well_linked_outsiders_raise_concern() {
        let (mut graph, groups) = graph_with_cliques(&[6, 8]);
        assert_eq!(report(&graph, &groups, 0).concern, 0);
        attach(&mut graph, "missed", &groups[0].members);
        assert_eq!(report(&graph, &groups, 0).concern, 1);

        let by_size = text(&graph, &groups, Order::Size);
        let by_concern = text(&graph, &groups, Order::Concern);
        let position = |s: &str, name: &str| s.find(&format!("Group: {name}")).unwrap();
        assert!(by_size.contains("! missed"));
        assert!(position(&by_size, "group1") < position(&by_size, "group0"));
        assert!(position(&by_concern, "group0") < position(&by_concern, "group1"));
    }

    #[test]
    fn long_candidate_lists_are_cut_short() {
        let (mut graph, groups) = graph_with_cliques(&[4]);
        for i in 0..13 {
            attach(&mut graph, &format!("extra{i}"), &groups[0].members[..2]);
        }
        let markdown = text(&graph, &groups, Order::Size);
        assert!(markdown.contains("extra9") && !markdown.contains("extra10"));
        assert!(markdown.contains("[3 more...]"));
    }

    #[test]
    fn odd_groups_do_not_break_the_report() {
        let (mut graph, _) = graph_with_cliques(&[3]);
        let loner = graph.add_node("löner-with-a-very-long-näme");
        let groups = [Group::new("one", vec![loner]), Group::new("none", vec![])];
        let markdown = text(&graph, &groups, Order::Concern);
        assert!(markdown.contains(" löner-with-a-very-lo |"));
        let html = render(&graph, &groups, Format::Html, Order::Size);
        assert!(html.contains("löner-with-a-very-long-näme"));
        assert!(!markdown.contains("NaN"));
    }
}
