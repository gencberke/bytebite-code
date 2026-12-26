//! Serves linked workspace recordings in bounded reads. Seeking reads only the requested piece.
use bytebite_code_contracts::WorkspaceFileContent;
use bytebite_code_engine::Engine;
use tauri::{
    Manager,
    http::{Method, Request, Response, StatusCode, header},
};

const PIECE_BYTES: usize = 1024 * 1024;

pub(crate) fn register(builder: tauri::Builder<tauri::Wry>) -> tauri::Builder<tauri::Wry> {
    builder.register_asynchronous_uri_scheme_protocol(
        "workspace-audio",
        |context, request, responder| {
            let engine = context
                .app_handle()
                .try_state::<Engine>()
                .map(|engine| engine.inner().clone());
            tauri::async_runtime::spawn(async move {
                let method = request.method().as_str().to_owned();
                let range = request
                    .headers()
                    .get(header::RANGE)
                    .and_then(|value| value.to_str().ok())
                    .map(str::to_owned);
                let response = match engine {
                    Some(engine) => {
                        let revision =
                            tauri::Url::parse(&request.uri().to_string())
                                .ok()
                                .and_then(|url| {
                                    url.query_pairs()
                                        .find(|(k, _)| k == "revision")
                                        .map(|(_, v)| v.into_owned())
                                });
                        respond(&request, async |session, path, start, limit| {
                            engine
                                .read_workspace_file_range(session, path, start, limit, revision)
                                .await
                        })
                        .await
                    }
                    None => refuse(StatusCode::SERVICE_UNAVAILABLE),
                };
                let size = response
                    .headers()
                    .get(header::CONTENT_RANGE)
                    .and_then(|value| value.to_str().ok())
                    .and_then(|value| value.rsplit_once('/'))
                    .and_then(|(_, total)| total.parse().ok())
                    .or_else(|| {
                        response
                            .headers()
                            .get(header::CONTENT_LENGTH)
                            .and_then(|value| value.to_str().ok())
                            .and_then(|value| value.parse().ok())
                    });
                crate::acceptance::record_audio_range(
                    &method,
                    range.as_deref(),
                    response.status().as_u16(),
                    response.body().len(),
                    size,
                );
                responder.respond(response);
            });
        },
    )
}

async fn respond(
    request: &Request<Vec<u8>>,
    read: impl AsyncFnOnce(String, String, u64, usize) -> Result<(Vec<u8>, u64), WorkspaceFileContent>,
) -> Response<Vec<u8>> {
    let head = match *request.method() {
        Method::GET => false,
        Method::HEAD => true,
        _ => return refuse(StatusCode::METHOD_NOT_ALLOWED),
    };
    let Some((session, path, kind)) = target(&request.uri().to_string()) else {
        return refuse(StatusCode::NOT_FOUND);
    };
    let range = request.headers().get(header::RANGE);
    let (start, limit) = if head {
        (0, 0)
    } else if let Some(range) = range {
        let Some(piece) = range.to_str().ok().and_then(piece) else {
            return refuse(StatusCode::RANGE_NOT_SATISFIABLE);
        };
        piece
    } else {
        (0, PIECE_BYTES)
    };
    let (bytes, size) = match read(session, path, start, limit).await {
        Ok(result) => result,
        Err(WorkspaceFileContent::TimedOut) => return refuse(StatusCode::SERVICE_UNAVAILABLE),
        Err(_) => return refuse(StatusCode::NOT_FOUND),
    };
    // A 200 promises the entire recording, even when the client didn't probe with Range.
    let length = bytes.len() as u64;
    if !head
        && (bytes.is_empty() || (range.is_none() && (size > PIECE_BYTES as u64 || length != size)))
    {
        let mut response = refuse(StatusCode::RANGE_NOT_SATISFIABLE);
        response.headers_mut().insert(
            header::CONTENT_RANGE,
            format!("bytes */{size}").parse().unwrap(),
        );
        return response;
    }
    let mut response = Response::builder()
        .header(header::CONTENT_TYPE, kind)
        .header(header::X_CONTENT_TYPE_OPTIONS, "nosniff")
        .header(header::CACHE_CONTROL, "no-store")
        .header(header::ACCEPT_RANGES, "bytes")
        .header(header::CONTENT_LENGTH, if head { size } else { length });
    if !head && range.is_some() {
        response = response.status(StatusCode::PARTIAL_CONTENT).header(
            header::CONTENT_RANGE,
            format!("bytes {start}-{}/{size}", start + length - 1),
        );
    }
    response
        .body(if head { Vec::new() } else { bytes })
        .expect("valid response headers")
}

