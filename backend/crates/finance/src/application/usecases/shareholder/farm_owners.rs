//! Whose each farm is (SOC-P7), read now: the sócio the owner chose in Configurações, while he is
//! on the list of sócios and his record exists; otherwise the one with the farm's CPF (user,
//! 2026-12-30).
use chrono::{DateTime, Utc};
use shared_kernel::UseCaseError;
use uuid::Uuid;

use super::farm_debts::NotLinkedReason;
use crate::application::ports::owner_directory::{FarmByCpf, OwnerDirectory};
use crate::application::usecases::settings::Shareholder;
use crate::application::usecases::{Ports, Repositories};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChosenShareholder {
    pub shareholder: Shareholder,
    /// `false` while he is off the list of sócios, or his record is removed: it counts for nothing.
    pub in_force: bool,
    pub linked_by: Uuid,
    pub linked_at: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FarmOwner {
    pub company_id: Uuid,
    pub farm_name: String,
    pub by_cpf: Result<Shareholder, NotLinkedReason>,
    pub choice: Option<ChosenShareholder>,
}

impl FarmOwner {
    pub fn owner(&self) -> Result<Uuid, NotLinkedReason> {
        match (&self.choice, &self.by_cpf) {
            (Some(choice), _) if choice.in_force => Ok(choice.shareholder.partner_id),
            (_, Ok(shareholder)) => Ok(shareholder.partner_id),
            (_, Err(reason)) => Err(*reason),
        }
    }
}

/// Of `farm_ids`, the farms not removed, by name.
pub async fn farm_owners(
    repositories: &Repositories,
    ports: &Ports,
    owners: &dyn OwnerDirectory,
    company_id: Uuid,
    farm_ids: &[Uuid],
) -> Result<Vec<FarmOwner>, UseCaseError> {
    let settings = repositories.settings.get(company_id).await?;
    let current = settings.shareholder_ids();
    let choices = repositories.shareholders.farm_choices(company_id).await?;
    let ids: Vec<Uuid> = current
        .iter()
        .copied()
        .chain(choices.iter().map(|choice| choice.partner_id))
        .collect();
    let names = ports.partners.names(company_id, &ids).await?;
    let named = |partner_id: Uuid| Shareholder {
        partner_id,
        partner_name: names.get(&partner_id).cloned(),
    };
    let mut found = Vec::new();
    for farm in owners.farms_by_cpf(company_id, current, farm_ids).await? {
        let choice = choices
            .iter()
            .find(|choice| choice.farm_company_id == farm.company_id)
            .map(|choice| ChosenShareholder {
                shareholder: named(choice.partner_id),
                in_force: current.contains(&choice.partner_id)
                    && names.contains_key(&choice.partner_id),
                linked_by: choice.linked_by,
                linked_at: choice.linked_at,
            });
        found.push(FarmOwner {
            company_id: farm.company_id,
            by_cpf: owner_by_cpf(repositories, owners, &farm).await?.map(named),
            farm_name: farm.name,
            choice,
        });
    }
    found.sort_by(|one, other| {
        (&one.farm_name, one.company_id).cmp(&(&other.farm_name, other.company_id))
    });
    Ok(found)
}

async fn owner_by_cpf(
    repositories: &Repositories,
    owners: &dyn OwnerDirectory,
    farm: &FarmByCpf,
) -> Result<Result<Uuid, NotLinkedReason>, UseCaseError> {
    let partners_there = repositories.settings.get(farm.company_id).await?;
    Ok(match (farm.partner_id, partners_there.shareholder_ids()) {
        (None, _) => Err(NotLinkedReason::OtherCpf),
        (Some(owner), []) => Ok(owner),
        (Some(owner), there @ [_]) => {
            let same = owners
                .farms_by_cpf(farm.company_id, there, &[farm.company_id])
                .await?;
            if same.iter().any(|farm| farm.partner_id.is_some()) {
                Ok(owner)
            } else {
                Err(NotLinkedReason::OtherPartner)
            }
        }
        (Some(_), _) => Err(NotLinkedReason::SeveralPartners),
    })
}
