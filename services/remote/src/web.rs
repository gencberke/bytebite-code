use super::*;
use axum::{
    Json, Router,
    extract::{DefaultBodyLimit, Request, State, rejection::JsonRejection},
    http::{HeaderMap, HeaderValue, StatusCode, header},
    middleware::{self, Next},
    response::{IntoResponse, Response},
    routing::{get, post},
};
use clap::Parser;
use std::{net::SocketAddr, path::PathBuf, time::Duration};
use tokio::sync::Semaphore;
use tower_http::services::ServeDir;
use url::{Host, Url};

#[derive(Parser)]
pub struct Options {
    #[arg(long)]
    pub origin: String,
    #[arg(long, default_value = "127.0.0.1:8080")]
    pub listen: SocketAddr,
    #[arg(long, conflicts_with = "listen")]
    pub socket: Option<PathBuf>,
    /// Also accept encrypted relay streams on a private same-machine route.
    #[arg(long, requires = "socket")]
    pub local_relay: bool,
    #[arg(long)]
    pub data_dir: PathBuf,
    #[arg(long)]
    pub web_root: PathBuf,
    #[arg(long)]
    pub allow_loopback_http: bool,
    #[arg(long)]
    pub push_contact: Option<String>,
    #[arg(long, requires = "google_secret_file")]
    pub google_client_id: Option<String>,
    #[arg(long, requires = "google_client_id")]
    pub google_secret_file: Option<PathBuf>,
}

#[derive(Clone)]
struct App {
    directory: Directory,
    policy: HeaderValue,
    passwords: Arc<PasswordQueue>,
    requests: Arc<Semaphore>,
    rooms: Arc<relay::Rooms>,
    unix: bool,
}

// Two Argon2 buffers fit the gateway's memory budget. Absorb a small sign-in
// burst without parking blocking threads or consuming all HTTP request slots.
struct PasswordQueue {
    workers: Arc<Semaphore>,
    waiting: Semaphore,
}

impl PasswordQueue {
    fn new() -> Self {
        Self {
            workers: Arc::new(Semaphore::new(2)),
            waiting: Semaphore::new(16),
        }
    }

    async fn admit(&self) -> Option<tokio::sync::OwnedSemaphorePermit> {
        let _slot = self.waiting.try_acquire().ok()?;
        tokio::time::timeout(Duration::from_secs(3), self.workers.clone().acquire_owned())
            .await
            .ok()?
            .ok()
    }
}

fn origin(input: &str, local: bool) -> anyhow::Result<String> {
    let url = Url::parse(input)?;
    let loopback = match url.host() {
        Some(Host::Domain("localhost")) => true,
        Some(Host::Ipv4(ip)) => ip.is_loopback(),
        Some(Host::Ipv6(ip)) => ip.is_loopback(),
        _ => false,
    };
    anyhow::ensure!(
        url.scheme() == "https" || local && url.scheme() == "http" && loopback,
        "HTTPS required except explicit loopback development"
    );
    let canonical = url.origin().ascii_serialization();
    anyhow::ensure!(
        input == canonical || input == format!("{canonical}/"),
        "expected a canonical origin without credentials, path or query"
    );
    Ok(canonical)
}

pub(super) fn valid_headers(headers: &HeaderMap, origin: &str) -> bool {
    let Some((_, authority)) = origin.split_once("://") else {
        return false;
    };
    let mut hosts = headers.get_all(header::HOST).iter();
    hosts.next().is_some_and(|h| h == authority)
        && hosts.next().is_none()
        && headers.get_all(header::ORIGIN).iter().count() <= 1
        && headers.get_all(header::ORIGIN).iter().all(|h| h == origin)
}

// Tailscale's Unix proxy replaces Host with localhost. Only our private
// socket accepts the proxy's single HTTPS authority. Restore the canonical
// Host before both the HTTP checks and the Iroh handshake.
fn ingress_headers(headers: &mut HeaderMap, origin: &str, unix: bool) -> bool {
    if unix
        && headers
            .get(header::HOST)
            .is_some_and(|host| host == "localhost")
    {
        if headers.get_all(header::HOST).iter().count() != 1
            || headers.get_all("x-forwarded-host").iter().count() != 1
            || headers.get_all("x-forwarded-proto").iter().count() != 1
            || !headers
                .get("x-forwarded-proto")
                .is_some_and(|scheme| scheme == "https")
        {
            return false;
        }
        let Some(host) = headers.remove("x-forwarded-host") else {
            return false;
        };
        headers.insert(header::HOST, host);
    }
    valid_headers(headers, origin)
}