fn refuse(status: StatusCode) -> Response<Vec<u8>> {
    Response::builder()
        .status(status)
        .header(header::CACHE_CONTROL, "no-store")
        .header(header::ACCEPT_RANGES, "bytes")
        .body(Vec::new())
        .expect("valid response headers")
}

/// The Session, workspace path and type an address names, for the kinds the player accepts.
fn target(address: &str) -> Option<(String, String, &'static str)> {
    let url = tauri::Url::parse(address).ok()?;
    let value = |name| {
        url.query_pairs()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.into_owned())
    };
    let path = value("path")?;
    let extension = std::path::Path::new(&path).extension()?.to_str()?;
    let kind = match extension.to_ascii_lowercase().as_str() {
        "mp3" => "audio/mpeg",
        "wav" => "audio/wav",
        "m4a" => "audio/mp4",
        "ogg" | "opus" => "audio/ogg",
        "flac" => "audio/flac",
        "aac" => "audio/aac",
        "mp4" | "m4v" => "video/mp4",
        "webm" => "video/webm",
        "mov" => "video/quicktime",
        "ogv" => "video/ogg",
        _ => return None,
    };
    Some((value("session")?, path, kind))
}

/// The first byte and the most bytes to send for one `Range` header.
fn piece(range: &str) -> Option<(u64, usize)> {
    let (start, end) = range.strip_prefix("bytes=")?.split_once('-')?;
    let start = start.parse().ok()?;
    if end.is_empty() {
        return Some((start, PIECE_BYTES));
    }
    let last = end.parse::<u64>().ok()?.checked_sub(start)?;
    Some((start, last.min(PIECE_BYTES as u64 - 1) as usize + 1))
}

#[cfg(test)]
mod tests {
    use super::*;

    async fn fetch(method: Method, range: Option<&str>, size: usize) -> Response<Vec<u8>> {
        let mut request = Request::builder()
            .method(method.clone())
            .uri("workspace-audio://localhost/?session=s1&path=a.wav");
        if let Some(range) = range {
            request = request.header(header::RANGE, range);
        }
        let response = respond(
            &request.body(vec![]).unwrap(),
            async |_, _, start, limit| {
                assert_ne!(method, Method::POST);
                if method == Method::HEAD {
                    assert_eq!((start, limit), (0, 0));
                }
                if range.is_none() && method == Method::GET {
                    assert_eq!((start, limit), (0, PIECE_BYTES));
                }
                assert_ne!(range, Some("bad"));
                let length = size.saturating_sub(start as usize).min(limit);
                Ok((vec![7; length], size as u64))
            },
        )
        .await;
        assert_eq!(response.headers()[header::CACHE_CONTROL], "no-store");
        assert_eq!(response.headers()[header::ACCEPT_RANGES], "bytes");
        response
    }

