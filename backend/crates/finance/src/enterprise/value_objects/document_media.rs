use shared_kernel::DomainError;
use shared_kernel::storage::{MediaKind, MediaPolicy, MediaType};

use crate::documents::s0a_stub::{MAX_XML_BYTES, looks_like_xml};

const MEGABYTE: u64 = 1024 * 1024;
pub const REFUSED_TYPE: &str = "Envie o documento em PDF, foto (JPG ou PNG) ou XML de NF-e.";

/// The kernel policy for the photo and PDF part of `DOCUMENTS_POLICY`; the XML part is the S0a
/// stub's sniffing until `MediaType::Xml` lands.
const KERNEL_POLICY: MediaPolicy = MediaPolicy {
    kinds: &[MediaKind::Photo, MediaKind::Document],
    refused_message: REFUSED_TYPE,
    max_bytes: None,
};

/// What a document version holds, read from its bytes (Decision 4, "Media").
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DocumentMedia {
    Jpeg,
    Png,
    Pdf,
    Xml,
}

fn invalid(message: &str) -> DomainError {
    DomainError::Invalid {
        field: "file",
        message: message.to_string(),
    }
}

impl DocumentMedia {
    pub fn sniff(first_bytes: &[u8]) -> Result<Self, DomainError> {
        if first_bytes.is_empty() {
            return Err(invalid("O arquivo está vazio."));
        }
        if looks_like_xml(first_bytes) {
            return Ok(Self::Xml);
        }
        match MediaType::sniff_for(first_bytes, &KERNEL_POLICY)? {
            MediaType::Jpeg => Ok(Self::Jpeg),
            MediaType::Png => Ok(Self::Png),
            MediaType::Pdf => Ok(Self::Pdf),
            _ => Err(invalid(REFUSED_TYPE)),
        }
    }

    pub fn from_stored(media: &str, content_type: &str) -> Option<Self> {
        match (media, content_type) {
            ("photo", "image/jpeg") => Some(Self::Jpeg),
            ("photo", "image/png") => Some(Self::Png),
            ("pdf", "application/pdf") => Some(Self::Pdf),
            ("xml", "application/xml") => Some(Self::Xml),
            _ => None,
        }
    }

    /// `photo`, `pdf` or `xml`, as stored.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Jpeg | Self::Png => "photo",
            Self::Pdf => "pdf",
            Self::Xml => "xml",
        }
    }

    /// The fixed content type every byte route serves (Amendment 5, M2).
    pub fn mime(self) -> &'static str {
        match self {
            Self::Jpeg => "image/jpeg",
            Self::Png => "image/png",
            Self::Pdf => "application/pdf",
            Self::Xml => "application/xml",
        }
    }

    pub fn extension(self) -> &'static str {
        match self {
            Self::Jpeg => "jpg",
            Self::Png => "png",
            Self::Pdf => "pdf",
            Self::Xml => "xml",
        }
    }

    pub fn is_photo(self) -> bool {
        matches!(self, Self::Jpeg | Self::Png)
    }

    /// Photo 10 MB, PDF 20 MB, XML 1 MB (fiscal's `MAX_XML_BYTES`).
    pub fn limit_bytes(self) -> u64 {
        match self {
            Self::Jpeg | Self::Png => 10 * MEGABYTE,
            Self::Pdf => 20 * MEGABYTE,
            Self::Xml => MAX_XML_BYTES,
        }
    }

    pub fn check_size(self, size_bytes: u64) -> Result<(), DomainError> {
        if size_bytes == 0 {
            return Err(invalid("O arquivo está vazio."));
        }
        if size_bytes <= self.limit_bytes() {
            return Ok(());
        }
        Err(invalid(match self {
            Self::Jpeg | Self::Png => "A foto passa de 10 MB.",
            Self::Pdf => "O arquivo passa de 20 MB.",
            Self::Xml => "O XML passa de 1 MB.",
        }))
    }
}

