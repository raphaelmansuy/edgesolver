//! Outward enclosure for the force elimination and transfer. Restrict the
//! operands before each stage so overflow cannot hide an empty intersection.
use std::ops::{Add, Mul, Neg, Sub};
#[derive(Copy, Clone, Debug, Default, PartialEq)]
pub(super) struct I(pub f64, pub f64);
pub(super) fn pt(x: f64) -> I {
    I(x, x)
}
impl I {
    pub fn bounded(self) -> bool {
        -1e60 <= self.0 && self.0 <= self.1 && self.1 <= 1e60
    }
    pub fn abs(self) -> f64 {
        self.0.abs().max(self.1.abs())
    }
    pub fn mid(self) -> f64 {
        (self.0 + self.1) * 0.5
    }
    pub fn sym(self) -> Self {
        I(-self.abs(), self.abs())
    }
    pub fn hull(self, b: Self) -> Self {
        I(self.0.min(b.0), self.1.max(b.1))
    }
    pub fn meet(self, b: Self) -> Option<Self> {
        let v = I(self.0.max(b.0), self.1.min(b.1));
        (v.0 <= v.1).then_some(v)
    }
    pub fn inv(self) -> Option<Self> {
        let r = I(self.1.recip().next_down(), self.0.recip().next_up());
        ((self.0 > 0. || self.1 < 0.) && r.bounded()).then_some(r)
    }
}
impl Neg for I {
    type Output = Self;
    fn neg(self) -> Self {
        I(-self.1, -self.0)
    }
}
impl Add for I {
    type Output = Self;
    fn add(self, b: Self) -> Self {
        if self == pt(0.) {
            return b;
        }
        if b == pt(0.) {
            return self;
        }
        I((self.0 + b.0).next_down(), (self.1 + b.1).next_up())
    }
}
impl Sub for I {
    type Output = Self;
    fn sub(self, b: Self) -> Self {
        self + (-b)
    }
}
impl Mul for I {
    type Output = Self;
    fn mul(self, b: Self) -> Self {
        if self == pt(0.) || b == pt(0.) {
            return pt(0.);
        }
        let (p, q, r, s) = (self.0 * b.0, self.0 * b.1, self.1 * b.0, self.1 * b.1);
        I(
            p.min(q).min(r.min(s)).next_down(),
            p.max(q).max(r.max(s)).next_up(),
        )
    }
}
