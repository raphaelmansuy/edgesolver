//! Packed machine-local order rows. Each task owns two rows whose width
//! depends only on its own machine, regardless of the largest machine.
use super::*;

pub(super) struct Orders {
    start: Vec<usize>,
    words: Vec<u64>,
}
impl Orders {
    pub(super) fn new(shop: &Shop) -> Self {
        let mut start = Vec::with_capacity(2 * shop.tasks.len() + 1);
        let mut size = 0;
        for t in &shop.tasks {
            let width = shop.by_machine[t.machine].len().div_ceil(64);
            start.extend([size, size + width]);
            size += 2 * width;
        }
        start.push(size);
        Self {
            start,
            words: vec![0; size],
        }
    }
    pub(super) fn word(&self, v: usize, k: usize) -> u64 {
        self.words[self.start[v] + k]
    }
    pub(super) fn has(&self, v: usize, j: usize) -> bool {
        self.word(v, j / 64) & (1 << (j % 64)) != 0
    }
    pub(super) fn set(&mut self, v: usize, j: usize, on: bool) {
        let x = &mut self.words[self.start[v] + j / 64];
        let bit = 1 << (j % 64);
        if on { *x |= bit } else { *x &= !bit }
    }
    pub(super) fn clear(&mut self) {
        self.words.fill(0)
    }
    pub(super) fn unknown(&self, i: usize, limit: usize, k: usize) -> u64 {
        let end = limit - 64 * k;
        let mask = if end >= 64 { u64::MAX } else { (1 << end) - 1 };
        mask & !(self.word(2 * i, k) | self.word(2 * i + 1, k))
    }
}
