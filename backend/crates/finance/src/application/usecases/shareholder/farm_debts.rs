//! What a sócio's farm owes the company (SOC-P7), beside his position and never in its sums. The
//! farm is his by its CPF, read now (user, 2026-12-30): nothing is stored and nothing is guessed.
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use crate::application::ports::owner_directory::OwnerDirectory;
use crate::application::usecases::Repositories;
use crate::enterprise::value_objects::shareholder_position::to_cents;

const TITLE_READ: &str = "title:read";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FarmDebt {
    pub farm_name: String,
    pub open_amount: i64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FarmDebts {
    pub of_partner: Vec<FarmDebt>,
    /// The farms that owe and are linked to no sócio, by name, with why.
    pub not_linked: Vec<FarmNotLinked>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FarmNotLinked {
    pub farm_name: String,
    pub reason: NotLinkedReason,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NotLinkedReason {
    /// Its document is no sócio's CPF.
    OtherCpf,
    /// It has a sócio's CPF, and more than one sócio in its own Settings.
    SeveralPartners,
    /// It has a sócio's CPF, and the one sócio in its own Settings has another.
    OtherPartner,
}

impl NotLinkedReason {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::OtherCpf => "other_cpf",
            Self::SeveralPartners => "several_partners",
            Self::OtherPartner => "other_partner",
        }
    }
}

/// Only for who may read titles here and in the farm's company, both read now. An assistant connection covers only the
/// companies chosen for it, so it reads none; neither does a caller that is not a user.
pub async fn farm_debts(
    repositories: &Repositories,
    owners: &dyn OwnerDirectory,
    actor: &Actor,
    partner_id: Uuid,
) -> Result<FarmDebts, UseCaseError> {
    let mut found = FarmDebts::default();
    let Some(user_id) = actor
        .user_id()
        .filter(|_| actor.caller().assistant_connection_id().is_none() && actor.has(TITLE_READ))
    else {
        return Ok(found);
    };
    let company_id = actor.company_id();
    let mut owed = Vec::new();
    for (other, open) in repositories
        .shareholders
        .owed_by_companies(company_id)
        .await?
    {
        if owners.allows(other, user_id, TITLE_READ).await? {
            owed.push((other, open));
        }
    }
    if owed.is_empty() {
        return Ok(found);
    }
    let settings = repositories.settings.get(company_id).await?;
    let ids: Vec<Uuid> = owed.iter().map(|(other, _)| *other).collect();
    for farm in owners
        .farms_by_cpf(company_id, settings.shareholder_ids(), &ids)
        .await?
    {
        let partners_there = repositories.settings.get(farm.company_id).await?;
        let owner = match (farm.partner_id, partners_there.shareholder_ids()) {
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
        };
        if owner == Ok(partner_id) {
            let open = owed
                .iter()
                .filter(|(other, _)| *other == farm.company_id)
                .map(|(_, open)| open)
                .sum();
            found.of_partner.push(FarmDebt {
                farm_name: farm.name,
                open_amount: to_cents(open)?,
            });
        } else if let Err(reason) = owner {
            found.not_linked.push(FarmNotLinked {
                farm_name: farm.name,
                reason,
            });
        }
    }
    found
        .of_partner
        .sort_by(|one, other| one.farm_name.cmp(&other.farm_name));
    found
        .not_linked
        .sort_by(|one, other| one.farm_name.cmp(&other.farm_name));
    Ok(found)
}
