use std::io::Cursor;

use bytes::Bytes;
use image::codecs::jpeg::JpegEncoder;
use image::{DynamicImage, ImageDecoder, ImageFormat, ImageReader, Limits};
use tokio::sync::Semaphore;

use crate::{DomainError, RepositoryError, UseCaseError};

const PREVIEW_SIDE: u32 = 320;
const PREVIEW_QUALITY: u8 = 80;
const MAX_SIDE: u32 = 6_000;
const MAX_PIXELS: u64 = 24_000_000;
const MAX_ALLOC: u64 = 96 * 1024 * 1024;

static DECODES: Semaphore = Semaphore::const_new(1);

fn unreadable() -> DomainError {
    DomainError::Invalid {
        field: "file",
        message: "Não foi possível ler esta foto. Envie em JPG, PNG ou WEBP.".to_string(),
    }
}

fn webp_chunks(bytes: &[u8]) -> impl Iterator<Item = (&[u8], &[u8])> {
    let mut rest = bytes;
    std::iter::from_fn(move || {
        let (header, after) = rest.split_at_checked(8)?;
        let (name, size) = header.split_at(4);
        let size = u32::from_le_bytes(size.try_into().ok()?) as usize;
        rest = after
            .get(size.saturating_add(size % 2)..)
            .unwrap_or_default();
        Some((name, &after[..size.min(after.len())]))
    })
}

fn webp_frame_is(frame: &[u8], width: u32, height: u32) -> bool {
    let side = |at: usize| {
        let bytes = frame.get(at..at + 2)?;
        Some(u32::from(u16::from_le_bytes([bytes[0], bytes[1]]) & 0x3FFF))
    };
    side(6) == Some(width) && side(8) == Some(height)
}

fn webp_animation_frame_is_sound(data: &[u8]) -> bool {
    let side = |at: usize| {
        let bytes = data.get(at..at + 3)?;
        Some(u32::from_le_bytes([bytes[0], bytes[1], bytes[2], 0]) + 1)
    };
    let (Some(width), Some(height)) = (side(6), side(9)) else {
        return false;
    };
    let mut chunks = webp_chunks(data.get(16..).unwrap_or_default());
    match chunks.next() {
        Some((b"VP8L", _)) => true,
        Some((b"VP8 ", frame)) => webp_frame_is(frame, width, height),
        Some((b"ALPH", _)) => matches!(
            chunks.next(),
            Some((b"VP8 ", frame)) if webp_frame_is(frame, width, height)
        ),
        _ => false,
    }
}

fn webp_frames_are_sound(photo: &[u8], width: u32, height: u32) -> bool {
    webp_chunks(photo.get(12..).unwrap_or_default()).all(|(name, data)| match name {
        b"ANMF" => webp_animation_frame_is_sound(data),
        b"VP8 " => webp_frame_is(data, width, height),
        _ => true,
    })
}

fn open(photo: &[u8]) -> Result<impl ImageDecoder + '_, DomainError> {
    let mut limits = Limits::default();
    limits.max_image_width = Some(MAX_SIDE);
    limits.max_image_height = Some(MAX_SIDE);
    limits.max_alloc = Some(MAX_ALLOC);
    let mut reader = ImageReader::new(Cursor::new(photo))
        .with_guessed_format()
        .map_err(|_| unreadable())?;
    let webp = reader.format() == Some(ImageFormat::WebP);
    reader.limits(limits.clone());
    let mut decoder = reader.into_decoder().map_err(|_| unreadable())?;
    let (width, height) = decoder.dimensions();
    if u64::from(width) * u64::from(height) > MAX_PIXELS {
        return Err(unreadable());
    }
    if webp && !webp_frames_are_sound(photo, width, height) {
        return Err(unreadable());
    }
    limits
        .reserve(decoder.total_bytes())
        .map_err(|_| unreadable())?;
    decoder.set_limits(limits).map_err(|_| unreadable())?;
    Ok(decoder)
}