/// A JPEG that still carries an APP1 `Exif` segment before its scan data. The device strips
/// every EXIF block (location, serial, thumbnail), so this only catches a bypass; it scans the
/// segment markers only, with no decoder (sec-review-fe-attachments L-3).
pub fn jpeg_has_exif(bytes: &[u8]) -> bool {
    if !bytes.starts_with(&[0xFF, 0xD8]) {
        return false;
    }
    let mut at = 2;
    while at + 4 <= bytes.len() {
        if bytes[at] != 0xFF {
            return false;
        }
        let marker = bytes[at + 1];
        if marker == 0xFF {
            at += 1;
            continue;
        }
        if marker == 0xDA || marker == 0xD9 {
            return false;
        }
        if (0xD0..=0xD7).contains(&marker) || marker == 0x01 {
            at += 2;
            continue;
        }
        let length = usize::from(u16::from_be_bytes([bytes[at + 2], bytes[at + 3]]));
        if length < 2 {
            return false;
        }
        let data = &bytes[(at + 4).min(bytes.len())..(at + 2 + length).min(bytes.len())];
        if marker == 0xE1 && data.starts_with(b"Exif\0") {
            return true;
        }
        at += 2 + length;
    }
    false
}

/// A PNG with an `eXIf` chunk (the PNG form of EXIF), found by walking the chunk headers.
pub fn png_has_exif(bytes: &[u8]) -> bool {
    const SIGNATURE: &[u8] = b"\x89PNG\r\n\x1a\n";
    if !bytes.starts_with(SIGNATURE) {
        return false;
    }
    let mut at = SIGNATURE.len();
    while at + 8 <= bytes.len() {
        let length = u32::from_be_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]]);
        let kind = &bytes[at + 4..at + 8];
        if kind == b"eXIf" {
            return true;
        }
        if kind == b"IEND" {
            return false;
        }
        let Some(next) = usize::try_from(length)
            .ok()
            .and_then(|length| at.checked_add(12)?.checked_add(length))
        else {
            return false;
        };
        at = next;
    }
    false
}

/// Whether a photo still carries EXIF metadata.
pub fn photo_has_exif(media: DocumentMedia, bytes: &[u8]) -> bool {
    match media {
        DocumentMedia::Jpeg => jpeg_has_exif(bytes),
        DocumentMedia::Png => png_has_exif(bytes),
        DocumentMedia::Pdf | DocumentMedia::Xml => false,
    }
}

