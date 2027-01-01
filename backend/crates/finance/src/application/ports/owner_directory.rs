use std::collections::HashMap;

use async_trait::async_trait;
use shared_kernel::UseCaseError;
use uuid::Uuid;

/// A farm among the companies asked about. Its document never leaves the port.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FarmByCpf {
    pub company_id: Uuid,
    pub name: String,
    /// The only partner asked about with the farm's CPF; `None` when the farm has a CNPJ, or none
    /// or more than one of them has it.
    pub partner_id: Option<Uuid>,
}

/// Ownership read live from `party` (ADR 0025 Decision 1 and Delta 1 M-1).
#[async_trait]
pub trait OwnerDirectory: Send + Sync {
    /// The user is an owner of the company now, and neither the membership, the user nor the
    /// company is removed. `false` for a company that does not exist.
    async fn is_owner(&self, company_id: Uuid, user_id: Uuid) -> Result<bool, UseCaseError>;

    /// The user is an active member of the company now and may do this there: an owner, or a member
    /// with the permission.
    async fn allows(
        &self,
        company_id: Uuid,
        user_id: Uuid,
        permission: &str,
    ) -> Result<bool, UseCaseError>;

    /// The companies not removed where the user may do this now, as `allows` answers.
    async fn companies_open_to(
        &self,
        user_id: Uuid,
        permission: &str,
    ) -> Result<Vec<Uuid>, UseCaseError>;

    /// At least one user is an owner of both companies now, and neither company is removed.
    async fn share_an_owner(&self, one: Uuid, other: Uuid) -> Result<bool, UseCaseError>;

    /// The names of the companies that exist and are not removed. A removed company's links are
    /// left out of the other company's lists (ADR 0025 Decision 6).
    async fn company_names(&self, ids: &[Uuid]) -> Result<HashMap<Uuid, String>, UseCaseError>;

    /// Which of `farm_ids` are farms not removed, each with the one of `partner_ids`, partners of
    /// `company_id`, that has the same CPF.
    async fn farms_by_cpf(
        &self,
        company_id: Uuid,
        partner_ids: &[Uuid],
        farm_ids: &[Uuid],
    ) -> Result<Vec<FarmByCpf>, UseCaseError>;
}