async fn guard(State(app): State<App>, mut request: Request, next: Next) -> Response {
    let Ok(_permit) = app.requests.try_acquire() else {
        return StatusCode::TOO_MANY_REQUESTS.into_response();
    };
    let callback =
        request.uri().path() == google::CALLBACK && request.method() == axum::http::Method::GET;
    if !ingress_headers(request.headers_mut(), &app.directory.origin, app.unix)
        || request.uri().authority().is_some()
        || (!callback && request.uri().query().is_some())
    {
        return StatusCode::FORBIDDEN.into_response();
    }
    let path = request.uri().path();
    // Vite names production chunks by content. Cache only those assets.
    // The HTML entry, service worker and every account response stay private.
    let versioned = versioned_asset(path);
    let allowed = if let Some(route) = path.strip_prefix("/r/") {
        route.split_once('/').is_some_and(|(account, action)| {
            relay::valid_account(account) && matches!(action, "relay" | "ping" | "generate_204")
        })
    } else {
        matches!(
            path,
            "/api/v1" | "/api/v2" | google::CALLBACK | "/generate_204"
        ) || asset(path)
    };
    if !allowed {
        return StatusCode::NOT_FOUND.into_response();
    }
    let Ok(mut response) = tokio::time::timeout(Duration::from_secs(12), next.run(request)).await
    else {
        return StatusCode::REQUEST_TIMEOUT.into_response();
    };
    if response.status().is_redirection() && response.status() != StatusCode::NOT_MODIFIED {
        return StatusCode::NOT_FOUND.into_response();
    }
    let h = response.headers_mut();
    h.insert(
        header::CONTENT_SECURITY_POLICY,
        if callback {
            HeaderValue::from_static(
                "default-src 'none'; base-uri 'none'; frame-ancestors 'none'; form-action 'none'",
            )
        } else {
            app.policy
        },
    );
    if callback {
        h.insert(
            "cross-origin-opener-policy",
            HeaderValue::from_static("same-origin"),
        );
    }
    h.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    h.insert(
        header::REFERRER_POLICY,
        HeaderValue::from_static("no-referrer"),
    );
    h.insert("permissions-policy",HeaderValue::from_static("camera=(self), microphone=(), geolocation=(), payment=(), usb=(), serial=(), bluetooth=(), accelerometer=(), gyroscope=(), magnetometer=(), display-capture=()"));
    h.insert(
        header::CACHE_CONTROL,
        HeaderValue::from_static(if versioned {
            "private, max-age=31536000, immutable"
        } else {
            "no-store"
        }),
    );
    h.insert(header::X_FRAME_OPTIONS, HeaderValue::from_static("DENY"));
    response
}

fn validate_assets(root: &Path) -> anyhow::Result<()> {
    let mut directories = vec![root.to_owned()];
    while let Some(dir) = directories.pop() {
        for entry in fs::read_dir(dir)? {
            let entry = entry?;
            let kind = entry.file_type()?;
            anyhow::ensure!(
                kind.is_file() || kind.is_dir(),
                "web root must contain only regular files and directories"
            );
            if kind.is_dir() {
                directories.push(entry.path());
            }
        }
    }
    Ok(())
}

// Vite appends a hyphen and eight URL-safe characters. A hyphen can
// also occur inside the hash (even as the last byte).
fn versioned_asset(path: &str) -> bool {
    let Some((base, _)) = path
        .strip_prefix("/assets/")
        .and_then(|s| s.rsplit_once('.'))
    else {
        return false;
    };
    if base.contains('/') || base.len() <= 9 {
        return false;
    }
    let suffix = &base.as_bytes()[base.len() - 9..];
    suffix[0] == b'-'
        && suffix[1..]
            .iter()
            .all(|b| b.is_ascii_alphanumeric() || b"-_".contains(b))
}

fn asset(path: &str) -> bool {
    if matches!(
        path,
        "/" | "/index.html" | "/manifest.json" | "/licenses.txt"
    ) {
        return true;
    }
    let Some(relative) = path.strip_prefix('/') else {
        return false;
    };
    if !relative.split('/').all(|part| {
        !part.is_empty()
            && !part.starts_with('.')
            && part
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || b"._-@".contains(&c))
    }) {
        return false;
    }
    matches!(
        relative.rsplit_once('.').map(|(_, ext)| ext),
        Some(
            "css"
                | "js"
                | "mjs"
                | "wasm"
                | "webmanifest"
                | "ico"
                | "png"
                | "svg"
                | "webp"
                | "woff"
                | "woff2"
                | "ttf"
        )
    )
}

