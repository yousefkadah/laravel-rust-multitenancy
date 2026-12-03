//! Universal routes: routes that work both in the central application and in tenants.

use laravel::routing::Router;

/// Routes that work both in the central application and in tenants, such as a health page or
/// shared marketing pages. Inside them, [`tenancy::current()`](crate::current) tells which one
/// is serving the request.
pub fn universal(route: &mut Router, routes: impl FnOnce(&mut Router)) {
    route.prefix("").group(routes);
}
