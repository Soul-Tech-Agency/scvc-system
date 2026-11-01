use crate::error::DomainError;

const MEGABYTE: u64 = 1024 * 1024;
const PHOTO_LIMIT: u64 = 10 * MEGABYTE;
const VIDEO_LIMIT: u64 = 60 * MEGABYTE;
pub const DOCUMENT_LIMIT: u64 = 20 * MEGABYTE;
const MP4_BRANDS: &[&[u8; 4]] = &[
    b"isom", b"iso2", b"iso3", b"iso4", b"iso5", b"iso6", b"mp41", b"mp42", b"avc1", b"M4V ",
    b"MSNV", b"dash", b"mmp4",
];

pub const PHOTO_OR_VIDEO_REFUSED: &str =
    "Envie uma foto (JPG, PNG ou WEBP) ou um vídeo (MP4, MOV ou WEBM).";

const PHOTO_OR_VIDEO: MediaPolicy = MediaPolicy {
    kinds: &[MediaKind::Photo, MediaKind::Video],
    refused_message: PHOTO_OR_VIDEO_REFUSED,
    max_bytes: None,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MediaKind {
    Photo,
    Video,
    Document,
}

impl MediaKind {
    pub fn limit_bytes(self) -> u64 {
        match self {
            Self::Photo => PHOTO_LIMIT,
            Self::Video => VIDEO_LIMIT,
            Self::Document => DOCUMENT_LIMIT,
        }
    }

    fn too_large(self, limit_bytes: u64) -> DomainError {
        let size = megabytes(limit_bytes);
        invalid(&match self {
            Self::Photo => format!("A foto passa de {size} MB."),
            Self::Video => format!("O vídeo passa de {size} MB. Grave um vídeo mais curto."),
            Self::Document => format!("O arquivo passa de {size} MB."),
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MediaType {
    Jpeg,
    Png,
    Webp,
    Mp4,
    QuickTime,
    Webm,
    Pdf,
}

impl MediaType {
    pub fn sniff(first_bytes: &[u8]) -> Result<Self, DomainError> {
        Self::sniff_for(first_bytes, &PHOTO_OR_VIDEO)
    }

    pub fn sniff_for(first_bytes: &[u8], policy: &MediaPolicy) -> Result<Self, DomainError> {
        if first_bytes.is_empty() {
            return Err(invalid("O arquivo está vazio."));
        }
        detect(first_bytes)
            .filter(|media| policy.kinds.contains(&media.kind()))
            .ok_or_else(|| invalid(policy.refused_message))
    }

    pub fn mime(self) -> &'static str {
        match self {
            Self::Jpeg => "image/jpeg",
            Self::Png => "image/png",
            Self::Webp => "image/webp",
            Self::Mp4 => "video/mp4",
            Self::QuickTime => "video/quicktime",
            Self::Webm => "video/webm",
            Self::Pdf => "application/pdf",
        }
    }

    pub fn kind(self) -> MediaKind {
        match self {
            Self::Jpeg | Self::Png | Self::Webp => MediaKind::Photo,
            Self::Mp4 | Self::QuickTime | Self::Webm => MediaKind::Video,
            Self::Pdf => MediaKind::Document,
        }
    }

    pub fn limit_bytes(self) -> u64 {
        self.kind().limit_bytes()
    }

    pub fn check_size(self, size_bytes: u64) -> Result<(), DomainError> {
        check_size(self.kind(), self.limit_bytes(), size_bytes)
    }
}

/// What one consumer accepts: the kinds it takes, its message for any other type, and
/// optionally a limit lower than the kind's (a higher one is ignored). `max_bytes` holds only
/// through `MediaPolicy::limit_bytes` and `MediaPolicy::check_size`; `MediaType::limit_bytes`
/// and `MediaType::check_size` know only the kind's limit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MediaPolicy {
    pub kinds: &'static [MediaKind],
    pub refused_message: &'static str,
    pub max_bytes: Option<u64>,
}

impl MediaPolicy {
    pub fn limit_bytes(&self, media: MediaType) -> u64 {
        let kind_limit = media.limit_bytes();
        self.max_bytes.map_or(kind_limit, |max| max.min(kind_limit))
    }

    pub fn check_size(&self, media: MediaType, size_bytes: u64) -> Result<(), DomainError> {
        check_size(media.kind(), self.limit_bytes(media), size_bytes)
    }
}

fn check_size(kind: MediaKind, limit_bytes: u64, size_bytes: u64) -> Result<(), DomainError> {
    if size_bytes <= limit_bytes {
        return Ok(());
    }
    Err(kind.too_large(limit_bytes))
}

fn megabytes(bytes: u64) -> String {
    let tenths = bytes.saturating_mul(10) / MEGABYTE;
    if tenths.is_multiple_of(10) {
        return (tenths / 10).to_string();
    }
    format!("{},{}", tenths / 10, tenths % 10)
}

fn detect(bytes: &[u8]) -> Option<MediaType> {
    if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        return Some(MediaType::Jpeg);
    }
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        return Some(MediaType::Png);
    }
    if bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP") {
        return Some(MediaType::Webp);
    }
    if bytes.get(4..8) == Some(b"ftyp") {
        let brand = bytes.get(8..12)?;
        if brand == b"qt  " {
            return Some(MediaType::QuickTime);
        }
        return MP4_BRANDS
            .iter()
            .any(|known| &known[..] == brand)
            .then_some(MediaType::Mp4);
    }
    if bytes.starts_with(&[0x1A, 0x45, 0xDF, 0xA3]) {
        let header = &bytes[..bytes.len().min(64)];
        return header
            .windows(4)
            .any(|window| window == b"webm")
            .then_some(MediaType::Webm);
    }
    if bytes.starts_with(b"%PDF-") {
        return Some(MediaType::Pdf);
    }
    None
}

