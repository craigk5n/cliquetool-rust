//! Sets of small numbers stored as bits, and a graph stored that way.

const WORD_BITS: usize = u64::BITS as usize;

pub fn set_bit(bits: &mut [u64], i: usize) {
    bits[i / WORD_BITS] |= 1 << (i % WORD_BITS);
}

pub fn clear_bit(bits: &mut [u64], i: usize) {
    bits[i / WORD_BITS] &= !(1 << (i % WORD_BITS));
}

pub fn first_bit(bits: &[u64]) -> Option<usize> {
    let word = bits.iter().position(|&word| word != 0)?;
    Some(word * WORD_BITS + bits[word].trailing_zeros() as usize)
}

/// Call `visit` for each number in the set, in order.
pub fn for_each_bit(words: impl Iterator<Item = u64>, mut visit: impl FnMut(usize)) {
    for (i, mut word) in words.enumerate() {
        while word != 0 {
            visit(i * WORD_BITS + word.trailing_zeros() as usize);
            word &= word - 1;
        }
    }
}

/// Some of the nodes of a graph, numbered from 0, and which of them are linked.
pub struct Matrix {
    /// The part that each number stands for.
    pub parts: Vec<usize>,
    /// The number of words in a row.
    pub words: usize,
    /// A row of bits for each node, for the nodes it links to.
    rows: Vec<u64>,
}

impl Matrix {
    /// Create a matrix for the first nodes of these parts. `later` has the later
    /// nodes that each links to. `numbers` is space to use, with a 0 for each
    /// part. It is left the same.
    pub fn new(later: &[Vec<usize>], parts: Vec<usize>, numbers: &mut [u32]) -> Self {
        let words = parts.len().div_ceil(WORD_BITS);
        let mut rows = vec![0; parts.len() * words];
        for (i, &part) in parts.iter().enumerate() {
            numbers[part] = u32::try_from(i + 1).expect("too many nodes");
        }
        for (i, &part) in parts.iter().enumerate() {
            for &linked in &later[part] {
                if numbers[linked] != 0 {
                    let number = numbers[linked] as usize - 1;
                    set_bit(&mut rows[i * words..], number);
                    set_bit(&mut rows[number * words..], i);
                }
            }
        }
        for &part in &parts {
            numbers[part] = 0;
        }
        Self { parts, words, rows }
    }

    pub fn len(&self) -> usize {
        self.parts.len()
    }

    pub fn row(&self, i: usize) -> &[u64] {
        &self.rows[i * self.words..][..self.words]
    }

    /// A set of every number.
    pub fn all(&self) -> Vec<u64> {
        let mut bits = vec![u64::MAX; self.words];
        if let Some(last) = bits.last_mut() {
            *last >>= self.words * WORD_BITS - self.len();
        }
        bits
    }
}
