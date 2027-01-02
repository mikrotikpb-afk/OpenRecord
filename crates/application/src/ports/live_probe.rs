//! What the checks before a stream ask of the system (ADR-0475).

use std::path::Path;
use std::time::Duration;

/// Looks at files and servers. Both calls block: call them from a background
/// thread.
pub trait LiveProbe: Send + Sync {
    /// Whether `file` is a file that is there.
    fn is_file(&self, file: &Path) -> bool;

    /// Whether `host` takes a connection on `port` within `wait`. Nothing is
    /// sent. An adapter never logs the host.
    fn answers(&self, host: &str, port: u16, wait: Duration) -> bool;
}
