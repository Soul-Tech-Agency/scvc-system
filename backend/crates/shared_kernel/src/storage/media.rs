use crate::error::DomainError;

const MEGABYTE: u64 = 1024 * 1024;
const PHOTO_LIMIT: u64 = 10 * MEGABYTE;
const VIDEO_LIMIT: u64 = 60 * MEGABYTE;
pub const DOCUMENT_LIMIT: u64 = 20 * MEGABYTE;
pub const XML_LIMIT: u64 = MEGABYTE;
pub const ARCHIVE_LIMIT: u64 = 50 * MEGABYTE;
pub const OFFICE_LIMIT: u64 = 20 * MEGABYTE;
const XML_STARTS: &[&[u8]] = &[b"<?xml", b"<nfeProc", b"<NFe"];
const MP4_BRANDS: &[&[u8; 4]] = &[
    b"isom", b"iso2", b"iso3", b"iso4", b"iso5", b"iso6", b"mp41", b"mp42", b"avc1", b"M4V ",
    b"MSNV", b"dash", b"mmp4",
];

pub const PHOTO_OR_VIDEO_REFUSED: &str = "Este arquivo não é uma foto nem um vídeo válido. Envie uma foto (JPG, PNG ou WEBP) ou um vídeo (MP4, MOV ou WEBM).";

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
    Archive,
    /// Word and Excel: never told by the first bytes, only by `office_type`.
    Office,
}

impl MediaKind {
    pub fn limit_bytes(self) -> u64 {
        match self {
            Self::Photo => PHOTO_LIMIT,
            Self::Video => VIDEO_LIMIT,
            Self::Document => DOCUMENT_LIMIT,
            Self::Archive => ARCHIVE_LIMIT,
            Self::Office => OFFICE_LIMIT,
        }
    }