fn client_ip(headers: &HeaderMap, unix: bool) -> IpAddr {
    let fallback = IpAddr::from([127, 0, 0, 1]);
    if !unix {
        return fallback;
    }
    let mut forwarded = headers.get_all("x-forwarded-for").iter();
    let ip = forwarded
        .next()
        .and_then(|v| v.to_str().ok()?.parse::<IpAddr>().ok());
    if forwarded.next().is_some() {
        return fallback;
    }
    ip.map(|ip| ip.to_canonical()).unwrap_or(fallback)
}

async fn upgrade(
    State(app): State<App>,
    axum::extract::Path(account): axum::extract::Path<String>,
    request: Request,
) -> Response {
    let ip = client_ip(request.headers(), app.unix);
    app.rooms
        .upgrade(&app.directory, account, ip, request)
        .await
}

async fn ping(axum::extract::Path(account): axum::extract::Path<String>) -> StatusCode {
    if relay::valid_account(&account) {
        StatusCode::OK
    } else {
        StatusCode::NOT_FOUND
    }
}

pub(super) async fn captive(headers: HeaderMap) -> Response {
    let mut reply = StatusCode::NO_CONTENT.into_response();
    if let Some(value) = headers
        .get("x-iroh-challenge")
        .and_then(|v| v.to_str().ok())
        && (1..64).contains(&value.len())
        && value
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b".-_".contains(&c))
        && let Ok(challenge) = HeaderValue::from_str(&format!("response {value}"))
    {
        reply.headers_mut().insert("x-iroh-response", challenge);
    }
    reply
}

async fn google_callback(State(app): State<App>, request: Request) -> Response {
    if request.method() != axum::http::Method::GET {
        return StatusCode::METHOD_NOT_ALLOWED.into_response();
    }
    let result = google::callback(
        &app.directory,
        client_ip(request.headers(), app.unix),
        request.uri().query().unwrap_or(""),
    )
    .await;
    match result {
        Ok(code)=>format!("ByteBite Remote\n\nConfirmation code: {code}\n\nReturn to the ByteBite window where you started Google sign-in. Enter this code only there. Never share it with anyone. If you did not start sign-in, close this page.").into_response(),
        Err(_)=>(StatusCode::BAD_REQUEST,"Google sign-in could not be completed. Return to ByteBite and try again.").into_response()
    }
}

// Desktops from before devices were grouped reject fields they do not know.
async fn api_v1(
    app: State<App>,
    headers: HeaderMap,
    payload: std::result::Result<Json<Call>, JsonRejection>,
) -> Json<Reply> {
    let Json(mut reply) = api(app, headers, payload).await;
    if let Reply::Session { snapshot, .. } | Reply::Snapshot { snapshot } = &mut reply {
        for device in &mut snapshot.devices {
            device.device_id = None;
            device.kind = None;
        }
    }
    Json(reply)
}

async fn api(
    State(app): State<App>,
    headers: HeaderMap,
    payload: std::result::Result<Json<Call>, JsonRejection>,
) -> Json<Reply> {
    let Ok(Json(call)) = payload else {
        return Json(Reply::Error {
            code: Error::Invalid,
        });
    };
    let permit = if matches!(
        call,
        Call::Login { .. }
            | Call::Register { .. }
            | Call::Recover { .. }
            | Call::GoogleBegin {
                link_password: Some(_)
            }
            | Call::GoogleUnlink { .. }
    ) {
        let Some(permit) = app.passwords.admit().await else {
            return Json(Reply::Error {
                code: Error::RateLimited,
            });
        };
        Some(permit)
    } else {
        None
    };
    let ip = client_ip(&headers, app.unix);
    let bearer = headers
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok()?.strip_prefix("Bearer "))
        .map(str::to_owned);
    let result = tokio::task::spawn_blocking(move || {
        let _permit = permit;
        app.directory.handle(ip, bearer.as_deref(), call)
    })
    .await
    .unwrap_or(Err(Error::Unavailable));
    Json(result.unwrap_or_else(|code| Reply::Error { code }))
}

