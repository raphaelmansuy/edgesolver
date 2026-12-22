//! Independent work limits. A deadline may interrupt a lane, but timing
//! and success in one lane never determine another lane's iteration cap.
use super::LinearProgram;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Plan {
    pub jumps: usize,
    pub exchange: usize,
    pub sweeps: usize,
    pub gate_passes: usize,
    pub root_iterations: usize,
    pub price_epochs: usize,
    pub repairs: usize,
    pub closure_edges: usize,
}

impl Plan {
    pub fn new(p: &LinearProgram) -> Self {
        // Normalize full matrix passes by the number of stored terms.
        // Keep minimum effort for large models, cap overhead on small ones.
        let size = p.row_val.len().max(1);
        Self {
            jumps: if p.num_vars <= 1000 { 2500 } else { 15000 },
            exchange: 120_000,
            sweeps: (4_000_000 / size).clamp(2, 5),
            gate_passes: (1_000_000 / size).clamp(2, 32),
            root_iterations: if p.num_vars <= 500 { 8000 } else { 20000 },
            price_epochs: (2_500_000 / size).clamp(4, 384),
            repairs: (16_000_000 / size).clamp(16, 1000),
            closure_edges: size.saturating_mul(8),
        }
    }
}
