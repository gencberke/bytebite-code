//! Keep the platform's DNS policy and address ordering on the normal path.
//! If getaddrinfo stalls on one family, try the configured nameservers by
//! family, still using the original hostname for TLS and HTTP.
use iroh::dns::{DnsError, DnsResolver};
use reqwest::dns::{Addrs, Name, Resolve, Resolving};
use std::{
    io,
    net::{IpAddr, SocketAddr},
    sync::{Arc, Mutex},
    time::Duration,
};
use tokio::time::{sleep, timeout};

const SYSTEM_HEAD_START: Duration = Duration::from_millis(400);
const FAMILY_WAIT: Duration = Duration::from_millis(100);
const QUERY_LIMIT: Duration = Duration::from_secs(2);

#[derive(Clone)]
pub(super) struct GatewayDns {
    host: String,
    route: Arc<Mutex<Route>>,
}

#[derive(Default)]
struct Route {
    first: Option<IpAddr>,
    avoid_once: Option<IpAddr>,
}

impl GatewayDns {
    pub fn new(host: &str) -> Self {
        Self {
            host: host.to_owned(),
            route: Arc::default(),
        }
    }

    // TCP may connect while TLS stalls on one ingress address. Ask the
    // resolver for a fresh answer and move that candidate to the back once.
    pub fn try_another(&self) -> bool {
        let Ok(mut route) = self.route.lock() else {
            return false;
        };
        // Concurrent cold calls may time out before either retry resolves.
        // A second timeout must not clear an already requested rotation.
        route.avoid_once = route.first;
        route.avoid_once.is_some()
    }

    pub(super) fn order(&self, addresses: &mut [SocketAddr]) {
        let Ok(mut route) = self.route.lock() else {
            return;
        };
        if let Some(skip) = route.avoid_once.take() {
            addresses.sort_by_key(|addr| addr.ip() == skip);
        }
        route.first = addresses
            .first()
            .map(SocketAddr::ip)
            .filter(|first| addresses.iter().any(|addr| addr.ip() != *first));
    }
}

impl Resolve for GatewayDns {
    fn resolve(&self, name: Name) -> Resolving {
        // A proxy hostname is outside the scope of the gateway retry.
        let retry = name.as_str().eq_ignore_ascii_case(&self.host) && eligible(name.as_str());
        let resolver = self.clone();
        Box::pin(async move {
            let host = name.as_str();
            let system = async {
                Ok(tokio::net::lookup_host((host, 0))
                    .await?
                    .collect::<Vec<_>>())
            };
            let addresses = if retry {
                let mut addresses = prefer_system(system, by_family(host)).await?;
                resolver.order(&mut addresses);
                addresses
            } else {
                system.await?
            };
            Ok(Box::new(addresses.into_iter()) as Addrs)
        })
    }
}

fn eligible(host: &str) -> bool {
    let host = host.trim_end_matches('.').to_ascii_lowercase();
    host.contains('.')
        && !host.contains(':')
        && host.parse::<IpAddr>().is_err()
        && ![
            "localhost",
            "local",
            "internal",
            "home.arpa",
            "onion",
            "lan",
        ]
        .iter()
        .any(|suffix| host == *suffix || host.ends_with(&format!(".{suffix}")))
}

type Addresses = io::Result<Vec<SocketAddr>>;

async fn prefer_system(
    system: impl Future<Output = Addresses>,
    retry: impl Future<Output = Addresses>,
) -> Addresses {
    tokio::pin!(system);
    tokio::select! {
        biased;
        result = &mut system => result,
        result = async {
            sleep(SYSTEM_HEAD_START).await;
            retry.await
        } => match result {
            // A transient failure of both family queries cannot improve on
            // getaddrinfo. Its original connection deadline remains in force.
            Ok(addresses) if addresses.is_empty() => system.await,
            result => result,
        },
    }
}

async fn by_family(host: &str) -> Addresses {
    // Construct lazily: Directory can be built before the runtime starts.
    let dns = DnsResolver::builder()
        .with_system_defaults()
        .disable_fallback()
        .build();
    families(
        async { addresses(dns.lookup_ipv4(host, QUERY_LIMIT).await) },
        async { addresses(dns.lookup_ipv6(host, QUERY_LIMIT).await) },
    )
    .await
}

