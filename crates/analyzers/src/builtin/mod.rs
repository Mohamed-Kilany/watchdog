//! Built-in analyzers that ship with the framework.
//!
//! M7-T01 provides the byte-oriented `file_checksum` analyzer so the engine,
//! report store and HTML renderer are exercised end to end before the
//! media-specific analyzers land (M7-T03 onwards).
//!
//! M7-T03 adds `stream_info`: container and stream metadata through the
//! bundled ffprobe.

mod checksum;
mod stream_info;

pub use checksum::FileChecksum;
pub use stream_info::StreamInfo;
