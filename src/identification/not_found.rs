//! What a request that names an unknown tenant gets.

use std::future::Future;

use futures_util::future::BoxFuture;
use laravel::http::{Request, Response};

use crate::error::TenancyError;

/// Answers a request whose host, path, header or origin names no tenant
/// ([`TenancyError::TenantCouldNotBeIdentified`]). The default answers `404`.
///
/// Register one with
/// [`TenancyServiceProvider::on_tenant_not_found`](crate::TenancyServiceProvider::on_tenant_not_found);
/// a closure works too:
///
/// ```no_run
/// use laravel::http::{IntoResponse, Redirect, Request};
/// use tenancy::TenancyError;
///
/// tenancy::TenancyServiceProvider::new().on_tenant_not_found(
///     |_error: TenancyError, _request: Request| async {
///         Ok(Redirect::to("https://example.com/?unknown-workspace").into_response())
///     },
/// );
/// ```
pub trait TenantNotFoundHandler: Send + Sync + 'static {
    /// The response for `request`.
    ///
    /// # Errors
    ///
    /// An error is rendered like any other, by its status.
    fn handle(
        &self,
        error: TenancyError,
        request: Request,
    ) -> BoxFuture<'static, laravel::Result<Response>>;
}

/// The default: the error itself, rendered as a `404`.
#[derive(Debug, Clone, Copy, Default)]
pub struct NotFound;

impl TenantNotFoundHandler for NotFound {
    fn handle(
        &self,
        error: TenancyError,
        _request: Request,
    ) -> BoxFuture<'static, laravel::Result<Response>> {
        Box::pin(async move { Err(error.into()) })
    }
}

impl<F, Fut> TenantNotFoundHandler for F
where
    F: Fn(TenancyError, Request) -> Fut + Send + Sync + 'static,
    Fut: Future<Output = laravel::Result<Response>> + Send + 'static,
{
    fn handle(
        &self,
        error: TenancyError,
        request: Request,
    ) -> BoxFuture<'static, laravel::Result<Response>> {
        Box::pin(self(error, request))
    }
}
