use super::*;
use axum::{
    body::Body,
    extract::Request,
    http::{HeaderMap, StatusCode, header},
    response::{IntoResponse, Response},
};
use base64::{Engine, engine::general_purpose::STANDARD};
use hyper_util::rt::TokioIo;
use iroh::EndpointId;
use iroh_relay::http::ProtocolVersion;
use iroh_relay::server::{
    Access, AccessControl, ClientRateLimit, ClientRequest, ConnectionId, RelayService, RelayUrls,
};
use std::{sync::Weak, time::Duration};
use tokio::{
    net::{TcpListener, TcpStream},
    sync::Semaphore,
    time::timeout,
};

struct Gate {
    directory: Directory,
    account: String,
    connections: Mutex<HashMap<EndpointId, ConnectionId>>,
}

impl std::fmt::Debug for Gate {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("DirectoryGate")
    }
}

pub(super) fn admitted(db: &Connection, account: &str, endpoint: &str, time: u64) -> bool {
    // A client must have a live destination. The host still verifies the peer,
    // grant id and scopes locally before admitting any application operation.
    db.prepare_cached(
        "SELECT EXISTS(SELECT 1 FROM devices d JOIN leases l USING(endpoint)
   WHERE endpoint=?1 AND l.expires>?2 AND d.account=?3 AND d.signed_in=1 AND d.suspended=0 AND
   (d.host=1 OR EXISTS(SELECT 1 FROM bindings b JOIN leases h ON h.endpoint=b.host
     WHERE b.client=d.endpoint AND b.account=d.account AND h.expires>?2)))",
    )
    .and_then(|mut statement| statement.query_row(params![endpoint, time, account], |r| r.get(0)))
    .unwrap_or(false)
}

impl AccessControl for Gate {
    async fn on_connect(&self, request: &ClientRequest) -> Access {
        let denied = Access::Deny { reason: None };
        let endpoint = request.endpoint_id();
        if !web::valid_headers(request.headers(), &self.directory.origin)
            || self
                .directory
                .limit(format!("relay:{endpoint}"), 30, now())
                .is_err()
        {
            return denied;
        }
        let directory = self.directory.clone();
        let account = self.account.clone();
        let allowed = tokio::task::spawn_blocking(move || {
            directory
                .lock()
                .is_ok_and(|db| admitted(&db, &account, &endpoint.to_string(), now()))
        })
        .await
        .unwrap_or(false);
        if !allowed {
            return denied;
        }
        let Ok(mut connections) = self.connections.lock() else {
            return denied;
        };
        if connections.len() >= 1024 || connections.contains_key(&endpoint) {
            return denied;
        }
        connections.insert(endpoint, request.connection_id());
        Access::Allow
    }

    fn on_disconnect(&self, endpoint: EndpointId, id: ConnectionId) {
        if let Ok(mut active) = self.connections.lock()
            && active.get(&endpoint) == Some(&id)
        {
            active.remove(&endpoint);
        }
    }
}

impl Gate {
    fn prune(&self, relay: &RelayService) {
        let Ok(active) = self.connections.lock().map(|m| m.clone()) else {
            return;
        };
        let db = self.directory.lock();
        for (endpoint, id) in active {
            if !db
                .as_ref()
                .is_ok_and(|db| admitted(db, &self.account, &endpoint.to_string(), now()))
            {
                relay.clients().disconnect(endpoint, Some(id));
            }
        }
    }
}

// Each account uses an independent Iroh client registry. An untrusted routing
// prefix selects a registry but never entitles a key to enter it.
struct Room {
    gate: Arc<Gate>,
    relay: RelayService,
    permits: Arc<Semaphore>,
}

pub(super) struct Rooms {
    local: Option<String>,
    entries: Mutex<HashMap<String, Weak<Room>>>,
    permits: Arc<Semaphore>,
}

impl Rooms {
    pub(super) fn new(local: Option<String>) -> Self {
        Self {
            local,
            entries: Mutex::default(),
            permits: Arc::new(Semaphore::new(512)),
        }
    }

    fn room(&self, directory: &Directory, account: &str) -> anyhow::Result<Arc<Room>> {
        let mut rooms = self
            .entries
            .lock()
            .map_err(|_| anyhow::anyhow!("room lock"))?;
        if let Some(room) = rooms.get(account).and_then(Weak::upgrade) {
            return Ok(room);
        }
        rooms.retain(|_, weak| weak.strong_count() > 0);
        anyhow::ensure!(rooms.len() < 256, "room capacity");
        let gate = Arc::new(Gate {
            directory: directory.clone(),
            account: account.into(),
            connections: Mutex::default(),
        });
        let url = format!("{}/r/{account}/", directory.origin).parse::<iroh::RelayUrl>()?;
        let mut urls = vec![url];
        if let Some(local) = &self.local {
            urls.push(format!("{local}/r/{account}/").parse()?);
        }
        let relay = RelayService::builder()
            .access(gate.clone())
            .relay_urls(RelayUrls::new(urls)?)
            .min_protocol_version(ProtocolVersion::V3)
            .client_rx_ratelimit(ClientRateLimit::new(
                std::num::NonZeroU32::new(4 * 1024 * 1024).unwrap(),
            ))
            .build()?;
        let room = Arc::new(Room {
            gate,
            relay,
            permits: Arc::new(Semaphore::new(40)),
        });
        rooms.insert(account.into(), Arc::downgrade(&room));
        Ok(room)
    }

