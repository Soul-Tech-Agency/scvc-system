use std::io::Cursor;
use std::time::Duration;

use bytes::Bytes;
use image::codecs::jpeg::{JpegDecoder, JpegEncoder};
use image::codecs::png::{CompressionType, FilterType, PngDecoder, PngEncoder};
use image::error::LimitErrorKind;
use image::metadata::Orientation;
use image::{DynamicImage, ImageDecoder, ImageError, ImageResult, Limits};
use sha2_v0_10::{Digest, Sha256};
use tokio::sync::Semaphore;

use crate::photo::decode_with;
use crate::{Detailed, DetailedStatus, DomainError, UseCaseError};

const MAX_SIDE: u32 = 4_096;
/// What the PNG decoder may keep besides the pixels: a compressed color profile opens to this at most.
const MAX_METADATA: u64 = 32 * 1024 * 1024;
/// The most a print file weighs.
pub const PRINT_BYTES: usize = 1024 * 1024;
const PRINT_SIDE: u32 = 1_600;
const PREVIEW_SIDE: u32 = 400;
const PREVIEW_BYTES: usize = 200 * 1024;
const REDUCTIONS: u32 = 4;
const JPEG_QUALITY: u8 = 85;
const TIME_LIMIT: Duration = Duration::from_secs(10);
const PNG_SIGNATURE: &[u8] = b"\x89PNG\r\n\x1a\n";
const JPEG_SIGNATURE: &[u8] = &[0xFF, 0xD8, 0xFF];

static DECODES: Semaphore = Semaphore::const_new(1);

/// Where an image is printed, which decides the size kept.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImagePurpose {
    Logo,
    Image,
}

impl ImagePurpose {
    pub const LARGEST_UPLOAD: usize = 5 * 1024 * 1024;

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Logo => "logo",
            Self::Image => "image",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        [Self::Logo, Self::Image]
            .into_iter()
            .find(|purpose| purpose.as_str() == value)
    }

    pub fn too_large(self) -> DomainError {
        refused(match self {
            Self::Logo => "O logotipo deve ter no máximo 1 MB.",
            Self::Image => "A imagem deve ter no máximo 5 MB.",
        })
    }

    pub fn check_upload_size(self, bytes: usize) -> Result<(), DomainError> {
        let limit = match self {
            Self::Logo => 1024 * 1024,
            Self::Image => Self::LARGEST_UPLOAD,
        };
        if bytes > limit {
            return Err(self.too_large());
        }
        Ok(())
    }

    fn print_side(self) -> u32 {
        match self {
            Self::Logo => 600,
            Self::Image => PRINT_SIDE,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PrintFormat {
    Png,
    Jpeg,
}

impl PrintFormat {
    pub fn mime(self) -> &'static str {
        match self {
            Self::Png => "image/png",
            Self::Jpeg => "image/jpeg",
        }
    }
}

pub struct PrintFile {
    bytes: Bytes,
    width: u32,
    height: u32,
}

impl PrintFile {
    pub fn bytes(&self) -> &Bytes {
        &self.bytes
    }

    pub fn width(&self) -> u32 {
        self.width
    }

    pub fn height(&self) -> u32 {
        self.height
    }
}

/// The two files made from an image a user sent (ADR 0035 A3.5). Only `print_image` makes one, so
/// the bytes it holds were always written here.
pub struct PrintImage {
    format: PrintFormat,
    print: PrintFile,
    preview: PrintFile,
}

impl PrintImage {
    pub fn format(&self) -> PrintFormat {
        self.format
    }

    pub fn print(&self) -> &PrintFile {
        &self.print
    }

    pub fn preview(&self) -> &PrintFile {
        &self.preview
    }
}

/// A file `print_image` wrote, read back from the storage: the only kind of image the document
/// engine takes (ADR 0035 A3.6).
#[derive(Clone, PartialEq, Eq)]
pub struct StoredImage {
    format: PrintFormat,
    bytes: Bytes,
}

impl std::fmt::Debug for StoredImage {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "StoredImage({:?}, {})", self.format, self.len())
    }
}

impl StoredImage {
    /// The print file, when it is the one whose hash was recorded.
    pub fn print(format: PrintFormat, bytes: Bytes, sha256: &[u8]) -> Option<Self> {
        let recorded = Sha256::digest(&bytes)[..] == *sha256;
        (recorded && bytes.len() <= PRINT_BYTES && fits(format, &bytes, PRINT_SIDE))
            .then_some(Self { format, bytes })
    }

    /// The preview file, whose hash isn't recorded.
    pub fn preview(format: PrintFormat, bytes: Bytes) -> Option<Self> {
        (bytes.len() <= PREVIEW_BYTES && fits(format, &bytes, PREVIEW_SIDE))
            .then_some(Self { format, bytes })
    }

    pub fn format(&self) -> PrintFormat {
        self.format
    }

    pub fn bytes(&self) -> &Bytes {
        &self.bytes
    }

    pub fn len(&self) -> usize {
        self.bytes.len()
    }

    pub fn is_empty(&self) -> bool {
        self.bytes.is_empty()
    }
}

fn fits(format: PrintFormat, bytes: &[u8], side: u32) -> bool {
    let reader = Cursor::new(bytes);
    let dimensions = match format {
        PrintFormat::Png => {
            PngDecoder::with_limits(reader, limits()).map(|decoder| decoder.dimensions())
        }
        PrintFormat::Jpeg => JpegDecoder::new(reader).map(|decoder| decoder.dimensions()),
    };
    dimensions.is_ok_and(|(width, height)| width.max(height) <= side)
}

