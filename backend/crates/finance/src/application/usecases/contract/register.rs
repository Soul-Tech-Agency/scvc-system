use chrono::NaiveDate;
use shared_kernel::events::ActionPerformed;
use shared_kernel::idempotency::{Attempt, CLAIMED, Outcome, RequestKey, key_reused, once};
use shared_kernel::value_objects::capped_money;
use shared_kernel::{Actor, RepositoryError, UseCaseError};
use uuid::Uuid;

use super::figures::{BrokerageOwed, ContractFigures, ContractView, owe, view};
use super::{contract_json, detail_label_ids, ensure_number_free};
use crate::application::repositories::traits::unit_of_work::{Changes, Stored};
use crate::application::usecases::barter::{barter_views, check_barter};
use crate::application::usecases::board_price::register::PRODUCT_NOT_GRAIN;
use crate::application::usecases::brokerage::{
    Book, BrokerageInput, books_json, register_brokerage, with_brokerage,
};
use crate::application::usecases::quality_standard::{
    QualityItemInput, items_json, personal_paths, quality_items,
};
use crate::application::usecases::{
    Labels, Ports, Repositories, attempt_of, find_product, invalid, load_labels, record_removed,
    require_partners, rule,
};
use crate::enterprise::entities::brokerage::Brokerage;
use crate::enterprise::entities::contract::{Contract, ContractTerms};
use crate::enterprise::entities::quality_standard::{
    CONTRACT_FIELD, ContractQuality, QualityItems, QualityStandard,
};
use crate::enterprise::value_objects::contract_kind::ContractKind;
use crate::enterprise::value_objects::contract_number::ContractNumber;
use crate::enterprise::value_objects::payment_modality::PaymentModality;
use crate::enterprise::value_objects::pricing::Pricing;

const NUMBER_ATTEMPTS: usize = 5;

pub struct RegisterContractRequest {
    pub kind: String,
    pub number: Option<String>,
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
    pub quality_items: Option<Vec<QualityItemInput>>,
    pub brokerage: Option<BrokerageInput>,
    pub barter_purchase_ids: Option<Vec<Uuid>>,
    pub additional_buyer_ids: Option<Vec<Uuid>>,
    pub retry: Option<RequestKey>,
}

pub struct RegisterContractResponse {
    pub data: ContractView,
    pub labels: Labels,
    /// The contract an earlier request with the same key saved; this one saved nothing.
    pub replayed: bool,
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

/// The figures of a contract nothing was delivered, fixed or linked to.
fn registered_figures(contract: &Contract, brokerage: Option<&Brokerage>) -> ContractFigures {
    ContractFigures {
        uncovered: contract.quantity(),
        effective_price: contract.pricing().price_per_sack(),
        unpriced_delivered: (contract.kind() == ContractKind::Sale
            && contract.pricing().is_to_be_fixed())
        .then_some(0),
        commission_per_sack: brokerage.and_then(|brokerage| {
            brokerage
                .rate()
                .per_sack(contract.pricing().price_per_sack(), contract.quantity())
        }),
        ..ContractFigures::default()
    }
}

fn registration(
    actor: &Actor,
    contract: &Contract,
    quality: Option<&ContractQuality>,
    book: Option<&Book>,
    attempt: Option<&Attempt>,
) -> Changes {
    let mut after = with_brokerage(contract_json(contract), book.map(Book::brokerage));
    let mut personal = vec!["/notes".to_string()];
    if let Some(quality) = quality {
        after["quality_items"] = items_json(quality.items());
        personal.extend(personal_paths("/quality_items", &[quality.items()]));
    }
    if let Some(book) = book {
        after["brokerage_changes"] = books_json(std::slice::from_ref(book));
    }
    let action = ActionPerformed::new(
        actor,
        "finance.contract.register",
        "contract",
        contract.id(),
    )
    .after(after)
    .personal_fields(personal)
    .subject_ids(
        contract
            .buyer_ids()
            .into_iter()
            .chain(book.map(Book::broker_id)),
    );
    let mut changes = Changes::audited(action);
    changes.idempotency = attempt.map(|attempt| (attempt.clone(), contract.id()));
    changes.contracts.push(Stored::New(contract.clone()));
    if let Some(quality) = quality.filter(|quality| !quality.items().is_empty()) {
        changes.contract_qualities.push(quality.clone());
    }
    if let Some(book) = book {
        book.write(&mut changes);
    }
    changes
}

impl RegisterContractUseCase {
    pub fn new(repositories: Repositories, ports: Ports) -> Self {
        Self {
            repositories,
            ports,
        }
    }

    async fn product_standard(
        &self,
        actor: &Actor,
        product_id: Uuid,
    ) -> Result<QualityItems, UseCaseError> {
        Ok(self
            .repositories
            .quality_standards
            .find(actor.company_id(), product_id)
            .await?
            .map(QualityStandard::into_items)
            .unwrap_or_default())
    }

