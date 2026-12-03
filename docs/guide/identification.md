# Identification

`TENANCY_IDENTIFICATION` chooses how a request finds its tenant. Each value is a variant of
`tenancy::IdentificationStrategy` (`manual` is none at all), and each strategy has its own
resolver in `src/identification/`:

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
- A request that names an unknown tenant gets a `404` (`TenancyError::TenantCouldNotBeIdentified`).
- Tenants in the pending pool are never identified.

An unknown value stops the application at startup with the valid ones listed.

## Resolver cache

`TENANCY_RESOLVER_CACHE_TTL=60` wraps every resolver in a `CachedResolver` that remembers
identifier → tenant lookups (a host, a header value, a path segment) in memory for 60 seconds.
Creating, updating or deleting tenants and domains clears it in that process. `0`, the default,
turns it off.

## When no tenant is found

The default answers `404` with the error. Register a handler to answer anything else, such as a
redirect to the sign-up page:

```rust
use laravel::http::{IntoResponse, Redirect, Request};
use tenancy::TenancyError;

TenancyServiceProvider::new().on_tenant_not_found(
    |_error: TenancyError, _request: Request| async {
        Ok(Redirect::to("https://example.com/?unknown-workspace").into_response())
    },
)
```

A type that implements `tenancy::identification::TenantNotFoundHandler` works too.

## Your own resolver

Replace the resolver of any strategy with one that implements
`tenancy::identification::Resolver`, such as one that finds tenants by API key:

```rust
TenancyServiceProvider::new().resolver(IdentificationStrategy::RequestData, ApiKeyResolver)
```

See [Architecture & extending](./architecture#a-resolver) for the full example.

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
