use chrono::{Datelike, NaiveDate};
use rust_decimal::Decimal;
use serde_json::json;
use shared_kernel::events::ActionPerformed;
use shared_kernel::idempotency::{Attempt, CLAIMED, Outcome, RequestKey, key_reused, once};
use shared_kernel::{Actor, DomainError, RepositoryError, UseCaseError};
use uuid::Uuid;

use super::{
    CREATE, ContractWaiver, Flagged, READ, ServiceContractView, ServiceFigures, audited,
    figures_of, number_in_use, view_one, views, write_error,
};
use crate::application::repositories::traits::service_contract_repository::SeededCategory;
use crate::application::repositories::traits::unit_of_work::{Changes, Stored};
use crate::application::usecases::board_price::register::PRODUCT_NOT_GRAIN;
use crate::application::usecases::category::category_json;
use crate::application::usecases::contract::register::check_harvest;
use crate::application::usecases::{
    LabelIds, Labels, Ports, Repositories, attempt_of, find_product, invalid, load_labels,
    record_removed, require_partner, rule,
};
use crate::enterprise::entities::category::Category;
use crate::enterprise::entities::service_contract::{
    ServiceContract, ServiceContractTerms, ServiceLine, line_field, service_payment,
};
use crate::enterprise::value_objects::billing_basis::BillingBasis;
use crate::enterprise::value_objects::calendar::today;
use crate::enterprise::value_objects::category_kind::CategoryKind;
use crate::enterprise::value_objects::contract_number::ContractNumber;
use crate::enterprise::value_objects::payment_modality::PaymentModality;
use crate::enterprise::value_objects::service_pricing::{ServicePricing, ServicePricingKind};
use crate::enterprise::value_objects::service_type::ServiceType;

const NUMBER_ATTEMPTS: usize = 5;
pub const SUGGESTED_CATEGORIES: [&str; 2] = ["Receita de limpeza", "Receita de secagem"];
pub const TRADING_FIELD: &str = "Contrato de serviço não tem campos de compra e venda de grão.";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServiceLineInput {
    pub service_type: String,
    pub pricing: String,
    pub price: i64,
    pub base_moisture: Option<Decimal>,
}

pub struct RegisterServiceContractRequest {
    pub number: Option<String>,
    pub partner_id: Uuid,
    pub product_id: Uuid,
    pub harvest_id: Uuid,
    pub estimated_quantity: Option<i64>,
    pub billing_basis: Option<String>,
    pub payment_modality: String,
    pub payment_term_days: Option<i32>,
    pub payment_due_on: Option<NaiveDate>,
    pub delivery_from: NaiveDate,
    pub delivery_until: NaiveDate,
    pub notes: Option<String>,
    pub lines: Vec<ServiceLineInput>,
    /// The first trading field the body carried, an explicit `null` included (ADR 0034 D1).
    pub trading_field: Option<&'static str>,
    pub retry: Option<RequestKey>,
}

pub struct RegisterServiceContractResponse {
    pub data: ServiceContractView,
    pub labels: Labels,
    /// The contract an earlier request with the same key saved; this one saved nothing.
    pub replayed: bool,
}

pub struct RegisterServiceContractUseCase {
    repositories: Repositories,
    ports: Ports,
}

pub fn refuse_trading_field(field: Option<&'static str>) -> Result<(), UseCaseError> {
    match field {
        Some(field) => Err(invalid(field, TRADING_FIELD)),
        None => Ok(()),
    }
}

fn on_line(index: usize, error: DomainError) -> DomainError {
    match error {
        DomainError::Invalid { field, message } => DomainError::Invalid {
            field: line_field(index, field),
            message,
        },
        other => other,
    }
}

pub fn lines_of(inputs: &[ServiceLineInput]) -> Result<Vec<ServiceLine>, DomainError> {
    inputs
        .iter()
        .enumerate()
        .map(|(index, input)| {
            let service_type: ServiceType = input
                .service_type
                .parse()
                .map_err(|error| on_line(index, error))?;
            let kind: ServicePricingKind = input
                .pricing
                .parse()
                .map_err(|error| on_line(index, error))?;
            let pricing = ServicePricing::new(kind, input.price, input.base_moisture)
                .map_err(|error| on_line(index, error))?;
            Ok(ServiceLine::new(service_type, pricing))
        })
        .collect()
}

