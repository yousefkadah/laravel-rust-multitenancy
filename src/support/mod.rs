//! Small helpers shared by several concerns. Nothing here is public API.

mod host;
mod ttl_cache;

pub(crate) use host::strip_port;
pub(crate) use ttl_cache::TtlCache;
