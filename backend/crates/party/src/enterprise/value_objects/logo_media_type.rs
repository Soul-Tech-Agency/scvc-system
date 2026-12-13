use std::str::FromStr;

use shared_kernel::DomainError;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LogoMediaType {
    Png,
    Jpeg,
}

impl LogoMediaType {
    pub fn as_str(&self) -> &'static str {
        match self {
            LogoMediaType::Png => "image/png",
            LogoMediaType::Jpeg => "image/jpeg",
        }
    }

    pub fn extension(&self) -> &'static str {
        match self {
            LogoMediaType::Png => "png",
            LogoMediaType::Jpeg => "jpg",
        }
    }
}

impl FromStr for LogoMediaType {
    type Err = DomainError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value {
            "image/png" => Ok(LogoMediaType::Png),
            "image/jpeg" => Ok(LogoMediaType::Jpeg),
            _ => Err(DomainError::Invalid {
                field: "media_type",
                message: "Envie uma imagem PNG ou JPEG.".to_string(),
            }),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn is_stored_as_its_mime_type_and_round_trips() {
        for (media_type, text) in [
            (LogoMediaType::Png, "image/png"),
            (LogoMediaType::Jpeg, "image/jpeg"),
        ] {
            assert_eq!(media_type.as_str(), text);
            assert_eq!(text.parse::<LogoMediaType>().unwrap(), media_type);
        }
    }

    #[test]
    fn a_jpeg_is_exported_as_jpg_and_a_png_as_png() {
        assert_eq!(LogoMediaType::Png.extension(), "png");
        assert_eq!(LogoMediaType::Jpeg.extension(), "jpg");
    }

    #[test]
    fn refuses_any_other_type() {
        for text in ["image/webp", "image/svg+xml", "IMAGE/PNG", ""] {
            assert!(text.parse::<LogoMediaType>().is_err(), "{text}");
        }
    }
}
