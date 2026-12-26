use std::collections::HashMap;

use async_trait::async_trait;
use shared_kernel::{Page, PageRequest, RepositoryError};
use uuid::Uuid;

use super::unit_of_work::Stored;
use crate::enterprise::entities::person_card_label::PersonCardLabel;
use crate::enterprise::entities::title::Reimbursement;

/// The label of an offset, as a settlement shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OffsetLabel {
    pub id: Uuid,
    pub name: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LabelUse {
    pub offset_id: Uuid,
    pub company_id: Uuid,
    pub label_id: Uuid,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReimbursementChange {
    Marked {
        company_id: Uuid,
        title_id: Uuid,
        installment_number: i16,
        reimbursement: Reimbursement,
    },
    Undone {
        company_id: Uuid,
        id: Uuid,
    },
}

/// What ADR 0053 D9 adds to a commit. The labels, and those used, are locked at the cards' step.
#[derive(Debug, Clone, Default)]
pub struct PaidByOtherChanges {
    pub labels: Vec<Stored<PersonCardLabel>>,
    pub used: Vec<LabelUse>,
    pub reimbursements: Vec<ReimbursementChange>,
}

/// Another label of the company, not removed, has the name.
pub const LABEL_NAME_KEY: &str = "card_labels_name_key";
/// The label was removed before the commit that uses it.
pub const LABEL_GONE: &str = "finance.card_labels.gone";

#[async_trait]
pub trait PaidByOtherRepository: Send + Sync {
    /// A label by its id, also a removed one.
    async fn find_any(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<PersonCardLabel>, RepositoryError>;

    async fn list(
        &self,
        company_id: Uuid,
        page: &PageRequest,
    ) -> Result<Page<PersonCardLabel>, RepositoryError>;

    /// By offset, also when the label was removed.
    async fn labels_of(
        &self,
        company_id: Uuid,
        offset_ids: &[Uuid],
    ) -> Result<HashMap<Uuid, OffsetLabel>, RepositoryError>;
}
