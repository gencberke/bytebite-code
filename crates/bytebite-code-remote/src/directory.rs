use super::computer;
use bytebite_code_contracts::{
    RemoteDeviceKind, RemoteDirectoryCall as Call, RemoteDirectoryError as Error,
    RemoteDirectoryReply as Reply, RemoteDirectorySnapshot, RemoteProofPurpose, RemoteRole,
};
use iroh::SecretKey;
use reqwest::{Client, redirect::Policy};
use std::time::Duration;
use url::Url;
use zeroize::Zeroizing;

pub(super) const OFFLINE: &str = "Cannot reach the gateway. Check the address and your connection.";
pub(super) const DENIED: &str =
    "Access has expired or this device is suspended. Sign out and sign in again.";
const OUTDATED: &str = "Update the ByteBite gateway, then try again.";
const REQUEST_LIMIT: Duration = Duration::from_secs(10);
const INVALID: &str = "The gateway did not return a valid response.";

pub fn origin(input: &str) -> Result<String, String> {
    gateway_url(input).map(|url| url.origin().ascii_serialization())
}

fn gateway_url(input: &str) -> Result<Url, String> {
    const MESSAGE: &str =
        "Enter the HTTPS address of your gateway without a path, query or credentials.";
    if input.len() > 1024
        || input
            .chars()
            .any(|ch| ch.is_control() || ch == '\\' || ch == '@')
    {
        return Err(MESSAGE.into());
    }
    let url = Url::parse(input.trim()).map_err(|_| MESSAGE)?;
    let local = cfg!(any(debug_assertions, feature = "acceptance"))
        && url.scheme() == "http"
        && matches!(url.host_str(), Some("127.0.0.1" | "[::1]" | "localhost"));
    if (url.scheme() != "https" && !local)
        || url.cannot_be_a_base()
        || !url.has_host()
        || !url.username().is_empty()
        || url.password().is_some()
        || url.path() != "/"
        || url.query().is_some()
        || url.fragment().is_some()
    {
        return Err(MESSAGE.into());
    }
    Ok(url)
}

#[derive(Clone)]
pub(super) struct Directory {
    http: Client,
    dns: super::resolution::GatewayDns,
    pub origin: String,
}

pub(super) struct Membership {
    pub token: Zeroizing<String>,
    pub snapshot: RemoteDirectorySnapshot,
}

// A gateway restart can invalidate a session token without revoking the device.
// Stop using that token's lease before attempting a fresh proof.
pub(super) fn sync_snapshot(
    result: Result<Reply, String>,
    disconnect: impl FnOnce() -> Result<(), String>,
) -> Result<Option<RemoteDirectorySnapshot>, String> {
    match result {
        Ok(Reply::Snapshot { snapshot }) => Ok(Some(snapshot)),
        Err(message) if message == DENIED => {
            disconnect()?;
            Ok(None)
        }
        Err(message) => Err(message),
        Ok(_) => Ok(None),
    }
}

pub(super) fn message(error: Error) -> String {
    match error {
        Error::Invalid => "Check your account, password and device name.",
        Error::Unauthorized => DENIED,
        Error::Forbidden => DENIED,
        Error::Conflict => {
            "This account or device already exists, or the request was already handled."
        }
        Error::Expired => "The request expired. Start again.",
        Error::RateLimited => "Too many requests. Wait a moment and try again.",
        Error::Unavailable => OFFLINE,
    }
    .into()
}

impl Directory {
    #[cfg(test)]
    pub(super) fn test_gateway(address: std::net::SocketAddr) -> Self {
        assert!(address.ip().is_loopback());
        let mut directory = Self::new("https://gateway.invalid").unwrap();
        directory.origin = format!("http://{address}");
        directory.http = Client::builder()
            .no_proxy()
            .timeout(REQUEST_LIMIT)
            .build()
            .unwrap();
        directory
    }

    pub fn new(input: &str) -> Result<Self, String> {
        let url = gateway_url(input)?;
        let host = url.host_str().ok_or(OFFLINE)?;
        let dns = super::resolution::GatewayDns::new(host);
        Ok(Self {
            dns: dns.clone(),
            origin: url.origin().ascii_serialization(),
            http: Client::builder()
                .dns_resolver(dns)
                .timeout(REQUEST_LIMIT)
                .connect_timeout(Duration::from_secs(5))
                .redirect(Policy::none())
                .build()
                .map_err(|_| OFFLINE)?,
        })
    }

