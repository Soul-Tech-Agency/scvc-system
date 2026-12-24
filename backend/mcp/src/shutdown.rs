use std::future::{Future, IntoFuture};
use std::io;
use std::net::SocketAddr;
use std::time::Duration;

use axum::Router;
use tokio::net::TcpListener;
use tokio_util::sync::CancellationToken;
use tokio_util::task::TaskTracker;

pub const DEADLINE: Duration = Duration::from_secs(35);

#[derive(Clone, Default)]
pub struct Work {
    pub calls: TaskTracker,
    pub stopping: CancellationToken,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Stop {
    Finished,
    Cut,
}

pub async fn serve(
    listener: TcpListener,
    router: Router,
    streams: CancellationToken,
    work: Work,
    deadline: Duration,
    signal: impl Future<Output = ()> + Send + 'static,
) -> io::Result<Stop> {
    let stopping = work.stopping.clone();
    let server = axum::serve(
        listener,
        router.into_make_service_with_connect_info::<SocketAddr>(),
    )
    .with_graceful_shutdown(async move {
        signal.await;
        stopping.cancel();
    })
    .into_future();
    let finished = async {
        server.await?;
        work.calls.close();
        work.calls.wait().await;
        Ok(Stop::Finished)
    };
    let expired = async {
        work.stopping.cancelled().await;
        tokio::time::sleep(deadline).await;
    };

    let stop = tokio::select! {
        stop = finished => stop,
        () = expired => {
            tracing::warn!("closing the calls still in progress at the shutdown deadline");
            Ok(Stop::Cut)
        }
    };
    streams.cancel();
    stop
}

#[cfg(unix)]
pub fn signal() -> io::Result<impl Future<Output = ()> + Send + 'static> {
    use tokio::signal::unix::{SignalKind, signal};

    let mut interrupt = signal(SignalKind::interrupt())?;
    let mut terminate = signal(SignalKind::terminate())?;
    Ok(async move {
        tokio::select! {
            _ = interrupt.recv() => {}
            _ = terminate.recv() => {}
        }
        tracing::info!("shutting down: finishing the calls in progress");
    })
}

#[cfg(windows)]
pub fn signal() -> io::Result<impl Future<Output = ()> + Send + 'static> {
    let mut interrupt = tokio::signal::windows::ctrl_c()?;
    Ok(async move {
        interrupt.recv().await;
        tracing::info!("shutting down: finishing the calls in progress");
    })
}

#[cfg(test)]
mod tests {
    use axum::routing::get;
    use tokio::sync::mpsc;

    use super::*;

    const SHORT: Duration = Duration::from_millis(200);

    async fn stop(router: Router, work: &Work, started: impl AsyncFnOnce(SocketAddr)) -> Stop {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let streams = CancellationToken::new();
        let stop = CancellationToken::new();
        let server = tokio::spawn(serve(
            listener,
            router,
            streams.clone(),
            work.clone(),
            SHORT,
            stop.clone().cancelled_owned(),
        ));
        started(address).await;
        assert!(!streams.is_cancelled());

        stop.cancel();

        let ended = tokio::time::timeout(Duration::from_secs(10), server)
            .await
            .expect("the server is still waiting")
            .unwrap()
            .unwrap();
        assert!(streams.is_cancelled());
        assert!(work.stopping.is_cancelled());
        ended
    }

    #[tokio::test]
    async fn an_idle_server_stops_with_nothing_cut() {
        let ended = stop(Router::new(), &Work::default(), async |_| {}).await;
        assert_eq!(ended, Stop::Finished);
    }

    #[tokio::test]
    async fn a_call_that_never_ends_does_not_hold_the_stop_past_the_deadline() {
        let (entered, mut started) = mpsc::unbounded_channel();
        let router = Router::new().route(
            "/stuck",
            get(move || {
                entered.send(()).unwrap();
                std::future::pending::<()>()
            }),
        );
        let ended = stop(router, &Work::default(), async |address| {
            tokio::spawn(reqwest::get(format!("http://{address}/stuck")));
            started.recv().await.unwrap();
        })
        .await;
        assert_eq!(ended, Stop::Cut);
    }

    #[tokio::test]
    async fn a_call_without_its_client_does_not_hold_the_stop_past_the_deadline() {
        let work = Work::default();
        work.calls.spawn(std::future::pending::<()>());
        let ended = stop(Router::new(), &work, async |_| {}).await;
        assert_eq!(ended, Stop::Cut);
    }
}
