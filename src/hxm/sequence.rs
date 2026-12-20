//! Immutable sequences share the same indexing semantics for explicit
//! arrays and piecewise constant runs with exclusive upper bounds.
use super::*;
use std::sync::Arc;

pub(super) enum Sequence {
    Items(Vec<Val>),
    Runs(Arc<Vec<(usize, f64)>>),
}
impl Sequence {
    pub(super) fn len(&self) -> usize {
        match self {
            Self::Items(items) => items.len(),
            Self::Runs(runs) => runs.last().unwrap().0,
        }
    }
    pub(super) fn get(&self, i: usize) -> Option<Val> {
        match self {
            Self::Items(items) => items.get(i).copied(),
            Self::Runs(runs) => runs
                .get(runs.partition_point(|&(end, _)| end <= i))
                .map(|&(_, x)| Val::Num(x)),
        }
    }
    pub(super) fn iter(&self) -> impl DoubleEndedIterator<Item = Val> + ExactSizeIterator + '_ {
        (0..self.len()).map(|i| self.get(i).unwrap())
    }
}
