use std::sync::Arc;
use std::time::{Duration, Instant};

use async_trait::async_trait;
use shared_kernel::UseCaseError;
use tokio::sync::Mutex;
use weighing::{SCALE_PROGRAM_SERVICE, ScaleProgramManifest, ScaleProgramSource};

/// How long a `Published` or `NotPublished` answer is served without asking the
/// downloads host again. A new release shows up within this time.
const TTL: Duration = Duration::from_secs(45);
/// How long a failure is served, so a slow or down host is not hit by every request.
const FAILURE_TTL: Duration = Duration::from_secs(10);

enum Outcome {
    Manifest(ScaleProgramManifest),
    Failed,
}

struct Entry {
    expires_at: Instant,
    outcome: Outcome,
}

/// Remembers the downloads host's answer for every caller (the manifest is
/// public and carries no company data). One request at a time reads the host:
/// the others wait for it and share its answer, so a burst makes one call.
pub struct CachedScaleProgramSource {
    inner: Arc<dyn ScaleProgramSource>,
    ttl: Duration,
    failure_ttl: Duration,
    entry: Mutex<Option<Entry>>,
}

impl CachedScaleProgramSource {
    pub fn new(inner: Arc<dyn ScaleProgramSource>) -> Self {
        Self::with_ttls(inner, TTL, FAILURE_TTL)
    }

    fn with_ttls(inner: Arc<dyn ScaleProgramSource>, ttl: Duration, failure_ttl: Duration) -> Self {
        Self {
            inner,
            ttl,
            failure_ttl,
            entry: Mutex::new(None),
        }
    }

    async fn latest_at(&self, now: Instant) -> Result<ScaleProgramManifest, UseCaseError> {
        let mut entry = self.entry.lock().await;
        if let Some(cached) = entry.as_ref().filter(|cached| now < cached.expires_at) {
            return match &cached.outcome {
                Outcome::Manifest(manifest) => Ok(manifest.clone()),
                Outcome::Failed => Err(recent_failure()),
            };
        }
        match self.inner.latest().await {
            Ok(manifest) => {
                *entry = Some(Entry {
                    expires_at: now + self.ttl,
                    outcome: Outcome::Manifest(manifest.clone()),
                });
                Ok(manifest)
            }
            Err(error) => {
                *entry = Some(Entry {
                    expires_at: now + self.failure_ttl,
                    outcome: Outcome::Failed,
                });
                Err(error)
            }
        }
    }
}

#[async_trait]
impl ScaleProgramSource for CachedScaleProgramSource {
    async fn latest(&self) -> Result<ScaleProgramManifest, UseCaseError> {
        self.latest_at(Instant::now()).await
    }
}