fn router(
    directory: Directory,
    root: PathBuf,
    rooms: Arc<relay::Rooms>,
    unix: bool,
) -> anyhow::Result<Router> {
    let websocket = directory.origin.replacen("http", "ws", 1);
    let policy = format!(
        "default-src 'self'; \
        script-src 'self' 'wasm-unsafe-eval'; \
        worker-src 'self' blob:; \
        style-src 'self' 'unsafe-inline'; \
        connect-src 'self' {websocket}; \
        img-src 'self' data: blob:; \
        object-src 'none'; \
        base-uri 'none'; \
        form-action 'self'; \
        frame-ancestors 'none'"
    )
    .parse()?;
    let app = App {
        directory,
        policy,
        passwords: Arc::new(PasswordQueue::new()),
        requests: Arc::new(Semaphore::new(128)),
        rooms,
        unix,
    };
    Ok(Router::new()
        .route("/api/v1", post(api_v1))
        .route("/api/v2", post(api))
        .route(google::CALLBACK, get(google_callback))
        .route("/r/{account}/relay", get(upgrade))
        .route("/r/{account}/ping", get(ping))
        .route("/generate_204", get(captive))
        .route("/r/{account}/generate_204", get(captive))
        .fallback_service(ServeDir::new(root).precompressed_br().precompressed_gzip())
        .layer(DefaultBodyLimit::max(16384))
        .layer(middleware::from_fn_with_state(app.clone(), guard))
        .with_state(app))
}

