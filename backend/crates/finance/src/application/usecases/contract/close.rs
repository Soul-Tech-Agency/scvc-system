use chrono::{NaiveDate, Utc};
use serde_json::json;
use shared_kernel::events::ActionPerformed;
use shared_kernel::value_objects::capped_money;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::figures::{ContractView, owe, view};
use super::{contract_json, detail_label_ids, shortfall_description};
use crate::application::repositories::traits::unit_of_work::{Changes, Stored};
use crate::application::usecases::commercial::{GeneratedTitle, generated};
use crate::application::usecases::partner_contract::require_member;
use crate::application::usecases::period_lock::due_months;
use crate::application::usecases::reversal::number_reissue;
use crate::application::usecases::{
    Labels, Ports, Repositories, invalid, load_labels, rule, system_category_of,
};
use crate::enterprise::entities::contract::Contract;
use crate::enterprise::entities::title::{InstallmentDraft, Title};
use crate::enterprise::value_objects::calendar::today;
use crate::enterprise::value_objects::contract_kind::ContractKind;
use crate::enterprise::value_objects::contract_shortfall::{ContractShortfall, ShortfallDebtor};
use crate::enterprise::value_objects::money::value_of;
use crate::enterprise::value_objects::system_category::SystemCategory;
use crate::enterprise::value_objects::title_kind::TitleKind;
use crate::enterprise::value_objects::title_origin::TitleOrigin;

/// The charge of the difference (#148), as whoever closes typed it. Refused to the assistant until
/// its preview shows the charge (slice 5).
pub struct ShortfallChargeInput {
    pub amount: i64,
    pub due_on: NaiveDate,
}

pub struct CloseContractRequest {
    pub id: Uuid,
    pub charge: Option<ShortfallChargeInput>,
}

pub struct CloseContractResponse {
    pub data: ContractView,
    pub labels: Labels,
}

pub struct CloseContractUseCase {
    repositories: Repositories,
    ports: Ports,
}

