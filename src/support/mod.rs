//! Small helpers shared by several concerns. Nothing here is public API.

mod host;
mod string_enum;
mod ttl_cache;

pub(crate) use host::strip_port;
pub(crate) use string_enum::string_enum;
pub(crate) use ttl_cache::TtlCache;
