use crate::support::string_enum;

string_enum! {
    /// How a request finds its tenant (`TENANCY_IDENTIFICATION`).
    ///
    /// The domain-based strategies, request data and origin run as *global* middleware, before
    /// the session starts, so sessions, authentication and everything after them already run
    /// inside the tenant. Path identification needs the matched route, so it runs as route
    /// middleware inside [`routes::tenant`](crate::routes::tenant).
    ///
    /// Each strategy has one [`Resolver`](crate::identification::Resolver), kept in the
    /// [`ResolverRegistry`](crate::identification::ResolverRegistry).
    #[non_exhaustive]
    #[derive(Default)]
    pub enum IdentificationStrategy("identification strategy") {
        /// A full hostname registered in the `domains` table, such as `acme.com`.
        Domain = "domain",
        /// The first label of a subdomain of a central domain, such as `acme` in
        /// `acme.example.com`.
        Subdomain = "subdomain",
        /// A subdomain of a central domain, or else a registered full hostname. The default.
        #[default]
        DomainOrSubdomain = "domain_or_subdomain",
        /// The `{tenant}` route parameter of a [`routes::tenant`](crate::routes::tenant) group.
        Path = "path",
        /// The `X-Tenant` header (`TENANCY_HEADER`), then the `?tenant=` query parameter.
        RequestData = "request_data" | "header",
        /// The host of the request's `Origin` header, matched like `Domain`. For SPAs calling
        /// an API.
        Origin = "origin",
    }
}

impl IdentificationStrategy {
    /// Whether the strategy runs as global middleware rather than route middleware.
    #[must_use]
    pub const fn is_global(self) -> bool {
        !matches!(self, Self::Path)
    }

    /// Whether the strategy reads the request's host, so central and tenant routes can be told
    /// apart by domain.
    #[must_use]
    pub const fn uses_host(self) -> bool {
        matches!(
            self,
            Self::Domain | Self::Subdomain | Self::DomainOrSubdomain
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strategies_parse_and_print() {
        assert_eq!("path".parse(), Ok(IdentificationStrategy::Path));
        assert_eq!(
            "Domain-Or-Subdomain".parse(),
            Ok(IdentificationStrategy::DomainOrSubdomain)
        );
        assert_eq!("header".parse(), Ok(IdentificationStrategy::RequestData));
        assert_eq!(
            IdentificationStrategy::RequestData.to_string(),
            "request_data"
        );
        let error = "nope".parse::<IdentificationStrategy>().unwrap_err();
        assert!(error.to_string().contains("domain, subdomain"));
        for strategy in IdentificationStrategy::ALL {
            assert_eq!(strategy.as_str().parse(), Ok(*strategy));
        }
    }

    #[test]
    fn strategies_round_trip_through_json() {
        let json = serde_json::to_string(&IdentificationStrategy::Origin).unwrap();
        assert_eq!(json, "\"origin\"");
        assert_eq!(
            serde_json::from_str::<IdentificationStrategy>(&json).unwrap(),
            IdentificationStrategy::Origin
        );
    }
}