impl CloseContractUseCase {
    pub fn new(repositories: Repositories, ports: Ports) -> Self {
        Self {
            repositories,
            ports,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: CloseContractRequest,
    ) -> Result<CloseContractResponse, UseCaseError> {
        actor.require("contract:update")?;
        if request.charge.is_some() {
            require_member(actor, "title:create")?;
        }

        let stored = self
            .repositories
            .contracts
            .find(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("contract"))?;
        let mut contract = stored.clone();
        if stored.closed_at().is_none() {
            let title = match &request.charge {
                Some(charge) => Some(self.charge(actor, &mut contract, charge).await?),
                None => {
                    contract.close();
                    None
                }
            };
            let mut after = contract_json(&contract);
            if let Some(title) = &title {
                after["shortfall_title_id"] = json!(title.id());
            }
            let broker_ids: Vec<Uuid> = self
                .repositories
                .brokerages
                .current_of(actor.company_id(), &[contract.id()])
                .await?
                .iter()
                .map(|brokerage| brokerage.broker_id())
                .collect();
            let action =
                ActionPerformed::new(actor, "finance.contract.close", "contract", contract.id())
                    .before(contract_json(&stored))
                    .after(after)
                    .personal_fields(["/notes"])
                    .subject_ids(std::iter::once(contract.partner_id()).chain(broker_ids));
            let mut changes = Changes::audited(action);
            changes.contracts.push(Stored::Changed(contract.clone()));
            changes.periods.extend(title.iter().flat_map(due_months));
            changes.titles.extend(title.map(Stored::New));
            self.repositories.unit_of_work.commit(changes).await?;
        }

        let mut data = view(&self.repositories, actor.company_id(), contract).await?;
        owe(&self.repositories, actor, std::slice::from_mut(&mut data)).await?;
        let labels = load_labels(
            &self.repositories,
            &self.ports,
            actor.company_id(),
            detail_label_ids(actor, &data),
        )
        .await?;
        Ok(CloseContractResponse { data, labels })
    }

    /// Closes `contract` with the charge and answers its account, both still to be saved.
    async fn charge(
        &self,
        actor: &Actor,
        contract: &mut Contract,
        charge: &ShortfallChargeInput,
    ) -> Result<Title, UseCaseError> {
        if contract.kind() == ContractKind::Sale {
            return Err(rule(
                "contract_shortfall_unavailable",
                "A diferença de um contrato de venda ainda não pode ser cobrada aqui.",
            ));
        }
        let company_id = actor.company_id();
        let totals = self
            .repositories
            .contracts
            .totals(company_id, &[contract.id()])
            .await?
            .get(&contract.id())
            .copied()
            .unwrap_or_default();
        let quantity = contract
            .chargeable(totals.delivered, totals.delivered_value)
            .ok_or_else(|| invalid("charge", "O contrato não tem diferença a cobrar."))?;
        if charge.amount <= 0 {
            return Err(invalid("charge.amount", "Informe um valor maior que zero."));
        }
        capped_money("charge.amount", charge.amount)?;
        if charge.due_on < today() {
            return Err(invalid(
                "charge.due_on",
                "O vencimento não pode ser antes de hoje.",
            ));
        }

        let contract_price = contract.pricing().price_per_sack();
        let board_price = self
            .repositories
            .board_prices
            .in_effect_at(company_id, contract.product_id(), Utc::now())
            .await?
            .map(|entry| entry.price_per_sack());
        let suggested_amount = contract_price
            .zip(board_price)
            .and_then(|(price, board_price)| value_of(quantity, board_price - price).ok())
            .filter(|amount| *amount > 0);
        contract.close_short(ContractShortfall {
            owed_by: ShortfallDebtor::Partner,
            quantity,
            contract_price,
            board_price,
            suggested_amount,
            amount: charge.amount,
        })?;
        let category = system_category_of(
            &self.repositories,
            actor,
            company_id,
            SystemCategory::ContractShortfallReceivable,
        )
        .await?;
        let mut title = generated(GeneratedTitle {
            company_id,
            kind: TitleKind::Receivable,
            partner_id: contract.partner_id(),
            description: &shortfall_description(contract, quantity),
            category_id: category.id(),
            origin: TitleOrigin::ContractShortfall(contract.id()),
            installments: vec![InstallmentDraft {
                due_on: charge.due_on,
                amount: charge.amount,
            }],
        })?;
        number_reissue(&self.repositories, &mut title).await?;
        Ok(title)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::fixtures::{Kit, assert_typed_text_is_personal};
    use crate::enterprise::value_objects::contract_kind::ContractKind;
    use crate::enterprise::value_objects::payment_modality::PaymentModality;
    use crate::enterprise::value_objects::pricing::Pricing;

    #[tokio::test]
    async fn closes_a_contract_once() {
        let kit = Kit::new();
        let contract = kit.contract(
            ContractKind::Sale,
            500,
            Pricing::Fixed(6_500),
            PaymentModality::OnDelivery,
            None,
            None,
        );
        let usecase = CloseContractUseCase::new(kit.repositories.clone(), kit.ports.clone());

        let closed = usecase
            .handle(
                &kit.member(&["contract:update"]),
                CloseContractRequest {
                    id: contract.id(),
                    charge: None,
                },
            )
            .await
            .unwrap()
            .data
            .contract;
        usecase
            .handle(
                &kit.owner(),
                CloseContractRequest {
                    id: contract.id(),
                    charge: None,
                },
            )
            .await
            .unwrap();

        assert!(closed.closed_at().is_some());
        assert_eq!(kit.store.action_names(), ["finance.contract.close"]);
    }

    #[tokio::test]
    async fn requires_contract_update() {
        let kit = Kit::new();

        assert!(matches!(
            CloseContractUseCase::new(kit.repositories.clone(), kit.ports.clone())
                .handle(
                    &kit.member(&["contract:read"]),
                    CloseContractRequest {
                        id: Uuid::now_v7(),
                        charge: None
                    }
                )
                .await,
            Err(UseCaseError::Forbidden("contract:update"))
        ));
    }

    #[tokio::test]
    async fn the_audit_marks_the_notes_before_and_after_and_names_the_counterparty() {
        let kit = Kit::new();
        let contract = kit.noted(
            kit.contract(
                ContractKind::Purchase,
                500,
                Pricing::Fixed(6_000),
                PaymentModality::OnDelivery,
                None,
                None,
            ),
            "Entrega na balsa",
        );

        CloseContractUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                &kit.owner(),
                CloseContractRequest {
                    id: contract.id(),
                    charge: None,
                },
            )
            .await
            .unwrap();

        let action = &kit.store.actions()[0];
        assert_typed_text_is_personal(action, &["Entrega na balsa"]);
        assert_eq!(action.subject_ids, [kit.producer]);
    }

    #[tokio::test]
    async fn closing_a_brokered_contract_keeps_its_brokerage_and_names_the_broker() {
        use crate::enterprise::value_objects::commission_rate::CommissionRate;

        let kit = Kit::new();
        let contract = kit.contract(
            ContractKind::Sale,
            500,
            Pricing::Fixed(6_500),
            PaymentModality::OnDelivery,
            None,
            None,
        );
        let brokerage = kit.brokerage(&contract, CommissionRate::Fixed(50_000), None);
        let usecase = CloseContractUseCase::new(kit.repositories.clone(), kit.ports.clone());

        let without = usecase
            .handle(
                &kit.member(&["contract:update"]),
                CloseContractRequest {
                    id: contract.id(),
                    charge: None,
                },
            )
            .await
            .unwrap();
        let with = usecase
            .handle(
                &kit.member(&["contract:update", "commission:read"]),
                CloseContractRequest {
                    id: contract.id(),
                    charge: None,
                },
            )
            .await
            .unwrap();

        assert!(without.data.contract.closed_at().is_some());
        assert_eq!(without.data.brokerage.unwrap().id(), brokerage.id());
        assert!(without.data.owed.is_none());
        assert_eq!(with.data.owed.unwrap().commissions_total, 50_000);
        assert!(kit.brokerages()[0].is_current());
        let action = &kit.store.actions()[0];
        assert!(action.subject_ids.contains(&kit.broker));
        assert!(action.subject_ids.contains(&kit.buyer));
    }
}
