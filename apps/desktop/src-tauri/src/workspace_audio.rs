//! Serves a linked workspace recording to the reply's player in short pieces, so neither the
//! host nor the webview holds a whole file and seeking reads only the part it needs.
use bytebite_code_contracts::WorkspaceFileContent;
use bytebite_code_engine::Engine;
use tauri::{
    Manager,
    http::{Request, Response, StatusCode, header},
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
                responder.respond(match engine {
                    Some(engine) => respond(&engine, &request).await,
                    None => refuse(StatusCode::SERVICE_UNAVAILABLE),
                });
            });
        },
    )
}

async fn respond(engine: &Engine, request: &Request<Vec<u8>>) -> Response<Vec<u8>> {
    let Some((session, path, kind)) = target(&request.uri().to_string()) else {
        return refuse(StatusCode::NOT_FOUND);
    };
    let range = request
        .headers()
        .get(header::RANGE)
        .and_then(|range| range.to_str().ok());
    // Media elements always ask for a range. Anything else would need the whole file at once.
    let Some((start, limit)) = range.and_then(piece) else {
        return refuse(StatusCode::RANGE_NOT_SATISFIABLE);
    };
    match engine
        .read_workspace_file_range(session, path, start, limit)
        .await
    {
        Ok((bytes, size)) if bytes.is_empty() => Response::builder()
            .status(StatusCode::RANGE_NOT_SATISFIABLE)
            .header(header::CONTENT_RANGE, format!("bytes */{size}"))
            .body(bytes)
            .expect("valid response headers"),
        Ok((bytes, size)) => Response::builder()
            .status(StatusCode::PARTIAL_CONTENT)
            .header(header::CONTENT_TYPE, kind)
            .header(header::X_CONTENT_TYPE_OPTIONS, "nosniff")
            .header(header::CACHE_CONTROL, "no-store")
            .header(header::ACCEPT_RANGES, "bytes")
            .header(header::CONTENT_LENGTH, bytes.len())
            .header(
                header::CONTENT_RANGE,
                format!("bytes {start}-{}/{size}", start + bytes.len() as u64 - 1),
            )
            .body(bytes)
            .expect("valid response headers"),
        Err(WorkspaceFileContent::TimedOut) => refuse(StatusCode::SERVICE_UNAVAILABLE),
        Err(_) => refuse(StatusCode::NOT_FOUND),
    }
}

fn refuse(status: StatusCode) -> Response<Vec<u8>> {
    Response::builder()
        .status(status)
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
    use super::{PIECE_BYTES, piece, target};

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
    fn an_address_names_only_audio() {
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