fn decode(photo: &[u8]) -> Result<DynamicImage, DomainError> {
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

pub(crate) async fn decode_with<T: Send + 'static>(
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
    use image::RgbImage;

    use super::*;

    const REFUSED: &str = "Não foi possível ler esta foto. Envie em JPG, PNG ou WEBP.";

    const LOSSY_FRAME_OF_16_PX: [u8; 42] = [
        0x90, 0x01, 0x00, 0x9D, 0x01, 0x2A, 0x10, 0x00, 0x10, 0x00, 0x02, 0xC0, 0x4C, 0x25, 0xA0,
        0x02, 0x74, 0xBA, 0x00, 0x03, 0x98, 0x00, 0xFE, 0xDE, 0x12, 0x7F, 0x73, 0x63, 0x9C, 0x5A,
        0xDE, 0x3F, 0xF2, 0x53, 0xF9, 0x2E, 0xE9, 0x5B, 0x66, 0x00, 0x00, 0x00,
    ];

    fn chunk(name: &[u8; 4], data: &[u8]) -> Vec<u8> {
        let size = u32::try_from(data.len()).unwrap();
        let mut bytes = [name.as_slice(), &size.to_le_bytes(), data].concat();
        bytes.resize(bytes.len() + data.len() % 2, 0);
        bytes
    }

    fn lossy_frame(width: u16, height: u16) -> Vec<u8> {
        let mut frame = LOSSY_FRAME_OF_16_PX.to_vec();
        frame[6..8].copy_from_slice(&width.to_le_bytes());
        frame[8..10].copy_from_slice(&height.to_le_bytes());
        chunk(b"VP8 ", &frame)
    }

    fn extended_webp(flags: u8, chunks: &[Vec<u8>]) -> Vec<u8> {
        let canvas = chunk(b"VP8X", &[flags, 0, 0, 0, 15, 0, 0, 15, 0, 0]);
        chunk(
            b"RIFF",
            &[b"WEBP".as_slice(), &canvas, &chunks.concat()].concat(),
        )
    }

    fn still_webp(frame: Vec<u8>) -> Vec<u8> {
        extended_webp(0, &[frame])
    }

    fn animated_webp(side: u8, chunks: &[Vec<u8>]) -> Vec<u8> {
        let last = side - 1;
        let place = [0, 0, 0, 0, 0, 0, last, 0, 0, last, 0, 0, 100, 0, 0, 2];
        let frame = chunk(b"ANMF", &[place.as_slice(), &chunks.concat()].concat());
        extended_webp(0x12, &[chunk(b"ANIM", &[0; 6]), frame.clone(), frame])
    }

    fn alpha() -> Vec<u8> {
        chunk(b"ALPH", &[&[0], [128; 256].as_slice()].concat())
    }

    fn assert_refused_by_open(webp: &[u8]) {
        assert!(matches!(
            open(webp).err(),
            Some(DomainError::Invalid { field: "file", message }) if message == REFUSED
        ));
    }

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
            open(&above_it).err(),
            Some(DomainError::Invalid { field: "file", message }) if message == REFUSED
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
    fn an_extended_webp_previews_from_its_first_frame() {
        let frame = || lossy_frame(16, 16);
        for webp in [
            still_webp(frame()),
            animated_webp(16, &[frame()]),
            animated_webp(16, &[alpha(), frame()]),
        ] {
            let image = image::load_from_memory(&preview_of(&webp).unwrap()).unwrap();
            assert_eq!(image.width(), image.height());
        }
    }

    #[test]
    fn an_animated_webp_without_loss_previews() {
        let still = photo(16, 16, ImageFormat::WebP);
        let frame = still[position(&still, b"VP8L")..].to_vec();

        assert!(preview_of(&animated_webp(16, &[frame])).is_ok());
    }

    #[test]
    fn a_webp_frame_of_another_size_is_refused_from_its_header() {
        for (width, height) in [(17, 16), (16, 17), (8, 8), (16_383, 16_383)] {
            let frame = || lossy_frame(width, height);
            assert_refused_by_open(&still_webp(frame()));
            assert_refused_by_open(&animated_webp(16, &[frame()]));
            assert_refused_by_open(&animated_webp(16, &[alpha(), frame()]));
        }
        assert_refused_by_open(&animated_webp(1, &[lossy_frame(16, 16)]));
    }

    #[test]
    fn a_webp_transparency_is_followed_by_its_frame() {
        for name in [b"XXXX", b"VP8L"] {
            let mut frame = lossy_frame(16, 16);
            frame[..4].copy_from_slice(name);
            assert_refused_by_open(&animated_webp(16, &[alpha(), frame]));
        }
        assert_refused_by_open(&animated_webp(16, &[alpha()]));
    }

    #[test]
    fn a_webp_with_a_cut_frame_is_refused() {
        let cut = || chunk(b"VP8 ", &LOSSY_FRAME_OF_16_PX[..9]);

        assert_refused_by_open(&animated_webp(16, &[cut()]));
        assert_refused_by_open(&animated_webp(16, &[alpha(), cut()]));
        assert_refused_by_open(&animated_webp(16, &[]));
    }

    #[test]
    fn a_progressive_jpeg_previews() {
        assert!(preview_of(include_bytes!("progressive.jpg")).is_ok());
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
    async fn a_second_decode_waits_for_the_one_running() {
        static PERMITS: Semaphore = Semaphore::const_new(1);
        assert_eq!(DECODES.available_permits(), PERMITS.available_permits());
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
        let first = tokio::spawn(gated(first_rx));
        while started.load(std::sync::atomic::Ordering::SeqCst) < 1 {
            tokio::task::yield_now().await;
        }
        let second = tokio::spawn(gated(second_rx));

        tokio::time::sleep(std::time::Duration::from_millis(200)).await;
        assert_eq!(started.load(std::sync::atomic::Ordering::SeqCst), 1);
        assert!(!second.is_finished());
        first_tx.send(()).unwrap();
        first.await.unwrap().unwrap();
        while started.load(std::sync::atomic::Ordering::SeqCst) < 2 {
            tokio::task::yield_now().await;
        }
        second_tx.send(()).unwrap();
        second.await.unwrap().unwrap();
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

    #[tokio::test]
    async fn a_decode_that_panics_frees_its_permit() {
        static PERMITS: Semaphore = Semaphore::const_new(1);

        let failed = decode_with(&PERMITS, || -> () { panic!("decode") }).await;

        assert!(failed.is_err());
        assert_eq!(PERMITS.available_permits(), 1);
    }
}
