use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use axum::body::Body;
use axum::extract::{Request, State};
use axum::http::Method;
use axum::middleware::Next;
use axum::response::Response;
use bytes::Bytes;
use futures_util::StreamExt;

const FILE_PART: &[u8] = b"name=\"file\"";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TargetRoute {
    Documents,
    DocumentReplace,
    ContractAttachments,
    PartnerContractAttachments,
    ServiceContractAttachments,
    PayrollRunDocuments,
    ObservationAttachments,
}

/// What the part pool did since its last log line (ADR 0029 D6), and how many requests still
/// brought a whole file to each route that takes a file sent in parts.
pub struct UploadMeter {
    in_flight: AtomicU64,
    peak: AtomicU64,
    busy: AtomicU64,
    parts: AtomicU64,
    single_requests: [AtomicU64; 7],
    since: Mutex<Option<Instant>>,
}

pub static METER: UploadMeter = UploadMeter::new();

#[derive(Debug, PartialEq, Eq)]
pub struct Window {
    pub lasted: Duration,
    pub peak: u64,
    pub busy: u64,
    pub parts: u64,
    single_requests: [u64; 7],
}

impl Window {
    pub fn single_requests(&self, route: TargetRoute) -> u64 {
        self.single_requests[route as usize]
    }
}

pub struct InFlight<'a>(&'a UploadMeter);

impl Drop for InFlight<'_> {
    fn drop(&mut self) {
        self.0.in_flight.fetch_sub(1, Ordering::Relaxed);
    }
}

impl UploadMeter {
    pub const fn new() -> Self {
        Self {
            in_flight: AtomicU64::new(0),
            peak: AtomicU64::new(0),
            busy: AtomicU64::new(0),
            parts: AtomicU64::new(0),
            single_requests: [const { AtomicU64::new(0) }; 7],
            since: Mutex::new(None),
        }
    }

    pub fn enter(&self) -> InFlight<'_> {
        let in_flight = self.in_flight.fetch_add(1, Ordering::Relaxed) + 1;
        self.peak.fetch_max(in_flight, Ordering::Relaxed);
        InFlight(self)
    }

    pub fn refused(&self) {
        self.busy.fetch_add(1, Ordering::Relaxed);
    }

    pub fn received(&self) {
        self.parts.fetch_add(1, Ordering::Relaxed);
    }

    /// The counts since the last call, which start over. The first window lasts `at_first`.
    pub fn take_window(&self, at_first: Duration) -> Window {
        let since = self
            .since
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .replace(Instant::now());
        Window {
            lasted: since.map_or(at_first, |since| since.elapsed()),
            peak: self
                .peak
                .swap(self.in_flight.load(Ordering::Relaxed), Ordering::Relaxed),
            busy: self.busy.swap(0, Ordering::Relaxed),
            parts: self.parts.swap(0, Ordering::Relaxed),
            single_requests: self
                .single_requests
                .each_ref()
                .map(|count| count.swap(0, Ordering::Relaxed)),
        }
    }
}

fn target_route(method: &Method, path: &str) -> Option<TargetRoute> {
    if method != Method::POST {
        return None;
    }
    if path == "/documents" {
        return Some(TargetRoute::Documents);
    }
    [
        ("/documents/", "/replace", TargetRoute::DocumentReplace),
        (
            "/contracts/",
            "/attachments",
            TargetRoute::ContractAttachments,
        ),
        (
            "/partner-contracts/",
            "/attachments",
            TargetRoute::PartnerContractAttachments,
        ),
        (
            "/service-contracts/",
            "/attachments",
            TargetRoute::ServiceContractAttachments,
        ),
        (
            "/payroll/runs/",
            "/documents",
            TargetRoute::PayrollRunDocuments,
        ),
        (
            "/observations/",
            "/attachments",
            TargetRoute::ObservationAttachments,
        ),
    ]
    .into_iter()
    .find(|(prefix, suffix, _)| {
        path.strip_prefix(prefix)
            .and_then(|rest| rest.strip_suffix(suffix))
            .is_some_and(|id| !id.is_empty() && !id.contains('/'))
    })
    .map(|(_, _, route)| route)
}

#[derive(Default)]
struct FilePartSearch {
    tail: Vec<u8>,
    found: bool,
}

impl FilePartSearch {
    /// Whether `chunk` completes the first header of a `file` part.
    fn finds_in(&mut self, chunk: &[u8]) -> bool {
        if self.found {
            return false;
        }
        let holds = |bytes: &[u8]| {
            bytes
                .windows(FILE_PART.len())
                .any(|window| window == FILE_PART)
        };
        let edge = FILE_PART.len() - 1;
        self.tail.extend_from_slice(&chunk[..chunk.len().min(edge)]);
        self.found = holds(&self.tail) || holds(chunk);
        if chunk.len() >= edge {
            self.tail.clear();
            self.tail.extend_from_slice(&chunk[chunk.len() - edge..]);
        } else {
            let old = self.tail.len().saturating_sub(edge);
            self.tail.drain(..old);
        }
        self.found
    }
}

