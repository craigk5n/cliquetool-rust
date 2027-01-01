//! Quickly finding a clique that is likely to be one of the largest.
//!
//! This is a tabu search: it changes one clique over and over, adding a node if
//! it can, or else swapping one for another. Nodes that were just removed
//! cannot come back for a while, so that it does not go around in circles. It
//! cannot tell if there is anything larger than what it finds.
//!
//! It follows "Multi-neighborhood tabu search for the maximum weight clique
//! problem" by Wu, Hao and Glover (2012).

use super::bits::{for_each_bit, Matrix};
use super::Deadline;

/// Start again from another node after this many steps with no improvement.
const MAX_IDLE_STEPS: u64 = 10_000;
/// How many steps a removed node must stay out for, at least.
const MIN_TABU_STEPS: u64 = 7;
const STEPS_PER_TIME_CHECK: u64 = 1024;

/// Random numbers that are the same each time (xorshift64*).
struct Random(u64);

impl Random {
    /// A number below `limit`, which must be below 2^32.
    fn below(&mut self, limit: usize) -> usize {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        let high = self.0.wrapping_mul(0x2545_f491_4f6c_dd1d) >> 32;
        ((high * limit as u64) >> 32) as usize
    }
}

/// A set that can quickly add, remove, and choose at random.
struct Choices {
    items: Vec<u32>,
    /// Where each number is in `items`, if it is.
    positions: Vec<u32>,
}

impl Choices {
    fn new(items: Vec<u32>, size: usize) -> Self {
        let mut positions = vec![0; size];
        for (i, &item) in items.iter().enumerate() {
            positions[item as usize] = i as u32;
        }
        Self { items, positions }
    }

    fn insert(&mut self, item: usize) {
        self.positions[item] = self.items.len() as u32;
        self.items.push(item as u32);
    }

    fn remove(&mut self, item: usize) {
        let position = self.positions[item] as usize;
        self.items.swap_remove(position);
        if let Some(&moved) = self.items.get(position) {
            self.positions[moved as usize] = position as u32;
        }
    }
}

/// A clique being changed, and how every other node relates to it.
struct Walk<'a> {
    matrix: &'a Matrix,
    clique: Choices,
    /// Nodes that link to all of the clique.
    addable: Choices,
    /// Nodes that link to all of the clique but one.
    swappable: Choices,
    /// How many members of the clique each node does not link to.
    missing: Vec<u32>,
    /// Those members combined with exclusive or. If there is one, this is it.
    missing_members: Vec<u32>,
    /// The step at which each node can be added again.
    allowed_from: Vec<u64>,
    step: u64,
    random: Random,
    /// How many nodes have been looked at, as a measure of time.
    work: u64,
}

impl<'a> Walk<'a> {
    fn new(matrix: &'a Matrix, seed: u64) -> Self {
        let size = matrix.len();
        Self {
            matrix,
            clique: Choices::new(Vec::new(), size),
            addable: Choices::new((0..size as u32).collect(), size),
            swappable: Choices::new(Vec::new(), size),
            missing: vec![0; size],
            missing_members: vec![0; size],
            allowed_from: vec![0; size],
            step: 0,
            random: Random(seed),
            work: 0,
        }
    }

    fn add(&mut self, node: usize) {
        self.addable.remove(node);
        self.clique.insert(node);
        let row = self.matrix.row(node).iter().map(|word| !word);
        let mut unlinked = 0;
        for_each_bit(row, |other| {
            if other == node || other >= self.missing.len() {
                return;
            }
            unlinked += 1;
            self.missing[other] += 1;
            self.missing_members[other] ^= node as u32;
            match self.missing[other] {
                1 => {
                    self.addable.remove(other);
                    self.swappable.insert(other);
                }
                2 => self.swappable.remove(other),
                _ => {}
            }
        });
        self.work += unlinked + self.matrix.words as u64;
    }

    fn remove(&mut self, node: usize) {
        self.clique.remove(node);
        self.addable.insert(node);
        let row = self.matrix.row(node).iter().map(|word| !word);
        let mut unlinked = 0;
        for_each_bit(row, |other| {
            if other == node || other >= self.missing.len() {
                return;
            }
            unlinked += 1;
            self.missing[other] -= 1;
            self.missing_members[other] ^= node as u32;
            match self.missing[other] {
                0 => {
                    self.swappable.remove(other);
                    self.addable.insert(other);
                }
                1 => self.swappable.insert(other),
                _ => {}
            }
        });
        self.work += unlinked + self.matrix.words as u64;
    }

