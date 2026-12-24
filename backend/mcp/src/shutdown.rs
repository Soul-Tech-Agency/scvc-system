use std::future::{Future, IntoFuture};
use std::io;
use std::net::SocketAddr;
use std::time::Duration;

use axum::Router;
use tokio::net::TcpListener;
use tokio_util::sync::CancellationToken;

pub const DEADLINE: Duration = Duration::from_secs(30);

pub async fn serve(
    listener: TcpListener,
    router: Router,
    calls: CancellationToken,
    deadline: Duration,
    signal: impl Future<Output = ()> + Send + 'static,
) -> io::Result<()> {
    let stopping = CancellationToken::new();
    let stop = stopping.clone();
    let server = axum::serve(
        listener,
        router.into_make_service_with_connect_info::<SocketAddr>(),
    )
    .with_graceful_shutdown(async move {
        signal.await;
        stop.cancel();
    })
    .into_future();
    let expired = async {
        stopping.cancelled().await;
        tokio::time::sleep(deadline).await;
    };

    let ended = tokio::select! {
        ended = server => ended,
        () = expired => {
            tracing::warn!("closing the calls still in progress at the shutdown deadline");
            Ok(())
        }
    };
    calls.cancel();
    ended
}

pub async fn signal() {
    let interrupt = async {
        if let Err(error) = tokio::signal::ctrl_c().await {
            tracing::error!(error = %error, "could not listen to ctrl-c");
            std::future::pending::<()>().await;
        }
    };

    #[cfg(unix)]
    let terminate = async {
        match tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) {
            Ok(mut signal) => {
                signal.recv().await;
            }
            Err(error) => {
                tracing::error!(error = %error, "could not listen to SIGTERM");
                std::future::pending::<()>().await;
            }
        }
    };

    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();

    tokio::select! {
        _ = interrupt => {}
        _ = terminate => {}
    }

    tracing::info!("shutting down: finishing the calls in progress");
}

#[cfg(test)]
mod tests {
    use axum::routing::get;
    use tokio::sync::mpsc;

    use super::*;

    #[tokio::test]
    async fn a_call_that_never_ends_does_not_hold_the_stop_past_the_deadline() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let (entered, mut started) = mpsc::unbounded_channel();
        let router = Router::new().route(
            "/stuck",
            get(move || {
                entered.send(()).unwrap();
                std::future::pending::<()>()
            }),
        );
        let calls = CancellationToken::new();
        let stop = CancellationToken::new();
        let server = tokio::spawn(serve(
            listener,
            router,
            calls.clone(),
            Duration::from_millis(200),
            stop.clone().cancelled_owned(),
        ));
        let call = tokio::spawn(reqwest::get(format!("http://{address}/stuck")));
        started.recv().await.unwrap();
        assert!(!calls.is_cancelled());

        stop.cancel();

        tokio::time::timeout(Duration::from_secs(10), server)
            .await
            .expect("the server is still waiting for the call")
            .unwrap()
            .unwrap();
        assert!(calls.is_cancelled());
        call.abort();
    }
}