fn invalid(message: &str) -> DomainError {
    DomainError::Invalid {
        field: "file",
        message: message.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn message_of(error: DomainError) -> String {
        match error {
            DomainError::Invalid {
                field: "file",
                message,
            } => message,
            other => panic!("expected an invalid file, got {other:?}"),
        }
    }

    const CONTRACT: MediaPolicy = MediaPolicy {
        kinds: &[MediaKind::Photo, MediaKind::Document],
        refused_message: "Envie o contrato assinado em PDF ou foto (JPG, PNG ou WEBP).",
        max_bytes: None,
    };
    const PDF: &[u8] = b"%PDF-1.7\n%\xe2\xe3\xcf\xd3";

    fn ftyp(brand: &[u8; 4]) -> Vec<u8> {
        let mut bytes = vec![0, 0, 0, 0x18];
        bytes.extend_from_slice(b"ftyp");
        bytes.extend_from_slice(brand);
        bytes.extend_from_slice(&[0; 8]);
        bytes
    }

    #[test]
    fn reads_each_accepted_type_from_its_first_bytes() {
        let cases: [(Vec<u8>, MediaType, &str); 6] = [
            (
                vec![0xFF, 0xD8, 0xFF, 0xE0, 0, 0x10],
                MediaType::Jpeg,
                "image/jpeg",
            ),
            (
                b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR".to_vec(),
                MediaType::Png,
                "image/png",
            ),
            (
                b"RIFF\x24\0\0\0WEBPVP8 ".to_vec(),
                MediaType::Webp,
                "image/webp",
            ),
            (ftyp(b"isom"), MediaType::Mp4, "video/mp4"),
            (ftyp(b"qt  "), MediaType::QuickTime, "video/quicktime"),
            (
                b"\x1a\x45\xdf\xa3\x9f\x42\x86\x81\x01\x42\x82\x84webm".to_vec(),
                MediaType::Webm,
                "video/webm",
            ),
        ];

        for (bytes, expected, mime) in cases {
            let sniffed = MediaType::sniff(&bytes).unwrap();
            assert_eq!(sniffed, expected);
            assert_eq!(sniffed.mime(), mime);
        }
    }

    #[test]
    fn every_documented_video_brand_is_read_as_mp4() {
        for brand in [
            b"isom", b"iso2", b"iso3", b"iso4", b"iso5", b"iso6", b"mp41", b"mp42", b"avc1",
            b"M4V ", b"MSNV", b"dash", b"mmp4",
        ] {
            assert_eq!(MediaType::sniff(&ftyp(brand)).unwrap(), MediaType::Mp4);
        }
    }

    #[test]
    fn a_pdf_named_as_a_photo_is_refused() {
        let error = MediaType::sniff(b"%PDF-1.7\n%\xe2\xe3\xcf\xd3").unwrap_err();

        assert_eq!(
            message_of(error),
            "Envie uma foto (JPG, PNG ou WEBP) ou um vídeo (MP4, MOV ou WEBM)."
        );
        assert_eq!(
            PHOTO_OR_VIDEO_REFUSED,
            "Envie uma foto (JPG, PNG ou WEBP) ou um vídeo (MP4, MOV ou WEBM)."
        );
    }

    #[test]
    fn refuses_heic_photos_matroska_and_other_types() {
        let mkv = b"\x1a\x45\xdf\xa3\x9f\x42\x86\x81\x01\x42\x82\x88matroska".to_vec();
        for bytes in [
            ftyp(b"heic"),
            ftyp(b"mif1"),
            ftyp(b"avif"),
            ftyp(b"M4A "),
            mkv,
            b"GIF89a".to_vec(),
            b"RIFF\x24\0\0\0WAVE".to_vec(),
            vec![0xFF, 0xD8],
            b"\0\0\0\x18ftyp".to_vec(),
        ] {
            assert!(MediaType::sniff(&bytes).is_err(), "{bytes:?}");
        }
    }

    #[test]
    fn an_empty_file_is_refused_as_empty() {
        assert_eq!(
            message_of(MediaType::sniff(&[]).unwrap_err()),
            "O arquivo está vazio."
        );
    }

    #[test]
    fn photos_and_videos_have_their_kinds_and_limits() {
        assert_eq!(MediaType::Png.kind(), MediaKind::Photo);
        assert_eq!(MediaType::Webm.kind(), MediaKind::Video);
        assert_eq!(MediaType::Jpeg.limit_bytes(), 10 * 1024 * 1024);
        assert_eq!(MediaType::QuickTime.limit_bytes(), 60 * 1024 * 1024);
    }

    #[test]
    fn a_file_above_its_limit_is_refused_with_its_message() {
        assert!(MediaType::Jpeg.check_size(10 * 1024 * 1024).is_ok());
        assert!(MediaType::Mp4.check_size(60 * 1024 * 1024).is_ok());

        assert_eq!(
            message_of(
                MediaType::Webp
                    .check_size(10 * 1024 * 1024 + 1)
                    .unwrap_err()
            ),
            "A foto passa de 10 MB."
        );
        assert_eq!(
            message_of(MediaType::Mp4.check_size(75 * 1024 * 1024).unwrap_err()),
            "O vídeo passa de 60 MB. Grave um vídeo mais curto."
        );
    }

    #[test]
    fn a_pdf_is_read_from_its_first_bytes_by_a_policy_that_takes_documents() {
        let pdf = MediaType::sniff_for(PDF, &CONTRACT).unwrap();

        assert_eq!(pdf, MediaType::Pdf);
        assert_eq!(pdf.mime(), "application/pdf");
        assert_eq!(pdf.kind(), MediaKind::Document);
        assert_eq!(
            MediaType::sniff_for(b"\xff\xd8\xff\xe0\0\x10", &CONTRACT).unwrap(),
            MediaType::Jpeg
        );
    }

    #[test]
    fn a_pdf_needs_its_marker_at_the_very_start() {
        for bytes in [
            b" %PDF-1.7".to_vec(),
            b"\xef\xbb\xbf%PDF-1.7".to_vec(),
            b"%PDF".to_vec(),
            b"%pdf-1.7".to_vec(),
            b"<html>%PDF-1.7".to_vec(),
        ] {
            assert_eq!(
                message_of(MediaType::sniff_for(&bytes, &CONTRACT).unwrap_err()),
                CONTRACT.refused_message,
                "{bytes:?}"
            );
        }
    }

    #[test]
    fn a_policy_refuses_the_kinds_it_does_not_take_with_its_own_message() {
        for bytes in [ftyp(b"isom"), b"GIF89a".to_vec()] {
            assert_eq!(
                message_of(MediaType::sniff_for(&bytes, &CONTRACT).unwrap_err()),
                "Envie o contrato assinado em PDF ou foto (JPG, PNG ou WEBP)."
            );
        }
        assert_eq!(
            message_of(MediaType::sniff_for(&[], &CONTRACT).unwrap_err()),
            "O arquivo está vazio."
        );
    }

    #[test]
    fn a_policy_of_documents_only_refuses_a_photo() {
        let documents = MediaPolicy {
            kinds: &[MediaKind::Document],
            refused_message: "Envie o laudo em PDF.",
            max_bytes: None,
        };

        assert_eq!(
            MediaType::sniff_for(PDF, &documents).unwrap(),
            MediaType::Pdf
        );
        for bytes in [
            b"\xff\xd8\xff\xe0\0\x10".to_vec(),
            b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR".to_vec(),
            ftyp(b"isom"),
        ] {
            assert_eq!(
                message_of(MediaType::sniff_for(&bytes, &documents).unwrap_err()),
                "Envie o laudo em PDF.",
                "{bytes:?}"
            );
        }
    }

    #[test]
    fn a_document_takes_twenty_megabytes() {
        assert_eq!(DOCUMENT_LIMIT, 20 * 1024 * 1024);
        assert_eq!(MediaType::Pdf.limit_bytes(), DOCUMENT_LIMIT);
        assert!(MediaType::Pdf.check_size(DOCUMENT_LIMIT).is_ok());
        assert_eq!(
            message_of(MediaType::Pdf.check_size(DOCUMENT_LIMIT + 1).unwrap_err()),
            "O arquivo passa de 20 MB."
        );
        assert_eq!(CONTRACT.limit_bytes(MediaType::Pdf), DOCUMENT_LIMIT);
        assert_eq!(CONTRACT.limit_bytes(MediaType::Png), 10 * 1024 * 1024);
    }

    #[test]
    fn a_policy_may_lower_a_kinds_limit_but_never_raise_it() {
        let lower = MediaPolicy {
            max_bytes: Some(5 * 1024 * 1024 + 512 * 1024),
            ..CONTRACT
        };
        let higher = MediaPolicy {
            max_bytes: Some(u64::MAX),
            ..CONTRACT
        };

        assert_eq!(lower.limit_bytes(MediaType::Pdf), 5_767_168);
        assert!(lower.check_size(MediaType::Pdf, 5_767_168).is_ok());
        assert_eq!(
            message_of(lower.check_size(MediaType::Pdf, 5_767_169).unwrap_err()),
            "O arquivo passa de 5,5 MB."
        );
        assert_eq!(
            message_of(
                lower
                    .check_size(MediaType::Jpeg, 6 * 1024 * 1024)
                    .unwrap_err()
            ),
            "A foto passa de 5,5 MB."
        );
        assert_eq!(higher.limit_bytes(MediaType::Pdf), DOCUMENT_LIMIT);
        assert_eq!(
            message_of(
                higher
                    .check_size(MediaType::Pdf, DOCUMENT_LIMIT + 1)
                    .unwrap_err()
            ),
            "O arquivo passa de 20 MB."
        );
    }
}