pub fn billing_basis_of(text: Option<&str>) -> Result<BillingBasis, DomainError> {
    text.map(str::parse)
        .transpose()
        .map(Option::unwrap_or_default)
}

pub fn seeded_categories(actor: &Actor) -> Result<Vec<SeededCategory>, DomainError> {
    SUGGESTED_CATEGORIES
        .iter()
        .map(|name| {
            let category = Category::new(actor.company_id(), name, CategoryKind::Income)?;
            let action = ActionPerformed::new(
                actor,
                "finance.category.register_defaults",
                "category",
                category.id(),
            )
            .after(json!({ "category": category_json(&category) }));
            Ok(SeededCategory { category, action })
        })
        .collect()
}

fn registration(
    actor: &Actor,
    contract: &ServiceContract,
    suggested: bool,
    seeds: &[SeededCategory],
    attempt: Option<&Attempt>,
) -> Changes {
    let mut changes = Changes::audited(audited(
        actor,
        "finance.service_contract.register",
        None,
        contract,
    ));
    changes.idempotency = attempt.map(|attempt| (attempt.clone(), contract.id()));
    changes
        .service
        .contracts
        .push(Stored::New(contract.clone()));
    if suggested {
        changes.service.suggested_numbers.push(contract.id());
    }
    changes.service.seeded_categories = seeds.to_vec();
    changes
}

