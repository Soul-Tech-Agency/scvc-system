use bytes::Bytes;
use shared_kernel::photo::preview_of;
use shared_kernel::{RepositoryError, UseCaseError};
use tokio::sync::Semaphore;

static DECODES: Semaphore = Semaphore::const_new(2);

async fn decode_with<T: Send + 'static>(
    permits: &'static Semaphore,
    work: impl FnOnce() -> T + Send + 'static,
) -> Result<T, UseCaseError> {
    let decoding = permits
        .acquire()
        .await
        .map_err(|error| RepositoryError::Unexpected(Box::new(error)))?;
    Ok(tokio::task::spawn_blocking(move || {
        let _decoding = decoding;
        work()
    })
    .await
    .map_err(|error| RepositoryError::Unexpected(Box::new(error)))?)
}

pub async fn preview(photo: Bytes) -> Result<Vec<u8>, UseCaseError> {
    Ok(decode_with(&DECODES, move || preview_of(&photo)).await??)
}

#[cfg(test)]
pub(crate) mod tests {
    use std::io::Cursor;

    use image::{DynamicImage, ImageFormat, RgbImage};

    use super::*;

    pub fn photo(width: u32, height: u32, format: ImageFormat) -> Vec<u8> {
        let mut bytes = Vec::new();
        DynamicImage::ImageRgb8(RgbImage::new(width, height))
            .write_to(&mut Cursor::new(&mut bytes), format)
            .unwrap();
        bytes
    }

    #[tokio::test]
    async fn a_third_decode_waits_for_one_of_the_two_running() {
        static PERMITS: Semaphore = Semaphore::const_new(2);
        let started = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let gated = |release: std::sync::mpsc::Receiver<()>| {
            let started = started.clone();
            decode_with(&PERMITS, move || {
                started.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                let _ = release.recv();
            })
        };
        let (first_tx, first_rx) = std::sync::mpsc::channel::<()>();
        let (second_tx, second_rx) = std::sync::mpsc::channel::<()>();
        let (third_tx, third_rx) = std::sync::mpsc::channel::<()>();
        let first = tokio::spawn(gated(first_rx));
        let second = tokio::spawn(gated(second_rx));
        while started.load(std::sync::atomic::Ordering::SeqCst) < 2 {
            tokio::task::yield_now().await;
        }
        let third = tokio::spawn(gated(third_rx));

        tokio::time::sleep(std::time::Duration::from_millis(200)).await;
        assert_eq!(started.load(std::sync::atomic::Ordering::SeqCst), 2);
        assert!(!third.is_finished());
        first_tx.send(()).unwrap();
        first.await.unwrap().unwrap();
        while started.load(std::sync::atomic::Ordering::SeqCst) < 3 {
            tokio::task::yield_now().await;
        }
        second_tx.send(()).unwrap();
        third_tx.send(()).unwrap();
        second.await.unwrap().unwrap();
        third.await.unwrap().unwrap();
    }

    #[tokio::test]
    async fn an_abandoned_request_keeps_its_permit_until_the_decode_ends() {
        static PERMITS: Semaphore = Semaphore::const_new(1);
        let (started_tx, started_rx) = tokio::sync::oneshot::channel();
        let (release_tx, release_rx) = std::sync::mpsc::channel::<()>();
        let request = tokio::spawn(decode_with(&PERMITS, move || {
            let _ = started_tx.send(());
            let _ = release_rx.recv();
        }));

        started_rx.await.unwrap();
        request.abort();
        let _ = request.await;
        assert_eq!(PERMITS.available_permits(), 0);

        release_tx.send(()).unwrap();
        let freed = tokio::time::timeout(std::time::Duration::from_secs(5), PERMITS.acquire())
            .await
            .unwrap()
            .unwrap();
        drop(freed);
    }
}
