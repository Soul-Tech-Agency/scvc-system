use shared_kernel::DomainError;
use shared_kernel::storage::MediaKind;

use crate::enterprise::entities::contract_attachment::REFUSED_TYPE;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ContractAttachmentKind {
    Photo,
    Document,
}

text_enum!(ContractAttachmentKind, "kind", "Escolha um PDF ou uma foto.", {
    Photo => "photo",
    Document => "document",
});

impl TryFrom<MediaKind> for ContractAttachmentKind {
    type Error = DomainError;

    fn try_from(kind: MediaKind) -> Result<Self, Self::Error> {
        match kind {
            MediaKind::Photo => Ok(ContractAttachmentKind::Photo),
            MediaKind::Document => Ok(ContractAttachmentKind::Document),
            MediaKind::Video | MediaKind::Archive | MediaKind::Office => {
                Err(DomainError::Invalid {
                    field: "file",
                    message: REFUSED_TYPE.to_string(),
                })
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    text_enum_tests!(ContractAttachmentKind);

    #[test]
    fn a_contract_takes_photos_and_documents_but_never_a_video() {
        assert_eq!(
            ContractAttachmentKind::try_from(MediaKind::Photo).unwrap(),
            ContractAttachmentKind::Photo
        );
        assert_eq!(
            ContractAttachmentKind::try_from(MediaKind::Document).unwrap(),
            ContractAttachmentKind::Document
        );
        assert!(matches!(
            ContractAttachmentKind::try_from(MediaKind::Video),
            Err(DomainError::Invalid { field: "file", message }) if message == REFUSED_TYPE
        ));
    }
}
