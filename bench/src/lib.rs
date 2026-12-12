//! The decoders compared, and the frames they decode: the benchmark's (`main.rs`).

pub mod zstd;

/// Every error of the benchmark.
pub type Error = Box<dyn std::error::Error + Send + Sync>;