    pub(super) async fn prune(self: Arc<Self>) -> anyhow::Result<()> {
        loop {
            tokio::time::sleep(Duration::from_secs(1)).await;
            let active = {
                let mut rooms = self
                    .entries
                    .lock()
                    .map_err(|_| anyhow::anyhow!("room lock"))?;
                rooms.retain(|_, weak| weak.strong_count() > 0);
                rooms.values().filter_map(Weak::upgrade).collect::<Vec<_>>()
            };
            if !active.is_empty() {
                tokio::task::spawn_blocking(move || {
                    for room in active {
                        room.gate.prune(&room.relay)
                    }
                })
                .await?;
            }
        }
    }

    pub(super) async fn upgrade(
        &self,
        directory: &Directory,
        account: String,
        ip: IpAddr,
        mut request: Request,
    ) -> Response {
        if !valid_account(&account) || request.method() != hyper::Method::GET {
            return StatusCode::NOT_FOUND.into_response();
        }
        let Some(backend) = upgrade_request(request.headers()) else {
            return StatusCode::BAD_REQUEST.into_response();
        };
        if directory.limit(format!("upgrade:{ip}"), 60, now()).is_err() {
            return StatusCode::TOO_MANY_REQUESTS.into_response();
        }
        let Ok(permit) = self.permits.clone().try_acquire_owned() else {
            return StatusCode::SERVICE_UNAVAILABLE.into_response();
        };
        let dir = directory.clone();
        let key = account.clone();
        let live = tokio::task::spawn_blocking(move || {
            dir.lock().is_ok_and(|db| {
                db.query_row(
                    "SELECT EXISTS(SELECT 1 FROM devices JOIN leases USING(endpoint)
    WHERE account=? AND host=1 AND signed_in=1 AND suspended=0 AND expires>?)",
                    params![key, now()],
                    |r| r.get::<_, bool>(0),
                )
                .unwrap_or(false)
            })
        })
        .await
        .unwrap_or(false);
        if !live {
            return StatusCode::FORBIDDEN.into_response();
        }
        let Ok(room) = self.room(directory, &account) else {
            return StatusCode::SERVICE_UNAVAILABLE.into_response();
        };
        let Ok(local) = room.permits.clone().try_acquire_owned() else {
            return StatusCode::TOO_MANY_REQUESTS.into_response();
        };
        let Ok(Ok(mut response)) = timeout(
            Duration::from_secs(3),
            handshake(room.relay.clone(), backend),
        )
        .await
        else {
            return StatusCode::BAD_GATEWAY.into_response();
        };
        if response.status() != StatusCode::SWITCHING_PROTOCOLS {
            return StatusCode::BAD_REQUEST.into_response();
        }
        let mut reply = StatusCode::SWITCHING_PROTOCOLS.into_response();
        for name in [
            header::CONNECTION,
            header::UPGRADE,
            header::SEC_WEBSOCKET_ACCEPT,
            header::SEC_WEBSOCKET_PROTOCOL,
        ] {
            let Some(value) = response.headers().get(&name) else {
                return StatusCode::BAD_GATEWAY.into_response();
            };
            reply.headers_mut().insert(name, value.clone());
        }
        let front = hyper::upgrade::on(&mut request);
        let back = hyper::upgrade::on(&mut response);
        tokio::spawn(async move {
            let _keep_alive = (room, permit, local);
            if let Ok(Ok((front, back))) = timeout(Duration::from_secs(4), async {
                tokio::try_join!(front, back)
            })
            .await
            {
                // Close both halves when either side leaves. In particular,
                // an unauthenticated peer cannot hold a permit after timeout.
                let (mut front_rx, mut front_tx) = tokio::io::split(TokioIo::new(front));
                let (mut back_rx, mut back_tx) = tokio::io::split(TokioIo::new(back));
                tokio::select! {
                    _=tokio::io::copy(&mut front_rx,&mut back_tx)=>{},
                    _=tokio::io::copy(&mut back_rx,&mut front_tx)=>{},
                }
            }
        });
        reply
    }
}

pub(super) fn valid_account(id: &str) -> bool {
    id.len() == 64
        && id
            .bytes()
            .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c))
}

