use super::*;
use axum::Router;
use hyper_util::{
    rt::{TokioIo, TokioTimer},
    service::TowerToHyperService,
};
use std::{net::SocketAddr, path::PathBuf, time::Duration};
use tokio::sync::Semaphore;

pub(super) async fn run(
    app: Router,
    listen: SocketAddr,
    socket: Option<PathBuf>,
    root: &Path,
    #[cfg(unix)] local: Option<(loopback::Listener, Directory, Arc<relay::Rooms>)>,
) -> anyhow::Result<()> {
    if let Some(path) = socket {
        #[cfg(unix)]
        {
            let (listener, _guard) = socket::bind(&path, root).await?;
            if let Some((local, directory, rooms)) = local {
                let _route = local.publish(path.parent().expect("private socket directory"))?;
                let (tcp, only_relay) = local.into_parts(directory, rooms);
                return tokio::select! {
                    result=accept(listener,app)=>result,
                    result=accept(tcp,only_relay)=>result,
                };
            }
            return accept(listener, app).await;
        }
        #[cfg(not(unix))]
        {
            let _ = (path, root);
            anyhow::bail!("Unix sockets are unavailable on this platform")
        }
    }
    accept(tokio::net::TcpListener::bind(listen).await?, app).await
}

pub(super) async fn accept(
    mut listener: impl axum::serve::Listener,
    app: Router,
) -> anyhow::Result<()> {
    let connections = Arc::new(Semaphore::new(256));
    loop {
        let permit = connections.clone().acquire_owned().await?;
        let (stream, _) = listener.accept().await;
        let service = TowerToHyperService::new(app.clone());
        tokio::spawn(async move {
            let _permit = permit;
            let mut http = hyper::server::conn::http1::Builder::new();
            http.timer(TokioTimer::new())
                .max_headers(64)
                .max_buf_size(32768)
                .header_read_timeout(Duration::from_secs(10));
            let serving = http
                .serve_connection(TokioIo::new(stream), service)
                .with_upgrades();
            let _ = tokio::time::timeout(Duration::from_secs(300), serving).await;
        });
    }
}
