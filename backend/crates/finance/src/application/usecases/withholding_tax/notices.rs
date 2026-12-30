use std::collections::{BTreeSet, HashMap};

use chrono::TimeDelta;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use crate::application::usecases::{Ports, Repositories};
use crate::enterprise::entities::withholding_notice::{WithholdingChange, WithholdingNotice};

const SHOWN_DAYS: i64 = 7;

pub struct ListWithholdingNoticesResponse {
    pub data: Vec<WithholdingNotice>,
    pub names: HashMap<Uuid, String>,
}

/// The bell: an owner sees every notice but the taxes and rates he changed himself; a member
/// who reads the payables sees the withholdings that moved to another month.
pub struct ListWithholdingNoticesUseCase {
    repositories: Repositories,
    ports: Ports,
}

impl ListWithholdingNoticesUseCase {
    pub fn new(repositories: Repositories, ports: Ports) -> Self {
        Self {
            repositories,
            ports,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
    ) -> Result<ListWithholdingNoticesResponse, UseCaseError> {
        let user_id = actor.caller().require_user()?;
        if actor.caller().assistant_connection_id().is_some() {
            return Err(UseCaseError::Forbidden("user"));
        }
        actor.require("title:read")?;

        let since = shared_kernel::now() - TimeDelta::days(SHOWN_DAYS);
        let mut data = self
            .repositories
            .withholding_taxes
            .notices(actor.company_id(), since, !actor.is_owner())
            .await?;
        data.retain(|notice| {
            notice.changed_by != Some(user_id)
                || matches!(notice.change, WithholdingChange::MonthMoved { .. })
        });
        let users: Vec<Uuid> = data
            .iter()
            .filter_map(|notice| notice.changed_by)
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect();
        let names = if users.is_empty() {
            HashMap::new()
        } else {
            self.ports.members.names(actor.company_id(), &users).await?
        };
        Ok(ListWithholdingNoticesResponse { data, names })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::fixtures::{Kit, date};
    use crate::enterprise::value_objects::withholding_rate::WithholdingRate;
    use crate::enterprise::value_objects::withholding_reason::WithholdingReason;

    fn removed(company_id: Uuid, by: Option<Uuid>) -> WithholdingNotice {
        WithholdingNotice::new(
            company_id,
            &["Funrural"],
            WithholdingChange::TaxRemoved {
                purchase_id: Uuid::now_v7(),
                reason: WithholdingReason::parse("reason", "Produtor isento por liminar").unwrap(),
            },
            by,
        )
    }

    fn rate_changed(company_id: Uuid, by: Option<Uuid>) -> WithholdingNotice {
        WithholdingNotice::new(
            company_id,
            &["Funrural"],
            WithholdingChange::RateChanged {
                reason: WithholdingReason::parse("reason", "Nova lei do Funrural").unwrap(),
                previous: WithholdingRate::new(150).unwrap(),
                rate: WithholdingRate::new(163).unwrap(),
            },
            by,
        )
    }

    fn moved(company_id: Uuid, by: Option<Uuid>) -> WithholdingNotice {
        WithholdingNotice::new(
            company_id,
            &["Funrural"],
            WithholdingChange::MonthMoved {
                purchase_id: Uuid::now_v7(),
                previous: date("2026-09-01"),
                month: date("2026-10-01"),
            },
            by,
        )
    }

    async fn kinds(kit: &Kit, actor: &Actor) -> Result<Vec<&'static str>, UseCaseError> {
        let response =
            ListWithholdingNoticesUseCase::new(kit.repositories.clone(), kit.ports.clone())
                .handle(actor)
                .await?;
        let mut kinds: Vec<&'static str> = response
            .data
            .iter()
            .map(|notice| notice.change.kind())
            .collect();
        kinds.sort_unstable();
        Ok(kinds)
    }

    #[tokio::test]
    async fn the_owner_sees_every_kind_and_a_member_who_reads_payables_only_the_moves() {
        let kit = Kit::new();
        let company = kit.company_id;
        let other = Some(Uuid::now_v7());
        kit.store.seed(|state| {
            state.withholding_notices = vec![
                removed(company, other),
                rate_changed(company, None),
                moved(company, other),
                moved(Uuid::now_v7(), other),
            ];
        });

        assert_eq!(
            kinds(&kit, &kit.owner()).await.unwrap(),
            ["month_moved", "rate_changed", "tax_removed"]
        );
        assert_eq!(
            kinds(&kit, &kit.member(&["title:read"])).await.unwrap(),
            ["month_moved"]
        );
        assert!(matches!(
            kinds(&kit, &kit.member(&["purchase:read"])).await,
            Err(UseCaseError::Forbidden("title:read"))
        ));
    }

    #[tokio::test]
    async fn the_owner_is_not_told_what_he_changed_himself_but_is_told_the_month_moved() {
        let kit = Kit::new();
        let owner = kit.owner();
        let me = owner.user_id();
        kit.store.seed(|state| {
            state.withholding_notices = vec![
                removed(kit.company_id, me),
                rate_changed(kit.company_id, me),
                moved(kit.company_id, me),
            ];
        });

        assert_eq!(kinds(&kit, &owner).await.unwrap(), ["month_moved"]);
    }

    #[tokio::test]
    async fn a_notice_leaves_the_bell_after_a_week() {
        let kit = Kit::new();
        let mut old = moved(kit.company_id, None);
        old.created_at -= TimeDelta::days(SHOWN_DAYS + 1);
        kit.store.seed(|state| state.withholding_notices.push(old));

        assert!(kinds(&kit, &kit.owner()).await.unwrap().is_empty());
    }
}
