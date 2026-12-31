//! The part of the report covering all groups.

use std::cmp::Reverse;
use std::collections::BTreeMap;

use super::document::{column, Align::*, Block};
use super::{percent, possible_links};
use crate::{Graph, Group, NodeId};

/// Ungrouped nodes with fewer links than this are not worth listing.
const MIN_UNGROUPED_LINKS: usize = 4;
const MAX_UNGROUPED_SHOWN: usize = 40;
const UNGROUPED_NAME_LENGTH: usize = 30;

pub fn describe(graph: &Graph, groups: &[Group], memberships: &[usize]) -> Vec<Block> {
    [
        size_table(groups),
        density_table(graph, groups),
        membership_table(graph, memberships),
        ungrouped_table(graph, memberships),
        statistics_table(graph, groups),
    ]
    .into_iter()
    .flatten()
    .collect()
}

fn heading(text: &str) -> Block {
    Block::Heading(2, text.to_owned())
}

/// Rows of a label, a count, and the running total of the counts.
fn cumulative_rows(counts: impl Iterator<Item = (String, usize)>) -> Vec<Vec<String>> {
    let mut total = 0;
    counts
        .map(|(label, count)| {
            total += count;
            vec![label, count.to_string(), total.to_string()]
        })
        .collect()
}

fn size_table(groups: &[Group]) -> [Block; 2] {
    let mut counts: BTreeMap<usize, usize> = BTreeMap::new();
    for group in groups {
        *counts.entry(group.len()).or_default() += 1;
    }
    let counts = counts.into_iter().rev();
    let table = Block::Table {
        columns: vec![
            column("Group Size", Left, 15),
            column("Count (=)", Right, 15),
            column("Count (>=)", Right, 15),
        ],
        rows: cumulative_rows(counts.map(|(size, count)| (size.to_string(), count))),
    };
    [heading("Group Size Summary"), table]
}

fn density_table(graph: &Graph, groups: &[Group]) -> [Block; 2] {
    let mut counts = [0usize; 11];
    for group in groups {
        let tenths = (10 * group.internal_links(graph))
            .checked_div(possible_links(group.len()))
            .unwrap_or(0);
        counts[tenths] += 1;
    }
    let rows = counts.iter().enumerate().rev().map(|(tenths, &count)| {
        let label = match tenths {
            10 => "100%".to_owned(),
            _ => format!("{tenths}0.0-{tenths}9.9%"),
        };
        (label, count)
    });
    let table = Block::Table {
        columns: vec![
            column("Group Density", Left, 15),
            column("Count (=)", Right, 15),
            column("Count (>=)", Right, 15),
        ],
        rows: cumulative_rows(rows),
    };
    [heading("Group Density Summary"), table]
}

fn membership_table(graph: &Graph, memberships: &[usize]) -> [Block; 2] {
    let most = memberships.iter().copied().max().unwrap_or(0);
    let mut counts = vec![0usize; most.max(2) + 1];
    for &groups in memberships {
        counts[groups] += 1;
    }
    let row = |label: String, count: usize| {
        let share = format!("{count} ({:.2}%)", percent(count, graph.len()));
        vec![label, share]
    };
    let mut rows = vec![
        row("1+ Groups".into(), graph.len() - counts[0]),
        row("No Groups".into(), counts[0]),
    ];
    rows.extend(
        counts
            .iter()
            .enumerate()
            .skip(1)
            .filter(|&(groups, &count)| count > 0 || groups <= 2)
            .map(|(groups, &count)| row(groups.to_string(), count)),
    );
    let table = Block::Table {
        columns: vec![
            column("No. Groups", Right, 15),
            column("No. Nodes", Right, 15),
        ],
        rows,
    };
    [heading("Node Group Membership Counts"), table]
}

fn ungrouped_table(graph: &Graph, memberships: &[usize]) -> [Block; 2] {
    let mut ids: Vec<NodeId> = graph
        .node_ids()
        .filter(|&id| memberships[id] == 0 && graph.links(id).len() >= MIN_UNGROUPED_LINKS)
        .collect();
    ids.sort_by_key(|&id| Reverse(graph.links(id).len()));
    ids.truncate(MAX_UNGROUPED_SHOWN);
    let body = if ids.is_empty() {
        Block::Text("None".into())
    } else {
        Block::Table {
            columns: vec![
                column("NodeId", Right, UNGROUPED_NAME_LENGTH).cut_to(UNGROUPED_NAME_LENGTH),
                column("No. Links", Right, 15),
            ],
            rows: ids
                .into_iter()
                .map(|id| vec![graph.name(id).to_owned(), graph.links(id).len().to_string()])
                .collect(),
        }
    };
    [heading("Ungrouped Nodes"), body]
}

fn statistics_table(graph: &Graph, groups: &[Group]) -> [Block; 2] {
    let rows = groups
        .iter()
        .map(|group| {
            let internal = group.internal_links(graph);
            let total: usize = group.members.iter().map(|&id| graph.links(id).len()).sum();
            let density = percent(internal, possible_links(group.len()));
            vec![
                group.name.clone(),
                group.len().to_string(),
                internal.to_string(),
                total.to_string(),
                format!("{density:.2}"),
            ]
        })
        .collect();
    let table = Block::Table {
        columns: vec![
            column("Name", Left, 25),
            column("Size", Right, 8),
            column("Group Links", Right, 12),
            column("Total Links", Right, 12),
            column("Density", Right, 9),
        ],
        rows,
    };
    [heading("Group Statistics"), table]
}
