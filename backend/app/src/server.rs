use std::future::Future;
use std::io;
use std::net::SocketAddr;
use std::time::Duration;

use axum::Router;
use hyper::server::conn::http1;
use hyper_util::rt::{TokioIo, TokioTimer};
use hyper_util::server::graceful::GracefulShutdown;
use hyper_util::service::TowerToHyperService;
use tokio::net::TcpListener;
use tokio::task::JoinSet;
use tower::Service;

pub const HEADER_READ_TIMEOUT: Duration = Duration::from_secs(10);
pub const SHUTDOWN_DEADLINE: Duration = Duration::from_secs(30);
const ACCEPT_RETRY: Duration = Duration::from_secs(1);

pub async fn serve(
    listener: TcpListener,
    router: Router,
    header_read_timeout: Duration,
    shutdown_deadline: Duration,
    shutdown: impl Future<Output = ()>,
) {
    let mut make_service = router.into_make_service_with_connect_info::<SocketAddr>();
    let graceful = GracefulShutdown::new();
    let mut builder = http1::Builder::new();
    builder
        .timer(TokioTimer::new())
        .header_read_timeout(header_read_timeout);
    let mut shutdown = std::pin::pin!(shutdown);
    let mut connections = JoinSet::new();

    loop {
        while connections.try_join_next().is_some() {}
        let (stream, remote) = tokio::select! {
            accepted = listener.accept() => match accepted {
                Ok(accepted) => accepted,
                Err(error) => {
                    accept_failed(error).await;
                    continue;
                }
            },
            () = &mut shutdown => break,
        };

        let Ok(service) = make_service.call(remote).await;
        let connection = graceful.watch(
            builder.serve_connection(TokioIo::new(stream), TowerToHyperService::new(service)),
        );
        connections.spawn(async move {
            if let Err(error) = connection.await {
                tracing::debug!(error = %error, "a connection ended with an error");
            }
        });
    }

    drop(listener);
    if tokio::time::timeout(shutdown_deadline, graceful.shutdown())
        .await
        .is_err()
    {
        tracing::warn!(
            connections = connections.len(),
            "closing the connections still open at the shutdown deadline"
        );
    }
    connections.shutdown().await;
}

