//! Find cliques in an undirected graph and build dense groups from them.
//!
//! The work is split into phases, normally run in this order:
//!
//! 1. **Find** ([`find_cliques`] or [`find_all_cliques`]): find cliques, i.e.
//!    groups in which every node links to every other node.
//! 2. **Build** ([`build_groups`]): grow each clique by adding nodes that link
//!    to enough (but not all) of its members, as set by [`GroupParams`]. This
//!    produces many overlapping groups.
//! 3. **Merge** ([`merge_groups`]): combine groups that share most of their
//!    members. Merged groups may violate the [`GroupParams`].
//! 4. **Prune** ([`prune_groups`]): remove members that violate the
//!    [`GroupParams`].
//!
//! A "node" is a vertex, a "link" is an edge and a "group" is a set of nodes.

mod build;
pub mod cli;
mod error;
mod exact;
mod expand;
mod find;
mod graph;
mod group;
mod grow;
mod input;
mod known;
mod maximum;
mod merge;
mod neighborhood;
mod params;
mod progress;
mod prune;
pub mod report;

#[cfg(test)]
mod test_support;

pub use build::build_groups;
pub use error::{Error, Result};
pub use exact::find_all_cliques;
pub use find::{find_cliques, Passes};
pub use graph::{Graph, NodeId};
pub use group::{remove_subsets, rename_groups, sort_by_size, Group};
pub use input::{read_csv_graph, read_dimacs_graph, read_groups, write_groups, WriteSummary};
pub use maximum::{find_largest_clique, hunt_for_clique, LargestClique};
pub use merge::{merge_groups, DEFAULT_MERGE_RATIO};
pub use params::GroupParams;
pub use prune::prune_groups;