fn recent_failure() -> UseCaseError {
    UseCaseError::Gateway {
        service: SCALE_PROGRAM_SERVICE,
        source: "the downloads host failed a moment ago".into(),
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use super::*;

    struct Counting {
        calls: AtomicUsize,
        answer: fn(usize) -> Result<ScaleProgramManifest, UseCaseError>,
    }

    impl Counting {
        fn new(answer: fn(usize) -> Result<ScaleProgramManifest, UseCaseError>) -> Arc<Self> {
            Arc::new(Self {
                calls: AtomicUsize::new(0),
                answer,
            })
        }

        fn calls(&self) -> usize {
            self.calls.load(Ordering::SeqCst)
        }
    }

    #[async_trait]
    impl ScaleProgramSource for Counting {
        async fn latest(&self) -> Result<ScaleProgramManifest, UseCaseError> {
            let call = self.calls.fetch_add(1, Ordering::SeqCst);
            tokio::task::yield_now().await;
            (self.answer)(call)
        }
    }

    fn published(call: usize) -> Result<ScaleProgramManifest, UseCaseError> {
        Ok(ScaleProgramManifest::Published {
            base_url: "https://downloads.example.com".into(),
            body: call.to_string().into_bytes(),
        })
    }

    fn not_published(_: usize) -> Result<ScaleProgramManifest, UseCaseError> {
        Ok(ScaleProgramManifest::NotPublished)
    }

    fn failing(_: usize) -> Result<ScaleProgramManifest, UseCaseError> {
        Err(UseCaseError::Gateway {
            service: SCALE_PROGRAM_SERVICE,
            source: "boom".into(),
        })
    }

    fn cache(inner: &Arc<Counting>) -> CachedScaleProgramSource {
        CachedScaleProgramSource::new(inner.clone())
    }

    #[tokio::test]
    async fn reads_within_the_ttl_call_the_host_once() {
        let host = Counting::new(published);
        let cache = cache(&host);
        let start = Instant::now();

        let first = cache.latest_at(start).await.unwrap();
        let second = cache
            .latest_at(start + TTL - Duration::from_secs(1))
            .await
            .unwrap();

        assert_eq!(first, second);
        assert_eq!(host.calls(), 1);
    }

    #[tokio::test]
    async fn after_the_ttl_the_host_is_read_again() {
        let host = Counting::new(published);
        let cache = cache(&host);
        let start = Instant::now();

        let first = cache.latest_at(start).await.unwrap();
        let second = cache.latest_at(start + TTL).await.unwrap();

        assert_ne!(first, second);
        assert_eq!(host.calls(), 2);
    }

    #[tokio::test]
    async fn not_published_is_cached_too() {
        let host = Counting::new(not_published);
        let cache = cache(&host);
        let start = Instant::now();

        for offset in [0, 20, 44] {
            let answer = cache.latest_at(start + Duration::from_secs(offset)).await;
            assert_eq!(answer.unwrap(), ScaleProgramManifest::NotPublished);
        }
        assert_eq!(host.calls(), 1);
    }

    #[tokio::test]
    async fn a_failure_is_served_for_ten_seconds_then_retried() {
        let host = Counting::new(failing);
        let cache = cache(&host);
        let start = Instant::now();

        assert!(cache.latest_at(start).await.is_err());
        let again = cache.latest_at(start + Duration::from_secs(9)).await;
        assert!(matches!(again, Err(UseCaseError::Gateway { .. })));
        assert_eq!(host.calls(), 1);

        assert!(cache.latest_at(start + FAILURE_TTL).await.is_err());
        assert_eq!(host.calls(), 2);
    }

    #[tokio::test]
    async fn a_success_after_a_failure_replaces_it() {
        fn flaky(call: usize) -> Result<ScaleProgramManifest, UseCaseError> {
            if call == 0 {
                failing(call)
            } else {
                published(call)
            }
        }
        let host = Counting::new(flaky);
        let cache = cache(&host);
        let start = Instant::now();

        assert!(cache.latest_at(start).await.is_err());
        assert!(cache.latest_at(start + FAILURE_TTL).await.is_ok());
        assert!(
            cache
                .latest_at(start + FAILURE_TTL + TTL - Duration::from_secs(1))
                .await
                .is_ok()
        );
        assert_eq!(host.calls(), 2);
    }

    #[tokio::test]
    async fn ten_concurrent_reads_make_one_call() {
        let host = Counting::new(published);
        let cache = Arc::new(cache(&host));

        let reads: Vec<_> = (0..10)
            .map(|_| {
                let cache = cache.clone();
                tokio::spawn(async move { cache.latest().await })
            })
            .collect();
        for read in reads {
            assert!(read.await.unwrap().is_ok());
        }

        assert_eq!(host.calls(), 1);
    }

    #[tokio::test]
    async fn ten_concurrent_reads_of_a_failing_host_make_one_call() {
        let host = Counting::new(failing);
        let cache = Arc::new(cache(&host));

        let reads: Vec<_> = (0..10)
            .map(|_| {
                let cache = cache.clone();
                tokio::spawn(async move { cache.latest().await })
            })
            .collect();
        for read in reads {
            assert!(read.await.unwrap().is_err());
        }

        assert_eq!(host.calls(), 1);
    }
}
