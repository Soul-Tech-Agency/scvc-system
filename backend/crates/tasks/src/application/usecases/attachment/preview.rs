use std::io::Cursor;

use bytes::Bytes;
use image::codecs::jpeg::JpegEncoder;
use image::{DynamicImage, ImageReader, Limits};
use shared_kernel::{DomainError, RepositoryError, UseCaseError};
use tokio::sync::Semaphore;

const PREVIEW_SIDE: u32 = 320;
const PREVIEW_QUALITY: u8 = 80;
const MAX_SIDE: u32 = 6_000;
const MAX_ALLOC: u64 = 96 * 1024 * 1024;

static DECODES: Semaphore = Semaphore::const_new(2);

fn unreadable() -> DomainError {
    DomainError::Invalid {
        field: "file",
        message: "Não foi possível ler esta foto. Envie em JPG ou PNG.".to_string(),
    }
}

pub fn preview_of(photo: &[u8]) -> Result<Vec<u8>, DomainError> {
    let mut reader = ImageReader::new(Cursor::new(photo))
        .with_guessed_format()
        .map_err(|_| unreadable())?;
    let mut limits = Limits::default();
    limits.max_image_width = Some(MAX_SIDE);
    limits.max_image_height = Some(MAX_SIDE);
    limits.max_alloc = Some(MAX_ALLOC);
    reader.limits(limits);
    let image = reader.decode().map_err(|_| unreadable())?;
    let preview = DynamicImage::ImageRgb8(image.thumbnail(PREVIEW_SIDE, PREVIEW_SIDE).to_rgb8());
    let mut jpeg = Vec::new();
    preview
        .write_with_encoder(JpegEncoder::new_with_quality(&mut jpeg, PREVIEW_QUALITY))
        .map_err(|_| unreadable())?;
    Ok(jpeg)
}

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
    use image::{ImageFormat, RgbImage};

    use super::*;

    pub fn photo(width: u32, height: u32, format: ImageFormat) -> Vec<u8> {
        let mut bytes = Vec::new();
        DynamicImage::ImageRgb8(RgbImage::new(width, height))
            .write_to(&mut Cursor::new(&mut bytes), format)
            .unwrap();
        bytes
    }

    #[test]
    fn a_preview_is_a_jpeg_of_320_px_on_the_long_side() {
        for format in [ImageFormat::Jpeg, ImageFormat::Png, ImageFormat::WebP] {
            let preview = preview_of(&photo(2048, 1536, format)).unwrap();

            let image = image::load_from_memory(&preview).unwrap();
            assert_eq!(
                image::guess_format(&preview).unwrap(),
                ImageFormat::Jpeg,
                "{format:?}"
            );
            assert_eq!((image.width(), image.height()), (320, 240), "{format:?}");
        }
    }

    #[test]
    fn a_photo_that_cannot_be_decoded_is_refused() {
        let mut broken = photo(64, 64, ImageFormat::Png);
        broken.truncate(40);

        assert!(matches!(
            preview_of(&broken),
            Err(DomainError::Invalid { field: "file", message })
                if message == "Não foi possível ler esta foto. Envie em JPG ou PNG."
        ));
    }

    #[test]
    fn a_photo_claiming_huge_dimensions_is_refused_before_decoding() {
        let mut png = photo(1, 1, ImageFormat::Png);
        png[16..20].copy_from_slice(&60_000u32.to_be_bytes());
        png[20..24].copy_from_slice(&60_000u32.to_be_bytes());

        assert!(preview_of(&png).is_err());
    }

    #[test]
    fn a_24_mp_phone_photo_still_previews() {
        let preview = preview_of(&photo(6000, 4000, ImageFormat::Jpeg)).unwrap();

        let image = image::load_from_memory(&preview).unwrap();
        assert_eq!((image.width(), image.height()), (320, 213));
    }

    #[tokio::test]
    async fn a_third_decode_waits_for_one_of_the_two_running() {
        let first = DECODES.acquire().await.unwrap();
        let second = DECODES.acquire().await.unwrap();
        let third = tokio::spawn(preview(Bytes::from(photo(64, 48, ImageFormat::Png))));

        tokio::time::sleep(std::time::Duration::from_millis(200)).await;
        assert!(!third.is_finished());
        drop(first);
        let preview = third.await.unwrap().unwrap();
        drop(second);

        assert_eq!(image::load_from_memory(&preview).unwrap().width(), 320);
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
