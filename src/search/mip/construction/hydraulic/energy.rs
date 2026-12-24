//! Bound the original (possibly split) network by its minimum hydraulic
//! work. Validate each implication separately from the tree heuristic.
use super::super::matches_row;
use super::{LinearProgram, Network, Pump, coeff, incident, valid, width};
use std::collections::BTreeSet;
fn equation(lp: &LinearProgram, terms: &[(usize, f64)]) -> Option<()> {
    valid(
        incident(lp, terms[0].0)
            .any(|i| lp.lc[i] == 0. && lp.uc[i] == 0. && matches_row(lp, i, terms)),
    )
}
fn binary(lp: &LinearProgram, j: usize) -> bool {
    lp.is_int[j] && lp.ux[j] == 1.
}

impl Pump {
    fn rate(&self, lp: &LinearProgram, q: usize) -> Option<f64> {
        let a = self.active;
        let b = self.installed;
        valid(
            binary(lp, a)
                && incident(lp, a)
                    .any(|i| lp.uc[i] == 0. && matches_row(lp, i, &[(a, 1.), (b, -1.)])),
        )?;
        let mut flags = vec![(a, -1.)];
        let mut weights = BTreeSet::new();
        for face in &self.faces {
            valid(binary(lp, face.flag))?;
            flags.push((face.flag, 1.));
            weights.extend(face.vars);
        }
        equation(lp, &flags)?;
        let mut sum = vec![(a, -1.)];
        let mut gain = vec![(self.gain, -1.)];
        let mut power = vec![(self.power, -1.)];
        let big = coeff(lp, self.flow_row, a);
        let mut flow = vec![(q, -1.), (a, big)];
        for j in weights {
            let mut support = vec![(j, 1.)];
            let mut values = None;
            for f in &self.faces {
                if let Some(k) = f.vars.iter().position(|&v| v == j) {
                    support.push((f.flag, -1.));
                    values = Some((f.flow[k], f.gain[k], f.power[k]));
                }
            }
            valid(incident(lp, j).any(|i| lp.uc[i] == 0. && matches_row(lp, i, &support)))?;
            sum.push((j, 1.));
            let (f, h, p) = values?;
            if f != 0. {
                flow.push((j, f));
            }
            if h != 0. {
                gain.push((j, h));
            }
            if p != 0. {
                power.push((j, p));
            }
        }
        equation(lp, &sum)?;
        equation(lp, &gain)?;
        equation(lp, &power)?;
        valid(lp.uc[self.flow_row] == big && matches_row(lp, self.flow_row, &flow))?;
        flow[1].1 = -big;
        valid(incident(lp, q).any(|i| lp.lc[i] == -big && matches_row(lp, i, &flow)))?;

        // On one active triangle q=F·λ, gain=G·λ, cost >= C·λ.
        // Multiply cost by sum λ=1. Nonnegative coefficients of the
        // symmetric quadratic suffice for cost >= rate*q*gain.
        let mut rate = f64::INFINITY;
        for f in &self.faces {
            let c = f
                .power
                .map(|p| (lp.c[b] + (lp.c[self.power] * p).next_down()).next_down());
            valid(c.iter().all(|&v| v > 0. && v.is_finite()))?;
            for i in 0..3 {
                for j in i..3 {
                    let den = ((f.flow[i] * f.gain[j]).next_up()
                        + (f.flow[j] * f.gain[i]).next_up())
                    .next_up();
                    valid(den.is_finite())?;
                    if den > 0. {
                        rate = rate.min(((c[i] + c[j]).next_down() / den).next_down());
                    }
                }
            }
        }
        Some(rate)
    }
}
impl Network {
    pub(super) fn energy(&self, lp: &LinearProgram) -> Option<f64> {
        valid(
            lp.c0 == 0.
                && lp.lx.iter().all(|&v| v >= 0.)
                && lp.c.iter().all(|&v| v >= 0. && v.is_finite()),
        )?;
        let n = self.nodes.len();
        let mut charged = vec![false; lp.num_vars];
        let mut level = vec![0.; n];
        let mut rate = f64::INFINITY;
        let mut total = 0.0f64;
        let mut work = 0.0f64;
        for j in 1..n {
            let head = self.nodes[j];
            valid(incident(lp, head).any(|i| {
                width(lp, i) == 1 && coeff(lp, i, head) == 1. && lp.lc[i] >= self.pressure
            }))?;
            let mut balance = vec![];
            let mut min_cost = f64::INFINITY;
            let mut min_rise = f64::INFINITY;
            for (i, &base) in level[..j].iter().enumerate() {
                let pipe = self.pipes[i][j].as_ref()?;
                let (q, z) = (pipe.flow, pipe.open);
                balance.push((q, -1.));
                valid(binary(lp, z) && !std::mem::replace(&mut charged[z], true))?;
                // Pipe::read checked q <= M*z. Its head loss is nonnegative.
                min_cost = min_cost.min(lp.c[z]);
                let mut terms = vec![
                    (self.nodes[i], -1.),
                    (head, 1.),
                    (pipe.loss, pipe.factor),
                    (z, coeff(lp, pipe.link, z)),
                ];
                for p in &pipe.pumps {
                    terms.push((p.gain, -1.));
                    for col in [p.power, p.installed] {
                        valid(!std::mem::replace(&mut charged[col], true))?;
                    }
                    rate = rate.min(p.rate(lp, q)?);
                }
                valid(matches_row(lp, pipe.link, &terms) && pipe.offset < 0.)?;
                min_rise = min_rise.min((base + (-pipe.offset).next_down()).next_down());
            }
            for pipe in self.pipes[j].iter().take(n).skip(j + 1) {
                balance.push((pipe.as_ref()?.flow, 1.));
            }
            valid(incident(lp, balance[0].0).any(|i| {
                lp.uc[i] == -self.demand && lp.lc[i] == lp.uc[i] && matches_row(lp, i, &balance)
            }))?;
            // Each sink needs an inlet. Summing the flow-weighted head
            // equations telescopes to demand*(head - source + rise).
            level[j] = min_rise;
            total = (total + min_cost).next_down();
            work = (work + (min_rise * self.demand).next_down()).next_down();
        }
        valid(rate.is_finite() && rate > 0. && work >= 0.)?;
        Some((total + (rate * work).next_down()).next_down())
    }
}
