use chrono::{Days, NaiveDate, Utc};
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::contract_json;
use crate::application::repositories::traits::unit_of_work::{
    Changes, ContractMark, ContractNoticeMark,
};
use crate::application::usecases::{LabelIds, Labels, Ports, Repositories, invalid, load_labels};
use crate::enterprise::value_objects::calendar::date_of;
use crate::enterprise::value_objects::contract_kind::ContractKind;

const REMOVAL_DAYS: u64 = 30;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoticeKind {
    Over,
    OutsidePeriod,
    Removed,
}

impl NoticeKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Over => "over",
            Self::OutsidePeriod => "outside_period",
            Self::Removed => "removed",
        }
    }
}

pub struct ContractNotice {
    pub contract_id: Uuid,
    pub kind: NoticeKind,
    pub contract_kind: ContractKind,
    pub number: Option<String>,
    pub partner_id: Uuid,
    pub quantity: Option<i64>,
    pub on: Option<NaiveDate>,
    pub removed_by: Option<Uuid>,
}

pub struct ContractNoticesResponse {
    pub data: Vec<ContractNotice>,
    pub labels: Labels,
}

pub struct ContractNoticesUseCase {
    repositories: Repositories,
    ports: Ports,
}

impl ContractNoticesUseCase {
    pub fn new(repositories: Repositories, ports: Ports) -> Self {
        Self {
            repositories,
            ports,
        }
    }

    pub async fn list(&self, actor: &Actor) -> Result<ContractNoticesResponse, UseCaseError> {
        actor.require("contract:read")?;
        let data = self.notices(actor.company_id()).await?;
        let ids = LabelIds {
            partners: data.iter().map(|notice| notice.partner_id).collect(),
            members: data.iter().filter_map(|notice| notice.removed_by).collect(),
            ..LabelIds::default()
        };
        let labels = load_labels(&self.repositories, &self.ports, actor.company_id(), ids).await?;
        Ok(ContractNoticesResponse { data, labels })
    }

    /// Takes a notice off the bell; loads that add to it bring it back.
    pub async fn seen(
        &self,
        actor: &Actor,
        contract_id: Uuid,
        kind: &str,
    ) -> Result<(), UseCaseError> {
        actor.require("contract:update")?;
        let company_id = actor.company_id();
        if !["over", "outside_period", "removed"].contains(&kind) {
            return Err(invalid("kind", "Aviso inválido."));
        }
        let notice = self
            .notices(company_id)
            .await?
            .into_iter()
            .find(|notice| notice.contract_id == contract_id && notice.kind.as_str() == kind);
        let Some(notice) = notice else {
            return Ok(());
        };
        let grams = notice.quantity.unwrap_or(0);
        let mark = match notice.kind {
            NoticeKind::Over => ContractMark::OverSeen(grams),
            NoticeKind::OutsidePeriod => ContractMark::OutsideSeen(grams),
            NoticeKind::Removed => ContractMark::RemovalSeen,
        };
        let record = match self
            .repositories
            .contracts
            .find(company_id, contract_id)
            .await?
        {
            Some(contract) => contract_json(&contract),
            None => serde_json::Value::Null,
        };
        let action = ActionPerformed::new(
            actor,
            "finance.contract.notice_seen",
            "contract",
            contract_id,
        )
        .after(serde_json::json!({ "notice": kind, "grams": notice.quantity, "contract": record }))
        .personal_fields(["/contract/notes"])
        .subject_ids([notice.partner_id]);
        let mut changes = Changes::audited(action);
        changes.contract_marks.push(ContractNoticeMark {
            company_id,
            contract_id,
            mark,
        });
        self.repositories.unit_of_work.commit(changes).await?;
        Ok(())
    }

    async fn notices(&self, company_id: Uuid) -> Result<Vec<ContractNotice>, UseCaseError> {
        let contracts = &self.repositories.contracts;
        let watch = contracts.load_watch(company_id).await?;
        let ids: Vec<Uuid> = watch.iter().map(|entry| entry.contract_id).collect();
        let totals = contracts.totals(company_id, &ids).await?;
        let open = contracts.find_many(company_id, &ids).await?;
        let mut notices = Vec::new();
        for entry in watch {
            let Some(contract) = open.iter().find(|one| one.id() == entry.contract_id) else {
                continue;
            };
            let delivered = totals.get(&contract.id()).map_or(0, |total| total.delivered);
            let over = contract
                .quantity()
                .map_or(0, |quantity| delivered - quantity);
            for (kind, grams, seen) in [
                (NoticeKind::Over, over, entry.over_seen),
                (NoticeKind::OutsidePeriod, entry.outside, entry.outside_seen),
            ] {
                if grams > 0 && grams > seen {
                    notices.push(ContractNotice {
                        contract_id: contract.id(),
                        kind,
                        contract_kind: contract.kind(),
                        number: contract.number().map(|number| number.as_str().to_string()),
                        partner_id: contract.partner_id(),
                        quantity: Some(grams),
                        on: entry.last_load,
                        removed_by: None,
                    });
                }
            }
        }
        let since = Utc::now() - Days::new(REMOVAL_DAYS);
        for removal in contracts.unseen_removals(company_id, since).await? {
            notices.push(ContractNotice {
                contract_id: removal.contract_id,
                kind: NoticeKind::Removed,
                contract_kind: removal.kind,
                number: removal.number,
                partner_id: removal.partner_id,
                quantity: None,
                on: Some(date_of(removal.removed_at)),
                removed_by: Some(removal.removed_by),
            });
        }
        Ok(notices)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::fixtures::{Kit, sacks};
    use crate::application::usecases::sale::update::{UpdateSaleRequest, UpdateSaleUseCase};
    use crate::enterprise::value_objects::payment_modality::PaymentModality;
    use crate::enterprise::value_objects::pricing::Pricing;

    #[tokio::test]
    async fn a_load_above_the_contract_is_noticed_until_seen() {
        let kit = Kit::new();
        let contract = kit.contract(
            ContractKind::Sale,
            1_000,
            Pricing::Fixed(6_500),
            PaymentModality::OnDelivery,
            None,
            None,
        );
        let sale = kit.sale(kit.buyer, 1_050, "2026-03-05T15:00:00Z");
        UpdateSaleUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                &kit.owner(),
                UpdateSaleRequest {
                    id: sale.id(),
                    buyer_id: None,
                    price_per_sack: None,
                    contract_id: Some(contract.id()),
                    due_on: None,
                    version: None,
                    confirm_end_allocations: None,
                    confirm_over_contract: None,
                },
            )
            .await
            .unwrap();
        let usecase = ContractNoticesUseCase::new(kit.repositories.clone(), kit.ports.clone());
        let over = |notices: &[ContractNotice]| {
            notices
                .iter()
                .find(|notice| notice.kind == NoticeKind::Over)
                .and_then(|notice| notice.quantity)
        };

        let before = usecase.list(&kit.owner()).await.unwrap().data;
        usecase
            .seen(&kit.owner(), contract.id(), "over")
            .await
            .unwrap();
        let after = usecase.list(&kit.owner()).await.unwrap().data;

        assert_eq!(over(&before), Some(sacks(50)));
        assert_eq!(over(&after), None);
    }
}
