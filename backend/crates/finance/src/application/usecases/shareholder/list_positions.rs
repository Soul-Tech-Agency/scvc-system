use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{require_read, totals};
use crate::application::usecases::{Ports, Repositories};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShareholderPositionSummary {
    pub partner_id: Uuid,
    pub partner_name: String,
    pub company_owes_total: i64,
    pub shareholder_owes_total: i64,
    pub net: i64,
    pub grain_value_missing: bool,
}

pub struct ListShareholderPositionsRequest;

pub struct ListShareholderPositionsResponse {
    pub data: Vec<ShareholderPositionSummary>,
}

pub struct ListShareholderPositionsUseCase {
    repositories: Repositories,
    ports: Ports,
}

impl ListShareholderPositionsUseCase {
    pub fn new(repositories: Repositories, ports: Ports) -> Self {
        Self {
            repositories,
            ports,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        _request: ListShareholderPositionsRequest,
    ) -> Result<ListShareholderPositionsResponse, UseCaseError> {
        require_read(actor)?;
        let company_id = actor.company_id();
        let snapshot = self
            .repositories
            .shareholders
            .position(company_id, None, 0)
            .await?;
        if snapshot.shareholder_ids.is_empty() {
            return Ok(ListShareholderPositionsResponse { data: Vec::new() });
        }
        let names = self
            .ports
            .partners
            .names(company_id, &snapshot.shareholder_ids)
            .await?;
        let current: Vec<Uuid> = snapshot
            .shareholder_ids
            .iter()
            .copied()
            .filter(|id| names.contains_key(id))
            .collect();
        let balances = if current.is_empty() {
            Vec::new()
        } else {
            self.ports
                .stock
                .negative_grain_balances(company_id, &current)
                .await?
        };
        let mut data = current
            .into_iter()
            .map(|partner_id| {
                let totals = totals(&snapshot, partner_id, &balances)?;
                Ok(ShareholderPositionSummary {
                    partner_id,
                    partner_name: names.get(&partner_id).cloned().unwrap_or_default(),
                    company_owes_total: totals.company_owes,
                    shareholder_owes_total: totals.shareholder_owes,
                    net: totals.net,
                    grain_value_missing: totals.grain_value_missing,
                })
            })
            .collect::<Result<Vec<_>, UseCaseError>>()?;
        data.sort_by(|one, other| {
            (one.partner_name.as_str(), one.partner_id)
                .cmp(&(other.partner_name.as_str(), other.partner_id))
        });
        Ok(ListShareholderPositionsResponse { data })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::shareholder::fixtures::Shareholders;
    use crate::enterprise::value_objects::title_kind::TitleKind;
    use crate::enterprise::value_objects::title_origin::TitleOrigin;

    async fn list(
        kit: &Shareholders,
        actor: &Actor,
    ) -> Result<Vec<ShareholderPositionSummary>, UseCaseError> {
        ListShareholderPositionsUseCase::new(kit.kit.repositories.clone(), kit.kit.ports.clone())
            .handle(actor, ListShareholderPositionsRequest)
            .await
            .map(|response| response.data)
    }

    #[tokio::test]
    async fn answers_one_row_per_current_shareholder_by_name_with_the_totals() {
        let kit = Shareholders::new();
        kit.open_payable(kit.marco, 15_000_000);
        kit.grain_debt(kit.marco, -180_379_800);
        kit.price(kit.marco, 6_000);
        kit.open_receivable(kit.carlos, 1_000);

        let rows = list(&kit, &kit.kit.member(&["shareholder_account:read"]))
            .await
            .unwrap();

        assert_eq!(
            rows,
            vec![
                ShareholderPositionSummary {
                    partner_id: kit.carlos,
                    partner_name: "Carlos Ramos".to_string(),
                    company_owes_total: 0,
                    shareholder_owes_total: 1_000,
                    net: -1_000,
                    grain_value_missing: false,
                },
                ShareholderPositionSummary {
                    partner_id: kit.marco,
                    partner_name: "Marco Antônio Martins Ramos".to_string(),
                    company_owes_total: 15_000_000,
                    shareholder_owes_total: 18_037_980,
                    net: -3_037_980,
                    grain_value_missing: false,
                },
            ]
        );
    }

    #[tokio::test]
    async fn a_removed_partner_is_not_listed() {
        let kit = Shareholders::new();
        kit.kit.partners.remove(kit.kit.company_id, kit.carlos);

        let rows = list(&kit, &kit.kit.owner()).await.unwrap();

        assert_eq!(
            rows.iter().map(|row| row.partner_id).collect::<Vec<_>>(),
            [kit.marco]
        );
    }

    #[tokio::test]
    async fn a_grain_debt_without_price_is_flagged_and_left_out_of_the_sum() {
        let kit = Shareholders::new();
        kit.grain_debt(kit.marco, -60_000);

        let rows = list(&kit, &kit.kit.owner()).await.unwrap();
        let marco = rows.iter().find(|row| row.partner_id == kit.marco).unwrap();

        assert!(marco.grain_value_missing);
        assert_eq!(marco.shareholder_owes_total, 0);
    }

    #[tokio::test]
    async fn is_empty_without_shareholders() {
        let kit = Shareholders::new();
        kit.kit.settings(None);

        assert!(list(&kit, &kit.kit.owner()).await.unwrap().is_empty());
    }

    #[tokio::test]
    async fn requires_shareholder_account_read() {
        let kit = Shareholders::new();

        assert!(matches!(
            list(
                &kit,
                &kit.kit.member(&["title:read", "shareholder_account:post"])
            )
            .await,
            Err(UseCaseError::Forbidden("shareholder_account:read"))
        ));
    }

    #[tokio::test]
    async fn another_companys_shareholders_never_show() {
        let kit = Shareholders::new();
        kit.title_of(
            Uuid::now_v7(),
            TitleKind::Payable,
            Some(kit.marco),
            TitleOrigin::Manual,
            "2026-09-30",
            5_000,
        );
        kit.kit.stock.set(
            Uuid::now_v7(),
            kit.kit.corn.id,
            Some(kit.marco),
            None,
            -60_000,
        );

        let rows = list(&kit, &kit.kit.owner()).await.unwrap();

        assert!(rows.iter().all(|row| row.company_owes_total == 0
            && row.shareholder_owes_total == 0
            && !row.grain_value_missing));
    }
}