    pub async fn call(&self, token: Option<&str>, call: Call) -> Result<Reply, String> {
        let request = || {
            let mut request = self
                .http
                .post(format!("{}/api/v2", self.origin))
                .json(&call);
            if let Some(token) = token {
                request = request.bearer_auth(token);
            }
            request
        };
        let started = tokio::time::Instant::now();
        let mut response = match request().send().await {
            // Only the connector can guarantee no HTTP request reached the
            // gateway. Never retry a response timeout, denial or lost reply.
            Err(error) if error.is_connect() && error.is_timeout() && self.dns.try_another() => {
                let remaining = REQUEST_LIMIT
                    .checked_sub(started.elapsed())
                    .ok_or(OFFLINE)?;
                request()
                    .timeout(remaining)
                    .send()
                    .await
                    .map_err(|_| OFFLINE)?
            }
            result => result.map_err(|_| OFFLINE)?,
        };
        let success = response.status().is_success();
        if response.status() == reqwest::StatusCode::NOT_FOUND {
            return Err(OUTDATED.into());
        }
        let mut data = Zeroizing::new(Vec::new());
        while let Some(bytes) = response.chunk().await.map_err(|_| OFFLINE)? {
            if data.len() + bytes.len() > 256 * 1024 {
                return Err(INVALID.into());
            }
            data.extend_from_slice(&bytes);
        }
        match serde_json::from_slice(&data).map_err(|_| INVALID)? {
            Reply::Error { code } => Err(message(code)),
            reply if success => Ok(reply),
            _ => Err(INVALID.into()),
        }
    }

    pub async fn prove(
        &self,
        key: &SecretKey,
        account: &str,
        label: &str,
        enrollment: Option<&str>,
    ) -> Result<Membership, String> {
        let kind = match enrollment {
            Some(_) => Some(computer::kind().await),
            None => None,
        };
        self.prove_role(key, account, label, enrollment, RemoteRole::Host, kind)
            .await
    }

    pub async fn prove_role(
        &self,
        key: &SecretKey,
        account: &str,
        label: &str,
        enrollment: Option<&str>,
        role: RemoteRole,
        device_kind: Option<RemoteDeviceKind>,
    ) -> Result<Membership, String> {
        let endpoint_id = key.public().to_string();
        let purpose = if enrollment.is_some() {
            RemoteProofPurpose::Enroll
        } else {
            RemoteProofPurpose::Renew
        };
        let Reply::Challenge { challenge } = self
            .call(
                enrollment,
                Call::Challenge {
                    account_id: account.to_owned(),
                    endpoint_id: endpoint_id.clone(),
                    role,
                    purpose,
                },
            )
            .await?
        else {
            return Err(INVALID.into());
        };
        let expected = format!(
            "ByteBite directory proof v1\n{}\n{account}\n{endpoint_id}\n{role:?}\n{purpose:?}\n",
            self.origin
        );
        if challenge.len() > 2048
            || !challenge.strip_prefix(&expected).is_some_and(|nonce| {
                nonce.len() >= 32 && nonce.bytes().all(|b| b.is_ascii_hexdigit())
            })
        {
            return Err(INVALID.into());
        }
        let signature = hex::encode(key.sign(challenge.as_bytes()).to_bytes());
        let Reply::Session { token, snapshot } = self
            .call(
                enrollment,
                Call::Prove {
                    challenge,
                    signature,
                    label: label.to_owned(),
                    device_kind,
                },
            )
            .await?
        else {
            return Err(INVALID.into());
        };
        if snapshot.account_id != account
            || !snapshot
                .devices
                .iter()
                .any(|d| d.role == role && d.endpoint_id == endpoint_id && !d.suspended)
        {
            return Err(DENIED.into());
        }
        Ok(Membership {
            token: Zeroizing::new(token),
            snapshot,
        })
    }
}

/// One sign-in handed from one key of this computer to the other.
pub(super) struct Companion {
    pub directory: Directory,
    pub account_id: String,
    pub label: String,
    pub token: Zeroizing<String>,
}

impl Directory {
    pub async fn companion(&self, session: &str, label: &str) -> Result<Companion, String> {
        let Reply::Account {
            account_id, token, ..
        } = self.call(Some(session), Call::Companion).await?
        else {
            return Err(INVALID.into());
        };
        Ok(Companion {
            directory: self.clone(),
            account_id,
            label: label.to_owned(),
            token: Zeroizing::new(token),
        })
    }
}

