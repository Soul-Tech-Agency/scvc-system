use chrono::{Datelike, NaiveDate};
use shared_kernel::idempotency::{Attempt, CLAIMED, Outcome, RequestKey, key_reused, once};
use shared_kernel::value_objects::capped_money;
use shared_kernel::{Actor, RepositoryError, UseCaseError};
use uuid::Uuid;

use super::{
    CREATE, PartnerContractView, READ, audited, ensure_number_free, is_conflict_on,
    is_eligible_seller, not_shareholder, require_member, view_one,
};
use crate::application::repositories::traits::unit_of_work::{Changes, Stored};
use crate::application::usecases::board_price::register::PRODUCT_NOT_GRAIN;
use crate::application::usecases::contract::register::check_harvest;
use crate::application::usecases::{
    LabelIds, Labels, Ports, Repositories, attempt_of, find_product, load_labels, record_removed,
    require_partner, rule,
};
use crate::enterprise::entities::partner_contract::{PartnerContract, PartnerContractTerms};
use crate::enterprise::value_objects::calendar::today;
use crate::enterprise::value_objects::contract_number::ContractNumber;

const NUMBER_ATTEMPTS: usize = 5;

pub struct RegisterPartnerContractRequest {
    pub number: Option<String>,
    pub seller_id: Uuid,
    pub buyer_id: Uuid,
    pub product_id: Uuid,
    pub harvest_id: Uuid,
    pub quantity: i64,
    pub price_per_sack: i64,
    pub delivery_from: NaiveDate,
    pub delivery_until: NaiveDate,
    pub notes: Option<String>,
    pub retry: Option<RequestKey>,
}

pub struct RegisterPartnerContractResponse {
    pub data: PartnerContractView,
    pub labels: Labels,
    /// The contract an earlier request with the same key saved; this one saved nothing.
    pub replayed: bool,
}

pub struct RegisterPartnerContractUseCase {
    repositories: Repositories,
    ports: Ports,
}

fn registration(
    actor: &Actor,
    contract: &PartnerContract,
    suggested: bool,
    attempt: Option<&Attempt>,
) -> Changes {
    let mut changes = Changes::audited(audited(
        actor,
        "finance.partner_contract.create",
        None,
        contract,
    ));
    changes.idempotency = attempt.map(|attempt| (attempt.clone(), contract.id()));
    changes
        .partner_contracts
        .push(Stored::New(contract.clone()));
    if suggested {
        changes.suggested_partner_numbers.push(contract.id());
    }
    changes
}

impl RegisterPartnerContractUseCase {
    pub fn new(repositories: Repositories, ports: Ports) -> Self {
        Self {
            repositories,
            ports,
        }
    }

