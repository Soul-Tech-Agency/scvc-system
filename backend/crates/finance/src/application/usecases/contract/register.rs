use chrono::NaiveDate;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::figures::{ContractFigures, ContractView};
use super::{contract_json, label_ids};
use crate::application::repositories::traits::unit_of_work::{Changes, Stored};
use crate::application::usecases::board_price::register::PRODUCT_NOT_GRAIN;
use crate::application::usecases::{
    Labels, Ports, Repositories, find_product, invalid, load_labels, require_partner, rule,
};
use crate::enterprise::entities::contract::{Contract, ContractTerms};
use crate::enterprise::value_objects::contract_kind::ContractKind;
use crate::enterprise::value_objects::payment_modality::PaymentModality;
use crate::enterprise::value_objects::pricing::Pricing;

pub struct RegisterContractRequest {
    pub kind: String,
    pub partner_id: Uuid,
    pub product_id: Uuid,
    pub harvest_id: Option<Uuid>,
    pub quantity: i64,
    pub pricing: String,
    pub price_per_sack: Option<i64>,
    pub premium: Option<i64>,
    pub payment_modality: String,
    pub payment_term_days: Option<i32>,
    pub payment_due_on: Option<NaiveDate>,
    pub delivery_from: NaiveDate,
    pub delivery_until: NaiveDate,
    pub notes: Option<String>,
}

pub struct RegisterContractResponse {
    pub data: ContractView,
    pub labels: Labels,
}

pub struct RegisterContractUseCase {
    repositories: Repositories,
    ports: Ports,
}

pub async fn check_harvest(
    ports: &Ports,
    company_id: Uuid,
    harvest_id: Uuid,
    crop: Option<&str>,
) -> Result<(), UseCaseError> {
    let harvest = ports
        .harvests
        .find(company_id, &[harvest_id])
        .await?
        .into_iter()
        .find(|harvest| harvest.id == harvest_id)
        .ok_or(UseCaseError::NotFound("harvest"))?;
    if Some(harvest.crop.as_str()) != crop {
        return Err(rule(
            "harvest_crop_mismatch",
            "A safra é de outra cultura, não da cultura do produto.",
        ));
    }
    Ok(())
}

