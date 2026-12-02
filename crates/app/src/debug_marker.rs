//! The debug-build marker (docs/0088 D8).
//!
//! Every debug build carries the string `my-dashboard-debug-build`, in a
//! static that exists only when `debug_assertions` is on. A release build
//! and a debug build with assertions switched off lack it, and so does the
//! Nix wrapper script around the installed app.
//! `dashboard-debug session start --binary` reads the file for the string
//! before launching it and refuses one that lacks it.
//!
//! The linker drops an unreferenced static (`#[used(linker)]` is unstable
//! on the pinned toolchain), so [`log_line`] reads it, and the app calls
//! that at startup.

/// The marker as stored in the binary.
#[cfg(debug_assertions)]
static MARKER: [u8; 24] = *b"my-dashboard-debug-build";

/// Text for the startup log line that says this is a debug build. It reads
/// the marker, which is what keeps the marker in the binary. `None` in a
/// build without debug assertions.
pub(crate) fn log_line() -> Option<String> {
    #[cfg(debug_assertions)]
    {
        let marker = std::hint::black_box(&MARKER);
        Some(format!(
            "debug build ({}): sealed from the installed app",
            String::from_utf8_lossy(marker)
        ))
    }
    #[cfg(not(debug_assertions))]
    {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The marker, built at run time from its reverse, so this file holds
    /// no whole copy of it: a whole literal in a test would sit in the test
    /// binary whether or not `MARKER` survives the linker.
    fn needle() -> Vec<u8> {
        let mut bytes = b"dliub-gubed-draobhsad-ym".to_vec();
        bytes.reverse();
        bytes
    }

    #[test]
    fn log_line_names_the_marker() {
        let line = log_line().unwrap();
        let needle = String::from_utf8(needle()).unwrap();
        assert!(line.contains(&needle));
    }

    #[test]
    fn test_binary_carries_the_marker() {
        // `log_line` is the only reader of `MARKER`; the test binary holds
        // the string only if that read keeps it.
        let _ = log_line();
        let exe = std::fs::read(std::env::current_exe().unwrap()).unwrap();
        let needle = needle();
        assert!(exe.windows(needle.len()).any(|w| w == needle));
    }
}
