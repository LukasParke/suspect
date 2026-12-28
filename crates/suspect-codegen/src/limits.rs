//! How much a generated client reads, and how much work it does for that.
//!
//! The size of a body is the limit that callers know and can change. Every
//! other limit guards against work that doesn't grow with the body, such as a
//! schema that branches without end, so a body within its limit never meets
//! one.

/// The largest request or response body, unless the caller chooses otherwise.
pub(crate) const BODY_BYTES: usize = 32 * 1024 * 1024;
/// The largest item of a stream.
pub(crate) const STREAM_ITEM_BYTES: usize = 1024 * 1024;
/// The steps of parsing, validating or converting one body. A schema with
/// several layers of `allOf` and `anyOf` takes about three steps per byte.
pub(crate) const WORK: usize = suspect_schema::DEFAULT_WORK;

const _: () = assert!(WORK >= 4 * BODY_BYTES);