/// Counts the requests that bring the whole file, as their body is read: the evidence for
/// removing the `file` part of each route (ADR 0029 S4).
pub async fn count_single_requests(
    State(meter): State<&'static UploadMeter>,
    request: Request,
    next: Next,
) -> Response {
    let Some(route) = target_route(request.method(), request.uri().path()) else {
        return next.run(request).await;
    };
    let mut search = FilePartSearch::default();
    let request = request.map(|body| {
        Body::from_stream(
            body.into_data_stream()
                .inspect(move |chunk: &Result<Bytes, _>| {
                    if let Ok(chunk) = chunk
                        && search.finds_in(chunk)
                    {
                        meter.single_requests[route as usize].fetch_add(1, Ordering::Relaxed);
                    }
                }),
        )
    });
    next.run(request).await
}

#[cfg(test)]
mod tests {
    use axum::Router;
    use axum::routing::post;
    use tower::ServiceExt;

    use super::*;

    const ID: &str = "0192f1c2-7a3b-7c4d-8e5f-60718293a4b5";

    fn meter() -> &'static UploadMeter {
        Box::leak(Box::new(UploadMeter::new()))
    }

    async fn send(meter: &'static UploadMeter, path: &str, chunks: &[&'static str]) -> Bytes {
        let router = Router::new()
            .fallback(post(|body: Bytes| async { body }))
            .layer(axum::middleware::from_fn_with_state(
                meter,
                count_single_requests,
            ));
        let chunks: Vec<_> = chunks
            .iter()
            .map(|chunk| Ok::<_, std::io::Error>(Bytes::from_static(chunk.as_bytes())))
            .collect();
        let request = Request::post(path)
            .body(Body::from_stream(futures_util::stream::iter(chunks)))
            .unwrap();
        let response = router.oneshot(request).await.unwrap();
        axum::body::to_bytes(response.into_body(), usize::MAX)
            .await
            .unwrap()
    }

    #[test]
    fn the_peak_and_the_counts_start_over_at_each_window() {
        let meter = UploadMeter::new();
        let first = meter.enter();
        let second = meter.enter();
        drop(first);
        meter.refused();
        meter.received();

        let window = meter.take_window(Duration::from_secs(300));
        assert_eq!(window.lasted, Duration::from_secs(300));
        assert_eq!((window.peak, window.busy, window.parts), (2, 1, 1));

        let window = meter.take_window(Duration::from_secs(300));
        assert!(window.lasted < Duration::from_secs(300));
        assert_eq!((window.peak, window.busy, window.parts), (1, 0, 0));
        drop(second);
        meter.take_window(Duration::ZERO);
        assert_eq!(meter.take_window(Duration::ZERO).peak, 0);
    }

    #[test]
    fn only_the_routes_that_take_a_file_in_parts_are_counted() {
        for (path, route) in [
            ("/documents".to_string(), TargetRoute::Documents),
            (
                format!("/documents/{ID}/replace"),
                TargetRoute::DocumentReplace,
            ),
            (
                format!("/contracts/{ID}/attachments"),
                TargetRoute::ContractAttachments,
            ),
            (
                format!("/partner-contracts/{ID}/attachments"),
                TargetRoute::PartnerContractAttachments,
            ),
            (
                format!("/service-contracts/{ID}/attachments"),
                TargetRoute::ServiceContractAttachments,
            ),
            (
                format!("/payroll/runs/{ID}/documents"),
                TargetRoute::PayrollRunDocuments,
            ),
            (
                format!("/observations/{ID}/attachments"),
                TargetRoute::ObservationAttachments,
            ),
        ] {
            assert_eq!(target_route(&Method::POST, &path), Some(route), "{path}");
            assert_eq!(target_route(&Method::GET, &path), None, "{path}");
        }
        for path in [
            "/documents/xml-preview",
            "/documents//replace",
            "/payroll/imports",
            "/invoices",
        ] {
            assert_eq!(target_route(&Method::POST, path), None, "{path}");
        }
    }

    #[tokio::test]
    async fn a_request_with_a_file_part_counts_once_and_its_body_arrives_whole() {
        let meter = meter();
        let whole =
            "form-data; name=\"type\"\r\n\r\nother; name=\"file\"; filename=\"a\" name=\"file\"";
        for chunks in [
            &[whole][..],
            &[
                "; na",
                "m",
                "e=\"fi",
                "le\"; filename=\"a\"",
                " name=\"file\"",
            ],
        ] {
            let sent: String = chunks.concat();
            assert_eq!(send(meter, "/documents", chunks).await, sent.as_bytes());
        }

        let window = meter.take_window(Duration::ZERO);
        assert_eq!(window.single_requests(TargetRoute::Documents), 2);
        assert_eq!(window.single_requests(TargetRoute::DocumentReplace), 0);
        let again = meter.take_window(Duration::ZERO);
        assert_eq!(again.single_requests(TargetRoute::Documents), 0);
    }

    #[tokio::test]
    async fn a_request_with_a_file_sent_in_parts_does_not_count() {
        let meter = meter();
        let form =
            "form-data; name=\"upload_id\"\r\n\r\n1\r\nform-data; name=\"file_name\"\r\n\r\na";
        send(meter, "/documents", &[form]).await;
        send(meter, "/invoices", &["name=\"file\""]).await;

        let window = meter.take_window(Duration::ZERO);
        assert_eq!(window.single_requests, [0; 7]);
    }
}
