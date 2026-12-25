use shared_kernel::DomainError;
use shared_kernel::storage::{MediaType, UploadPurpose};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TaskFileKind {
    Excel,
    Pdf,
    Photo,
    Word,
}

text_enum!(TaskFileKind, "kind", "Tipo de arquivo inválido.", {
    Excel => "excel",
    Pdf => "pdf",
    Photo => "photo",
    Word => "word",
});

pub fn refused() -> DomainError {
    DomainError::Invalid {
        field: "file",
        message: UploadPurpose::TasksTaskFile.refused_message().to_string(),
    }
}

impl TryFrom<MediaType> for TaskFileKind {
    type Error = DomainError;

    fn try_from(media: MediaType) -> Result<Self, Self::Error> {
        match media {
            MediaType::Jpeg | MediaType::Png | MediaType::Webp => Ok(Self::Photo),
            MediaType::Pdf => Ok(Self::Pdf),
            MediaType::Docx => Ok(Self::Word),
            MediaType::Xlsx => Ok(Self::Excel),
            _ => Err(refused()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_through_its_stored_text_and_takes_only_its_types() {
        for kind in TaskFileKind::ALL {
            assert_eq!(kind.as_str().parse::<TaskFileKind>().unwrap(), *kind);
        }
        for media in [MediaType::Zip, MediaType::Xml, MediaType::Mp4] {
            assert!(TaskFileKind::try_from(media).is_err());
        }
    }
}
