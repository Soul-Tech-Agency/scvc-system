use std::collections::HashMap;

use chrono::{Days, NaiveDate, Utc};
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::contract_json;
use crate::application::repositories::traits::contract_repository::RemovalNote;
use crate::application::repositories::traits::unit_of_work::{
    Changes, ContractMark, ContractNoticeMark,
};
use crate::application::usecases::{LabelIds, Labels, Ports, Repositories, invalid, load_labels};
use crate::enterprise::entities::contract::Contract;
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
    pub removal: Option<RemovalNote>,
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
            members: data
                .iter()
                .filter_map(|notice| notice.removal.as_ref()?.by)
                .collect(),
            ..LabelIds::default()
        };
        let labels = load_labels(&self.repositories, &self.ports, actor.company_id(), ids).await?;
        Ok(ContractNoticesResponse { data, labels })
    }

    /// Takes a notice off the bell until its quantity is no longer the one the person saw.
    pub async fn seen(
        &self,
        actor: &Actor,
        contract_id: Uuid,
        kind: &str,
        quantity: Option<i64>,
    ) -> Result<(), UseCaseError> {
        actor.require("contract:update")?;
        let company_id = actor.company_id();
        if !["over", "outside_period", "removed"].contains(&kind) {
            return Err(invalid("kind", "Aviso inválido."));
        }
        let grams = quantity.filter(|grams| *grams > 0);
        if kind != "removed" && grams.is_none() {
            return Err(invalid("quantity", "Informe a quantidade do aviso."));
        }
        let notice = self
            .notices(company_id)
            .await?
            .into_iter()
            .find(|notice| notice.contract_id == contract_id && notice.kind.as_str() == kind);
        let Some(notice) = notice else {
            return Ok(());
        };
        let grams = grams.unwrap_or(0);
        let mark = match notice.kind {
            NoticeKind::Over => ContractMark::OverSeen(grams),
            NoticeKind::OutsidePeriod => ContractMark::OutsideSeen(grams),
            NoticeKind::Removed => ContractMark::RemovalSeen,
        };
        let contract = self
            .repositories
            .contracts
            .find(company_id, contract_id)
            .await?;
        let people = self
            .repositories
            .contracts
            .people(company_id, &[contract_id])
            .await?;
        let record = contract.as_ref().map(contract_json);
        let action = ActionPerformed::new(
            actor,
            "finance.contract.notice_seen",
            "contract",
            contract_id,
        )
        .after(serde_json::json!({ "notice": kind, "grams": quantity, "contract": record }))
        .personal_fields(["/contract/notes"])
        .subject_ids(people);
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
        let pending = |grams: i64, seen: i64| grams > 0 && grams != seen;
        let ids: Vec<Uuid> = watch
            .iter()
            .filter(|entry| {
                pending(entry.over, entry.over_seen) || pending(entry.outside, entry.outside_seen)
            })
            .map(|entry| entry.contract_id)
            .collect();
        let found: HashMap<Uuid, Contract> = contracts
            .find_many(company_id, &ids)
            .await?
            .into_iter()
            .map(|contract| (contract.id(), contract))
            .collect();
        let mut notices = Vec::new();
        for entry in watch {
            let Some(contract) = found.get(&entry.contract_id) else {
                continue;
            };
            for (kind, grams, seen) in [
                (NoticeKind::Over, entry.over, entry.over_seen),
                (NoticeKind::OutsidePeriod, entry.outside, entry.outside_seen),
            ] {
                if pending(grams, seen) {
                    notices.push(ContractNotice {
                        contract_id: contract.id(),
                        kind,
                        contract_kind: contract.kind(),
                        number: contract.number().map(|number| number.as_str().to_string()),
                        partner_id: contract.partner_id(),
                        quantity: Some(grams),
                        on: entry.last_load,
                        removal: None,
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
                removal: Some(removal.note),
            });
        }
        Ok(notices)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::contract::remove::{
        RemoveContractRequest, RemoveContractUseCase,
    };
    use crate::application::usecases::contract::restore::{
        RestoreContractRequest, RestoreContractUseCase,
    };
    use crate::application::usecases::fixtures::{Kit, owner, sacks};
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
                    confirm_over_contract: Some(true),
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
            .seen(&kit.owner(), contract.id(), "over", Some(sacks(50)))
            .await
            .unwrap();
        let after = usecase.list(&kit.owner()).await.unwrap().data;

        assert_eq!(over(&before), Some(sacks(50)));
        assert_eq!(over(&after), None);
    }

    fn link(kit: &Kit, contract: Uuid, sacks_count: i64, on: &str) {
        let mut sale = kit.sale(kit.buyer, sacks_count, on);
        sale.allocate_to_be_fixed(contract, None).unwrap();
        kit.store_sale(&sale);
    }

    fn contract(kit: &Kit) -> Contract {
        kit.contract(
            ContractKind::Sale,
            1_000,
            Pricing::ToBeFixed,
            PaymentModality::OnFixation,
            None,
            None,
        )
    }

    fn usecase(kit: &Kit) -> ContractNoticesUseCase {
        ContractNoticesUseCase::new(kit.repositories.clone(), kit.ports.clone())
    }

    async fn listed(kit: &Kit, actor: &Actor) -> Vec<(NoticeKind, Option<i64>)> {
        usecase(kit)
            .list(actor)
            .await
            .unwrap()
            .data
            .iter()
            .map(|notice| (notice.kind, notice.quantity))
            .collect()
    }

    #[tokio::test]
    async fn a_load_outside_the_period_warns_again_when_the_quantity_is_not_the_one_seen() {
        let kit = Kit::new();
        let contract = contract(&kit);
        link(&kit, contract.id(), 100, "2030-01-10T15:00:00Z");
        let outside = |grams| vec![(NoticeKind::OutsidePeriod, Some(sacks(grams)))];
        assert_eq!(listed(&kit, &kit.owner()).await, outside(100));

        usecase(&kit)
            .seen(
                &kit.owner(),
                contract.id(),
                "outside_period",
                Some(sacks(60)),
            )
            .await
            .unwrap();
        assert_eq!(listed(&kit, &kit.owner()).await, outside(100));

        usecase(&kit)
            .seen(
                &kit.owner(),
                contract.id(),
                "outside_period",
                Some(sacks(100)),
            )
            .await
            .unwrap();
        assert_eq!(listed(&kit, &kit.owner()).await, []);

        kit.store.seed(|state| state.sales.clear());
        link(&kit, contract.id(), 40, "2030-01-10T15:00:00Z");
        assert_eq!(listed(&kit, &kit.owner()).await, outside(40));
    }

    #[tokio::test]
    async fn a_contract_removed_by_a_person_or_a_key_is_noticed_until_seen() {
        let kit = Kit::new();
        let key = Actor::integration(
            None,
            Uuid::now_v7(),
            kit.company_id,
            ["contract:delete".to_string()].into(),
        );
        for actor in [kit.owner(), key] {
            let contract = contract(&kit);
            RemoveContractUseCase::new(kit.repositories.clone(), kit.ports.clone())
                .handle(
                    &actor,
                    RemoveContractRequest {
                        id: contract.id(),
                        reason: Some("Digitado duas vezes".to_string()),
                    },
                )
                .await
                .unwrap();
            assert_eq!(
                listed(&kit, &kit.owner()).await,
                [(NoticeKind::Removed, None)]
            );

            usecase(&kit)
                .seen(&kit.owner(), contract.id(), "removed", None)
                .await
                .unwrap();
            assert_eq!(listed(&kit, &kit.owner()).await, []);
        }
    }

    #[tokio::test]
    async fn the_notice_tells_who_and_why_and_leaves_when_the_contract_comes_back() {
        let kit = Kit::new();
        let owner = kit.owner();
        let contract = contract(&kit);
        let remove = async || {
            RemoveContractUseCase::new(kit.repositories.clone(), kit.ports.clone())
                .handle(
                    &owner,
                    RemoveContractRequest {
                        id: contract.id(),
                        reason: Some("Digitado duas vezes".to_string()),
                    },
                )
                .await
                .unwrap()
                .data
                .contract
        };

        let removed = remove().await;
        let notices = usecase(&kit).list(&owner).await.unwrap().data;
        usecase(&kit)
            .seen(&owner, contract.id(), "removed", None)
            .await
            .unwrap();
        RestoreContractUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                &owner,
                RestoreContractRequest {
                    id: removed.id(),
                    version: removed.version(),
                },
            )
            .await
            .unwrap();
        let back = listed(&kit, &owner).await;
        remove().await;

        assert_eq!(
            notices[0].removal,
            Some(RemovalNote {
                by: owner.user_id(),
                reason: Some("Digitado duas vezes".to_string()),
            })
        );
        assert_eq!(back, []);
        assert_eq!(
            listed(&kit, &owner).await,
            [(NoticeKind::Removed, None)],
            "a second removal is news again"
        );
    }

    #[tokio::test]
    async fn another_company_neither_sees_nor_marks_a_notice() {
        let kit = Kit::new();
        let contract = contract(&kit);
        link(&kit, contract.id(), 100, "2030-01-10T15:00:00Z");
        let other = owner(Uuid::now_v7());

        assert_eq!(listed(&kit, &other).await, []);
        usecase(&kit)
            .seen(&other, contract.id(), "outside_period", Some(sacks(100)))
            .await
            .unwrap();
        assert_eq!(listed(&kit, &kit.owner()).await.len(), 1);
    }

    #[tokio::test]
    async fn listing_and_marking_need_their_permissions() {
        let kit = Kit::new();
        let none = kit.member(&[]);

        let list = usecase(&kit).list(&none).await.err();
        let seen = usecase(&kit)
            .seen(
                &kit.member(&["contract:read"]),
                Uuid::now_v7(),
                "removed",
                None,
            )
            .await
            .err();

        assert!(matches!(list, Some(UseCaseError::Forbidden(_))));
        assert!(matches!(seen, Some(UseCaseError::Forbidden(_))));
    }
}