    async fn check_seller(&self, actor: &Actor, seller_id: Uuid) -> Result<(), UseCaseError> {
        if is_eligible_seller(
            &self.repositories,
            &self.ports,
            actor.company_id(),
            seller_id,
        )
        .await?
        {
            Ok(())
        } else {
            Err(not_shareholder())
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RegisterPartnerContractRequest,
    ) -> Result<RegisterPartnerContractResponse, UseCaseError> {
        require_member(actor, CREATE)?;
        let created_by = actor.caller().require_user()?;
        let attempt = attempt_of(actor, request.retry.as_ref())?;

        let outcome = once(
            attempt.as_ref(),
            |attempt| self.repositories.write_idempotency.find(attempt),
            self.save(actor, created_by, &request, attempt.as_ref()),
        )
        .await?;
        match outcome {
            Outcome::Saved(response) => Ok(response),
            Outcome::Replayed(id) => {
                let contract = self
                    .repositories
                    .partner_contracts
                    .find(actor.company_id(), id)
                    .await?
                    .ok_or_else(record_removed)?;
                if !actor.has(READ) {
                    if contract.version() != 0 {
                        return Err(key_reused());
                    }
                    return self.respond_registered(actor, contract, true).await;
                }
                let (data, labels) = view_one(
                    &self.repositories,
                    &self.ports,
                    actor.company_id(),
                    contract,
                )
                .await?;
                Ok(RegisterPartnerContractResponse {
                    data,
                    labels,
                    replayed: true,
                })
            }
        }
    }

    async fn save(
        &self,
        actor: &Actor,
        created_by: Uuid,
        request: &RegisterPartnerContractRequest,
        attempt: Option<&Attempt>,
    ) -> Result<RegisterPartnerContractResponse, UseCaseError> {
        capped_money("price_per_sack", request.price_per_sack)?;
        let typed = request
            .number
            .as_deref()
            .map(ContractNumber::new)
            .transpose()?;
        let year = today().year();
        let mut contract = PartnerContract::new(
            actor.company_id(),
            created_by,
            typed
                .clone()
                .unwrap_or_else(|| ContractNumber::following(None, year)),
            PartnerContractTerms {
                seller_id: request.seller_id,
                buyer_id: request.buyer_id,
                product_id: request.product_id,
                harvest_id: request.harvest_id,
                quantity: request.quantity,
                price_per_sack: request.price_per_sack,
                delivery_from: request.delivery_from,
                delivery_until: request.delivery_until,
                notes: request.notes.as_deref(),
            },
        )?;
        self.check_seller(actor, contract.seller_id()).await?;
        require_partner(&self.ports, actor.company_id(), contract.buyer_id()).await?;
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

        let mut tries = 1;
        loop {
            let suggested = typed.is_none();
            match &typed {
                Some(number) => {
                    ensure_number_free(&self.repositories, actor.company_id(), number, None).await?
                }
                None => {
                    let year = contract.registered_year();
                    let highest = self
                        .repositories
                        .partner_contracts
                        .highest_sequence(actor.company_id(), year)
                        .await?;
                    contract.set_number(ContractNumber::following(highest, year));
                }
            }
            match self
                .repositories
                .unit_of_work
                .commit(registration(actor, &contract, suggested, attempt))
                .await
            {
                Err(error) if is_conflict_on(&error, "partner_contracts_seller") => {
                    self.check_seller(actor, contract.seller_id()).await?;
                    if tries >= NUMBER_ATTEMPTS {
                        return Err(error.into());
                    }
                    tries += 1;
                }
                Err(RepositoryError::Conflict(what))
                    if suggested && what != CLAIMED && tries < NUMBER_ATTEMPTS =>
                {
                    tries += 1
                }
                Err(error) => match &typed {
                    Some(number) if is_conflict_on(&error, "partner_contracts_number_key") => {
                        return Err(super::number_in_use(number));
                    }
                    _ => return Err(error.into()),
                },
                Ok(_) => break,
            }
        }

        self.respond_registered(actor, contract, false).await
    }

    /// The contract as its creation shows it, with no loads or attachments.
    async fn respond_registered(
        &self,
        actor: &Actor,
        contract: PartnerContract,
        replayed: bool,
    ) -> Result<RegisterPartnerContractResponse, UseCaseError> {
        let data = PartnerContractView {
            delivered: 0,
            seller_is_shareholder: true,
            loads: Some(Vec::new()),
            attachments: Some(Vec::new()),
            contract,
        };
        let labels = load_labels(
            &self.repositories,
            &self.ports,
            actor.company_id(),
            LabelIds {
                partners: vec![data.contract.seller_id(), data.contract.buyer_id()],
                products: vec![data.contract.product_id()],
                harvests: vec![data.contract.harvest_id()],
                ..LabelIds::default()
            },
        )
        .await?;
        Ok(RegisterPartnerContractResponse {
            data,
            labels,
            replayed,
        })
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::DomainError;

    use super::*;
    use crate::application::usecases::fixtures::{Kit, assert_typed_text_sits_on_personal_paths};
    use crate::application::usecases::partner_contract::fixtures::{
        ready, request, shareholders, year,
    };

    fn usecase(kit: &Kit) -> RegisterPartnerContractUseCase {
        RegisterPartnerContractUseCase::new(kit.repositories.clone(), kit.ports.clone())
    }

    fn code_of(result: Result<RegisterPartnerContractResponse, UseCaseError>) -> String {
        match result {
            Err(UseCaseError::Domain(DomainError::Rule { code, .. })) => code.to_string(),
            Err(UseCaseError::Domain(DomainError::Invalid { field, .. })) => {
                format!("invalid:{field}")
            }
            Err(UseCaseError::Conflict { code, .. }) => code.to_string(),
            Err(UseCaseError::NotFound(entity)) => format!("not_found:{entity}"),
            Err(UseCaseError::Forbidden(permission)) => format!("forbidden:{permission}"),
            Err(other) => format!("{other:?}"),
            Ok(_) => "ok".to_string(),
        }
    }

    #[tokio::test]
    async fn a_member_with_create_registers_an_open_numbered_contract_audited_and_protected() {
        let kit = ready();

        let response = usecase(&kit)
            .handle(&kit.member(&["partner_contract:create"]), request(&kit))
            .await
            .unwrap();

        let contract = &response.data.contract;
        assert!(contract.is_open());
        assert_eq!(contract.number().as_str(), format!("001/{}", year()));
        assert_eq!(response.labels.partner(kit.producer), Some("João da Silva"));
        assert_eq!(kit.store.state().partner_contracts.len(), 1);
        let action = &kit.store.actions()[0];
        assert_eq!(action.action, "finance.partner_contract.create");
        assert_eq!(
            action.read_permission.as_deref(),
            Some("partner_contract:read")
        );
        assert!(action.subject_ids.contains(&kit.producer));
        assert!(action.subject_ids.contains(&kit.buyer));
        assert_typed_text_sits_on_personal_paths(action, &["Retirada pela Trading"]);
        for path in ["/price_per_sack", "/quantity"] {
            assert!(action.personal_fields.iter().any(|marked| marked == path));
        }
    }

    #[tokio::test]
    async fn an_integration_key_cannot_register_even_with_the_permission() {
        let kit = ready();
        let key = crate::application::usecases::partner_contract::fixtures::key(
            &kit,
            &["partner_contract:create"],
        );

        let refused = usecase(&kit).handle(&key, request(&kit)).await;

        assert!(matches!(refused, Err(UseCaseError::Forbidden("user"))));
        assert!(kit.store.state().partner_contracts.is_empty());
    }

    #[tokio::test]
    async fn the_sequence_is_its_own_and_counts_typed_and_removed_numbers() {
        let kit = ready();
        let sale = kit.contract(
            crate::enterprise::value_objects::contract_kind::ContractKind::Sale,
            500,
            crate::enterprise::value_objects::pricing::Pricing::Fixed(6_500),
            crate::enterprise::value_objects::payment_modality::PaymentModality::OnDelivery,
            None,
            None,
        );
        kit.numbered(sale, &format!("007/{}", year()));
        let usecase = usecase(&kit);

        let first = usecase.handle(&kit.owner(), request(&kit)).await.unwrap();
        let mut typed = request(&kit);
        typed.number = Some(format!(" 010/{} ", year()));
        let typed = usecase.handle(&kit.owner(), typed).await.unwrap();
        let next = usecase.handle(&kit.owner(), request(&kit)).await.unwrap();

        assert_eq!(
            first.data.contract.number().as_str(),
            format!("001/{}", year())
        );
        assert_eq!(
            typed.data.contract.number().as_str(),
            format!("010/{}", year())
        );
        assert_eq!(
            next.data.contract.number().as_str(),
            format!("011/{}", year())
        );
    }

    #[tokio::test]
    async fn a_typed_number_in_use_is_refused_without_case_but_a_removed_ones_is_free() {
        let kit = ready();
        let usecase = usecase(&kit);
        let mut typed = request(&kit);
        typed.number = Some("CT-77".to_string());
        let first = usecase.handle(&kit.owner(), typed).await.unwrap();
        let mut again = request(&kit);
        again.number = Some(" ct-77 ".to_string());

        let refused = usecase.handle(&kit.owner(), again).await;
        match refused {
            Err(UseCaseError::Conflict { code, message }) => {
                assert_eq!(code, "partner_contract_number_in_use");
                assert_eq!(
                    message,
                    "Já existe um contrato de sócio com o número ct-77."
                );
            }
            Err(other) => panic!("expected the number in use, got {other:?}"),
            Ok(_) => panic!("expected the number in use"),
        }

        kit.store.seed(|state| {
            for contract in &mut state.partner_contracts {
                if contract.id() == first.data.contract.id() {
                    contract.remove(Uuid::now_v7());
                }
            }
        });
        let mut reused = request(&kit);
        reused.number = Some("CT-77".to_string());
        assert!(usecase.handle(&kit.owner(), reused).await.is_ok());
        assert_eq!(
            usecase
                .handle(&kit.owner(), request(&kit))
                .await
                .unwrap()
                .data
                .contract
                .number()
                .as_str(),
            format!("001/{}", year())
        );
    }

    #[tokio::test]
    async fn the_seller_must_be_a_current_shareholder_whose_partner_exists() {
        let kit = Kit::new();
        let usecase = usecase(&kit);

        let not_listed = usecase.handle(&kit.owner(), request(&kit)).await;
        let ghost = Uuid::now_v7();
        shareholders(&kit, &[kit.producer, ghost]);
        let mut purged = request(&kit);
        purged.seller_id = ghost;
        let purged = usecase.handle(&kit.owner(), purged).await;

        for refused in [not_listed, purged] {
            match refused {
                Err(UseCaseError::Domain(DomainError::Rule { code, message })) => {
                    assert_eq!(code, "partner_contract_seller_not_shareholder");
                    assert_eq!(
                        message,
                        "Só um sócio cadastrado nas configurações pode ser o vendedor."
                    );
                }
                Err(other) => panic!("expected not a shareholder, got {other:?}"),
                Ok(_) => panic!("expected not a shareholder"),
            }
        }
        assert!(kit.store.actions().is_empty());
        assert!(usecase.handle(&kit.owner(), request(&kit)).await.is_ok());
    }

    #[tokio::test]
    async fn the_permission_comes_first_then_the_body_then_the_seller() {
        let kit = Kit::new();
        let usecase = usecase(&kit);
        let mut self_sale = request(&kit);
        self_sale.buyer_id = kit.producer;

        assert_eq!(
            code_of(
                usecase
                    .handle(
                        &kit.member(&["partner_contract:read", "contract:create"]),
                        request(&kit)
                    )
                    .await
            ),
            "forbidden:partner_contract:create"
        );
        assert_eq!(
            code_of(usecase.handle(&kit.owner(), self_sale).await),
            "invalid:buyer_id"
        );
        assert_eq!(
            code_of(usecase.handle(&kit.owner(), request(&kit)).await),
            "partner_contract_seller_not_shareholder"
        );
    }

    #[tokio::test]
    async fn an_assistant_connection_cannot_register_even_for_the_owner() {
        let kit = ready();

        let refused = usecase(&kit)
            .handle(
                &kit.owner().with_assistant_connection(Uuid::now_v7()),
                request(&kit),
            )
            .await;

        assert_eq!(code_of(refused), "forbidden:partner_contract:create");
        assert!(kit.store.state().partner_contracts.is_empty());
    }

    #[tokio::test]
    async fn the_buyer_product_and_harvest_are_checked_in_the_company() {
        let kit = ready();
        let other = Kit::new();
        let usecase = usecase(&kit);
        let mut stranger = request(&kit);
        stranger.buyer_id = other.buyer;
        let mut diesel = request(&kit);
        diesel.product_id = kit.diesel.id;
        let mut corn_harvest = request(&kit);
        corn_harvest.harvest_id = kit.corn_harvest.id;
        let mut foreign_harvest = request(&kit);
        foreign_harvest.harvest_id = other.harvest.id;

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
    async fn invalid_terms_and_a_price_above_the_cap_are_refused() {
        let kit = ready();
        let usecase = usecase(&kit);
        let mut zero = request(&kit);
        zero.quantity = 0;
        let mut negative = request(&kit);
        negative.price_per_sack = -1;
        let mut huge = request(&kit);
        huge.price_per_sack = 10_i64.pow(13) + 1;
        let mut reversed = request(&kit);
        reversed.delivery_until = crate::application::usecases::fixtures::date("2026-02-01");
        let mut blank = request(&kit);
        blank.number = Some("  ".to_string());

        assert_eq!(
            code_of(usecase.handle(&kit.owner(), zero).await),
            "invalid:quantity"
        );
        assert_eq!(
            code_of(usecase.handle(&kit.owner(), negative).await),
            "invalid:price_per_sack"
        );
        assert_eq!(
            code_of(usecase.handle(&kit.owner(), huge).await),
            "invalid:price_per_sack"
        );
        assert_eq!(
            code_of(usecase.handle(&kit.owner(), reversed).await),
            "invalid:delivery_until"
        );
        assert_eq!(
            code_of(usecase.handle(&kit.owner(), blank).await),
            "invalid:number"
        );
        assert_eq!(kit.store.commits(), 0);
    }

    #[tokio::test]
    async fn a_price_of_zero_is_accepted() {
        let kit = ready();
        let mut free = request(&kit);
        free.price_per_sack = 0;

        let response = usecase(&kit).handle(&kit.owner(), free).await.unwrap();

        assert_eq!(response.data.contract.price_per_sack(), 0);
    }

    #[tokio::test]
    async fn registering_never_touches_money_or_company_contracts() {
        let kit = ready();

        usecase(&kit)
            .handle(&kit.owner(), request(&kit))
            .await
            .unwrap();

        let state = kit.store.state();
        assert!(state.titles.is_empty());
        assert!(state.settlements.is_empty());
        assert!(state.commissions.is_empty());
        assert!(state.transactions.is_empty());
        assert!(state.contracts.is_empty());
    }
}