fn addresses(result: Result<impl Iterator<Item = IpAddr>, DnsError>) -> Addresses {
    match result {
        Ok(ips) => Ok(ips.map(|ip| SocketAddr::new(ip, 0)).collect()),
        Err(DnsError::NxDomain { .. }) => Err(io::ErrorKind::NotFound.into()),
        Err(_) => Ok(Vec::new()),
    }
}

async fn families(
    ipv4: impl Future<Output = Addresses>,
    ipv6: impl Future<Output = Addresses>,
) -> Addresses {
    tokio::pin!(ipv4, ipv6);
    tokio::select! {
        first = &mut ipv4 => complete(first?, ipv6).await,
        first = &mut ipv6 => complete(first?, ipv4).await,
    }
}

async fn complete(mut first: Vec<SocketAddr>, other: impl Future<Output = Addresses>) -> Addresses {
    if first.is_empty() {
        return other.await;
    }
    if let Ok(second) = timeout(FAMILY_WAIT, other).await {
        first.extend(second?);
    }
    Ok(first)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::future::{pending, ready};

    const V4: SocketAddr = SocketAddr::new(IpAddr::V4(std::net::Ipv4Addr::LOCALHOST), 0);
    const V6: SocketAddr = SocketAddr::new(IpAddr::V6(std::net::Ipv6Addr::LOCALHOST), 0);

    #[test]
    fn a_stalled_candidate_moves_back_once_without_pinning_stale_dns() {
        let resolver = GatewayDns::new("gateway.example.com");
        let mut initial = [V6, V4];
        resolver.order(&mut initial);
        assert_eq!(initial, [V6, V4]);
        assert!(resolver.try_another());
        assert!(resolver.try_another());
        resolver.order(&mut initial);
        assert_eq!(initial, [V4, V6]);
        let mut fresh = [V6, V4];
        resolver.order(&mut fresh);
        assert_eq!(fresh, [V6, V4]);
        assert!(resolver.try_another());
        let mut only = [V6];
        resolver.order(&mut only);
        assert_eq!(only, [V6]);
        assert!(!resolver.try_another());
    }

    #[tokio::test(start_paused = true)]
    async fn neither_stalled_family_blocks_the_other() {
        for (fast, slow) in [(V4, V6), (V6, V4)] {
            let lookup = |addr| async move {
                if addr == slow {
                    sleep(QUERY_LIMIT).await;
                }
                Ok(vec![addr])
            };
            let result = timeout(
                Duration::from_secs(1),
                prefer_system(pending(), families(lookup(V4), lookup(V6))),
            )
            .await
            .unwrap()
            .unwrap();
            assert_eq!(result, [fast]);
        }
    }

    #[tokio::test(start_paused = true)]
    async fn keep_both_families_and_respect_negative_answers() {
        let delayed = async {
            sleep(FAMILY_WAIT / 2).await;
            Ok(vec![V4])
        };
        assert_eq!(
            families(delayed, ready(Ok(vec![V6]))).await.unwrap(),
            [V6, V4]
        );
        let missing = || ready(Err(io::ErrorKind::NotFound.into()));
        assert_eq!(
            families(missing(), ready(Ok(vec![V6])))
                .await
                .unwrap_err()
                .kind(),
            io::ErrorKind::NotFound
        );
        assert_eq!(
            prefer_system(missing(), ready(Ok(vec![V4])))
                .await
                .unwrap_err()
                .kind(),
            io::ErrorKind::NotFound
        );
        assert_eq!(
            prefer_system(ready(Ok(vec![V4])), async {
                panic!("unnecessary DNS query")
            })
            .await
            .unwrap(),
            [V4]
        );
    }

    #[test]
    fn avoid_retrying_literals_and_private_names() {
        for host in [
            "localhost",
            "a.LOCALHOST.",
            "127.0.0.1",
            "::1",
            "[::1]",
            "server",
            "gateway.local",
            "pc.home.arpa",
        ] {
            assert!(!eligible(host));
        }
        assert!(eligible("gateway.example.org"));
    }
}
