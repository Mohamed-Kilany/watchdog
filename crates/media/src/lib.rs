//! Media store: SQLite index, sync transfers, integrity verification, retention. See TASK.md M5.
//!
//! M7-T02 adds [`tools`]: discovery, checksum verification and extraction of the
//! bundled ffmpeg/ffprobe pair used by the analyzers.

#![warn(missing_docs)]

pub mod tools;

// The SQLite media store lands in the milestone that owns this crate (see docs/PROGRESS.md).
