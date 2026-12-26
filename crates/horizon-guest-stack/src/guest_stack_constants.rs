/// At the reporter's measured ceiling of about 1.8 KB per frame, 128 MiB
/// covers about 70k plain frames, including Java's deepest reported 59k case.
#[cfg(not(target_vendor = "ps5"))]
pub const GUEST_STACK_BYTES: usize = 128 * 1024 * 1024;
/// A PlayStation 5 title's thread stacks share about 400 MiB, all of it committed (docs/ps5.md).
#[cfg(target_vendor = "ps5")]
pub const GUEST_STACK_BYTES: usize = 16 * 1024 * 1024;
/// Room for Rust host frames below the guest and synchronous host imports above it.
pub const HOST_HEADROOM: usize = 8 * 1024 * 1024;
