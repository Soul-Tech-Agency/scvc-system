pub mod get;
pub mod list;
pub mod purge;
pub mod register;
pub mod remove;
pub mod set_auto_reversal;
pub mod update;

use std::collections::HashMap;

use chrono::{DateTime, Utc};
use serde_json::{Value, json};
use shared_kernel::UseCaseError;
use uuid::Uuid;

use super::{rule, unique};
use crate::application::ports::membership_directory::MembershipDirectory;
use crate::application::repositories::traits::scale_repository::{
    AutoReversalVolume, ScaleRepository,
};
use crate::enterprise::entities::scale::Scale;
use crate::enterprise::value_objects::scale_review::daily_cap;

const NAME_IN_USE: &str = "Já existe uma balança com este nome nesta companhia.";

fn scale_json(scale: &Scale) -> Value {
    json!({
        "id": scale.id(),
        "company_id": scale.company_id(),
        "name": scale.name(),
        "responsible_user_id": scale.responsible_user_id(),
        "created_at": scale.created_at(),
        "deleted_at": scale.deleted_at(),
    })
}

async fn check_responsible(
    memberships: &dyn MembershipDirectory,
    company_id: Uuid,
    user_id: Uuid,
) -> Result<(), UseCaseError> {
    if memberships
        .allows(company_id, user_id, "ticket:read")
        .await?
    {
        return Ok(());
    }
    Err(rule(
        "invalid_responsible",
        "O responsável precisa ser membro da companhia e poder ver os tickets.",
    ))
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ScaleLabels {
    responsibles: HashMap<Uuid, String>,
    last_tickets: HashMap<Uuid, DateTime<Utc>>,
    auto_reversals: HashMap<Uuid, AutoReversalVolume>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AutoReversalUsage {
    pub daily_cap: i64,
    pub used_last_24h: i64,
}

impl ScaleLabels {
    pub async fn load(
        scales: &dyn ScaleRepository,
        memberships: &dyn MembershipDirectory,
        company_id: Uuid,
        list: &[&Scale],
    ) -> Result<Self, UseCaseError> {
        if list.is_empty() {
            return Ok(Self::default());
        }
        let responsibles = unique(list.iter().flat_map(|scale| {
            std::iter::once(scale.responsible_user_id())
                .chain(scale.auto_resolve_enabled_by_user_id())
        }));
        let ids = unique(list.iter().map(|scale| scale.id()));
        Ok(Self {
            responsibles: memberships.names(company_id, &responsibles).await?,
            last_tickets: scales.last_tickets(company_id, &ids).await?,
            auto_reversals: scales
                .auto_reversal_volumes(company_id, &ids, Utc::now())
                .await?,
        })
    }

    pub fn auto_reversal(&self, scale_id: Uuid) -> AutoReversalUsage {
        let volume = self
            .auto_reversals
            .get(&scale_id)
            .copied()
            .unwrap_or_default();
        AutoReversalUsage {
            daily_cap: daily_cap(volume.tickets, volume.days_with_tickets),
            used_last_24h: volume.used_last_24h,
        }
    }

    pub fn user_name(&self, user_id: Uuid) -> Option<&str> {
        self.responsibles.get(&user_id).map(String::as_str)
    }

    pub fn responsible_name(&self, user_id: Uuid) -> Option<&str> {
        self.responsibles.get(&user_id).map(String::as_str)
    }

    pub fn last_ticket_at(&self, scale_id: Uuid) -> Option<DateTime<Utc>> {
        self.last_tickets.get(&scale_id).copied()
    }
}