    #[tokio::test]
    async fn metadata_and_complete_reads_never_send_a_truncated_success() {
        let large = PIECE_BYTES + 1;
        let head = fetch(Method::HEAD, Some("bytes=0-1"), large).await;
        assert_eq!(head.status(), StatusCode::OK);
        assert!(head.body().is_empty());
        assert_eq!(head.headers()[header::CONTENT_LENGTH], large.to_string());
        assert_eq!(head.headers()[header::CONTENT_TYPE], "audio/wav");
        assert_eq!(head.headers()[header::X_CONTENT_TYPE_OPTIONS], "nosniff");
        let full = fetch(Method::GET, None, PIECE_BYTES).await;
        assert_eq!(full.status(), StatusCode::OK);
        assert_eq!(full.body().len(), PIECE_BYTES);
        assert_eq!(
            full.headers()[header::CONTENT_LENGTH],
            PIECE_BYTES.to_string()
        );
        for size in [0, large] {
            let response = fetch(Method::GET, None, size).await;
            assert_eq!(response.status(), StatusCode::RANGE_NOT_SATISFIABLE);
            assert_eq!(
                response.headers()[header::CONTENT_RANGE],
                format!("bytes */{size}")
            );
            assert!(response.body().is_empty());
        }
    }

    #[tokio::test]
    async fn ranges_and_refusals_are_uncached() {
        let part = fetch(Method::GET, Some("bytes=2-4"), 10).await;
        assert_eq!(part.status(), StatusCode::PARTIAL_CONTENT);
        assert_eq!(part.headers()[header::CONTENT_RANGE], "bytes 2-4/10");
        assert_eq!(part.body(), &[7, 7, 7]);
        let beyond = fetch(Method::GET, Some("bytes=10-"), 10).await;
        assert_eq!(beyond.status(), StatusCode::RANGE_NOT_SATISFIABLE);
        assert_eq!(beyond.headers()[header::CONTENT_RANGE], "bytes */10");
        assert_eq!(
            fetch(Method::GET, Some("bad"), 10).await.status(),
            StatusCode::RANGE_NOT_SATISFIABLE
        );
        assert_eq!(
            fetch(Method::POST, None, 10).await.status(),
            StatusCode::METHOD_NOT_ALLOWED
        );
        for method in [Method::HEAD, Method::GET] {
            for (error, status) in [
                (WorkspaceFileContent::Missing, StatusCode::NOT_FOUND),
                (
                    WorkspaceFileContent::TimedOut,
                    StatusCode::SERVICE_UNAVAILABLE,
                ),
            ] {
                let request = Request::builder()
                    .method(method.clone())
                    .uri("workspace-audio://localhost/?session=s1&path=a.wav")
                    .body(vec![])
                    .unwrap();
                let response = respond(&request, async |_, _, _, _| Err(error)).await;
                assert_eq!(response.status(), status);
                assert_eq!(response.headers()[header::CACHE_CONTROL], "no-store");
            }
        }
    }

    #[test]
    fn a_range_never_asks_for_more_than_one_piece() {
        assert_eq!(piece("bytes=0-"), Some((0, PIECE_BYTES)));
        assert_eq!(piece("bytes=0-1"), Some((0, 2)));
        assert_eq!(piece("bytes=7-7"), Some((7, 1)));
        assert_eq!(
            piece("bytes=5-18446744073709551615"),
            Some((5, PIECE_BYTES))
        );
        for refused in ["bytes=9-3", "bytes=-5", "bytes=0-1,4-5", "items=0-1", ""] {
            assert_eq!(piece(refused), None, "{refused}");
        }
    }

    #[test]
    fn an_address_names_only_supported_media() {
        assert_eq!(
            target("workspace-audio://localhost/?session=s1&path=film.MP4&revision=1"),
            Some(("s1".into(), "film.MP4".into(), "video/mp4"))
        );
        assert_eq!(
            target("workspace-audio://localhost/?session=s1&path=out%2F%C3%A7+a%26b.MP3"),
            Some(("s1".into(), "out/ç a&b.MP3".into(), "audio/mpeg"))
        );
        for refused in ["?session=s1&path=.env", "?path=a.mp3", ""] {
            let address = format!("workspace-audio://localhost/{refused}");
            assert_eq!(target(&address), None, "{address}");
        }
    }
}