/// The name another device may have given this one.
pub(super) fn label_of<'a>(snapshot: &'a RemoteDirectorySnapshot, id: &str) -> Option<&'a str> {
    snapshot
        .devices
        .iter()
        .find(|d| d.endpoint_id == id)
        .map(|d| d.label.as_str())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_a_denied_sync_invalidates_the_lease_before_reproof() {
        let mut disconnected = false;
        let outage = OFFLINE;
        let error = sync_snapshot(Err(outage.into()), || {
            disconnected = true;
            Ok(())
        });
        assert_eq!(error.unwrap_err(), outage);
        assert!(!disconnected);
        let reprove = sync_snapshot(Err(DENIED.into()), || {
            disconnected = true;
            Ok(())
        });
        assert!(reprove.unwrap().is_none());
        assert!(disconnected);
    }

    #[tokio::test]
    async fn retry_only_a_stalled_connection_never_an_unanswered_http_request() {
        use tokio::{io::AsyncReadExt, net::TcpListener, time::timeout};
        // The first TLS setup in a new macOS binary can block for seconds. Spend
        // that before the limits below are measured.
        let silent = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let warm = Client::builder().no_proxy().build().unwrap();
        let _ = warm
            .get(format!("https://{}", silent.local_addr().unwrap()))
            .timeout(Duration::from_millis(50))
            .send()
            .await;
        for (scheme, expected) in [("https", 2), ("http", 1)] {
            let server = TcpListener::bind("127.0.0.1:0").await.unwrap();
            let addr = server.local_addr().unwrap();
            let mut directory = Directory::new("https://gateway.invalid").unwrap();
            // A private listener deliberately never replies to ClientHello or POST.
            directory.origin = format!("{scheme}://{addr}");
            directory
                .dns
                .order(&mut [addr, "127.0.0.2:443".parse().unwrap()]);
            directory.http = Client::builder()
                .no_proxy()
                .connect_timeout(Duration::from_millis(200))
                .timeout(Duration::from_secs(3))
                .build()
                .unwrap();
            let mut connections = Vec::new();
            let request = directory.call(None, Call::GoogleStatus);
            tokio::pin!(request);
            timeout(Duration::from_secs(20), async {
                loop {
                    tokio::select! {
                        result = &mut request => {
                            assert!(result.is_err());
                            break;
                        }
                        accepted = server.accept() => {
                            connections.push(accepted.unwrap().0);
                        }
                    }
                }
            })
            .await
            .unwrap();
            assert_eq!(connections.len(), expected, "{scheme}");
            for mut stream in connections {
                let first = stream.read_u8().await.unwrap();
                assert_eq!(first, if scheme == "http" { b'P' } else { 0x16 });
            }
        }
    }

    #[test]
    fn directory_construction_does_not_need_a_tokio_runtime() {
        assert!(Directory::new("https://gateway.example.org").is_ok());
    }

    #[tokio::test]
    #[ignore = "requires an explicitly configured public gateway"]
    async fn gateway_status_without_credentials() {
        let origin = std::env::var("BYTEBITE_REMOTE_PROBE_ORIGIN").unwrap();
        let directory = Directory::new(&origin).unwrap();
        assert!(matches!(
            directory.call(None, Call::GoogleStatus).await.unwrap(),
            Reply::GoogleStatus { .. }
        ));
    }

    #[test]
    fn credentials_only_go_to_a_single_explicit_origin() {
        assert_eq!(
            origin("https://Gate.Example.org:443/").unwrap(),
            "https://gate.example.org"
        );
        #[cfg(feature = "acceptance")]
        assert_eq!(
            origin("http://127.0.0.1:8123/").unwrap(),
            "http://127.0.0.1:8123"
        );
        #[cfg(not(any(debug_assertions, feature = "acceptance")))]
        assert!(origin("http://127.0.0.1:8123").is_err());
        for bad in [
            "http://127.0.0.1.invalid:8123",
            "https://evil.test@gate.example.org",
            "http://example.org",
            "https://gate.example.org/path",
            "https://gate.example.org/?redirect=evil",
            "file:///mnt/host",
            "data:text/html,foo",
            "https://host/#fragment",
            "https://foo\\bar",
            "https://bad\nurl",
            "http://localhost.work",
        ] {
            assert!(origin(bad).is_err(), "{bad}");
        }
    }
}
