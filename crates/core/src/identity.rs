//! Which build this is (docs/0088 D1).
//!
//! The build profile is the boundary: a release build
//! (`debug_assertions` off) is the real app, a debug build and every
//! test is sealed. This module is the one place that asks the compiler;
//! everything else calls [`current`] or [`is_debug`], and pure functions
//! that guard behaviour take an [`Identity`] argument so both arms are
//! testable from a debug build.

/// The build's identity: the real app or a sealed (debug) build.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Identity {
    /// A release build: OS folders, keychain, GitHub, as always.
    Release,
    /// A debug build or a test: sealed from the real app.
    Debug,
}

/// The identity of this build.
pub const fn current() -> Identity {
    if cfg!(debug_assertions) {
        Identity::Debug
    } else {
        Identity::Release
    }
}

/// True in a sealed (debug) build. The three test hooks (fixture
/// directory, pinned clock, usage seed) ask this.
pub const fn is_debug() -> bool {
    matches!(current(), Identity::Debug)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tests_run_sealed() {
        assert!(is_debug());
        assert_eq!(current(), Identity::Debug);
    }
}
