//! Built-in analyzers that ship with the framework.
//!
//! M7-T01 provides the byte-oriented `file_checksum` analyzer so the engine,
//! report store and HTML renderer are exercised end to end before the
//! media-specific analyzers land (M7-T03 onwards).

mod checksum;

pub use checksum::FileChecksum;
