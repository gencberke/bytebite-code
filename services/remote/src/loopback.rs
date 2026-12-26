//! Optional same-machine shortcut for encrypted Iroh streams. The browser,
//! account API, device proofs and every grant still use the HTTPS origin.
//! This separate listener never handles those requests or serves web files.
use super::*;
use axum::{
    Router,
    extract::{Request, State},
    http::{HeaderValue, Method, StatusCode, header},
    response::{IntoResponse, Response},
    routing::get,
};
use std::{net::Ipv4Addr, path::PathBuf};
use tokio::net::TcpListener;

pub(super) struct Listener {
    listener: TcpListener,
    authority: String,
    capability: String,
    origin: String,
}

#[derive(Clone)]
struct Local {
    authority: String,
    capability: String,
    directory: Directory,
    rooms: Arc<relay::Rooms>,
}

impl Listener {
    pub async fn bind(origin: &str) -> anyhow::Result<Self> {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await?;
        let addr = listener.local_addr()?;
        anyhow::ensure!(addr.port() >= 1024 && addr.ip().is_loopback());
        Ok(Self {
            listener,
            authority: addr.to_string(),
            origin: origin.into(),
            capability: random(),
        })
    }

    pub fn base(&self) -> String {
        format!("http://{}/{}", self.authority, self.capability)
    }

    // The caller has already bound and exclusively locked the user-owned
    // 0700 socket directory. Publish one consistent route for this process.
    pub fn publish(&self, parent: &Path) -> anyhow::Result<RouteFile> {
        let path = parent.join("route.json");
        if let Ok(meta) = fs::symlink_metadata(&path) {
            anyhow::ensure!(meta.file_type().is_file(), "invalid route file");
        }
        let temp = parent.join(format!(".route-{}", random()));
        let mut options = File::options();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let file = options.open(&temp)?;
        serde_json::to_writer(
            file,
            &serde_json::json!({
                "origin":self.origin,
                "port":self.listener.local_addr()?.port(),
                "capability":self.capability,
            }),
        )?;
        fs::rename(&temp, &path)?;
        Ok(RouteFile(path))
    }

    pub fn into_parts(
        self,
        directory: Directory,
        rooms: Arc<relay::Rooms>,
    ) -> (TcpListener, Router) {
        let local = Local {
            authority: self.authority,
            capability: self.capability,
            directory,
            rooms,
        };
        let app = Router::new()
            .route("/{capability}/r/{account}/{action}", get(connect))
            .with_state(local);
        (self.listener, app)
    }
}

pub(super) struct RouteFile(PathBuf);
impl Drop for RouteFile {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

async fn connect(
    State(local): State<Local>,
    axum::extract::Path((capability, account, action)): axum::extract::Path<(
        String,
        String,
        String,
    )>,
    mut request: Request,
) -> Response {
    let headers = request.headers();
    if request.method() != Method::GET
        || request.uri().query().is_some()
        || request.uri().authority().is_some()
        || capability != local.capability
        || !relay::valid_account(&account)
        || headers.get_all(header::HOST).iter().count() != 1
        || !headers
            .get(header::HOST)
            .is_some_and(|h| h == local.authority.as_str())
        || headers.contains_key(header::ORIGIN)
        || headers.contains_key(header::AUTHORIZATION)
        || headers.contains_key(header::COOKIE)
    {
        return StatusCode::NOT_FOUND.into_response();
    }
    match action.as_str() {
        "ping" => return StatusCode::OK.into_response(),
        "generate_204" => return web::captive(request.headers().clone()).await,
        "relay" => {}
        _ => return StatusCode::NOT_FOUND.into_response(),
    }
    let Some(value) = local
        .directory
        .origin
        .strip_prefix("https://")
        .and_then(|value| HeaderValue::from_str(value).ok())
    else {
        return StatusCode::FORBIDDEN.into_response();
    };
    // The inner handoff accepts the canonical authority. Iroh checks the
    // endpoint's proof against this account's two registered relay URLs.
    request.headers_mut().insert(header::HOST, value);
    local
        .rooms
        .upgrade(
            &local.directory,
            account,
            IpAddr::V4(Ipv4Addr::LOCALHOST),
            request,
        )
        .await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn only_local_unauthenticated_websocket_handshakes_reach_admission() {
        let root = tempfile::tempdir().unwrap();
        let directory =
            Directory::open(&root.path().join("private"), "https://gateway.test").unwrap();
        let listener = Listener::bind(&directory.origin).await.unwrap();
        let base = listener.base();
        let marker = listener.publish(root.path()).unwrap();
        let path = root.path().join("route.json");
        let meta: serde_json::Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        assert_eq!(meta["origin"], "https://gateway.test");
        assert_eq!(meta["port"], listener.listener.local_addr().unwrap().port());
        let account = random();
        let url = format!("{base}/r/{account}/relay");
        let (listener, app) =
            listener.into_parts(directory, Arc::new(relay::Rooms::new(Some(base.clone()))));
        let server = tokio::spawn(ingress::accept(listener, app));
        let client = reqwest::Client::builder().no_proxy().build().unwrap();
        let wrong = base.rsplit_once('/').unwrap().0;
        for endpoint in [
            format!("{wrong}/api/v1"),
            format!("{base}/api/v1"),
            format!("{wrong}/fake/r/{account}/relay"),
        ] {
            assert_eq!(client.get(endpoint).send().await.unwrap().status(), 404);
        }
        for (key, value) in [
            ("origin", "https://gateway.test"),
            ("host", "gateway.test"),
            ("authorization", "Bearer unknown"),
            ("cookie", "test=1"),
        ] {
            assert_eq!(
                client
                    .get(&url)
                    .header(key, value)
                    .send()
                    .await
                    .unwrap()
                    .status(),
                404
            );
        }
        assert_eq!(
            client
                .get(format!("{base}/r/{account}/ping"))
                .send()
                .await
                .unwrap()
                .status(),
            200
        );
        assert_eq!(
            client
                .get(format!("{base}/r/{account}/generate_204"))
                .send()
                .await
                .unwrap()
                .status(),
            204
        );
        // Correct capability alone is insufficient to open a room.
        assert_eq!(client.get(&url).send().await.unwrap().status(), 400);
        let response = client
            .get(&url)
            .header("connection", "upgrade")
            .header("upgrade", "websocket")
            .header("sec-websocket-version", "13")
            .header("sec-websocket-key", "dGhlIHNhbXBsZSBub25jZQ==")
            .header("sec-websocket-protocol", "iroh-relay-v3")
            .send()
            .await
            .unwrap();
        assert_eq!(response.status(), 403);
        server.abort();
        drop(marker);
        assert!(!path.exists());
    }
}