    /// Choose one that is allowed now, starting the search from a random place.
    fn choose(&mut self, from: fn(&Self) -> &Choices) -> Option<usize> {
        let count = from(self).items.len();
        if count == 0 {
            return None;
        }
        let start = self.random.below(count);
        let (before, after) = from(self).items.split_at(start);
        after
            .iter()
            .chain(before)
            .map(|&node| node as usize)
            .find(|&node| self.allowed_from[node] <= self.step)
    }

    fn change(&mut self) {
        self.step += 1;
        if let Some(node) = self.choose(|walk| &walk.addable) {
            self.add(node);
        } else if let Some(node) = self.choose(|walk| &walk.swappable) {
            let other = self.missing_members[node] as usize;
            let extra = self.random.below(self.swappable.items.len()) as u64;
            self.allowed_from[other] = self.step + MIN_TABU_STEPS + extra;
            self.remove(other);
            self.add(node);
        } else if !self.clique.items.is_empty() {
            let position = self.random.below(self.clique.items.len());
            let node = self.clique.items[position] as usize;
            self.allowed_from[node] = self.step + MIN_TABU_STEPS;
            self.remove(node);
        }
    }

    fn restart(&mut self) {
        while let Some(&node) = self.clique.items.last() {
            self.remove(node as usize);
        }
        let node = self.random.below(self.matrix.len());
        self.add(node);
    }
}

/// Look for a large clique until `max_work` nodes have been looked at, or one of
/// `enough` nodes is found. A different `seed`, which must not be 0, gives a
/// different search. Returns the numbers of its nodes in the matrix.
pub fn sample(
    matrix: &Matrix,
    seed: u64,
    max_work: u64,
    enough: usize,
    deadline: &Deadline,
) -> Vec<u32> {
    let mut best = Vec::new();
    if matrix.len() == 0 {
        return best;
    }
    let mut walk = Walk::new(matrix, seed);
    while walk.work < max_work && best.len() < enough {
        walk.restart();
        let mut largest = 0;
        let mut idle = 0;
        while idle < MAX_IDLE_STEPS && walk.work < max_work {
            if walk.clique.items.len() > largest {
                largest = walk.clique.items.len();
                idle = 0;
                if largest > best.len() {
                    best.clone_from(&walk.clique.items);
                    if largest >= enough {
                        break;
                    }
                }
            }
            idle += 1;
            walk.change();
            if walk.step.is_multiple_of(STEPS_PER_TIME_CHECK) && deadline.has_passed() {
                return best;
            }
        }
    }
    best
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::random_graph;

    #[test]
    fn what_is_known_about_other_nodes_stays_correct() {
        let graph = random_graph(90, 70, &mut 3);
        // Here, the part for each node has the same number as the node.
        let later: Vec<Vec<usize>> = graph
            .node_ids()
            .map(|id| {
                graph
                    .links(id)
                    .iter()
                    .copied()
                    .filter(|&b| b > id)
                    .collect()
            })
            .collect();
        let matrix = Matrix::new(&later, graph.node_ids().collect(), &mut vec![0; 90]);
        let mut walk = Walk::new(&matrix, 1);
        for _ in 0..2000 {
            walk.change();
            let clique = &walk.clique.items;
            for node in graph.node_ids() {
                let missing: Vec<u32> = clique
                    .iter()
                    .copied()
                    .filter(|&id| id as usize != node && !graph.are_linked(node, id as usize))
                    .collect();
                let is_member = clique.contains(&(node as u32));
                assert_eq!(walk.missing[node] as usize, missing.len());
                assert!(!is_member || missing.is_empty());
                let is_in = |set: &Choices| set.items.contains(&(node as u32));
                assert_eq!(is_in(&walk.addable), !is_member && missing.is_empty());
                assert_eq!(is_in(&walk.swappable), missing.len() == 1);
                if let [only] = missing[..] {
                    assert_eq!(walk.missing_members[node], only);
                }
            }
        }
    }
}