impl RegisterServiceContractUseCase {
    pub fn new(repositories: Repositories, ports: Ports) -> Self {
        Self {
            repositories,
            ports,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RegisterServiceContractRequest,
    ) -> Result<RegisterServiceContractResponse, UseCaseError> {
        actor.require(CREATE)?;
        let attempt = attempt_of(actor, request.retry.as_ref())?;

        let outcome = once(
            attempt.as_ref(),
            |attempt| self.repositories.write_idempotency.find(attempt),
            self.save(actor, &request, attempt.as_ref()),
        )
        .await?;
        match outcome {
            Outcome::Saved(response) => Ok(response),
            Outcome::Replayed(id) => {
                let contract = self
                    .repositories
                    .service_contracts
                    .find(actor.company_id(), id)
                    .await?
                    .ok_or_else(record_removed)?;
                let (data, labels) = if actor.has(READ) {
                    view_one(
                        &self.repositories,
                        &self.ports,
                        actor.company_id(),
                        contract,
                    )
                    .await?
                } else if contract.version() == 0 {
                    self.registered_view(contract).await?
                } else {
                    return Err(key_reused());
                };
                Ok(RegisterServiceContractResponse {
                    data,
                    labels,
                    replayed: true,
                })
            }
        }
    }

    /// The contract as its creation shows it, with nothing linked, billed, or attached.
    async fn registered_view(
        &self,
        contract: ServiceContract,
    ) -> Result<(ServiceContractView, Labels), UseCaseError> {
        let labels = load_labels(
            &self.repositories,
            &self.ports,
            contract.company_id(),
            LabelIds {
                partners: vec![contract.partner_id()],
                products: vec![contract.product_id()],
                harvests: vec![contract.harvest_id()],
                ..LabelIds::default()
            },
        )
        .await?;
        let data = ServiceContractView {
            figures: figures_of(&contract, &[], &labels),
            signed: false,
            attachments: Some(Vec::new()),
            flagged: Some(Flagged::default()),
            waiver: Some(ContractWaiver {
                measured: 0,
                waived: 0,
                until: contract.waiver_window_until(),
                pending_charges: 0,
            }),
            contract,
        };
        Ok((data, labels))
    }

    async fn save(
        &self,
        actor: &Actor,
        request: &RegisterServiceContractRequest,
        attempt: Option<&Attempt>,
    ) -> Result<RegisterServiceContractResponse, UseCaseError> {
        refuse_trading_field(request.trading_field)?;
        let typed = request
            .number
            .as_deref()
            .map(ContractNumber::new)
            .transpose()?;
        let modality: PaymentModality = request.payment_modality.parse()?;
        let payment = service_payment(modality, request.payment_term_days, request.payment_due_on)?;
        let year = today().year();
        let mut contract = ServiceContract::new(
            actor.company_id(),
            typed
                .clone()
                .unwrap_or_else(|| ContractNumber::following(None, year)),
            ServiceContractTerms {
                partner_id: request.partner_id,
                product_id: request.product_id,
                harvest_id: request.harvest_id,
                estimated_quantity: request.estimated_quantity,
                billing_basis: billing_basis_of(request.billing_basis.as_deref())?,
                payment,
                delivery_from: request.delivery_from,
                delivery_until: request.delivery_until,
                notes: request.notes.as_deref(),
                lines: lines_of(&request.lines)?,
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
            contract.harvest_id(),
            product.subcategory.as_deref(),
        )
        .await?;
        let seeds = seeded_categories(actor)?;

        let suggested = typed.is_none();
        let mut tries = 1;
        loop {
            match &typed {
                Some(number) => {
                    if self
                        .repositories
                        .service_contracts
                        .number_taken(actor.company_id(), number, None)
                        .await?
                    {
                        return Err(number_in_use(number));
                    }
                }
                None => {
                    let year = contract.registered_year();
                    let highest = self
                        .repositories
                        .service_contracts
                        .highest_sequence(actor.company_id(), year)
                        .await?;
                    contract.set_number(ContractNumber::following(highest, year));
                }
            }
            match self
                .repositories
                .unit_of_work
                .commit(registration(actor, &contract, suggested, &seeds, attempt))
                .await
            {
                Ok(_) => break,
                Err(RepositoryError::Conflict(what))
                    if suggested && what != CLAIMED && tries < NUMBER_ATTEMPTS =>
                {
                    tries += 1;
                }
                Err(error) if suggested => return Err(error.into()),
                Err(error) => return Err(write_error(error, typed.as_ref())),
            }
        }

        let (mut found, labels) = views(
            &self.repositories,
            &self.ports,
            actor.company_id(),
            vec![contract.clone()],
            true,
        )
        .await?;
        let data = found.pop().unwrap_or(ServiceContractView {
            contract,
            figures: ServiceFigures::default(),
            signed: false,
            attachments: Some(Vec::new()),
            flagged: None,
            waiver: None,
        });
        Ok(RegisterServiceContractResponse {
            data,
            labels,
            replayed: false,
        })
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use async_trait::async_trait;

    use super::*;
    use crate::application::repositories::traits::unit_of_work::UnitOfWork;
    use crate::application::usecases::fixtures::{Kit, assert_typed_text_sits_on_personal_paths};
    use crate::application::usecases::service_contract::fixtures::{
        code_of, registered, request, year,
    };
    use crate::enterprise::value_objects::contract_kind::ContractKind;
    use crate::enterprise::value_objects::pricing::Pricing;

    fn usecase(kit: &Kit) -> RegisterServiceContractUseCase {
        RegisterServiceContractUseCase::new(kit.repositories.clone(), kit.ports.clone())
    }

    #[tokio::test]
    async fn a_member_with_create_registers_an_open_numbered_contract_audited() {
        let kit = Kit::new();

        let response = usecase(&kit)
            .handle(&kit.member(&["service_contract:create"]), request(&kit))
            .await
            .unwrap();

        let contract = &response.data.contract;
        assert!(contract.is_open());
        assert_eq!(contract.number().as_str(), format!("001/{}", year()));
        assert_eq!(contract.lines().len(), 2);
        assert_eq!(contract.billing_basis(), BillingBasis::NetBeforeDiscounts);
        assert_eq!(response.labels.partner(kit.producer), Some("João da Silva"));
        let actions = kit.store.actions();
        let action = actions
            .iter()
            .find(|action| action.action == "finance.service_contract.register")
            .unwrap();
        assert_eq!(action.subject_ids, [kit.producer]);
        assert_typed_text_sits_on_personal_paths(action, &["Serviço do Prado"]);
        assert!(!action.personal_fields.iter().any(|path| path == "/number"));
    }

    #[tokio::test]
    async fn the_permission_comes_first_and_contract_create_grants_nothing() {
        let kit = Kit::new();
        let mut trading = request(&kit);
        trading.trading_field = Some("price_per_sack");

        assert_eq!(
            code_of(
                usecase(&kit)
                    .handle(&kit.member(&["contract:create"]), trading)
                    .await
            ),
            "forbidden:service_contract:create"
        );
        assert!(kit.store.state().service_contracts.is_empty());
    }

    #[tokio::test]
    async fn a_trading_field_is_refused_on_its_field() {
        let kit = Kit::new();
        for field in [
            "pricing",
            "price_per_sack",
            "premium",
            "quantity",
            "brokerage",
            "quality_items",
            "additional_buyer_ids",
            "barter",
            "on_fixation",
        ] {
            let mut trading = request(&kit);
            trading.trading_field = Some(field);

            assert_eq!(
                code_of(usecase(&kit).handle(&kit.owner(), trading).await),
                format!("invalid:{field}")
            );
        }
        assert_eq!(kit.store.commits(), 0);
    }

    #[tokio::test]
    async fn on_fixation_is_refused_on_the_payment_modality() {
        let kit = Kit::new();
        let mut fixation = request(&kit);
        fixation.payment_modality = "on_fixation".to_string();

        assert_eq!(
            code_of(usecase(&kit).handle(&kit.owner(), fixation).await),
            "invalid:payment_modality"
        );
    }

    #[tokio::test]
    async fn the_lines_are_checked_with_their_index() {
        let kit = Kit::new();
        let mut cleaning_by_point = request(&kit);
        cleaning_by_point.lines[0].pricing = "per_sack_per_moisture_point".to_string();
        cleaning_by_point.lines[0].base_moisture = Some(Decimal::from(14));
        let mut free = request(&kit);
        free.lines[1].price = 0;
        let mut unknown = request(&kit);
        unknown.lines[0].service_type = "storage".to_string();
        let mut no_base = request(&kit);
        no_base.lines[1].base_moisture = None;
        let mut none = request(&kit);
        none.lines.clear();
        let mut twice = request(&kit);
        twice.lines[1] = twice.lines[0].clone();

        let usecase = usecase(&kit);
        assert_eq!(
            code_of(usecase.handle(&kit.owner(), cleaning_by_point).await),
            "invalid:lines[0].pricing"
        );
        assert_eq!(
            code_of(usecase.handle(&kit.owner(), free).await),
            "invalid:lines[1].price"
        );
        assert_eq!(
            code_of(usecase.handle(&kit.owner(), unknown).await),
            "invalid:lines[0].service_type"
        );
        assert_eq!(
            code_of(usecase.handle(&kit.owner(), no_base).await),
            "invalid:lines[1].base_moisture"
        );
        assert_eq!(
            code_of(usecase.handle(&kit.owner(), none).await),
            "invalid:lines"
        );
        assert_eq!(
            code_of(usecase.handle(&kit.owner(), twice).await),
            "invalid:lines[1].service_type"
        );
    }

    #[tokio::test]
    async fn per_tonne_and_the_final_weight_are_accepted() {
        let kit = Kit::new();
        let mut per_ton = request(&kit);
        per_ton.lines = vec![ServiceLineInput {
            service_type: "cleaning".to_string(),
            pricing: "per_ton".to_string(),
            price: 2_500,
            base_moisture: None,
        }];
        per_ton.billing_basis = Some("final_after_discounts".to_string());

        let response = usecase(&kit).handle(&kit.owner(), per_ton).await.unwrap();

        assert_eq!(
            response.data.contract.lines()[0].pricing(),
            ServicePricing::PerTon(2_500)
        );
        assert_eq!(
            response.data.contract.billing_basis(),
            BillingBasis::FinalAfterDiscounts
        );
    }

    #[tokio::test]
    async fn the_client_product_and_harvest_are_checked_in_the_company() {
        let kit = Kit::new();
        let other = Kit::new();
        let mut stranger = request(&kit);
        stranger.partner_id = other.producer;
        let mut diesel = request(&kit);
        diesel.product_id = kit.diesel.id;
        let mut corn_harvest = request(&kit);
        corn_harvest.harvest_id = kit.corn_harvest.id;
        let mut foreign_harvest = request(&kit);
        foreign_harvest.harvest_id = other.harvest.id;

        let usecase = usecase(&kit);
        assert_eq!(
            code_of(usecase.handle(&kit.owner(), stranger).await),
            "not_found:partner"
        );
        assert_eq!(
            code_of(usecase.handle(&kit.owner(), diesel).await),
            "product_not_grain"
        );
        assert_eq!(
            code_of(usecase.handle(&kit.owner(), corn_harvest).await),
            "harvest_crop_mismatch"
        );
        assert_eq!(
            code_of(usecase.handle(&kit.owner(), foreign_harvest).await),
            "not_found:harvest"
        );
    }

    #[tokio::test]
    async fn the_sequence_is_its_own_counts_typed_and_removed_numbers_and_skips_other_text() {
        let kit = Kit::new();
        let sale = kit.contract(
            ContractKind::Sale,
            500,
            Pricing::Fixed(6_500),
            PaymentModality::OnDelivery,
            None,
            None,
        );
        kit.numbered(sale, &format!("001/{}", year()));
        let usecase = usecase(&kit);

        let first = usecase.handle(&kit.owner(), request(&kit)).await.unwrap();
        kit.store.seed(|state| {
            for contract in &mut state.service_contracts {
                contract.remove();
            }
        });
        let after_removal = usecase.handle(&kit.owner(), request(&kit)).await.unwrap();
        let mut typed = request(&kit);
        typed.number = Some(format!(" 010/{} ", year()));
        usecase.handle(&kit.owner(), typed).await.unwrap();
        let mut text = request(&kit);
        text.number = Some("CT-99".to_string());
        usecase.handle(&kit.owner(), text).await.unwrap();
        let next = usecase.handle(&kit.owner(), request(&kit)).await.unwrap();

        assert_eq!(
            first.data.contract.number().as_str(),
            format!("001/{}", year())
        );
        assert_eq!(
            after_removal.data.contract.number().as_str(),
            format!("002/{}", year())
        );
        assert_eq!(
            next.data.contract.number().as_str(),
            format!("011/{}", year())
        );
    }

    #[tokio::test]
    async fn another_companys_numbers_do_not_move_the_sequence() {
        let kit = Kit::new();
        let foreign = ServiceContract::new(
            Uuid::now_v7(),
            ContractNumber::new(&format!("040/{}", year())).unwrap(),
            registered(&Kit::new()).await.terms(),
        )
        .unwrap();
        kit.store
            .seed(|state| state.service_contracts.push(foreign));

        let response = usecase(&kit)
            .handle(&kit.owner(), request(&kit))
            .await
            .unwrap();

        assert_eq!(
            response.data.contract.number().as_str(),
            format!("001/{}", year())
        );
    }

    #[tokio::test]
    async fn a_typed_number_in_use_is_409_without_case_and_a_removed_ones_is_free() {
        let kit = Kit::new();
        let usecase = usecase(&kit);
        let mut typed = request(&kit);
        typed.number = Some("CT-77".to_string());
        usecase.handle(&kit.owner(), typed).await.unwrap();
        let mut again = request(&kit);
        again.number = Some(" ct-77 ".to_string());

        match usecase.handle(&kit.owner(), again).await {
            Err(UseCaseError::Conflict { code, message }) => {
                assert_eq!(code, "service_contract_number_in_use");
                assert_eq!(
                    message,
                    "Já existe um contrato de serviço com o número ct-77."
                );
            }
            other => panic!("expected the number in use, got {:?}", other.err()),
        }
        kit.store.seed(|state| {
            for contract in &mut state.service_contracts {
                contract.remove();
            }
        });
        let mut reused = request(&kit);
        reused.number = Some("CT-77".to_string());
        assert!(usecase.handle(&kit.owner(), reused).await.is_ok());
    }

    #[tokio::test]
    async fn a_typed_number_committed_between_the_suggestion_and_the_insert_retries_to_the_next() {
        let kit = Kit::new();
        let usecase = usecase(&kit);
        for _ in 0..4 {
            usecase.handle(&kit.owner(), request(&kit)).await.unwrap();
        }
        let first = kit.store.state().service_contracts[0].id();
        let racing = crate::application::usecases::service_contract::fixtures::stored(&kit, first);
        let racing = ServiceContract::new(
            kit.company_id,
            ContractNumber::new(&format!("005/{}", year())).unwrap(),
            racing.terms(),
        )
        .unwrap();
        kit.store
            .seed(|state| state.service_contract_race.push(racing));

        let response = usecase.handle(&kit.owner(), request(&kit)).await.unwrap();

        assert_eq!(
            response.data.contract.number().as_str(),
            format!("006/{}", year())
        );
    }

    struct AlwaysTaken {
        attempts: Mutex<usize>,
    }

    #[async_trait]
    impl UnitOfWork for AlwaysTaken {
        async fn commit(&self, _changes: Changes) -> Result<bool, RepositoryError> {
            *self.attempts.lock().unwrap() += 1;
            Err(RepositoryError::Conflict(
                "service_contracts_number_key".to_string(),
            ))
        }
    }

    #[tokio::test]
    async fn a_suggested_number_taken_five_times_is_the_generic_conflict() {
        let kit = Kit::new();
        let unit_of_work = Arc::new(AlwaysTaken {
            attempts: Mutex::new(0),
        });
        let repositories = Repositories {
            unit_of_work: unit_of_work.clone(),
            ..kit.repositories.clone()
        };

        let result = RegisterServiceContractUseCase::new(repositories, kit.ports.clone())
            .handle(&kit.owner(), request(&kit))
            .await;

        assert_eq!(code_of(result), "conflict");
        assert_eq!(*unit_of_work.attempts.lock().unwrap(), 5);
    }

    #[tokio::test]
    async fn the_first_contract_ever_creates_the_two_suggested_categories_once() {
        let kit = Kit::new();
        kit.store.seed(|state| {
            state.categories.push(
                Category::new(kit.company_id, "Receita de limpeza", CategoryKind::Income).unwrap(),
            )
        });

        let first = registered(&kit).await;
        assert!(
            kit.store
                .state()
                .categories
                .iter()
                .any(|category| category.name() == "Receita de secagem")
        );
        kit.store.seed(|state| {
            for contract in &mut state.service_contracts {
                contract.remove();
            }
            state
                .categories
                .retain(|category| category.name() != "Receita de secagem");
        });
        registered(&kit).await;

        let state = kit.store.state();
        let names: Vec<&str> = state.categories.iter().map(Category::name).collect();
        assert_eq!(names, ["Receita de limpeza"]);
        let seeded: Vec<_> = state
            .actions
            .iter()
            .filter(|action| action.action == "finance.category.register_defaults")
            .collect();
        assert_eq!(seeded.len(), 1);
        assert_eq!(seeded[0].entity, "category");
        assert!(first.is_open());
        assert!(
            state
                .categories
                .iter()
                .all(|category| category.kind() == CategoryKind::Income
                    && category.system_key().is_none())
        );
    }

    #[tokio::test]
    async fn a_service_contract_is_never_a_contract_nor_linkable() {
        use crate::application::usecases::contract::list::{
            ListContractsRequest, ListContractsUseCase,
        };
        use crate::application::usecases::contract_link::register::{
            RegisterContractLinkRequest, RegisterContractLinkUseCase,
        };
        let kit = Kit::new();
        let service = registered(&kit).await;
        let sale = kit.contract(
            ContractKind::Sale,
            500,
            Pricing::Fixed(6_500),
            PaymentModality::OnDelivery,
            None,
            None,
        );

        let contracts = ListContractsUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                &kit.owner(),
                ListContractsRequest {
                    page: None,
                    per_page: None,
                    kind: None,
                    partner_id: None,
                    product_id: None,
                    harvest_id: None,
                    payment_modality: None,
                    status: None,
                    number: None,
                    broker_id: None,
                    signed: None,
                    complete: None,
                    advance_balance: None,
                },
            )
            .await
            .unwrap();
        let link = RegisterContractLinkUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                &kit.owner(),
                RegisterContractLinkRequest {
                    sale_contract_id: sale.id(),
                    purchase_contract_id: service.id(),
                    quantity: 60_000,
                },
            )
            .await;

        assert_eq!(contracts.meta.total, 1);
        assert!(matches!(link, Err(UseCaseError::NotFound(_))));
    }

    #[tokio::test]
    async fn registering_touches_no_trading_record() {
        let kit = Kit::new();

        registered(&kit).await;

        let state = kit.store.state();
        assert!(state.contracts.is_empty());
        assert!(state.partner_contracts.is_empty());
        assert!(state.titles.is_empty());
        assert!(state.links.is_empty());
    }
}