// Whitelist the minimum WebSocket handshake. TLS terminates outside Iroh, so
// omit the native TLS exporter header and use the URL-bound challenge instead.
fn upgrade_request(headers: &HeaderMap) -> Option<Request> {
    let has = |name: header::HeaderName, part: &str| {
        headers
            .get_all(name)
            .iter()
            .filter_map(|h| h.to_str().ok())
            .flat_map(|v| v.split(','))
            .any(|v| v.trim().eq_ignore_ascii_case(part))
    };
    let key = headers.get(header::SEC_WEBSOCKET_KEY)?;
    if !has(header::CONNECTION, "upgrade")
        || !has(header::UPGRADE, "websocket")
        || !has(header::SEC_WEBSOCKET_PROTOCOL, ProtocolVersion::V3.to_str())
        || headers.get(header::SEC_WEBSOCKET_VERSION)? != "13"
        || headers.get_all(header::SEC_WEBSOCKET_KEY).iter().count() != 1
        || STANDARD.decode(key).ok()?.len() != 16
        || headers.contains_key(header::TRANSFER_ENCODING)
        || headers
            .get(header::CONTENT_LENGTH)
            .is_some_and(|v| v != "0")
    {
        return None;
    }
    let mut builder = hyper::Request::get("/relay")
        .header(header::HOST, headers.get(header::HOST)?)
        .header(header::CONNECTION, "upgrade")
        .header(header::UPGRADE, "websocket")
        .header(header::SEC_WEBSOCKET_KEY, key)
        .header(header::SEC_WEBSOCKET_VERSION, "13")
        .header(header::SEC_WEBSOCKET_PROTOCOL, ProtocolVersion::V3.to_str());
    if let Some(origin) = headers.get(header::ORIGIN) {
        builder = builder.header(header::ORIGIN, origin)
    }
    builder.body(Body::empty()).ok()
}

async fn handshake(
    relay: RelayService,
    request: Request,
) -> anyhow::Result<hyper::Response<hyper::body::Incoming>> {
    // Iroh requires a real TcpStream. The listener stays bound while connecting
    // and both peers are checked before any data is sent. No discoverable,
    // long-lived relay socket or reusable upstream address exists.
    let listener = TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0)).await?;
    let addr = listener.local_addr()?;
    let (client, (server, peer)) = tokio::try_join!(TcpStream::connect(addr), listener.accept())?;
    anyhow::ensure!(
        client.local_addr()? == peer && client.peer_addr()? == server.local_addr()?,
        "unexpected socket peer"
    );
    drop(listener);
    client.set_nodelay(true)?;
    tokio::spawn(relay.handle_connection(server, None, Duration::from_secs(8)));
    let (mut sender, connection) =
        hyper::client::conn::http1::handshake(TokioIo::new(client)).await?;
    tokio::spawn(connection.with_upgrades());
    Ok(sender.send_request(request).await?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn upgrade_is_fixed_and_forwards_only_protocol_headers() {
        let mut headers = HeaderMap::new();
        for (k, v) in [
            ("host", "bytebite.test"),
            ("origin", "https://bytebite.test"),
            ("connection", "keep-alive, Upgrade"),
            ("upgrade", "websocket"),
            ("sec-websocket-key", "dGhlIHNhbXBsZSBub25jZQ=="),
            ("sec-websocket-version", "13"),
            ("sec-websocket-protocol", "iroh-relay-v3, iroh-relay-v2"),
            ("authorization", "Bearer private"),
            ("cookie", "session=private"),
            ("x-iroh-relay-client-auth-v1", "exported"),
            ("x-forwarded-for", "192.0.2.1"),
            ("x-original-url", "https://evil.test/"),
        ] {
            headers.insert(k, v.parse().unwrap());
        }
        let req = upgrade_request(&headers).unwrap();
        assert_eq!(req.uri(), "/relay");
        assert_eq!(
            req.headers()[header::SEC_WEBSOCKET_PROTOCOL],
            "iroh-relay-v3"
        );
        for header in [
            "cookie",
            "authorization",
            "x-iroh-relay-client-auth-v1",
            "x-forwarded-for",
            "x-original-url",
        ] {
            assert!(!req.headers().contains_key(header));
        }
        headers.insert("sec-websocket-protocol", "iroh-relay-v2".parse().unwrap());
        assert!(upgrade_request(&headers).is_none());
    }

    #[tokio::test]
    async fn routing_prefix_never_shares_registries_across_accounts() {
        let root = tempfile::tempdir().unwrap();
        let directory =
            Directory::open(&root.path().join("private"), "https://bytebite.test").unwrap();
        let rooms = Rooms::new(None);
        let a = random();
        let b = random();
        let first = rooms.room(&directory, &a).unwrap();
        let second = rooms.room(&directory, &b).unwrap();
        assert!(!std::ptr::eq(first.relay.clients(), second.relay.clients()));
        assert!(Arc::ptr_eq(&first, &rooms.room(&directory, &a).unwrap()));
        drop(first);
        let _third = rooms.room(&directory, &random()).unwrap();
        assert!(!rooms.entries.lock().unwrap().contains_key(&a));
    }
}
