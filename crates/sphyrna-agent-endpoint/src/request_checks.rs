//! What a request must look like before its credential is even read: the
//! loopback `Host`, no browser `Origin`, `POST` to `/mcp`, a bounded body.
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
    if headers
        .get(header::HOST)
        .and_then(|host| host.to_str().ok())
        != Some(&expected_host)
    {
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
    let declared = headers
        .get(header::CONTENT_LENGTH)
        .and_then(|length| length.to_str().ok()?.parse::<u64>().ok());
    if declared.is_some_and(|length| length > MAX_BODY_BYTES as u64) {
        return Some(status(StatusCode::PAYLOAD_TOO_LARGE));
    }
    None
}

/// The bearer credential, or `None` for anything else.
pub(crate) fn bearer(headers: &HeaderMap) -> Option<&str> {
    let value = headers.get(header::AUTHORIZATION)?.to_str().ok()?;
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
