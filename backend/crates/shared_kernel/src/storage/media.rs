use crate::error::DomainError;

const PHOTO_LIMIT: u64 = 10 * 1024 * 1024;
const VIDEO_LIMIT: u64 = 60 * 1024 * 1024;
const MP4_BRANDS: &[&[u8; 4]] = &[
    b"isom", b"iso2", b"iso3", b"iso4", b"iso5", b"iso6", b"mp41", b"mp42", b"avc1", b"M4V ",
    b"MSNV", b"dash", b"mmp4",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MediaKind {
    Photo,
    Video,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MediaType {
    Jpeg,
    Png,
    Webp,
    Mp4,
    QuickTime,
    Webm,
}

impl MediaType {
    pub fn sniff(first_bytes: &[u8]) -> Result<Self, DomainError> {
        if first_bytes.is_empty() {
            return Err(invalid("O arquivo está vazio."));
        }
        detect(first_bytes).ok_or_else(|| {
            invalid("Envie uma foto (JPG, PNG ou WEBP) ou um vídeo (MP4, MOV ou WEBM).")
        })
    }

    pub fn mime(self) -> &'static str {
        match self {
            Self::Jpeg => "image/jpeg",
            Self::Png => "image/png",
            Self::Webp => "image/webp",
            Self::Mp4 => "video/mp4",
            Self::QuickTime => "video/quicktime",
            Self::Webm => "video/webm",
        }
    }

    pub fn kind(self) -> MediaKind {
        match self {
            Self::Jpeg | Self::Png | Self::Webp => MediaKind::Photo,
            Self::Mp4 | Self::QuickTime | Self::Webm => MediaKind::Video,
        }
    }

    pub fn limit_bytes(self) -> u64 {
        match self.kind() {
            MediaKind::Photo => PHOTO_LIMIT,
            MediaKind::Video => VIDEO_LIMIT,
        }
    }

    pub fn check_size(self, size_bytes: u64) -> Result<(), DomainError> {
        if size_bytes <= self.limit_bytes() {
            return Ok(());
        }
        Err(invalid(match self.kind() {
            MediaKind::Photo => "A foto passa de 10 MB.",
            MediaKind::Video => "O vídeo passa de 60 MB. Grave um vídeo mais curto.",
        }))
    }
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
}