pub async fn serve(options: Options) -> anyhow::Result<()> {
    #[cfg(not(feature = "web-push"))]
    anyhow::ensure!(
        options.push_contact.is_none(),
        "--push-contact requires a build with the web-push feature"
    );
    let origin = origin(&options.origin, options.allow_loopback_http)?;
    #[cfg(not(feature = "web-push"))]
    anyhow::ensure!(
        origin.starts_with("http://") && options.socket.is_none(),
        "a build without web-push is restricted to explicit loopback HTTP"
    );
    anyhow::ensure!(
        options.listen.ip().is_loopback()
            && (options.socket.is_none() || origin.starts_with("https://")),
        "TCP must be loopback and Unix mode requires an HTTPS origin"
    );
    let root = options.web_root.canonicalize()?;
    anyhow::ensure!(root.join("index.html").is_file(), "missing web index");
    validate_assets(&root)?;
    let mut directory = Directory::open(&options.data_dir, &origin)?;
    #[cfg(feature = "web-push")]
    if let Some(contact) = options.push_contact {
        let push = push::Push::new(
            &*directory
                .lock()
                .map_err(|_| anyhow::anyhow!("directory unavailable"))?,
            contact,
        )?;
        directory.push = Some(Arc::new(push));
    }
    let data = options.data_dir.canonicalize()?;
    anyhow::ensure!(
        !data.starts_with(&root) && !root.starts_with(data),
        "web and data directories must be separate"
    );
    match (options.google_client_id, options.google_secret_file) {
        (Some(id), Some(path)) => google::configure(&mut directory, id, &path, &root)?,
        (None, None) => {}
        _ => anyhow::bail!("Google client ID and secret file must both be configured"),
    }
    #[cfg(unix)]
    let local = if options.local_relay {
        Some(loopback::Listener::bind(&origin).await?)
    } else {
        None
    };
    #[cfg(unix)]
    let route = local.as_ref().map(loopback::Listener::base);
    #[cfg(not(unix))]
    let route = None;
    let rooms = Arc::new(relay::Rooms::new(route));
    #[cfg(unix)]
    let local = local.map(|listener| (listener, directory.clone(), rooms.clone()));
    let app = router(
        directory.clone(),
        root.clone(),
        rooms.clone(),
        options.socket.is_some(),
    )?;
    let server = ingress::run(
        app,
        options.listen,
        options.socket,
        &root,
        #[cfg(unix)]
        local,
    );
    #[cfg(feature = "web-push")]
    let server = async {
        tokio::select! {
            result = server => result,
            result = push::run(directory.clone()) => result,
        }
    };
    tokio::select! {
     result=server=>result,
     _=usage::maintain(directory.clone())=>unreachable!(),
     result=rooms.prune()=>result,
     result=tokio::signal::ctrl_c()=>Ok(result?),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn a_login_burst_waits_without_growing_the_worker_pool_or_queue() {
        let passwords = PasswordQueue::new();
        let first = passwords.admit().await.unwrap();
        let second = passwords.admit().await.unwrap();
        let mut burst: Vec<_> = (0..16).map(|_| Box::pin(passwords.admit())).collect();
        let mut cx = std::task::Context::from_waker(std::task::Waker::noop());
        for request in &mut burst {
            assert!(request.as_mut().poll(&mut cx).is_pending());
        }
        assert!(passwords.admit().await.is_none());
        drop(first);
        for request in burst {
            drop(request.await.unwrap());
        }
        drop(second);
    }
    #[test]
    fn funnel_rewrites_only_a_trusted_unix_authority_and_keeps_origin_checks() {
        let origin = "https://bytebite.test";
        let mut headers = HeaderMap::new();
        headers.insert(header::HOST, HeaderValue::from_static("localhost"));
        headers.insert(
            "x-forwarded-host",
            HeaderValue::from_static("bytebite.test"),
        );
        assert!(!ingress_headers(&mut headers.clone(), origin, true));
        headers.insert("x-forwarded-proto", HeaderValue::from_static("https"));
        assert!(!ingress_headers(&mut headers.clone(), origin, false));
        let mut accepted = headers.clone();
        assert!(ingress_headers(&mut accepted, origin, true));
        assert!(valid_headers(&accepted, origin));
        assert_eq!(accepted[header::HOST], "bytebite.test");
        for (name, value) in [
            ("x-forwarded-host", "other.test"),
            ("x-forwarded-proto", "http"),
            ("origin", "https://other.test"),
        ] {
            let mut wrong = headers.clone();
            wrong.insert(name, HeaderValue::from_static(value));
            assert!(!ingress_headers(&mut wrong, origin, true));
        }
        for name in ["x-forwarded-proto", "x-forwarded-host", "host"] {
            let mut duplicate = headers.clone();
            duplicate.append(name, headers[name].clone());
            assert!(!ingress_headers(&mut duplicate, origin, true));
        }
    }

    #[test]
    fn only_unix_proxy_supplies_a_single_client_address() {
        let mut headers = HeaderMap::new();
        let local = IpAddr::from([127, 0, 0, 1]);
        headers.insert("x-real-ip", HeaderValue::from_static("192.0.2.1"));
        assert_eq!(client_ip(&headers, true), local);
        headers.insert("x-forwarded-for", HeaderValue::from_static("192.0.2.2"));
        assert_eq!(client_ip(&headers, false), local);
        assert_eq!(client_ip(&headers, true), IpAddr::from([192, 0, 2, 2]));
        headers.append("x-forwarded-for", HeaderValue::from_static("192.0.2.3"));
        assert_eq!(client_ip(&headers, true), local);
        headers.insert(
            "x-forwarded-for",
            HeaderValue::from_static("192.0.2.2, 192.0.2.3"),
        );
        assert_eq!(client_ip(&headers, true), local);
    }

    #[test]
    fn static_assets_exclude_sources_hidden_files_and_encodings() {
        for path in [
            "/",
            "/index.html",
            "/manifest.webmanifest",
            "/licenses.txt",
            "/sw.js",
            "/assets/iroh_bg.wasm",
        ] {
            assert!(asset(path))
        }
        for path in [
            "/.env",
            "/secret.txt",
            "/.git/HEAD",
            "/src/api.ts",
            "/src/app.tsx",
            "/assets/app.js.map",
            "/assets/%2e%2e/app.js",
            "/assets/../app.js",
            "/directory.sqlite3",
            "/assets/secret.js.gz",
        ] {
            assert!(!asset(path))
        }
    }

    #[test]
    fn only_versioned_build_assets_are_immutable_including_base64url_hashes() {
        for file in [
            "/assets/protocol_bg-DaKY3Cvs.wasm",
            "/assets/shared-6Tp-p9b-.js",
            "/assets/app-1_345678.css",
        ] {
            assert!(versioned_asset(file));
        }
        for path in [
            "/api/v1",
            "/sw.js",
            "/index.html",
            "/assets/app.js",
            "/assets/sub/app-12345678.js",
            "/assets/app-1234.js",
        ] {
            assert!(!versioned_asset(path));
        }
    }

    #[test]
    fn unix_and_tcp_are_mutually_exclusive() {
        let args = [
            "service",
            "--origin",
            "https://bytebite.test",
            "--data-dir",
            "private",
            "--web-root",
            "www",
            "--socket",
            "/run/service/remote.sock",
        ];
        assert!(Options::try_parse_from(args).is_ok());
        assert!(
            Options::try_parse_from(args.into_iter().chain(["--listen", "127.0.0.1:4000"]))
                .is_err()
        );
    }
}

#[cfg(all(test, not(feature = "web-push")))]
mod loopback_without_push;