pub fn photo_has_metadata() -> DomainError {
    DomainError::Rule {
        code: "photo_has_metadata",
        message: "A foto ainda tem metadados (EXIF). Envie de novo pelo aplicativo.".to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn segment(marker: u8, data: &[u8]) -> Vec<u8> {
        let length = u16::try_from(data.len() + 2).unwrap().to_be_bytes();
        [vec![0xFF, marker], length.to_vec(), data.to_vec()].concat()
    }

    #[test]
    fn a_jpeg_with_an_exif_app1_segment_is_found_and_one_without_is_not() {
        let start = vec![0xFF, 0xD8];
        let jfif = segment(0xE0, b"JFIF\0\x01\x01");
        let exif = segment(0xE1, b"Exif\0\0MM\0*");
        let xmp = segment(0xE1, b"http://ns.adobe.com/xap/1.0/\0");
        let scan = [vec![0xFF, 0xDA, 0, 2], b"Exif\0\0 inside the scan".to_vec()].concat();
        let with = [start.clone(), jfif.clone(), exif, scan.clone()].concat();
        let without = [start.clone(), jfif, xmp, scan].concat();
        assert!(jpeg_has_exif(&with));
        assert!(!jpeg_has_exif(&without));
        assert!(!jpeg_has_exif(b"%PDF-1.7"));
        assert!(!jpeg_has_exif(&[0xFF, 0xD8, 0xFF, 0xE1, 0x00]));
    }

    #[test]
    fn a_png_with_an_exif_chunk_is_found() {
        let chunk = |kind: &[u8], data: &[u8]| {
            [
                u32::try_from(data.len()).unwrap().to_be_bytes().to_vec(),
                kind.to_vec(),
                data.to_vec(),
                vec![0, 0, 0, 0],
            ]
            .concat()
        };
        let signature = b"\x89PNG\r\n\x1a\n".to_vec();
        let header = chunk(b"IHDR", &[0; 13]);
        let with = [
            signature.clone(),
            header.clone(),
            chunk(b"eXIf", b"MM\0*"),
            chunk(b"IEND", b""),
        ]
        .concat();
        let without = [signature, header, chunk(b"IDAT", b"x"), chunk(b"IEND", b"")].concat();
        assert!(png_has_exif(&with));
        assert!(!png_has_exif(&without));
        assert!(photo_has_exif(DocumentMedia::Png, &with));
        assert!(!photo_has_exif(DocumentMedia::Pdf, &with));
    }

    fn message(error: DomainError) -> String {
        match error {
            DomainError::Invalid {
                field: "file",
                message,
            } => message,
            other => panic!("expected an invalid file, got {other:?}"),
        }
    }

    #[test]
    fn photos_pdfs_and_xml_are_told_apart_by_their_bytes() {
        assert_eq!(
            DocumentMedia::sniff(&[0xFF, 0xD8, 0xFF, 0xE0, 0, 0x10]).unwrap(),
            DocumentMedia::Jpeg
        );
        assert_eq!(
            DocumentMedia::sniff(b"%PDF-1.7\n").unwrap(),
            DocumentMedia::Pdf
        );
        assert_eq!(
            DocumentMedia::sniff(b"<?xml version=\"1.0\"?><nfeProc>").unwrap(),
            DocumentMedia::Xml
        );
    }

    #[test]
    fn a_webp_a_video_and_unknown_bytes_are_refused() {
        let webp = b"RIFF\x24\0\0\0WEBPVP8 ";
        assert_eq!(
            message(DocumentMedia::sniff(webp).unwrap_err()),
            REFUSED_TYPE
        );
        let mp4 = b"\0\0\0\x18ftypisom\0\0\0\0isomavc1";
        assert_eq!(
            message(DocumentMedia::sniff(mp4).unwrap_err()),
            REFUSED_TYPE
        );
        assert_eq!(
            message(DocumentMedia::sniff(b"hello").unwrap_err()),
            REFUSED_TYPE
        );
        assert_eq!(
            message(DocumentMedia::sniff(b"").unwrap_err()),
            "O arquivo está vazio."
        );
    }

    #[test]
    fn each_media_has_its_limit() {
        assert!(DocumentMedia::Pdf.check_size(20 * MEGABYTE).is_ok());
        assert_eq!(
            message(
                DocumentMedia::Pdf
                    .check_size(20 * MEGABYTE + 1)
                    .unwrap_err()
            ),
            "O arquivo passa de 20 MB."
        );
        assert_eq!(
            message(
                DocumentMedia::Png
                    .check_size(10 * MEGABYTE + 1)
                    .unwrap_err()
            ),
            "A foto passa de 10 MB."
        );
        assert_eq!(
            message(DocumentMedia::Xml.check_size(MEGABYTE + 1).unwrap_err()),
            "O XML passa de 1 MB."
        );
    }

    #[test]
    fn the_stored_pair_round_trips() {
        for media in [
            DocumentMedia::Jpeg,
            DocumentMedia::Png,
            DocumentMedia::Pdf,
            DocumentMedia::Xml,
        ] {
            assert_eq!(
                DocumentMedia::from_stored(media.as_str(), media.mime()),
                Some(media)
            );
        }
        assert_eq!(DocumentMedia::from_stored("photo", "image/webp"), None);
    }
}