impl RegisterContractUseCase {
    pub fn new(repositories: Repositories, ports: Ports) -> Self {
        Self {
            repositories,
            ports,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RegisterContractRequest,
    ) -> Result<RegisterContractResponse, UseCaseError> {
        actor.require("contract:create")?;

        let harvest_id = request
            .harvest_id
            .ok_or_else(|| invalid("harvest_id", "Informe a safra do contrato."))?;
        let contract = Contract::new(
            actor.company_id(),
            ContractTerms {
                kind: request.kind.parse::<ContractKind>()?,
                partner_id: request.partner_id,
                product_id: request.product_id,
                harvest_id,
                quantity: request.quantity,
                pricing: Pricing::new(&request.pricing, request.price_per_sack)?,
                premium: request.premium,
                payment_modality: request.payment_modality.parse::<PaymentModality>()?,
                payment_term_days: request.payment_term_days,
                payment_due_on: request.payment_due_on,
                delivery_from: request.delivery_from,
                delivery_until: request.delivery_until,
                notes: request.notes.as_deref(),
            },
        )?;
        require_partner(&self.ports, actor.company_id(), contract.partner_id()).await?;
        let product = find_product(&self.ports, actor.company_id(), contract.product_id()).await?;
        if !product.is_grain() {
            return Err(rule("product_not_grain", PRODUCT_NOT_GRAIN));
        }
        check_harvest(
            &self.ports,
            actor.company_id(),
            harvest_id,
            product.subcategory.as_deref(),
        )
        .await?;

        let action = ActionPerformed::new(
            actor,
            "finance.contract.register",
            "contract",
            contract.id(),
        )
        .after(contract_json(&contract))
        .personal_fields(["/notes"])
        .subject_ids([contract.partner_id()]);
        let mut changes = Changes::audited(action);
        changes.contracts.push(Stored::New(contract.clone()));
        self.repositories.unit_of_work.commit(changes).await?;

        let labels = load_labels(
            &self.repositories,
            &self.ports,
            actor.company_id(),
            label_ids(std::iter::once(&contract)),
        )
        .await?;
        Ok(RegisterContractResponse {
            data: ContractView {
                figures: ContractFigures {
                    uncovered: contract.quantity(),
                    effective_price: contract.pricing().price_per_sack(),
                    unpriced_delivered: (contract.kind() == ContractKind::Sale
                        && contract.pricing().is_to_be_fixed())
                    .then_some(0),
                    ..ContractFigures::default()
                },
                contract,
            },
            labels,
        })
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::DomainError;

    use super::*;
    use crate::application::usecases::fixtures::{Kit, date, personal_values, sacks};

    fn request(kit: &Kit) -> RegisterContractRequest {
        RegisterContractRequest {
            kind: "purchase".to_string(),
            partner_id: kit.producer,
            product_id: kit.soybean.id,
            harvest_id: Some(kit.harvest.id),
            quantity: sacks(500),
            pricing: "fixed".to_string(),
            price_per_sack: Some(6_000),
            premium: None,
            payment_modality: "term".to_string(),
            payment_term_days: Some(30),
            payment_due_on: None,
            delivery_from: date("2026-02-01"),
            delivery_until: date("2026-04-30"),
            notes: Some("Contrato do Produtor A".to_string()),
        }
    }

    #[tokio::test]
    async fn registers_a_contract_for_one_harvest() {
        let kit = Kit::new();

        let response = RegisterContractUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(&kit.member(&["contract:create"]), request(&kit))
            .await
            .unwrap();

        let contract = &response.data.contract;
        assert_eq!(contract.harvest_id(), kit.harvest.id);
        assert_eq!(response.data.figures.uncovered, sacks(500));
        assert_eq!(response.data.figures.effective_price, Some(6_000));
        assert_eq!(
            response.labels.harvest(kit.harvest.id),
            Some("Soja 2025/26")
        );
        assert_eq!(kit.store.action_names(), ["finance.contract.register"]);
    }

    #[tokio::test]
    async fn a_contract_without_a_harvest_or_of_another_crop_is_refused() {
        let kit = Kit::new();
        let usecase = RegisterContractUseCase::new(kit.repositories.clone(), kit.ports.clone());

        assert!(matches!(
            usecase
                .handle(
                    &kit.owner(),
                    RegisterContractRequest {
                        harvest_id: None,
                        ..request(&kit)
                    }
                )
                .await,
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "harvest_id",
                ..
            }))
        ));
        assert!(matches!(
            usecase
                .handle(
                    &kit.owner(),
                    RegisterContractRequest {
                        harvest_id: Some(kit.corn_harvest.id),
                        ..request(&kit)
                    }
                )
                .await,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "harvest_crop_mismatch",
                ..
            }))
        ));
        assert!(matches!(
            usecase
                .handle(
                    &kit.owner(),
                    RegisterContractRequest {
                        harvest_id: Some(Uuid::now_v7()),
                        ..request(&kit)
                    }
                )
                .await,
            Err(UseCaseError::NotFound("harvest"))
        ));
    }

    #[tokio::test]
    async fn a_fixed_contract_is_not_paid_on_fixation_and_a_term_needs_one_due_rule() {
        let kit = Kit::new();
        let usecase = RegisterContractUseCase::new(kit.repositories.clone(), kit.ports.clone());

        assert!(matches!(
            usecase
                .handle(
                    &kit.owner(),
                    RegisterContractRequest {
                        payment_modality: "on_fixation".to_string(),
                        payment_term_days: None,
                        ..request(&kit)
                    }
                )
                .await,
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "payment_modality",
                ..
            }))
        ));
        assert!(matches!(
            usecase
                .handle(
                    &kit.owner(),
                    RegisterContractRequest {
                        payment_due_on: Some(date("2026-04-30")),
                        ..request(&kit)
                    }
                )
                .await,
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "payment_term_days",
                ..
            }))
        ));
    }

    #[tokio::test]
    async fn the_product_is_a_grain_and_the_partner_exists() {
        let kit = Kit::new();
        let usecase = RegisterContractUseCase::new(kit.repositories.clone(), kit.ports.clone());

        assert!(matches!(
            usecase
                .handle(
                    &kit.owner(),
                    RegisterContractRequest {
                        product_id: kit.diesel.id,
                        ..request(&kit)
                    }
                )
                .await,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "product_not_grain",
                ..
            }))
        ));
        assert!(matches!(
            usecase
                .handle(
                    &kit.owner(),
                    RegisterContractRequest {
                        partner_id: Uuid::now_v7(),
                        ..request(&kit)
                    }
                )
                .await,
            Err(UseCaseError::NotFound("partner"))
        ));
    }

    #[tokio::test]
    async fn requires_contract_create() {
        let kit = Kit::new();

        assert!(matches!(
            RegisterContractUseCase::new(kit.repositories.clone(), kit.ports.clone())
                .handle(&kit.member(&["contract:read"]), request(&kit))
                .await,
            Err(UseCaseError::Forbidden("contract:create"))
        ));
    }

    #[tokio::test]
    async fn the_audit_marks_the_notes_as_personal_and_names_the_counterparty() {
        let kit = Kit::new();

        RegisterContractUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(&kit.owner(), request(&kit))
            .await
            .unwrap();

        let action = &kit.store.actions()[0];
        assert_eq!(action.personal_fields, ["/notes"]);
        assert_eq!(personal_values(action), ["Contrato do Produtor A"]);
        assert_eq!(action.subject_ids, [kit.producer]);
    }
}