    fn too_large(self, limit_bytes: u64) -> DomainError {
        let size = megabytes(limit_bytes);
        invalid(&match self {
            Self::Photo => format!("A foto passa de {size} MB."),
            Self::Video => format!("O vídeo passa de {size} MB. Grave um vídeo mais curto."),
            Self::Document | Self::Archive | Self::Office => {
                format!("O arquivo passa de {size} MB.")
            }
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
    Xml,
    Zip,
    Docx,
    Xlsx,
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
            Self::Xml => "application/xml",
            Self::Zip => "application/zip",
            Self::Docx => "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
            Self::Xlsx => "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        }
    }

    pub fn kind(self) -> MediaKind {
        match self {
            Self::Jpeg | Self::Png | Self::Webp => MediaKind::Photo,
            Self::Mp4 | Self::QuickTime | Self::Webm => MediaKind::Video,
            Self::Pdf | Self::Xml => MediaKind::Document,
            Self::Zip => MediaKind::Archive,
            Self::Docx | Self::Xlsx => MediaKind::Office,
        }
    }

    pub fn limit_bytes(self) -> u64 {
        match self {
            Self::Xml => XML_LIMIT,
            _ => self.kind().limit_bytes(),
        }
    }

    pub fn check_size(self, size_bytes: u64) -> Result<(), DomainError> {
        check_size(self.kind(), self.limit_bytes(), size_bytes)
    }
}

fn is_xml(bytes: &[u8]) -> bool {
    let bytes = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes);
    let start = bytes
        .iter()
        .position(|byte| !matches!(byte, b' ' | b'\t' | b'\r' | b'\n'))
        .map_or(&[][..], |index| &bytes[index..]);
    XML_STARTS.iter().any(|marker| {
        start.starts_with(marker)
            && start
                .get(marker.len())
                .is_some_and(|next| matches!(next, b' ' | b'\t' | b'\r' | b'\n' | b'>' | b'/'))
    })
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
    if bytes.starts_with(b"PK\x03\x04") {
        return Some(MediaType::Zip);
    }
    if is_xml(bytes) {
        return Some(MediaType::Xml);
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
            "Este arquivo não é uma foto nem um vídeo válido. Envie uma foto (JPG, PNG ou WEBP) ou um vídeo (MP4, MOV ou WEBM)."
        );
        assert_eq!(
            PHOTO_OR_VIDEO_REFUSED,
            "Este arquivo não é uma foto nem um vídeo válido. Envie uma foto (JPG, PNG ou WEBP) ou um vídeo (MP4, MOV ou WEBM)."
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

    const NOTES: MediaPolicy = MediaPolicy {
        kinds: &[MediaKind::Photo, MediaKind::Document],
        refused_message: "Envie a nota em XML, PDF ou foto.",
        max_bytes: None,
    };
    const IMPORT: MediaPolicy = MediaPolicy {
        kinds: &[MediaKind::Document, MediaKind::Archive],
        refused_message: "Envie XML, PDF ou .zip.",
        max_bytes: None,
    };

    #[test]
    fn an_xml_is_read_from_its_declaration_or_its_nfe_root() {
        for bytes in [
            b"<?xml version=\"1.0\" encoding=\"UTF-8\"?><nfeProc/>".to_vec(),
            b"\xEF\xBB\xBF<?xml version=\"1.0\"?>".to_vec(),
            b" \r\n\t<?xml version=\"1.0\"?>".to_vec(),
            b"<nfeProc xmlns=\"http://www.portalfiscal.inf.br/nfe\">".to_vec(),
            b"<NFe xmlns=\"http://www.portalfiscal.inf.br/nfe\">".to_vec(),
            b"\xEF\xBB\xBF\n<NFe>".to_vec(),
        ] {
            let media = MediaType::sniff_for(&bytes, &NOTES).unwrap();
            assert_eq!(media, MediaType::Xml, "{bytes:?}");
            assert_eq!(media.mime(), "application/xml");
            assert_eq!(media.kind(), MediaKind::Document);
        }
    }

    #[test]
    fn other_markup_is_not_an_xml() {
        for bytes in [
            b"<html><body/></html>".to_vec(),
            b"<NFeX>".to_vec(),
            b"<?xml-stylesheet href=\"a\"?>".to_vec(),
            b"x<?xml version=\"1.0\"?>".to_vec(),
            b"<?XML version=\"1.0\"?>".to_vec(),
            b"\xFF\xFE<\0?\0x\0m\0l\0".to_vec(),
            b"   ".to_vec(),
        ] {
            assert_eq!(
                message_of(MediaType::sniff_for(&bytes, &NOTES).unwrap_err()),
                NOTES.refused_message,
                "{bytes:?}"
            );
        }
    }

    #[test]
    fn an_xml_takes_one_megabyte() {
        assert_eq!(XML_LIMIT, 1024 * 1024);
        assert_eq!(MediaType::Xml.limit_bytes(), XML_LIMIT);
        assert_eq!(NOTES.limit_bytes(MediaType::Xml), XML_LIMIT);
        assert!(MediaType::Xml.check_size(XML_LIMIT).is_ok());
        assert_eq!(
            message_of(MediaType::Xml.check_size(XML_LIMIT + 1).unwrap_err()),
            "O arquivo passa de 1 MB."
        );
    }

    #[cfg(feature = "nfe")]
    #[test]
    fn the_xml_limit_is_the_nfe_readers_limit() {
        assert_eq!(XML_LIMIT, crate::nfe::MAX_XML_BYTES as u64);
    }

    #[test]
    fn a_zip_is_an_archive_of_up_to_fifty_megabytes() {
        let zip = MediaType::sniff_for(b"PK\x03\x04\x14\0\0\0", &IMPORT).unwrap();

        assert_eq!(zip, MediaType::Zip);
        assert_eq!(zip.mime(), "application/zip");
        assert_eq!(zip.kind(), MediaKind::Archive);
        assert_eq!(zip.limit_bytes(), 50 * 1024 * 1024);
        assert_eq!(
            message_of(zip.check_size(ARCHIVE_LIMIT + 1).unwrap_err()),
            "O arquivo passa de 50 MB."
        );
        assert_eq!(
            MediaType::sniff_for(b"<?xml version=\"1.0\"?>", &IMPORT).unwrap(),
            MediaType::Xml
        );
    }

    #[test]
    fn a_zip_is_refused_by_policies_that_do_not_take_archives() {
        for policy in [&NOTES, &CONTRACT] {
            assert_eq!(
                message_of(MediaType::sniff_for(b"PK\x03\x04\x14\0", policy).unwrap_err()),
                policy.refused_message
            );
        }
        assert!(MediaType::sniff(b"PK\x03\x04\x14\0").is_err());
        assert!(MediaType::sniff(b"<?xml version=\"1.0\"?>").is_err());
        assert!(MediaType::sniff_for(b"PK\x05\x06", &IMPORT).is_err());
    }
}
