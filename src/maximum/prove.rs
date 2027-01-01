//! Finding the largest clique in part of a graph, by ruling out everything else.
//!
//! This tries every way to grow a clique, except those that cannot beat the
//! largest found. To tell, it splits the nodes that could be added into classes
//! in which no two are linked. A clique has at most one from each, so it cannot
//! grow by more than the number of classes.
//!
//! It is based on "An exact bit-parallel algorithm for the maximum clique
//! problem" by San Segundo and others (2011), and "Infra-chromatic bound for
//! exact maximum clique search" by San Segundo, Nikolaev and Batsyn (2015).

use super::bits::{clear_bit, first_bit, set_bit, Matrix};

/// How many words of bits to look at between each time. This takes about a
/// millisecond.
const WORK_PER_STOP_CHECK: usize = 1 << 20;

/// The nodes that could be added to the clique at one point in the search.
#[derive(Default)]
struct Level {
    candidates: Vec<u64>,
    /// Those that must be tried, last first, with the most nodes that could be
    /// added from that one and those before it. The rest need not be.
    to_try: Vec<(u32, u32)>,
}

/// Classes of nodes in which no two are linked.
#[derive(Default)]
struct Classes {
    words: usize,
    bits: Vec<u64>,
    /// Classes that can no longer change, as they have been used in a proof.
    used: Vec<bool>,
    /// How many words have been looked at since the last check of whether to stop.
    work: usize,
}

impl Classes {
    fn clear(&mut self, count: usize, words: usize) {
        self.words = words;
        self.bits.clear();
        self.bits.resize(count * words, 0);
        self.used.clear();
        self.used.resize(count, false);
    }

    fn get(&self, class: usize) -> &[u64] {
        &self.bits[class * self.words..][..self.words]
    }

    fn get_mut(&mut self, class: usize) -> &mut [u64] {
        &mut self.bits[class * self.words..][..self.words]
    }

    /// Try to show that a node can be included without needing another class.
    fn absorb(&mut self, matrix: &Matrix, node: usize) -> bool {
        let row = matrix.row(node);
        let mut proof = None;
        for class in 0..self.used.len() {
            if self.used[class] {
                continue;
            }
            self.work += self.words;
            let other = match only_common(self.get(class), row) {
                Common::None => {
                    set_bit(self.get_mut(class), node);
                    return true;
                }
                Common::One(other) => other,
                Common::Many => continue,
            };
            // The only thing in the way is `other`, so try to move it.
            let other_row = matrix.row(other);
            for target in 0..self.used.len() {
                if target == class || self.used[target] {
                    continue;
                }
                self.work += self.words;
                let (any, any_shared) = overlaps(self.get(target), other_row, row);
                if !any {
                    clear_bit(self.get_mut(class), other);
                    set_bit(self.get_mut(class), node);
                    set_bit(self.get_mut(target), other);
                    return true;
                }
                if !any_shared && proof.is_none() {
                    // A clique with `node` and `other` has none from `target`,
                    // so at most two of these three.
                    proof = Some((class, target));
                }
            }
        }
        let Some((a, b)) = proof else {
            return false;
        };
        self.used[a] = true;
        self.used[b] = true;
        true
    }
}

enum Common {
    None,
    One(usize),
    Many,
}

/// The numbers that are in both sets.
fn only_common(a: &[u64], b: &[u64]) -> Common {
    let mut found = Common::None;
    for (i, (a, b)) in a.iter().zip(b).enumerate() {
        let both = a & b;
        if both == 0 {
            continue;
        }
        if both & (both - 1) != 0 || matches!(found, Common::One(_)) {
            return Common::Many;
        }
        found = Common::One(i * u64::BITS as usize + both.trailing_zeros() as usize);
    }
    found
}

/// Is anything in both `a` and `b`, and is anything in all three?
fn overlaps(a: &[u64], b: &[u64], c: &[u64]) -> (bool, bool) {
    let mut any = 0;
    for ((a, b), c) in a.iter().zip(b).zip(c) {
        any |= a & b;
        if a & b & c != 0 {
            return (true, true);
        }
    }
    (any != 0, false)
}

/// Space for the search, which can be used again.
#[derive(Default)]
pub struct Search {
    levels: Vec<Level>,
    classes: Classes,
    unassigned: Vec<u64>,
    available: Vec<u64>,
}

impl Search {
    /// Find the largest clique of more than `smallest` nodes, if there is one.
    /// If `should_stop` returns true, this returns the largest so far instead.
    pub fn run(
        &mut self,
        matrix: &Matrix,
        smallest: usize,
        should_stop: impl Fn() -> bool,
    ) -> Option<Vec<u32>> {
        let mut best = None;
        let mut largest = smallest;
        let mut clique: Vec<u32> = Vec::new();
        self.reserve_level(0);
        self.levels[0].candidates = matrix.all();
        if !self.choose_what_to_try(matrix, 0, largest, &should_stop) {
            return best;
        }
        loop {
            let depth = clique.len();
            let level = &mut self.levels[depth];
            let next = level.to_try.pop();
            let Some((node, _)) = next.filter(|&(_, most)| depth + most as usize > largest) else {
                if clique.pop().is_none() {
                    return best;
                }
                continue;
            };
            clear_bit(&mut level.candidates, node as usize);
            clique.push(node);
            self.reserve_level(depth + 1);
            let (before, after) = self.levels.split_at_mut(depth + 1);
            let candidates = &mut after[0].candidates;
            candidates.clear();
            candidates.extend(
                before[depth]
                    .candidates
                    .iter()
                    .zip(matrix.row(node as usize))
                    .map(|(candidates, linked)| candidates & linked),
            );
            if clique.len() > largest {
                largest = clique.len();
                best = Some(clique.clone());
            }
            if !self.choose_what_to_try(matrix, depth + 1, largest, &should_stop) {
                return best;
            }
        }
    }

    fn reserve_level(&mut self, depth: usize) {
        if self.levels.len() <= depth {
            self.levels.resize_with(depth + 1, Level::default);
        }
    }

    /// Choose which candidates to try adding to a clique of `depth` nodes, to
    /// get one of more than `largest`. Returns false if it stopped early.
    fn choose_what_to_try(
        &mut self,
        matrix: &Matrix,
        depth: usize,
        largest: usize,
        should_stop: &impl Fn() -> bool,
    ) -> bool {
        let level = &mut self.levels[depth];
        level.to_try.clear();
        // Without anything that needs more classes than this, it is no larger.
        let spare = largest - depth;
        self.classes.clear(spare, matrix.words);
        self.unassigned.clone_from(&level.candidates);
        let mut extra = 0;
        let mut class = 0;
        while first_bit(&self.unassigned).is_some() {
            self.available.clone_from(&self.unassigned);
            let before = level.to_try.len();
            while let Some(node) = first_bit(&self.available) {
                clear_bit(&mut self.available, node);
                clear_bit(&mut self.unassigned, node);
                self.classes.work += matrix.words;
                if self.classes.work >= WORK_PER_STOP_CHECK {
                    self.classes.work = 0;
                    if should_stop() {
                        return false;
                    }
                }
                if class < spare {
                    set_bit(self.classes.get_mut(class), node);
                } else if self.classes.absorb(matrix, node) {
                    continue;
                } else {
                    level.to_try.push((node as u32, (spare + extra + 1) as u32));
                }
                for (available, linked) in self.available.iter_mut().zip(matrix.row(node)) {
                    *available &= !linked;
                }
            }
            if level.to_try.len() > before {
                extra += 1;
            }
            class += 1;
        }
        true
    }
}
