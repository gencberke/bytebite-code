//! What a request must look like before its credential is even read: one
//! loopback `Host`, no browser `Origin`, `POST` to `/mcp`. The body is read
//! only after the credential is admitted, and its size is bounded there.
use bytes::Bytes;
use http_body_util::Full;
use hyper::header::{self, HeaderMap, HeaderValue};
use hyper::{Method, Response, StatusCode};

pub(crate) const PATH: &str = "/mcp";
/// The largest request body accepted.
pub(crate) const MAX_BODY_BYTES: usize = 1024 * 1024;

pub(crate) type Reply = Response<Full<Bytes>>;

/// A refusal decided from the method, path and headers alone.
pub(crate) fn refusal(
    method: &Method,
    path: &str,
    headers: &HeaderMap,
    port: u16,
) -> Option<Reply> {
    let expected_host = format!("127.0.0.1:{port}");
    let mut hosts = headers.get_all(header::HOST).iter();
    let host = hosts.next().and_then(|host| host.to_str().ok());
    if host != Some(&expected_host) || hosts.next().is_some() {
        return Some(status(StatusCode::FORBIDDEN));
    }
    if headers.contains_key(header::ORIGIN) {
        return Some(status(StatusCode::FORBIDDEN));
    }
    if path != PATH {
        return Some(status(StatusCode::NOT_FOUND));
    }
    if method != Method::POST {
        let mut reply = status(StatusCode::METHOD_NOT_ALLOWED);
        reply
            .headers_mut()
            .insert(header::ALLOW, HeaderValue::from_static("POST"));
        return Some(reply);
    }
    None
}

/// The body length a request declares, if it declares one.
pub(crate) fn declared_length(headers: &HeaderMap) -> Option<u64> {
    headers
        .get(header::CONTENT_LENGTH)?
        .to_str()
        .ok()?
        .parse()
        .ok()
}

/// The bearer credential from the one `Authorization` header, or `None` for
/// anything else.
pub(crate) fn bearer(headers: &HeaderMap) -> Option<&str> {
    let mut values = headers.get_all(header::AUTHORIZATION).iter();
    let value = values.next()?.to_str().ok()?;
    if values.next().is_some() {
        return None;
    }
    let (scheme, token) = value.split_once(' ')?;
    let token = token.trim();
    (scheme.eq_ignore_ascii_case("bearer") && !token.is_empty()).then_some(token)
}

/// `401` with no hint about why the credential failed.
pub(crate) fn unauthorized() -> Reply {
    let mut reply = json_reply(
        StatusCode::UNAUTHORIZED,
        br#"{"error":"invalid_credential"}"#.as_slice().into(),
    );
    reply.headers_mut().insert(
        header::WWW_AUTHENTICATE,
        HeaderValue::from_static(r#"Bearer error="invalid_token""#),
    );
    reply
}

pub(crate) fn status(code: StatusCode) -> Reply {
    let mut reply = Response::new(Full::new(Bytes::new()));
    *reply.status_mut() = code;
    reply
        .headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    reply
}

/// A refusal that also ends the connection, so a client that is refused
/// cannot keep holding one of the endpoint's connection slots.
pub(crate) fn closing(mut reply: Reply) -> Reply {
    reply
        .headers_mut()
        .insert(header::CONNECTION, HeaderValue::from_static("close"));
    reply
}

pub(crate) fn json_reply(code: StatusCode, body: Bytes) -> Reply {
    let mut reply = Response::new(Full::new(body));
    *reply.status_mut() = code;
    let headers = reply.headers_mut();
    headers.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("application/json"),
    );
    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    reply
}
