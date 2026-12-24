//! Portable fork-join scoped parallelism (`#![forbid(unsafe_code)]`, zero external crates).
//!
//! - On native targets (`not(target_arch = "wasm32")`): re-exports `std::thread::scope` directly
//!   with zero overhead.
//! - On `wasm32-unknown-unknown`: executes scoped tasks sequentially in-place so `std::thread::scope`
//!   never triggers an `unreachable` thread-unsupported WebAssembly trap!

#[cfg(not(target_arch = "wasm32"))]
pub use std::thread::scope;

#[cfg(not(target_arch = "wasm32"))]
#[inline]
pub fn available_workers(max_workers: usize) -> usize {
    std::thread::available_parallelism()
        .map_or(1, usize::from)
        .min(max_workers.max(1))
}

#[cfg(target_arch = "wasm32")]
mod wasm_seq {
    /// Zero-overhead sequential handle matching `std::thread::ScopedJoinHandle::join`.
    pub struct SeqJoinHandle<T>(T);

    impl<T> SeqJoinHandle<T> {
        #[inline]
        pub fn join(self) -> std::result::Result<T, ()> {
            Ok(self.0)
        }
    }

    /// Zero-overhead sequential scope matching `std::thread::Scope::spawn`.
    pub struct SeqScope;

    impl SeqScope {
        #[inline]
        pub fn spawn<F, T>(&self, f: F) -> SeqJoinHandle<T>
        where
            F: FnOnce() -> T,
        {
            SeqJoinHandle(f())
        }
    }

    #[inline]
    pub fn scope<F, R>(f: F) -> R
    where
        F: FnOnce(&SeqScope) -> R,
    {
        f(&SeqScope)
    }

    #[inline]
    pub fn available_workers(_max_workers: usize) -> usize {
        1
    }
}

#[cfg(target_arch = "wasm32")]
pub use wasm_seq::{available_workers, scope};
