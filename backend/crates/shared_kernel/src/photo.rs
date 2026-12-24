use std::io::Cursor;

use bytes::Bytes;
use image::codecs::jpeg::JpegEncoder;
use image::{DynamicImage, ImageDecoder, ImageReader, Limits};
use tokio::sync::Semaphore;

use crate::{DomainError, RepositoryError, UseCaseError};

const PREVIEW_SIDE: u32 = 320;
const PREVIEW_QUALITY: u8 = 80;
const MAX_SIDE: u32 = 6_000;
const MAX_PIXELS: u64 = 24_000_000;
const MAX_ALLOC: u64 = 96 * 1024 * 1024;

static DECODES: Semaphore = Semaphore::const_new(2);

fn unreadable() -> DomainError {
    DomainError::Invalid {
        field: "file",
        message: "Não foi possível ler esta foto. Envie em JPG, PNG ou WEBP.".to_string(),
    }
}

fn open(photo: &[u8]) -> Result<impl ImageDecoder + '_, DomainError> {
    let mut limits = Limits::default();
    limits.max_image_width = Some(MAX_SIDE);
    limits.max_image_height = Some(MAX_SIDE);
    limits.max_alloc = Some(MAX_ALLOC);
    let mut reader = ImageReader::new(Cursor::new(photo))
        .with_guessed_format()
        .map_err(|_| unreadable())?;
    reader.limits(limits.clone());
    let mut decoder = reader.into_decoder().map_err(|_| unreadable())?;
    let (width, height) = decoder.dimensions();
    if u64::from(width) * u64::from(height) > MAX_PIXELS {
        return Err(unreadable());
    }
    limits
        .reserve(decoder.total_bytes())
        .map_err(|_| unreadable())?;
    decoder.set_limits(limits).map_err(|_| unreadable())?;
    Ok(decoder)
}

pub fn decode(photo: &[u8]) -> Result<DynamicImage, DomainError> {
    DynamicImage::from_decoder(open(photo)?).map_err(|_| unreadable())
}

fn preview_of(photo: &[u8]) -> Result<Vec<u8>, DomainError> {
    let image = decode(photo)?;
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
mod tests {
    use image::{ImageFormat, RgbImage};

    use super::*;

    const REFUSED: &str = "Não foi possível ler esta foto. Envie em JPG, PNG ou WEBP.";

    fn photo(width: u32, height: u32, format: ImageFormat) -> Vec<u8> {
        let mut bytes = Vec::new();
        DynamicImage::ImageRgb8(RgbImage::new(width, height))
            .write_to(&mut Cursor::new(&mut bytes), format)
            .unwrap();
        bytes
    }

    fn position(bytes: &[u8], marker: &[u8]) -> usize {
        bytes
            .windows(marker.len())
            .position(|window| window == marker)
            .unwrap()
    }

    fn header_only(width: u32, height: u32, format: ImageFormat) -> Vec<u8> {
        let mut bytes = photo(width, height, format);
        let end = match format {
            ImageFormat::Jpeg => {
                let scan = position(&bytes, &[0xFF, 0xDA]);
                let length = u16::from_be_bytes([bytes[scan + 2], bytes[scan + 3]]);
                scan + 2 + usize::from(length)
            }
            ImageFormat::Png => position(&bytes, b"IDAT") + 4,
            ImageFormat::WebP => position(&bytes, b"VP8L") + 13,
            other => panic!("{other:?}"),
        };
        bytes.truncate(end);
        bytes
    }

    fn assert_the_limit_is_read_from_the_header(format: ImageFormat) {
        let at_the_limit = header_only(6_000, 4_000, format);
        let above_it = header_only(6_000, 4_001, format);

        assert_eq!(open(&at_the_limit).unwrap().dimensions(), (6_000, 4_000));
        assert!(matches!(
            preview_of(&above_it),
            Err(DomainError::Invalid { field: "file", message }) if message == REFUSED
        ));
    }

    #[test]
    fn a_jpeg_above_24_million_pixels_is_refused_from_its_header() {
        assert_the_limit_is_read_from_the_header(ImageFormat::Jpeg);
    }

    #[test]
    fn a_png_above_24_million_pixels_is_refused_from_its_header() {
        assert_the_limit_is_read_from_the_header(ImageFormat::Png);
    }

    #[test]
    fn a_webp_above_24_million_pixels_is_refused_from_its_header() {
        assert_the_limit_is_read_from_the_header(ImageFormat::WebP);
    }

    #[test]
    fn a_side_above_6000_px_is_refused() {
        for format in [ImageFormat::Jpeg, ImageFormat::Png, ImageFormat::WebP] {
            assert!(open(&photo(6_000, 1, format)).is_ok(), "{format:?}");
            assert!(open(&photo(6_001, 1, format)).is_err(), "{format:?}");
            assert!(open(&photo(1, 6_001, format)).is_err(), "{format:?}");
        }
    }

    #[test]
    fn a_24_million_pixel_phone_photo_still_previews() {
        let preview = preview_of(&photo(6_000, 4_000, ImageFormat::Jpeg)).unwrap();

        let image = image::load_from_memory(&preview).unwrap();
        assert_eq!((image.width(), image.height()), (320, 213));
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
                if message == REFUSED
        ));
    }

    #[test]
    fn a_photo_claiming_huge_dimensions_is_refused_before_decoding() {
        let mut png = photo(1, 1, ImageFormat::Png);
        png[16..20].copy_from_slice(&60_000u32.to_be_bytes());
        png[20..24].copy_from_slice(&60_000u32.to_be_bytes());

        assert!(preview_of(&png).is_err());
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
