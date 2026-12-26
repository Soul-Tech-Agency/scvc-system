use std::str::FromStr;

use shared_kernel::DomainError;
use shared_kernel::storage::{MediaType, UploadPurpose};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QuoteFileKind {
    Excel,
    Pdf,
    Photo,
    Word,
}

impl QuoteFileKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Excel => "excel",
            Self::Pdf => "pdf",
            Self::Photo => "photo",
            Self::Word => "word",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Excel => "Excel",
            Self::Pdf => "PDF",
            Self::Photo => "Foto",
            Self::Word => "Word",
        }
    }
}

impl FromStr for QuoteFileKind {
    type Err = DomainError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value {
            "excel" => Ok(Self::Excel),
            "pdf" => Ok(Self::Pdf),
            "photo" => Ok(Self::Photo),
            "word" => Ok(Self::Word),
            _ => Err(DomainError::Invalid {
                field: "kind",
                message: "Tipo de arquivo inválido.".to_string(),
            }),
        }
    }
}

impl TryFrom<MediaType> for QuoteFileKind {
    type Error = DomainError;

    fn try_from(media: MediaType) -> Result<Self, Self::Error> {
        match media {
            MediaType::Jpeg | MediaType::Png | MediaType::Webp => Ok(Self::Photo),
            MediaType::Pdf => Ok(Self::Pdf),
            MediaType::Docx => Ok(Self::Word),
            MediaType::Xlsx => Ok(Self::Excel),
            _ => Err(DomainError::Invalid {
                field: "file",
                message: UploadPurpose::ProcurementQuoteFile
                    .refused_message()
                    .to_string(),
            }),
        }
    }
}
