//! Portable monotonic `Instant` abstraction (`#![forbid(unsafe_code)]`, zero external crates).
//!
//! - On native targets (`not(target_arch = "wasm32")`): re-exports `std::time::Instant` directly
//!   with zero overhead and 100% ABI compatibility.
//! - On `wasm32-unknown-unknown`: avoids `std::time::Instant::now()` (which panics at runtime on
//!   browser WebAssembly!) by reading a host-registered monotonic millisecond clock (`performance.now()`
//!   installed via [`install_clock`]), falling back safely to a monotonic atomic counter when no
//!   host clock is registered.

pub use std::time::Duration;

#[cfg(not(target_arch = "wasm32"))]
pub use std::time::Instant;

/// Register a host monotonic clock returning elapsed milliseconds (e.g. JS `performance.now()`).
/// No-op on native targets where `std::time::Instant` is native.
#[cfg(not(target_arch = "wasm32"))]
pub fn install_clock(_now_ms: fn() -> f64) {}

#[cfg(target_arch = "wasm32")]
mod wasm_clock {
    use std::{
        cmp::Ordering,
        ops::{Add, Sub},
        sync::{
            OnceLock,
            atomic::{AtomicU64, Ordering as AtomicOrd},
        },
        time::Duration,
    };

    static HOST_CLOCK: OnceLock<fn() -> f64> = OnceLock::new();
    static FALLBACK_TICKS: AtomicU64 = AtomicU64::new(0);

    /// Register a host monotonic millisecond clock (`performance.now()`) once at WASM init.
    pub fn install_clock(now_ms: fn() -> f64) {
        let _ = HOST_CLOCK.set(now_ms);
    }

    /// Monotonic instant backed by host `performance.now()` (milliseconds) on `wasm32`.
    #[derive(Clone, Copy, Debug)]
    pub struct Instant {
        ms: f64,
    }

    impl Instant {
        #[inline]
        pub fn now() -> Self {
            let ms = if let Some(f) = HOST_CLOCK.get() {
                let v = f();
                if v.is_finite() && v >= 0.0 { v } else { 0.0 }
            } else {
                // Safe deterministic fallback if a bare WASM test doesn't install a host clock.
                (FALLBACK_TICKS.fetch_add(1, AtomicOrd::Relaxed) as f64) * 0.001
            };
            Self { ms }
        }

        #[inline]
        pub fn duration_since(&self, earlier: Self) -> Duration {
            self.saturating_duration_since(earlier)
        }

        #[inline]
        pub fn saturating_duration_since(&self, earlier: Self) -> Duration {
            let diff_ms = self.ms - earlier.ms;
            if diff_ms.is_finite() && diff_ms > 0.0 {
                Duration::from_secs_f64(diff_ms * 1e-3)
            } else {
                Duration::ZERO
            }
        }

        #[inline]
        pub fn elapsed(&self) -> Duration {
            Self::now().saturating_duration_since(*self)
        }

        #[inline]
        pub fn checked_add(&self, duration: Duration) -> Option<Self> {
            let next = self.ms + duration.as_secs_f64() * 1e3;
            next.is_finite().then_some(Self { ms: next })
        }

        #[inline]
        pub fn checked_sub(&self, duration: Duration) -> Option<Self> {
            let next = self.ms - duration.as_secs_f64() * 1e3;
            (next.is_finite() && next >= 0.0).then_some(Self { ms: next })
        }
    }

    impl PartialEq for Instant {
        #[inline]
        fn eq(&self, other: &Self) -> bool {
            self.ms.total_cmp(&other.ms) == Ordering::Equal
        }
    }
    impl Eq for Instant {}

    impl PartialOrd for Instant {
        #[inline]
        fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
            Some(self.cmp(other))
        }
    }

    impl Ord for Instant {
        #[inline]
        fn cmp(&self, other: &Self) -> Ordering {
            self.ms.total_cmp(&other.ms)
        }
    }

    impl Add<Duration> for Instant {
        type Output = Self;
        #[inline]
        fn add(self, rhs: Duration) -> Self {
            Self {
                ms: self.ms + rhs.as_secs_f64() * 1e3,
            }
        }
    }

    impl Sub<Duration> for Instant {
        type Output = Self;
        #[inline]
        fn sub(self, rhs: Duration) -> Self {
            Self {
                ms: (self.ms - rhs.as_secs_f64() * 1e3).max(0.0),
            }
        }
    }
}

#[cfg(target_arch = "wasm32")]
pub use wasm_clock::{Instant, install_clock};