fn refused(message: &str) -> DomainError {
    DomainError::Invalid {
        field: "file",
        message: message.to_string(),
    }
}

fn unreadable(error: ImageError) -> DomainError {
    match error {
        ImageError::Limits(limit) if limit.kind() == LimitErrorKind::DimensionError => {
            refused("A imagem deve ter no máximo 4096 × 4096 pixels.")
        }
        _ => refused("Não foi possível ler esta imagem."),
    }
}

/// The answer when too many files are being sent at once.
pub fn busy() -> UseCaseError {
    Detailed::new(
        DetailedStatus::ServiceUnavailable,
        "busy",
        "Muitos arquivos sendo enviados agora. Tente novamente em instantes.",
    )
    .into()
}

fn limits() -> Limits {
    let mut limits = Limits::default();
    limits.max_image_width = Some(MAX_SIDE);
    limits.max_image_height = Some(MAX_SIDE);
    limits.max_alloc = Some(MAX_METADATA);
    limits
}

fn pixels(mut decoder: impl ImageDecoder) -> ImageResult<(DynamicImage, Orientation)> {
    decoder.set_limits(limits())?;
    let orientation = decoder.orientation()?;
    Ok((DynamicImage::from_decoder(decoder)?, orientation))
}

fn decode(file: &[u8]) -> Result<(DynamicImage, Orientation), DomainError> {
    let reader = Cursor::new(file);
    if file.starts_with(PNG_SIGNATURE) {
        PngDecoder::with_limits(reader, limits()).and_then(pixels)
    } else if file.starts_with(JPEG_SIGNATURE) {
        JpegDecoder::new(reader).and_then(pixels)
    } else {
        return Err(refused("Envie a imagem em PNG ou JPG."));
    }
    .map_err(unreadable)
}

fn within(image: DynamicImage, side: u32) -> DynamicImage {
    if image.width().max(image.height()) > side {
        image.thumbnail(side, side)
    } else {
        image
    }
}

/// Gray, RGB, or RGBA only when some pixel is transparent.
fn eight_bits(image: DynamicImage) -> DynamicImage {
    let color = image.color();
    if color.has_alpha() {
        let image = image.into_rgba8();
        if image.pixels().any(|pixel| pixel.0[3] < u8::MAX) {
            return DynamicImage::ImageRgba8(image);
        }
        return DynamicImage::ImageRgb8(DynamicImage::ImageRgba8(image).into_rgb8());
    }
    if color.has_color() {
        DynamicImage::ImageRgb8(image.into_rgb8())
    } else {
        DynamicImage::ImageLuma8(image.into_luma8())
    }
}

fn encode(image: &DynamicImage, format: PrintFormat) -> ImageResult<Vec<u8>> {
    let mut bytes = Vec::new();
    match format {
        PrintFormat::Png => image.write_with_encoder(PngEncoder::new_with_quality(
            &mut bytes,
            CompressionType::Default,
            FilterType::Adaptive,
        )),
        PrintFormat::Jpeg => {
            image.write_with_encoder(JpegEncoder::new_with_quality(&mut bytes, JPEG_QUALITY))
        }
    }?;
    Ok(bytes)
}

fn file_within(
    mut image: DynamicImage,
    format: PrintFormat,
    limit: usize,
) -> Result<PrintFile, DomainError> {
    for _ in 0..=REDUCTIONS {
        let bytes = encode(&image, format).map_err(unreadable)?;
        if bytes.len() <= limit {
            return Ok(PrintFile {
                bytes: bytes.into(),
                width: image.width(),
                height: image.height(),
            });
        }
        let side = image.width().max(image.height()) * 3 / 4;
        image = within(image, side.max(1));
    }
    Err(refused(
        "A imagem continua acima de 1 MB depois de reduzida. Envie uma imagem mais simples.",
    ))
}

fn convert(file: &[u8], purpose: ImagePurpose) -> Result<PrintImage, DomainError> {
    purpose.check_upload_size(file.len())?;
    let (image, orientation) = decode(file)?;
    let mut image = eight_bits(within(image, purpose.print_side()));
    image.apply_orientation(orientation);
    let format = if image.color().has_alpha() {
        PrintFormat::Png
    } else {
        PrintFormat::Jpeg
    };
    Ok(PrintImage {
        format,
        preview: file_within(within(image.clone(), PREVIEW_SIDE), format, PREVIEW_BYTES)?,
        print: file_within(image, format, PRINT_BYTES)?,
    })
}

/// The wait for the gate counts in the limit. The gate opens only when the work really ends.
async fn gated<T: Send + 'static>(
    gate: &'static Semaphore,
    limit: Duration,
    work: impl FnOnce() -> T + Send + 'static,
) -> Result<T, UseCaseError> {
    tokio::time::timeout(limit, decode_with(gate, work))
        .await
        .map_err(|_| busy())?
}

/// Decodes a PNG or a JPEG and writes it again, without anything but its pixels. One image at a
/// time in the process, apart from the photos.
pub async fn print_image(file: Bytes, purpose: ImagePurpose) -> Result<PrintImage, UseCaseError> {
    Ok(gated(&DECODES, TIME_LIMIT, move || convert(&file, purpose)).await??)
}

#[cfg(test)]
mod tests;
