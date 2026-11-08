use chrono::{DateTime, Utc};
use shared_kernel::DomainError;
use uuid::Uuid;

use crate::enterprise::entities::contract_attachment::{
    ContractAttachment, Removal, position_among,
};
use crate::enterprise::value_objects::contract_number::ContractNumber;

pub const FILE_PREFIX: &str = "contrato-socio";
pub const NOT_LINKED: &str = "Esta carga não está ligada a este contrato.";

pub fn not_linked() -> DomainError {
    DomainError::Invalid {
        field: "withdrawal_id",
        message: NOT_LINKED.to_string(),
    }
}

/// The sócio's note or signed copy attached to a partner contract: the file rules (types, limits,
/// keys, hash, removal) of a contract attachment, plus the load it covers (ADR 0019, Decision 6).
/// `file.contract_id()` is the partner contract's id.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PartnerContractAttachment {
    file: ContractAttachment,
    withdrawal_id: Option<Uuid>,
}

impl PartnerContractAttachment {
    pub fn new(file: ContractAttachment, withdrawal_id: Option<Uuid>) -> Self {
        Self {
            file,
            withdrawal_id,
        }
    }

    pub fn file(&self) -> &ContractAttachment {
        &self.file
    }

    pub fn id(&self) -> Uuid {
        self.file.id()
    }

    pub fn company_id(&self) -> Uuid {
        self.file.company_id()
    }

    pub fn partner_contract_id(&self) -> Uuid {
        self.file.contract_id()
    }

    pub fn withdrawal_id(&self) -> Option<Uuid> {
        self.withdrawal_id
    }

    pub fn uploaded_at(&self) -> DateTime<Utc> {
        self.file.uploaded_at()
    }

    pub fn removal(&self) -> Option<Removal> {
        self.file.removal()
    }

    pub fn is_removed(&self) -> bool {
        self.file.is_removed()
    }

    pub fn remove(&mut self, removed_by: Uuid) {
        self.file.remove(removed_by);
    }

    pub fn name_the_load(&mut self, withdrawal_id: Option<Uuid>) {
        self.withdrawal_id = withdrawal_id;
    }

    pub fn file_name(&self, number: &ContractNumber, position: usize) -> String {
        self.file
            .file_name_with(FILE_PREFIX, Some(number), position)
    }
}

pub fn position_of(attachments: &[PartnerContractAttachment], id: Uuid) -> usize {
    position_among(
        attachments
            .iter()
            .map(|attachment| (attachment.uploaded_at(), attachment.id())),
        id,
    )
}

#[cfg(test)]
mod tests {
    use shared_kernel::storage::MediaType;

    use super::*;
    use crate::enterprise::entities::contract_attachment::ContractAttachmentUpload;

    const SHA: &str = "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855";

    fn attachment(withdrawal: Option<Uuid>) -> PartnerContractAttachment {
        let file = ContractAttachmentUpload::new(
            Uuid::now_v7(),
            Uuid::now_v7(),
            MediaType::Pdf,
            Uuid::now_v7(),
        )
        .unwrap()
        .stored(10, SHA.to_string())
        .unwrap();
        PartnerContractAttachment::new(file, withdrawal)
    }

    #[test]
    fn the_file_is_named_after_the_partner_contract_and_its_place() {
        let number = ContractNumber::new("004/2026").unwrap();

        assert_eq!(
            attachment(None).file_name(&number, 2),
            "contrato-socio-004-2026-2.pdf"
        );
    }

    #[test]
    fn a_load_is_named_and_cleared_and_removal_sets_both_stamps() {
        let load = Uuid::now_v7();
        let mut attached = attachment(Some(load));
        assert_eq!(attached.withdrawal_id(), Some(load));

        attached.name_the_load(None);
        attached.remove(Uuid::now_v7());

        assert_eq!(attached.withdrawal_id(), None);
        assert!(attached.is_removed());
    }

    #[test]
    fn a_position_counts_removed_attachments_in_the_order_they_were_sent() {
        let mut first = attachment(None);
        let second = attachment(None);
        first.remove(Uuid::now_v7());
        let all = vec![first.clone(), second.clone()];

        assert_eq!(position_of(&all, first.id()), 1);
        assert_eq!(position_of(&all, second.id()), 2);
        assert_eq!(position_of(&all, Uuid::now_v7()), 3);
    }
}
