# Identification

`TENANCY_IDENTIFICATION` chooses how a request finds its tenant:

| Mode | Reads | Runs as |
| --- | --- | --- |
| `domain_or_subdomain` (default) | a subdomain of a central domain, else the full host | global middleware |
| `domain` | the full host, matched against `domains` | global middleware |
| `subdomain` | the label in `<label>.<central domain>` | global middleware |
| `request_data` | the `X-Tenant` header (`TENANCY_HEADER`), then `?tenant=` (`TENANCY_QUERY_PARAMETER`) | global middleware |
| `origin` | the host of the `Origin` header | global middleware |
| `path` | the `{tenant}` route parameter (`TENANCY_PATH_PARAMETER`) | route middleware |
| `manual` | nothing automatically | — |

Global identification runs **before** the session starts, so the session, authentication and every
handler already run inside the tenant. This is the "early identification" of stancl/tenancy, and
it's the default.

- A request on a host listed in `TENANCY_CENTRAL_DOMAINS` is central.
- A request that names an unknown tenant gets a `404` (`TenancyError::CouldNotIdentify`).
- Tenants in the pending pool are never identified.

## Resolver cache

`TENANCY_RESOLVER_CACHE_TTL=60` remembers host → tenant lookups in memory for 60 seconds. Creating,
updating or deleting tenants and domains clears it in that process.

## Middleware

| Middleware | |
| --- | --- |
| `InitializeTenancyByDomain`, `…BySubdomain`, `…ByDomainOrSubdomain`, `…ByPath`, `…ByRequestData`, `…ByOriginHeader` | identify on specific routes (`manual` mode) |
| `PreventAccessFromCentralDomains` (`RequireTenant`) | `404` unless a tenant is active |
| `CentralDomainsOnly` | `404` for tenant requests and non-central hosts |
| `PreventAccessFromUnwantedDomains` | `404` on hosts that are neither central nor a tenant's |
| `ScopeSessions` | pins sessions to their tenant (registered in `web` for you) |

```rust
use tenancy::identification::InitializeTenancyByRequestData;

route.prefix("/api").middleware(InitializeTenancyByRequestData).group(|route| {
    route.get("/me", api::me);
});
```
