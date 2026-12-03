/// `host` without a `:port`, keeping bracketed IPv6 addresses whole.
pub(crate) fn strip_port(host: &str) -> &str {
    if host.starts_with('[') {
        return host
            .split_once(']')
            .map_or(host, |(ip, _)| &host[..=ip.len()]);
    }
    host.split(':').next().unwrap_or(host)
}

#[cfg(test)]
mod tests {
    use super::strip_port;

    #[test]
    fn ports_are_stripped() {
        assert_eq!(strip_port("acme.com:8080"), "acme.com");
        assert_eq!(strip_port("acme.com"), "acme.com");
        assert_eq!(strip_port("[::1]:8080"), "[::1]");
    }
}