async fn accept_failed(error: io::Error) {
    if matches!(
        error.kind(),
        io::ErrorKind::ConnectionRefused
            | io::ErrorKind::ConnectionAborted
            | io::ErrorKind::ConnectionReset
    ) {
        return;
    }
    tracing::error!(error = %error, "could not accept a connection");
    tokio::time::sleep(ACCEPT_RETRY).await;
}

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use axum::extract::ConnectInfo;
    use axum::routing::get;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpStream;
    use tokio::sync::oneshot;
    use tokio::task::JoinHandle;

    use super::*;

    const SHORT: Duration = Duration::from_millis(300);

    async fn peer(ConnectInfo(address): ConnectInfo<SocketAddr>) -> String {
        address.ip().to_string()
    }

    async fn slow() -> &'static str {
        tokio::time::sleep(SHORT).await;
        "finished"
    }

    async fn start() -> (SocketAddr, oneshot::Sender<()>, JoinHandle<()>) {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let router = Router::new()
            .route("/peer", get(peer))
            .route("/slow", get(slow));
        let (stop, stopped) = oneshot::channel::<()>();
        let server = tokio::spawn(serve(
            listener,
            router,
            SHORT,
            SHUTDOWN_DEADLINE,
            async move {
                let _ = stopped.await;
            },
        ));
        (address, stop, server)
    }

    async fn get_text(address: SocketAddr, path: &str) -> String {
        let mut stream = TcpStream::connect(address).await.unwrap();
        stream
            .write_all(
                format!("GET {path} HTTP/1.1\r\nHost: api\r\nConnection: close\r\n\r\n").as_bytes(),
            )
            .await
            .unwrap();
        let mut answer = String::new();
        stream.read_to_string(&mut answer).await.unwrap();
        answer
    }

    #[tokio::test]
    async fn a_request_sent_in_time_is_answered_with_the_peer_address() {
        let (address, _stop, _server) = start().await;

        let answer = get_text(address, "/peer").await;

        assert!(answer.starts_with("HTTP/1.1 200 OK"), "{answer}");
        assert!(answer.ends_with("127.0.0.1"), "{answer}");
    }

    #[tokio::test]
    async fn a_client_that_does_not_finish_its_headers_in_time_is_disconnected() {
        let (address, _stop, _server) = start().await;
        let mut stream = TcpStream::connect(address).await.unwrap();
        stream
            .write_all(b"GET /peer HTTP/1.1\r\nHost: api\r\n")
            .await
            .unwrap();
        let started = Instant::now();

        let mut answer = Vec::new();
        let closed =
            tokio::time::timeout(Duration::from_secs(20), stream.read_to_end(&mut answer)).await;

        assert!(matches!(closed, Ok(Ok(_))), "the connection stayed open");
        assert!(started.elapsed() >= SHORT - Duration::from_millis(50));
        assert!(!String::from_utf8_lossy(&answer).contains("200 OK"));
    }

    #[tokio::test]
    async fn a_client_that_sends_nothing_is_disconnected() {
        let (address, _stop, _server) = start().await;
        let mut stream = TcpStream::connect(address).await.unwrap();

        let mut answer = Vec::new();
        let closed =
            tokio::time::timeout(Duration::from_secs(20), stream.read_to_end(&mut answer)).await;

        assert!(matches!(closed, Ok(Ok(_))), "the connection stayed open");
    }

    #[tokio::test]
    async fn shutdown_finishes_the_request_in_progress_and_stops_accepting() {
        let (address, stop, server) = start().await;
        let in_progress = tokio::spawn(get_text(address, "/slow"));
        tokio::time::sleep(Duration::from_millis(100)).await;

        stop.send(()).unwrap();
        let answer = in_progress.await.unwrap();
        tokio::time::timeout(Duration::from_secs(20), server)
            .await
            .unwrap()
            .unwrap();

        assert!(answer.starts_with("HTTP/1.1 200 OK"), "{answer}");
        assert!(answer.ends_with("finished"), "{answer}");
        assert!(TcpStream::connect(address).await.is_err());
    }

    async fn start_with_header_timeout(
        header_read_timeout: Duration,
    ) -> (SocketAddr, oneshot::Sender<()>, JoinHandle<()>) {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let router = Router::new().route("/peer", get(peer)).route(
            "/ignores-the-body",
            axum::routing::post(|| async { "done" }),
        );
        let (stop, stopped) = oneshot::channel::<()>();
        let server = tokio::spawn(serve(
            listener,
            router,
            header_read_timeout,
            SHUTDOWN_DEADLINE,
            async move {
                let _ = stopped.await;
            },
        ));
        (address, stop, server)
    }

    async fn read_until(stream: &mut TcpStream, wanted: &str) -> String {
        let mut answer = String::new();
        let mut buffer = [0u8; 1024];
        while !answer.contains(wanted) {
            let read = tokio::time::timeout(Duration::from_secs(20), stream.read(&mut buffer))
                .await
                .expect("the answer did not arrive")
                .unwrap();
            assert!(
                read > 0,
                "the connection closed before {wanted:?}: {answer}"
            );
            answer.push_str(&String::from_utf8_lossy(&buffer[..read]));
        }
        answer
    }

    async fn closed_within(stream: &mut TcpStream, limit: Duration) -> bool {
        let mut rest = Vec::new();
        matches!(
            tokio::time::timeout(limit, stream.read_to_end(&mut rest)).await,
            Ok(Ok(_))
        )
    }

    #[tokio::test]
    async fn a_connection_left_idle_between_two_requests_is_closed_after_the_timeout() {
        let (address, _stop, _server) = start().await;
        let mut stream = TcpStream::connect(address).await.unwrap();
        stream
            .write_all(b"GET /peer HTTP/1.1\r\nHost: api\r\n\r\n")
            .await
            .unwrap();
        read_until(&mut stream, "127.0.0.1").await;
        let started = Instant::now();

        assert!(closed_within(&mut stream, Duration::from_secs(20)).await);

        assert!(started.elapsed() >= SHORT - Duration::from_millis(100));
    }

    #[tokio::test]
    async fn a_second_request_on_the_same_connection_is_answered_in_time() {
        let (address, _stop, _server) = start().await;
        let mut stream = TcpStream::connect(address).await.unwrap();

        for _ in 0..2 {
            stream
                .write_all(b"GET /peer HTTP/1.1\r\nHost: api\r\n\r\n")
                .await
                .unwrap();
            let answer = read_until(&mut stream, "127.0.0.1").await;
            assert!(answer.starts_with("HTTP/1.1 200 OK"), "{answer}");
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    }

    #[tokio::test]
    async fn shutdown_closes_a_connection_idle_between_requests_at_once() {
        let (address, stop, server) = start_with_header_timeout(Duration::from_secs(30)).await;
        let mut stream = TcpStream::connect(address).await.unwrap();
        stream
            .write_all(b"GET /peer HTTP/1.1\r\nHost: api\r\n\r\n")
            .await
            .unwrap();
        read_until(&mut stream, "127.0.0.1").await;

        stop.send(()).unwrap();

        assert!(closed_within(&mut stream, Duration::from_secs(20)).await);
        tokio::time::timeout(Duration::from_secs(20), server)
            .await
            .expect("the shutdown waited for an idle connection")
            .unwrap();
    }

    #[tokio::test]
    async fn shutdown_waits_for_a_client_with_half_a_request_no_longer_than_the_header_timeout() {
        let (address, stop, server) = start().await;
        let mut stream = TcpStream::connect(address).await.unwrap();
        stream
            .write_all(b"GET /peer HTTP/1.1\r\nHost: api\r\n")
            .await
            .unwrap();
        tokio::time::sleep(Duration::from_millis(50)).await;
        let started = Instant::now();

        stop.send(()).unwrap();

        tokio::time::timeout(Duration::from_secs(20), server)
            .await
            .expect("the shutdown waited past the header timeout")
            .unwrap();
        assert!(started.elapsed() < Duration::from_secs(15));
        assert!(closed_within(&mut stream, Duration::from_secs(20)).await);
    }

    #[tokio::test]
    async fn a_route_that_never_reads_a_slow_body_does_not_hold_the_connection() {
        let (address, _stop, _server) = start_with_header_timeout(Duration::from_secs(30)).await;
        let mut stream = TcpStream::connect(address).await.unwrap();
        stream
            .write_all(
                b"POST /ignores-the-body HTTP/1.1\r\nHost: api\r\nContent-Length: 100000\r\n\r\nabc",
            )
            .await
            .unwrap();

        let answer = read_until(&mut stream, "done").await;

        assert!(answer.starts_with("HTTP/1.1 200 OK"), "{answer}");
        assert!(
            closed_within(&mut stream, Duration::from_secs(20)).await,
            "the connection stayed open waiting for the rest of the body"
        );
    }

    #[tokio::test]
    async fn many_connections_that_send_nothing_are_all_closed() {
        let (address, _stop, _server) = start().await;
        let mut streams = Vec::new();
        for _ in 0..200 {
            streams.push(TcpStream::connect(address).await.unwrap());
        }

        for stream in &mut streams {
            assert!(closed_within(stream, Duration::from_secs(20)).await);
        }
    }

    #[tokio::test]
    async fn the_shutdown_deadline_closes_a_request_that_is_still_running() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let router = Router::new().route(
            "/endless",
            get(|| async {
                tokio::time::sleep(Duration::from_secs(60)).await;
                "never"
            }),
        );
        let (stop, stopped) = oneshot::channel::<()>();
        let server = tokio::spawn(serve(
            listener,
            router,
            SHORT,
            Duration::from_millis(200),
            async move {
                let _ = stopped.await;
            },
        ));
        let mut stream = TcpStream::connect(address).await.unwrap();
        stream
            .write_all(b"GET /endless HTTP/1.1\r\nHost: api\r\n\r\n")
            .await
            .unwrap();
        tokio::time::sleep(Duration::from_millis(100)).await;
        let started = Instant::now();

        stop.send(()).unwrap();

        tokio::time::timeout(Duration::from_secs(20), server)
            .await
            .expect("the shutdown waited past its deadline")
            .unwrap();
        assert!(started.elapsed() < Duration::from_secs(15));
        let mut answer = Vec::new();
        let closed =
            tokio::time::timeout(Duration::from_secs(20), stream.read_to_end(&mut answer)).await;
        assert!(closed.is_ok(), "the connection stayed open");
        assert!(!String::from_utf8_lossy(&answer).contains("never"));
    }

    async fn start_router(
        router: Router,
        shutdown_deadline: Duration,
    ) -> (SocketAddr, oneshot::Sender<()>, JoinHandle<()>) {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let (stop, stopped) = oneshot::channel::<()>();
        let server = tokio::spawn(serve(
            listener,
            router,
            Duration::from_secs(10),
            shutdown_deadline,
            async move {
                let _ = stopped.await;
            },
        ));
        (address, stop, server)
    }

    fn endless_download() -> axum::body::Body {
        axum::body::Body::from_stream(futures_util::stream::unfold((), |()| async {
            Some((Ok::<_, io::Error>(vec![b'z'; 64 * 1024]), ()))
        }))
    }

    #[tokio::test]
    async fn the_deadline_cuts_a_download_the_client_stopped_reading() {
        let router = Router::new().route("/zip", get(|| async { endless_download() }));
        let (address, stop, server) = start_router(router, Duration::from_millis(300)).await;
        let mut stream = TcpStream::connect(address).await.unwrap();
        stream
            .write_all(b"GET /zip HTTP/1.1\r\nHost: api\r\n\r\n")
            .await
            .unwrap();
        tokio::time::sleep(Duration::from_millis(300)).await;
        let started = Instant::now();

        stop.send(()).unwrap();

        tokio::time::timeout(Duration::from_secs(20), server)
            .await
            .expect("the shutdown waited for a client that stopped reading")
            .unwrap();
        assert!(started.elapsed() < Duration::from_secs(15));
        let mut received = 0usize;
        let mut buffer = vec![0u8; 64 * 1024];
        let ended = tokio::time::timeout(Duration::from_secs(10), async {
            loop {
                match stream.read(&mut buffer).await {
                    Ok(0) | Err(_) => break,
                    Ok(read) => received += read,
                }
            }
        })
        .await;
        assert!(ended.is_ok(), "the connection stayed open");
    }

    #[tokio::test]
    async fn the_deadline_cuts_an_upload_that_is_still_arriving() {
        let router = Router::new().route(
            "/upload",
            axum::routing::post(|body: axum::body::Bytes| async move { body.len().to_string() }),
        );
        let (address, stop, server) = start_router(router, Duration::from_millis(300)).await;
        let mut stream = TcpStream::connect(address).await.unwrap();
        stream
            .write_all(b"POST /upload HTTP/1.1\r\nHost: api\r\nContent-Length: 100000\r\n\r\nabc")
            .await
            .unwrap();
        tokio::time::sleep(Duration::from_millis(100)).await;
        let started = Instant::now();

        stop.send(()).unwrap();

        tokio::time::timeout(Duration::from_secs(20), server)
            .await
            .expect("the shutdown waited for an upload that never ends")
            .unwrap();
        assert!(started.elapsed() < Duration::from_secs(15));
        assert!(closed_within(&mut stream, Duration::from_secs(20)).await);
    }

    #[tokio::test]
    async fn a_download_that_ends_before_the_deadline_arrives_whole_after_the_stop() {
        let router = Router::new().route(
            "/zip",
            get(|| async {
                axum::body::Body::from_stream(futures_util::stream::unfold(
                    0u8,
                    |sent| async move {
                        if sent == 4 {
                            return None;
                        }
                        tokio::time::sleep(Duration::from_millis(100)).await;
                        Some((Ok::<_, io::Error>(format!("part {sent};")), sent + 1))
                    },
                ))
            }),
        );
        let (address, stop, server) = start_router(router, Duration::from_secs(5)).await;
        let mut stream = TcpStream::connect(address).await.unwrap();
        stream
            .write_all(b"GET /zip HTTP/1.1\r\nHost: api\r\nConnection: close\r\n\r\n")
            .await
            .unwrap();
        tokio::time::sleep(Duration::from_millis(150)).await;

        stop.send(()).unwrap();

        let mut answer = String::new();
        stream.read_to_string(&mut answer).await.unwrap();
        tokio::time::timeout(Duration::from_secs(20), server)
            .await
            .unwrap()
            .unwrap();
        for part in 0..4 {
            assert!(answer.contains(&format!("part {part};")), "{answer}");
        }
        assert!(answer.ends_with("0\r\n\r\n"), "{answer}");
    }

    #[tokio::test]
    async fn the_shutdown_returns_at_once_when_no_connection_is_open() {
        let (_, stop, server) = start_router(Router::new(), Duration::from_secs(30)).await;
        let started = Instant::now();

        stop.send(()).unwrap();

        tokio::time::timeout(Duration::from_secs(20), server)
            .await
            .unwrap()
            .unwrap();
        assert!(started.elapsed() < Duration::from_secs(5));
    }

    #[test]
    fn the_shutdown_waits_thirty_seconds_at_most() {
        assert_eq!(SHUTDOWN_DEADLINE, Duration::from_secs(30));
    }
}