    async fn save_with_suggestion(
        &self,
        actor: &Actor,
        contract: &mut Contract,
        quality: Option<&ContractQuality>,
        book: Option<&Book>,
        attempt: Option<&Attempt>,
    ) -> Result<(), UseCaseError> {
        let year = contract.registered_year();
        let mut tries = 1;
        loop {
            let highest = self
                .repositories
                .contracts
                .highest_sequence(actor.company_id(), contract.kind(), year)
                .await?;
            contract.set_number(ContractNumber::following(highest, year));
            let mut changes = registration(actor, contract, quality, book, attempt);
            changes.suggested_numbers.push(contract.id());
            match self.repositories.unit_of_work.commit(changes).await {
                Err(RepositoryError::Conflict(what))
                    if what != CLAIMED && tries < NUMBER_ATTEMPTS =>
                {
                    tries += 1
                }
                result => {
                    result?;
                    return Ok(());
                }
            }
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RegisterContractRequest,
    ) -> Result<RegisterContractResponse, UseCaseError> {
        actor.require("contract:create")?;
        let attempt = attempt_of(actor, request.retry.as_ref())?;

        let outcome = once(
            attempt.as_ref(),
            |attempt| self.repositories.write_idempotency.find(attempt),
            self.save(actor, &request, attempt.as_ref()),
        )
        .await?;
        match outcome {
            Outcome::Saved(response) => Ok(response),
            Outcome::Replayed(id) => self.replay(actor, id).await,
        }
    }

    async fn replay(
        &self,
        actor: &Actor,
        id: Uuid,
    ) -> Result<RegisterContractResponse, UseCaseError> {
        let contract = self
            .repositories
            .contracts
            .find(actor.company_id(), id)
            .await?
            .ok_or_else(record_removed)?;
        let reads = actor.has("contract:read");
        if !reads && (contract.version() != 0 || !contract.barter_purchase_ids().is_empty()) {
            return Err(key_reused());
        }
        let mut data = view(&self.repositories, actor.company_id(), contract).await?;
        if !reads {
            data.figures = registered_figures(&data.contract, data.brokerage.as_ref());
            data.attachments.clear();
        }
        owe(&self.repositories, actor, std::slice::from_mut(&mut data)).await?;
        self.respond(actor, data, true).await
    }

    async fn respond(
        &self,
        actor: &Actor,
        data: ContractView,
        replayed: bool,
    ) -> Result<RegisterContractResponse, UseCaseError> {
        let labels = load_labels(
            &self.repositories,
            &self.ports,
            actor.company_id(),
            detail_label_ids(actor, &data),
        )
        .await?;
        Ok(RegisterContractResponse {
            data,
            labels,
            replayed,
        })
    }

    async fn save(
        &self,
        actor: &Actor,
        request: &RegisterContractRequest,
        attempt: Option<&Attempt>,
    ) -> Result<RegisterContractResponse, UseCaseError> {
        request
            .price_per_sack
            .map(|price| capped_money("price_per_sack", price))
            .transpose()?;
        request
            .premium
            .map(|premium| capped_money("premium", premium))
            .transpose()?;

        let harvest_id = request
            .harvest_id
            .ok_or_else(|| invalid("harvest_id", "Informe a safra do contrato."))?;
        let mut contract = Contract::new(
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
        let number = request
            .number
            .as_deref()
            .map(ContractNumber::new)
            .transpose()?;
        let typed_quality = match request.quality_items.as_deref() {
            Some(inputs) => {
                ContractQuality::check_kind(contract.kind())?;
                Some(quality_items(CONTRACT_FIELD, inputs)?)
            }
            None => None,
        };
        if let Some(ids) = &request.barter_purchase_ids {
            contract.set_barter(ids.clone())?;
        }
        if let Some(ids) = &request.additional_buyer_ids {
            contract.set_additional_buyers(ids.clone())?;
        }
        require_partners(&self.ports, actor.company_id(), &contract.buyer_ids()).await?;
        check_barter(&self.repositories, &contract).await?;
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
        let quality = match typed_quality {
            Some(items) => Some(ContractQuality::new(&contract, items)?),
            None if contract.kind() == ContractKind::Sale => Some(ContractQuality::new(
                &contract,
                self.product_standard(actor, contract.product_id()).await?,
            )?),
            None => None,
        };
        let book = match &request.brokerage {
            Some(input) => Some(
                register_brokerage(&self.repositories, &self.ports, actor, &contract, input)
                    .await?,
            ),
            None => None,
        };

        match number {
            Some(number) => {
                ensure_number_free(
                    &self.repositories,
                    actor.company_id(),
                    contract.kind(),
                    &number,
                    None,
                )
                .await?;
                contract.set_number(number);
                self.repositories
                    .unit_of_work
                    .commit(registration(
                        actor,
                        &contract,
                        quality.as_ref(),
                        book.as_ref(),
                        attempt,
                    ))
                    .await?;
            }
            None => {
                self.save_with_suggestion(
                    actor,
                    &mut contract,
                    quality.as_ref(),
                    book.as_ref(),
                    attempt,
                )
                .await?
            }
        }

        let brokerage = book.as_ref().map(|book| book.brokerage().clone());
        let data = ContractView {
            figures: registered_figures(&contract, brokerage.as_ref()),
            owed: book
                .as_ref()
                .filter(|_| actor.has("commission:read"))
                .map(|book| BrokerageOwed {
                    commissions_total: book.total(),
                    payable: book.payable().cloned(),
                    payable_not_charged: 0,
                }),
            brokerage,
            quality_items: quality
                .map(|quality| quality.items().clone())
                .unwrap_or_default(),
            barter: barter_views(&self.repositories, std::slice::from_ref(&contract))
                .await?
                .remove(&contract.id()),
            attachments: Vec::new(),
            contract,
        };
        self.respond(actor, data, false).await
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use async_trait::async_trait;
    use chrono::Datelike;
    use shared_kernel::DomainError;

    use super::*;
    use crate::application::repositories::fakes::FakeFinance;
    use crate::application::repositories::traits::unit_of_work::UnitOfWork;
    use crate::application::usecases::fixtures::{Kit, date, personal_values, sacks};
    use crate::enterprise::value_objects::calendar::today;

    fn request(kit: &Kit) -> RegisterContractRequest {
        RegisterContractRequest {
            retry: None,
            kind: "purchase".to_string(),
            number: None,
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
            quality_items: None,
            brokerage: None,
            barter_purchase_ids: None,
            additional_buyer_ids: None,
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

    fn year() -> i32 {
        today().year()
    }

    fn numbered(year: i32, sequence: u32) -> String {
        format!("{sequence:03}/{year}")
    }

    fn sale(kit: &Kit, number: Option<&str>) -> RegisterContractRequest {
        RegisterContractRequest {
            kind: "sale".to_string(),
            number: number.map(str::to_string),
            partner_id: kit.buyer,
            ..request(kit)
        }
    }

    fn purchase(kit: &Kit, number: Option<&str>) -> RegisterContractRequest {
        RegisterContractRequest {
            number: number.map(str::to_string),
            ..request(kit)
        }
    }

    async fn number_of(
        usecase: &RegisterContractUseCase,
        kit: &Kit,
        request: RegisterContractRequest,
    ) -> String {
        usecase
            .handle(&kit.owner(), request)
            .await
            .unwrap()
            .data
            .contract
            .number()
            .unwrap()
            .as_str()
            .to_string()
    }

    fn seeded(kit: &Kit, kind: ContractKind, number: &str) -> Contract {
        kit.numbered(
            kit.contract(
                kind,
                500,
                Pricing::Fixed(6_500),
                PaymentModality::OnDelivery,
                None,
                None,
            ),
            number,
        )
    }

    #[tokio::test]
    async fn a_contract_without_a_number_takes_the_next_of_its_kind_and_year() {
        let kit = Kit::new();
        let usecase = RegisterContractUseCase::new(kit.repositories.clone(), kit.ports.clone());
        let year = year();

        let first_sale = number_of(&usecase, &kit, sale(&kit, None)).await;
        let second_sale = number_of(&usecase, &kit, sale(&kit, None)).await;
        let first_purchase = number_of(&usecase, &kit, purchase(&kit, None)).await;

        assert_eq!(first_sale, numbered(year, 1));
        assert_eq!(second_sale, numbered(year, 2));
        assert_eq!(first_purchase, numbered(year, 1));
    }

    #[tokio::test]
    async fn a_typed_number_is_kept_and_moves_the_sequence_only_in_the_system_format() {
        let kit = Kit::new();
        let usecase = RegisterContractUseCase::new(kit.repositories.clone(), kit.ports.clone());
        let year = year();

        let buyers = number_of(&usecase, &kit, sale(&kit, Some("CT-7781"))).await;
        let after_buyers = number_of(&usecase, &kit, sale(&kit, None)).await;
        let typed = numbered(year, 10);
        number_of(&usecase, &kit, sale(&kit, Some(&typed))).await;
        let after_typed = number_of(&usecase, &kit, sale(&kit, None)).await;

        assert_eq!(buyers, "CT-7781");
        assert_eq!(after_buyers, numbered(year, 1));
        assert_eq!(after_typed, numbered(year, 11));
    }

    #[tokio::test]
    async fn a_number_another_contract_of_the_kind_has_is_in_use() {
        let kit = Kit::new();
        let usecase = RegisterContractUseCase::new(kit.repositories.clone(), kit.ports.clone());
        let taken = numbered(year(), 4);
        seeded(&kit, ContractKind::Sale, &taken);
        seeded(&kit, ContractKind::Sale, "CT-7781");

        for typed in [taken.clone(), format!(" {taken} "), "ct-7781".to_string()] {
            match usecase.handle(&kit.owner(), sale(&kit, Some(&typed))).await {
                Err(UseCaseError::Conflict { code, message }) => {
                    assert_eq!(code, "contract_number_in_use");
                    assert_eq!(
                        message,
                        format!(
                            "Já existe um contrato de venda com o número {}.",
                            typed.trim()
                        )
                    );
                }
                other => panic!("expected contract_number_in_use, got {:?}", other.err()),
            }
        }
        let purchase_number = number_of(&usecase, &kit, purchase(&kit, Some(&taken))).await;

        assert_eq!(purchase_number, taken);
        assert_eq!(kit.store.action_names(), ["finance.contract.register"]);
    }

    #[tokio::test]
    async fn a_purchase_number_in_use_names_the_purchase_kind() {
        let kit = Kit::new();
        seeded(&kit, ContractKind::Purchase, "P-1");

        let result = RegisterContractUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(&kit.owner(), purchase(&kit, Some("P-1")))
            .await;

        assert!(matches!(
            result,
            Err(UseCaseError::Conflict { code: "contract_number_in_use", message })
                if message == "Já existe um contrato de compra com o número P-1."
        ));
    }

    #[tokio::test]
    async fn a_removed_contracts_number_may_be_typed_again_but_is_never_suggested() {
        let kit = Kit::new();
        let usecase = RegisterContractUseCase::new(kit.repositories.clone(), kit.ports.clone());
        let year = year();
        let mut removed = seeded(&kit, ContractKind::Sale, &numbered(year, 4));
        removed.remove();
        kit.store.seed(|state| {
            state.contracts.retain(|stored| stored.id() != removed.id());
            state.contracts.push(removed.clone());
        });

        let retyped = number_of(&usecase, &kit, sale(&kit, Some(&numbered(year, 4)))).await;
        let suggested = number_of(&usecase, &kit, sale(&kit, None)).await;

        assert_eq!(retyped, numbered(year, 4));
        assert_eq!(suggested, numbered(year, 5));
    }

    #[tokio::test]
    async fn an_empty_long_or_broken_typed_number_is_invalid() {
        let kit = Kit::new();
        let usecase = RegisterContractUseCase::new(kit.repositories.clone(), kit.ports.clone());

        for typed in [" ".to_string(), "1".repeat(31), "004\t2026".to_string()] {
            assert!(matches!(
                usecase.handle(&kit.owner(), sale(&kit, Some(&typed))).await,
                Err(UseCaseError::Domain(DomainError::Invalid {
                    field: "number",
                    ..
                }))
            ));
        }
        assert_eq!(kit.store.commits(), 0);
    }

    #[tokio::test]
    async fn the_number_is_audited_and_not_marked_as_personal() {
        let kit = Kit::new();

        RegisterContractUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(&kit.owner(), sale(&kit, None))
            .await
            .unwrap();

        let action = &kit.store.actions()[0];
        assert_eq!(
            action.after.as_ref().unwrap()["number"],
            numbered(year(), 1)
        );
        assert_eq!(action.personal_fields, ["/notes"]);
    }

    struct RacingUnitOfWork {
        store: Arc<FakeFinance>,
        rival: Mutex<Option<Contract>>,
    }

    #[async_trait]
    impl UnitOfWork for RacingUnitOfWork {
        async fn commit(&self, changes: Changes) -> Result<bool, RepositoryError> {
            let rival = self.rival.lock().unwrap().take();
            if let Some(rival) = rival {
                self.store.seed(|state| state.contracts.push(rival));
            }
            UnitOfWork::commit(self.store.as_ref(), changes).await
        }
    }

    #[tokio::test]
    async fn a_suggestion_another_contract_took_meanwhile_gives_way_to_the_next() {
        let kit = Kit::new();
        let year = year();
        let mut rival = kit.contract(
            ContractKind::Sale,
            100,
            Pricing::Fixed(6_500),
            PaymentModality::OnDelivery,
            None,
            None,
        );
        kit.store.seed(|state| state.contracts.clear());
        rival.set_number(ContractNumber::new(&numbered(year, 1)).unwrap());
        let repositories = Repositories {
            unit_of_work: Arc::new(RacingUnitOfWork {
                store: kit.store.clone(),
                rival: Mutex::new(Some(rival)),
            }),
            ..kit.repositories.clone()
        };
        let usecase = RegisterContractUseCase::new(repositories, kit.ports.clone());

        let number = number_of(&usecase, &kit, sale(&kit, None)).await;

        assert_eq!(number, numbered(year, 2));
        assert_eq!(kit.store.action_names(), ["finance.contract.register"]);
    }

    #[tokio::test]
    async fn a_typed_number_of_another_year_moves_only_that_years_sequence() {
        let kit = Kit::new();
        let usecase = RegisterContractUseCase::new(kit.repositories.clone(), kit.ports.clone());
        let year = year();

        let typed = number_of(&usecase, &kit, sale(&kit, Some(&numbered(year - 1, 10)))).await;
        let suggested = number_of(&usecase, &kit, sale(&kit, None)).await;

        assert_eq!(typed, numbered(year - 1, 10));
        assert_eq!(suggested, numbered(year, 1));
        assert_eq!(
            kit.repositories
                .contracts
                .highest_sequence(kit.company_id, ContractKind::Sale, year - 1)
                .await
                .unwrap(),
            Some(10)
        );
    }

    #[tokio::test]
    async fn the_numbers_of_another_company_neither_collide_nor_move_the_sequence() {
        let kit = Kit::new();
        let usecase = RegisterContractUseCase::new(kit.repositories.clone(), kit.ports.clone());
        let year = year();
        kit.contract_of_another_company(ContractKind::Sale, Some("CT-7781"));
        kit.contract_of_another_company(ContractKind::Sale, Some(&numbered(year, 9)));

        let typed = number_of(&usecase, &kit, sale(&kit, Some("ct-7781"))).await;
        let suggested = number_of(&usecase, &kit, sale(&kit, None)).await;

        assert_eq!(typed, "ct-7781");
        assert_eq!(suggested, numbered(year, 1));
    }

    #[tokio::test]
    async fn a_typed_number_is_audited_after_the_registration_and_not_personal() {
        let kit = Kit::new();

        RegisterContractUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(&kit.owner(), sale(&kit, Some(" CT-7781 ")))
            .await
            .unwrap();

        let action = &kit.store.actions()[0];
        assert_eq!(action.action, "finance.contract.register");
        assert_eq!(action.before, None);
        assert_eq!(action.after.as_ref().unwrap()["number"], "CT-7781");
        assert_eq!(action.personal_fields, ["/notes"]);
        assert!(kit.store.events().is_empty());
    }

    #[tokio::test]
    async fn a_member_with_contract_create_registers_a_numbered_contract_and_one_without_is_refused()
     {
        let kit = Kit::new();
        let usecase = RegisterContractUseCase::new(kit.repositories.clone(), kit.ports.clone());

        let refused = usecase
            .handle(&kit.member(&["contract:read"]), sale(&kit, Some("CT-1")))
            .await;
        let registered = usecase
            .handle(&kit.member(&["contract:create"]), sale(&kit, None))
            .await
            .unwrap();

        assert!(matches!(
            refused,
            Err(UseCaseError::Forbidden("contract:create"))
        ));
        assert_eq!(
            registered
                .data
                .contract
                .number()
                .map(ContractNumber::as_str),
            Some(numbered(year(), 1).as_str())
        );
        assert_eq!(kit.store.commits(), 1);
    }

    #[tokio::test]
    async fn a_removed_contracts_number_is_free_again_and_the_suggestion_never_goes_back_to_it() {
        use crate::application::usecases::contract::remove::{
            RemoveContractRequest, RemoveContractUseCase,
        };

        let kit = Kit::new();
        let usecase = RegisterContractUseCase::new(kit.repositories.clone(), kit.ports.clone());
        let year = year();
        number_of(&usecase, &kit, sale(&kit, None)).await;
        let second = usecase
            .handle(&kit.owner(), sale(&kit, None))
            .await
            .unwrap()
            .data
            .contract;
        RemoveContractUseCase::new(
            kit.repositories.clone(),
            kit.ports.clone(),
            kit.storage.clone(),
        )
        .handle(&kit.owner(), RemoveContractRequest { id: second.id() })
        .await
        .unwrap();

        let suggested = number_of(&usecase, &kit, sale(&kit, None)).await;
        let retyped = number_of(&usecase, &kit, sale(&kit, Some(&numbered(year, 2)))).await;
        let in_use = usecase
            .handle(&kit.owner(), sale(&kit, Some(&numbered(year, 2))))
            .await;

        assert_eq!(
            second.number().map(ContractNumber::as_str),
            Some(numbered(year, 2).as_str())
        );
        assert_eq!(suggested, numbered(year, 3));
        assert_eq!(retyped, numbered(year, 2));
        assert!(matches!(
            in_use,
            Err(UseCaseError::Conflict {
                code: "contract_number_in_use",
                ..
            })
        ));
    }

    struct AlwaysTakenUnitOfWork {
        attempts: Mutex<usize>,
    }

    #[async_trait]
    impl UnitOfWork for AlwaysTakenUnitOfWork {
        async fn commit(&self, _changes: Changes) -> Result<bool, RepositoryError> {
            *self.attempts.lock().unwrap() += 1;
            Err(RepositoryError::Conflict(
                "finance.contracts_number_sequence".to_string(),
            ))
        }
    }

    #[tokio::test]
    async fn gives_up_with_the_generic_conflict_when_every_suggestion_is_taken() {
        let kit = Kit::new();
        let unit_of_work = Arc::new(AlwaysTakenUnitOfWork {
            attempts: Mutex::new(0),
        });
        let repositories = Repositories {
            unit_of_work: unit_of_work.clone(),
            ..kit.repositories.clone()
        };

        let result = RegisterContractUseCase::new(repositories, kit.ports.clone())
            .handle(&kit.owner(), sale(&kit, None))
            .await;

        assert!(matches!(
            result,
            Err(UseCaseError::Repository(RepositoryError::Conflict(_)))
        ));
        assert_eq!(*unit_of_work.attempts.lock().unwrap(), NUMBER_ATTEMPTS);
        assert!(kit.store.actions().is_empty());
    }

    #[tokio::test]
    async fn a_typed_number_taken_at_the_same_time_is_refused_and_nothing_is_renumbered() {
        let kit = Kit::new();
        let mut rival = kit.contract(
            ContractKind::Sale,
            100,
            Pricing::Fixed(6_500),
            PaymentModality::OnDelivery,
            None,
            None,
        );
        kit.store.seed(|state| state.contracts.clear());
        rival.set_number(ContractNumber::new("CT-7781").unwrap());
        let repositories = Repositories {
            unit_of_work: Arc::new(RacingUnitOfWork {
                store: kit.store.clone(),
                rival: Mutex::new(Some(rival.clone())),
            }),
            ..kit.repositories.clone()
        };

        let result = RegisterContractUseCase::new(repositories, kit.ports.clone())
            .handle(&kit.owner(), sale(&kit, Some("ct-7781")))
            .await;

        assert!(matches!(
            result,
            Err(UseCaseError::Repository(RepositoryError::Conflict(_)))
        ));
        assert!(kit.store.actions().is_empty());
        let stored = kit
            .repositories
            .contracts
            .find(kit.company_id, rival.id())
            .await
            .unwrap()
            .unwrap();
        assert_eq!(stored.number().map(ContractNumber::as_str), Some("CT-7781"));
    }

    mod quality {
        use super::*;
        use crate::application::usecases::fixtures::assert_typed_text_is_personal;
        use crate::application::usecases::quality_standard::testing::{
            maximum, seed_standard, soybean_standard, text,
        };
        use crate::application::usecases::quality_standard::update::{
            UpdateQualityStandardRequest, UpdateQualityStandardUseCase,
        };

        fn usecase(kit: &Kit) -> RegisterContractUseCase {
            RegisterContractUseCase::new(kit.repositories.clone(), kit.ports.clone())
        }

        fn sale_with(kit: &Kit, items: Option<Vec<QualityItemInput>>) -> RegisterContractRequest {
            RegisterContractRequest {
                quality_items: items,
                ..sale(kit, None)
            }
        }

        fn stored_items(kit: &Kit, contract_id: Uuid) -> Vec<String> {
            kit.store
                .state()
                .contract_qualities
                .iter()
                .filter(|quality| quality.contract_id() == contract_id)
                .flat_map(|quality| quality.items().items().to_vec())
                .map(|item| item.name().to_string())
                .collect()
        }

        fn names(items: &QualityItems) -> Vec<&str> {
            items.items().iter().map(|item| item.name()).collect()
        }

        #[tokio::test]
        async fn a_new_sale_contract_starts_with_a_copy_of_its_product_standard() {
            let kit = Kit::new();
            let standard = seed_standard(&kit, kit.soybean.id, &soybean_standard());

            let response = usecase(&kit)
                .handle(&kit.member(&["contract:create"]), sale_with(&kit, None))
                .await
                .unwrap();

            assert_eq!(&response.data.quality_items, standard.items());
            assert_eq!(
                stored_items(&kit, response.data.contract.id()),
                names(standard.items())
            );
        }

        #[tokio::test]
        async fn a_sale_contract_takes_the_items_in_the_request_or_none_with_an_empty_list() {
            let kit = Kit::new();
            seed_standard(&kit, kit.soybean.id, &soybean_standard());

            let typed = usecase(&kit)
                .handle(
                    &kit.owner(),
                    sale_with(&kit, Some(vec![maximum("Umidade", "13", "percent")])),
                )
                .await
                .unwrap();
            let empty = usecase(&kit)
                .handle(&kit.owner(), sale_with(&kit, Some(vec![])))
                .await
                .unwrap();

            assert_eq!(names(&typed.data.quality_items), ["Umidade"]);
            assert_eq!(stored_items(&kit, typed.data.contract.id()), ["Umidade"]);
            assert!(empty.data.quality_items.is_empty());
            assert!(stored_items(&kit, empty.data.contract.id()).is_empty());
        }

        #[tokio::test]
        async fn a_product_without_a_standard_starts_without_items_and_takes_typed_ones() {
            let kit = Kit::new();
            seed_standard(&kit, kit.corn.id, &soybean_standard());

            let without = usecase(&kit)
                .handle(&kit.owner(), sale_with(&kit, None))
                .await
                .unwrap();
            let typed = usecase(&kit)
                .handle(
                    &kit.owner(),
                    sale_with(
                        &kit,
                        Some(vec![text("Tipo de produto", "Declarado Intacta")]),
                    ),
                )
                .await
                .unwrap();

            assert!(without.data.quality_items.is_empty());
            assert_eq!(kit.store.state().contract_qualities.len(), 1);
            assert_eq!(names(&typed.data.quality_items), ["Tipo de produto"]);
        }

        #[tokio::test]
        async fn the_standard_of_another_company_is_never_copied() {
            let kit = Kit::new();
            let foreign = QualityStandard::new(
                Uuid::now_v7(),
                kit.soybean.id,
                quality_items("items", &soybean_standard()).unwrap(),
            );
            kit.store
                .seed(|state| state.quality_standards.push(foreign));

            let response = usecase(&kit)
                .handle(&kit.owner(), sale_with(&kit, None))
                .await
                .unwrap();

            assert!(response.data.quality_items.is_empty());
        }

        #[tokio::test]
        async fn a_changed_standard_reaches_only_the_contracts_registered_after_it() {
            let kit = Kit::new();
            seed_standard(&kit, kit.soybean.id, &soybean_standard());
            let before = usecase(&kit)
                .handle(&kit.owner(), sale_with(&kit, None))
                .await
                .unwrap();

            UpdateQualityStandardUseCase::new(kit.repositories.clone(), kit.ports.clone())
                .handle(
                    &kit.owner(),
                    UpdateQualityStandardRequest {
                        product_id: kit.soybean.id,
                        items: vec![maximum("Umidade", "13", "percent")],
                    },
                )
                .await
                .unwrap();
            let after = usecase(&kit)
                .handle(&kit.owner(), sale_with(&kit, None))
                .await
                .unwrap();

            assert_eq!(
                stored_items(&kit, before.data.contract.id()),
                [
                    "Umidade",
                    "Matérias estranhas e impurezas",
                    "Ardidos e avariados (total)",
                    "Insetos vivos",
                    "Tipo de produto"
                ]
            );
            assert_eq!(stored_items(&kit, after.data.contract.id()), ["Umidade"]);
        }

        #[tokio::test]
        async fn a_purchase_contract_has_no_standard_and_refuses_quality_items() {
            let kit = Kit::new();
            seed_standard(&kit, kit.soybean.id, &soybean_standard());

            let plain = usecase(&kit)
                .handle(&kit.owner(), purchase(&kit, None))
                .await
                .unwrap();
            for items in [vec![], soybean_standard()] {
                let result = usecase(&kit)
                    .handle(
                        &kit.owner(),
                        RegisterContractRequest {
                            quality_items: Some(items),
                            ..purchase(&kit, None)
                        },
                    )
                    .await;
                assert!(matches!(
                    result,
                    Err(UseCaseError::Domain(DomainError::Invalid {
                        field: "quality_items",
                        message,
                    })) if message == "Só contratos de venda têm padrão de classificação."
                ));
            }

            assert!(plain.data.quality_items.is_empty());
            assert!(kit.store.state().contract_qualities.is_empty());
            assert_eq!(kit.store.commits(), 1);
        }

        #[tokio::test]
        async fn invalid_items_are_refused_on_quality_items() {
            let kit = Kit::new();
            let cases = [
                vec![maximum("", "14", "percent")],
                vec![
                    maximum("Umidade", "14", "percent"),
                    maximum("umidade", "13", "percent"),
                ],
                vec![maximum("Umidade", "100.01", "percent")],
                vec![text("Tipo de produto", "")],
            ];

            for items in cases {
                assert!(matches!(
                    usecase(&kit)
                        .handle(&kit.owner(), sale_with(&kit, Some(items)))
                        .await,
                    Err(UseCaseError::Domain(DomainError::Invalid {
                        field: "quality_items",
                        ..
                    }))
                ));
            }
            assert_eq!(kit.store.commits(), 0);
        }

        #[tokio::test]
        async fn the_audit_carries_the_items_and_marks_their_names_and_texts() {
            let kit = Kit::new();
            seed_standard(&kit, kit.soybean.id, &soybean_standard());

            usecase(&kit)
                .handle(&kit.owner(), sale_with(&kit, None))
                .await
                .unwrap();

            let action = &kit.store.actions()[0];
            assert_eq!(
                action.after.as_ref().unwrap()["quality_items"][0]["max_value"],
                "14"
            );
            assert_typed_text_is_personal(
                action,
                &[
                    "Umidade",
                    "Matérias estranhas e impurezas",
                    "Ardidos e avariados (total)",
                    "Insetos vivos",
                    "Tipo de produto",
                    "Declarado Intacta",
                ],
            );
        }
    }

    mod brokerage {
        use super::*;
        use crate::application::usecases::brokerage::{RateInput, RateValueInput};
        use crate::application::usecases::fixtures::assert_typed_text_is_personal;
        use crate::enterprise::value_objects::commission_origin::CommissionOrigin;
        use crate::enterprise::value_objects::commission_rate::CommissionRate;

        fn rate(kind: &str, value: Option<RateValueInput>) -> Option<RateInput> {
            Some(RateInput {
                kind: kind.to_string(),
                value,
            })
        }

        fn brokered(
            kit: &Kit,
            rate: Option<RateInput>,
            due_on: Option<&str>,
        ) -> RegisterContractRequest {
            RegisterContractRequest {
                brokerage: Some(BrokerageInput {
                    broker_id: Some(kit.broker),
                    rate,
                    due_on: Some(due_on.map(date)),
                }),
                ..sale(kit, None)
            }
        }

        async fn register(
            kit: &Kit,
            request: RegisterContractRequest,
        ) -> Result<RegisterContractResponse, UseCaseError> {
            RegisterContractUseCase::new(kit.repositories.clone(), kit.ports.clone())
                .handle(&kit.owner(), request)
                .await
        }

        #[tokio::test]
        async fn a_sale_contract_registered_with_a_broker_shows_its_brokerage() {
            let kit = Kit::new();

            let response = register(
                &kit,
                brokered(
                    &kit,
                    rate("per_sack", Some(RateValueInput::Cents(10))),
                    Some("2026-06-30"),
                ),
            )
            .await
            .unwrap();

            let brokerage = response.data.brokerage.as_ref().unwrap();
            assert_eq!(brokerage.broker_id(), kit.broker);
            assert_eq!(brokerage.rate(), CommissionRate::PerSack(10));
            assert_eq!(brokerage.due_on(), Some(date("2026-06-30")));
            assert_eq!(brokerage.contract_id(), response.data.contract.id());
            assert_eq!(response.data.figures.commission_per_sack, Some(10));
            assert_eq!(
                response.labels.partner(kit.broker),
                Some("Vinicius Corretor")
            );
            let owed = response.data.owed.as_ref().unwrap();
            assert_eq!(owed.commissions_total, 0);
            assert!(owed.payable.is_none());
            assert_eq!(kit.brokerages().len(), 1);
            assert!(kit.commissions().is_empty());
        }

        #[tokio::test]
        async fn the_record_of_the_contract_names_its_broker() {
            let kit = Kit::new();

            register(
                &kit,
                brokered(
                    &kit,
                    rate("per_sack", Some(RateValueInput::Cents(10))),
                    None,
                ),
            )
            .await
            .unwrap();

            let action = &kit.store.actions()[0];
            assert_eq!(action.subject_ids, [kit.buyer, kit.broker]);
            assert_eq!(
                action.after.as_ref().unwrap()["brokerage"]["broker_id"],
                kit.broker.to_string()
            );
            assert_typed_text_is_personal(action, &["Contrato do Produtor A"]);
        }

        #[tokio::test]
        async fn a_broker_who_is_not_a_partner_of_the_company_is_not_found() {
            let kit = Kit::new();
            let mut request = brokered(
                &kit,
                rate("per_sack", Some(RateValueInput::Cents(10))),
                None,
            );
            if let Some(brokerage) = request.brokerage.as_mut() {
                brokerage.broker_id = Some(Uuid::now_v7());
            }

            let result = register(&kit, request).await;

            assert!(matches!(result, Err(UseCaseError::NotFound("partner"))));
            assert_eq!(kit.store.commits(), 0);
        }

        #[tokio::test]
        async fn a_broker_without_a_valid_rate_is_invalid_on_rate() {
            let kit = Kit::new();

            for invalid in [
                None,
                rate("per_sack", None),
                rate("per_sack", Some(RateValueInput::Cents(0))),
                rate("fixed", Some(RateValueInput::Cents(-1))),
                rate(
                    "percentage",
                    Some(RateValueInput::Text("100.01".to_string())),
                ),
                rate(
                    "percentage",
                    Some(RateValueInput::Text("0.505".to_string())),
                ),
            ] {
                let result = register(&kit, brokered(&kit, invalid.clone(), None)).await;
                assert!(
                    matches!(
                        result,
                        Err(UseCaseError::Domain(DomainError::Invalid {
                            field: "rate",
                            ..
                        }))
                    ),
                    "{invalid:?}"
                );
            }
            assert_eq!(kit.store.commits(), 0);
        }

        #[tokio::test]
        async fn a_fixed_amount_is_earned_when_the_contract_starts_and_owed_on_its_date() {
            let kit = Kit::new();

            let response = register(
                &kit,
                brokered(
                    &kit,
                    rate("fixed", Some(RateValueInput::Cents(50_000))),
                    Some("2026-06-30"),
                ),
            )
            .await
            .unwrap();

            let commissions = kit.commissions();
            assert_eq!(commissions.len(), 1);
            assert_eq!(commissions[0].origin(), CommissionOrigin::Fixed);
            assert_eq!(commissions[0].value(), Some(50_000));
            let brokerage = response.data.brokerage.unwrap();
            let payable = kit.broker_payable(brokerage.id()).unwrap();
            assert_eq!(payable.amount(), 50_000);
            assert_eq!(payable.partner_id(), Some(kit.broker));
            assert_eq!(payable.installments()[0].due_on(), date("2026-06-30"));
            assert_eq!(response.data.owed.unwrap().commissions_total, 50_000);
        }

        #[tokio::test]
        async fn a_member_without_commission_read_gets_no_owed_amounts_back() {
            let kit = Kit::new();

            let response =
                RegisterContractUseCase::new(kit.repositories.clone(), kit.ports.clone())
                    .handle(
                        &kit.member(&["contract:create"]),
                        brokered(
                            &kit,
                            rate("fixed", Some(RateValueInput::Cents(50_000))),
                            Some("2026-06-30"),
                        ),
                    )
                    .await
                    .unwrap();

            assert!(response.data.brokerage.is_some());
            assert!(response.data.owed.is_none());
        }
    }
}
