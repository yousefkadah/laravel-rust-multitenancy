//! Reading identifiers out of a request.

use laravel::http::Request;

/// The tenant ID a request names in the header, or else the query parameter.
pub(crate) fn header_or_query(request: &Request, header: &str, parameter: &str) -> Option<String> {
    if let Some(id) = request
        .header(header)
        .map(str::trim)
        .filter(|id| !id.is_empty())
    {
        return Some(id.to_owned());
    }
    query_value(request, parameter)
}

/// A query-string parameter, decoded. Empty values count as missing.
pub(crate) fn query_value(request: &Request, name: &str) -> Option<String> {
    let query = request.uri().query()?;
    url::form_urlencoded::parse(query.as_bytes())
        .find(|(key, _)| key == name)
        .map(|(_, value)| value.into_owned())
        .filter(|value| !value.is_empty())
}

/// A cookie's raw value.
pub(crate) fn cookie(request: &Request, name: &str) -> Option<String> {
    request.header("cookie")?.split(';').find_map(|pair| {
        let (key, value) = pair.trim().split_once('=')?;
        (key == name).then(|| value.to_owned())
    })
}

/// The host of the request's `Origin` header.
pub(crate) fn origin_host(request: &Request) -> Option<String> {
    request
        .header("origin")
        .and_then(|origin| url::Url::parse(origin).ok())
        .and_then(|origin| origin.host_str().map(str::to_owned))
}
