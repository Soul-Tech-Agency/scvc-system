use chrono::NaiveDate;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::register::{ServiceLineInput, billing_basis_of, lines_of, refuse_trading_field};
use super::{
    ServiceContractView, UPDATE, audited, billed_on, check_version, find_contract, in_use_on,
    number_in_use, view_one, write_error,
};
use crate::application::repositories::traits::unit_of_work::{Changes, Stored};
use crate::application::usecases::board_price::register::PRODUCT_NOT_GRAIN;
use crate::application::usecases::contract::register::check_harvest;
use crate::application::usecases::{
    Labels, Ports, Repositories, find_product, require_partner, rule,
};
use crate::enterprise::entities::service_contract::{
    ServiceContract, ServiceContractTerms, closed_rule, service_payment, waiver,
};
use crate::enterprise::value_objects::contract_number::ContractNumber;
use crate::enterprise::value_objects::payment_modality::PaymentModality;

const WHILE_CLOSED: [&str; 3] = [
    "number",
    "waives_withdrawal_fee",
    "waives_withdrawal_fee_until",
];
const AFTER_BILLING: [&str; 6] = [
    "number",
    "notes",
    "delivery_until",
    "estimated_quantity",
    "waives_withdrawal_fee",
    "waives_withdrawal_fee_until",
];

#[derive(Default)]
pub struct UpdateServiceContractRequest {
    pub id: Uuid,
    pub version: i64,
    pub number: Option<Option<String>>,
    pub partner_id: Option<Uuid>,
    pub product_id: Option<Uuid>,
    pub harvest_id: Option<Uuid>,
    pub estimated_quantity: Option<Option<i64>>,
    pub billing_basis: Option<String>,
    pub payment_modality: Option<String>,
    pub payment_term_days: Option<Option<i32>>,
    pub payment_due_on: Option<Option<NaiveDate>>,
    pub delivery_from: Option<NaiveDate>,
    pub delivery_until: Option<NaiveDate>,
    pub waives_withdrawal_fee: Option<bool>,
    pub waives_withdrawal_fee_until: Option<Option<NaiveDate>>,
    pub notes: Option<Option<String>>,
    pub lines: Option<Vec<ServiceLineInput>>,
    pub trading_field: Option<&'static str>,
}

pub struct UpdateServiceContractResponse {
    pub data: ServiceContractView,
    pub labels: Labels,
}

pub struct UpdateServiceContractUseCase {
    repositories: Repositories,
    ports: Ports,
}

fn merged(
    stored: &ServiceContract,
    request: &UpdateServiceContractRequest,
) -> Result<ServiceContract, UseCaseError> {
    let mut contract = stored.clone();
    match &request.number {
        Some(Some(number)) => contract.set_number(ContractNumber::new(number)?),
        Some(None) => return Err(ContractNumber::missing().into()),
        None => {}
    }
    let payment = stored.payment();
    let modality: PaymentModality = match request.payment_modality.as_deref() {
        Some(text) => text.parse()?,
        None => payment.modality(),
    };
    let payment = service_payment(
        modality,
        request.payment_term_days.unwrap_or(payment.term_days()),
        request.payment_due_on.unwrap_or(payment.due_on()),
    )?;
    let waives = request
        .waives_withdrawal_fee
        .unwrap_or(stored.waives_withdrawal_fee());
    let until = match request.waives_withdrawal_fee_until {
        Some(until) => until,
        None if !waives => None,
        None => stored.waiver_until(),
    };
    let lines = match &request.lines {
        Some(lines) => lines_of(lines)?,
        None => stored.lines().to_vec(),
    };
    let notes = match &request.notes {
        Some(notes) => notes.clone(),
        None => stored.notes().map(str::to_string),
    };
    contract.amend(ServiceContractTerms {
        partner_id: request.partner_id.unwrap_or(stored.partner_id()),
        product_id: request.product_id.unwrap_or(stored.product_id()),
        harvest_id: request.harvest_id.unwrap_or(stored.harvest_id()),
        estimated_quantity: request
            .estimated_quantity
            .unwrap_or(stored.estimated_quantity()),
        billing_basis: match request.billing_basis.as_deref() {
            Some(text) => billing_basis_of(Some(text))?,
            None => stored.billing_basis(),
        },
        payment,
        delivery_from: request.delivery_from.unwrap_or(stored.delivery_from()),
        delivery_until: request.delivery_until.unwrap_or(stored.delivery_until()),
        waiver_until: waiver(waives, until)?,
        notes: notes.as_deref(),
        lines,
    })?;
    Ok(contract)
}

impl UpdateServiceContractUseCase {
    pub fn new(repositories: Repositories, ports: Ports) -> Self {
        Self {
            repositories,
            ports,
        }
    }

    async fn check_references(
        &self,
        actor: &Actor,
        stored: &ServiceContract,
        contract: &ServiceContract,
        changed: &[&str],
    ) -> Result<(), UseCaseError> {
        if changed.contains(&"partner_id") {
            require_partner(&self.ports, actor.company_id(), contract.partner_id()).await?;
        }
        if changed.contains(&"product_id") || changed.contains(&"harvest_id") {
            let product =
                find_product(&self.ports, actor.company_id(), contract.product_id()).await?;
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
        }
        if changed.contains(&"number")
            && self
                .repositories
                .service_contracts
                .number_taken(actor.company_id(), contract.number(), Some(stored.id()))
                .await?
        {
            return Err(number_in_use(contract.number()));
        }
        Ok(())
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: UpdateServiceContractRequest,
    ) -> Result<UpdateServiceContractResponse, UseCaseError> {
        actor.require(UPDATE)?;
        refuse_trading_field(request.trading_field)?;
        let stored = find_contract(&self.repositories, actor.company_id(), request.id).await?;
        check_version(&stored, request.version)?;
        let contract = merged(&stored, &request)?;
        let changed = stored.changed_fields(&contract);
        if changed.is_empty() {
            let (data, labels) =
                view_one(&self.repositories, &self.ports, actor.company_id(), stored).await?;
            return Ok(UpdateServiceContractResponse { data, labels });
        }
        if !stored.is_open()
            && let Some(field) = changed.iter().find(|field| !WHILE_CLOSED.contains(field))
        {
            return Err(closed_rule(field));
        }
        let usage = self
            .repositories
            .service_contracts
            .usage(actor.company_id(), stored.id())
            .await?;
        if usage.links > 0 {
            for field in ["partner_id", "product_id"] {
                if changed.contains(&field) {
                    return Err(in_use_on(field));
                }
            }
        }
        if usage.confirmed_statements > 0
            && let Some(field) = changed.iter().find(|field| !AFTER_BILLING.contains(field))
        {
            return Err(billed_on(field));
        }
        self.check_references(actor, &stored, &contract, &changed)
            .await?;
        let mut changes = Changes::audited(audited(
            actor,
            "finance.service_contract.update",
            Some(&stored),
            &contract,
        ));
        changes
            .service
            .contracts
            .push(Stored::Changed(contract.clone()));
        self.repositories
            .unit_of_work
            .commit(changes)
            .await
            .map_err(|error| write_error(error, Some(contract.number())))?;
        let saved = find_contract(&self.repositories, actor.company_id(), contract.id()).await?;
        let (data, labels) =
            view_one(&self.repositories, &self.ports, actor.company_id(), saved).await?;
        Ok(UpdateServiceContractResponse { data, labels })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::fixtures::{Kit, date};
    use crate::application::usecases::service_contract::fixtures::{
        cleaning_line, code_of, linked, registered, registered_with, request, stored, ticket,
    };
    use crate::application::usecases::service_statement::fixtures::confirmed;

    fn usecase(kit: &Kit) -> UpdateServiceContractUseCase {
        UpdateServiceContractUseCase::new(kit.repositories.clone(), kit.ports.clone())
    }

    fn patch(contract: &ServiceContract) -> UpdateServiceContractRequest {
        UpdateServiceContractRequest {
            id: contract.id(),
            version: contract.version(),
            ..UpdateServiceContractRequest::default()
        }
    }

    fn echo(contract: &ServiceContract) -> UpdateServiceContractRequest {
        let payment = contract.payment();
        UpdateServiceContractRequest {
            number: Some(Some(contract.number().as_str().to_string())),
            partner_id: Some(contract.partner_id()),
            product_id: Some(contract.product_id()),
            harvest_id: Some(contract.harvest_id()),
            estimated_quantity: Some(contract.estimated_quantity()),
            billing_basis: Some(contract.billing_basis().as_str().to_string()),
            payment_modality: Some(payment.modality().as_str().to_string()),
            payment_term_days: Some(payment.term_days()),
            payment_due_on: Some(payment.due_on()),
            delivery_from: Some(contract.delivery_from()),
            delivery_until: Some(contract.delivery_until()),
            waives_withdrawal_fee: Some(contract.waives_withdrawal_fee()),
            waives_withdrawal_fee_until: Some(contract.waiver_until()),
            notes: Some(contract.notes().map(str::to_string)),
            lines: Some(
                contract
                    .lines()
                    .iter()
                    .map(|line| ServiceLineInput {
                        service_type: line.service_type().as_str().to_string(),
                        pricing: line.pricing().kind().as_str().to_string(),
                        price: line.pricing().price(),
                        base_moisture: line.pricing().base_moisture(),
                    })
                    .collect(),
            ),
            ..patch(contract)
        }
    }

    fn close(kit: &Kit, id: Uuid) {
        kit.store.seed(|state| {
            for contract in &mut state.service_contracts {
                if contract.id() == id {
                    contract.close();
                }
            }
        });
    }

    #[tokio::test]
    async fn changes_the_fields_sent_bumps_the_version_and_audits_before_and_after() {
        let kit = Kit::new();
        let contract = registered(&kit).await;

        let response = usecase(&kit)
            .handle(
                &kit.member(&["service_contract:update"]),
                UpdateServiceContractRequest {
                    delivery_until: Some(date("2026-12-31")),
                    lines: Some(vec![cleaning_line()]),
                    notes: Some(None),
                    ..patch(&contract)
                },
            )
            .await
            .unwrap();

        let saved = response.data.contract;
        assert_eq!(saved.delivery_until(), date("2026-12-31"));
        assert_eq!(saved.lines().len(), 1);
        assert_eq!(saved.notes(), None);
        assert_eq!(saved.version(), contract.version() + 1);
        let action = kit.store.actions().pop().unwrap();
        assert_eq!(action.action, "finance.service_contract.update");
        assert!(action.before.is_some());
        assert_eq!(action.personal_fields, ["/notes"]);
    }

    #[tokio::test]
    async fn a_stale_version_is_a_conflict_and_an_update_that_changes_nothing_writes_nothing() {
        let kit = Kit::new();
        let contract = registered(&kit).await;
        let commits = kit.store.commits();

        assert_eq!(
            code_of(
                usecase(&kit)
                    .handle(
                        &kit.owner(),
                        UpdateServiceContractRequest {
                            version: contract.version() + 1,
                            notes: Some(None),
                            ..patch(&contract)
                        }
                    )
                    .await
            ),
            "conflict"
        );
        usecase(&kit)
            .handle(&kit.owner(), echo(&contract))
            .await
            .unwrap();
        assert_eq!(kit.store.commits(), commits);
    }

    #[tokio::test]
    async fn moving_delivery_from_past_the_stored_waiver_date_is_invalid_not_a_check_violation() {
        let kit = Kit::new();
        let mut waived = request(&kit);
        waived.waives_withdrawal_fee = true;
        waived.waives_withdrawal_fee_until = Some(date("2026-11-20"));
        let contract = registered_with(&kit, waived).await;

        assert_eq!(
            code_of(
                usecase(&kit)
                    .handle(
                        &kit.owner(),
                        UpdateServiceContractRequest {
                            delivery_from: Some(date("2026-11-25")),
                            ..patch(&contract)
                        }
                    )
                    .await
            ),
            "invalid:waives_withdrawal_fee_until"
        );
        assert_eq!(
            stored(&kit, contract.id()).delivery_from(),
            date("2026-11-01")
        );
    }

    #[tokio::test]
    async fn moving_delivery_until_back_past_a_year_before_the_waiver_end_is_invalid() {
        let kit = Kit::new();
        let mut waived = request(&kit);
        waived.delivery_until = date("2026-12-31");
        waived.waives_withdrawal_fee = true;
        waived.waives_withdrawal_fee_until = Some(date("2027-12-31"));
        let contract = registered_with(&kit, waived).await;
        let usecase = usecase(&kit);

        assert_eq!(
            code_of(
                usecase
                    .handle(
                        &kit.owner(),
                        UpdateServiceContractRequest {
                            delivery_until: Some(date("2026-11-30")),
                            ..patch(&contract)
                        }
                    )
                    .await
            ),
            "invalid:waives_withdrawal_fee_until"
        );
        assert_eq!(
            code_of(
                usecase
                    .handle(
                        &kit.owner(),
                        UpdateServiceContractRequest {
                            waives_withdrawal_fee_until: Some(Some(date("2028-01-01"))),
                            ..patch(&contract)
                        }
                    )
                    .await
            ),
            "invalid:waives_withdrawal_fee_until"
        );
        assert_eq!(
            stored(&kit, contract.id()).delivery_until(),
            date("2026-12-31")
        );
    }

    #[tokio::test]
    async fn the_waiver_rules_hold_on_the_merged_contract() {
        let kit = Kit::new();
        let contract = registered(&kit).await;
        let usecase = usecase(&kit);

        assert_eq!(
            code_of(
                usecase
                    .handle(
                        &kit.owner(),
                        UpdateServiceContractRequest {
                            waives_withdrawal_fee: Some(true),
                            ..patch(&contract)
                        }
                    )
                    .await
            ),
            "invalid:waives_withdrawal_fee_until"
        );
        assert_eq!(
            code_of(
                usecase
                    .handle(
                        &kit.owner(),
                        UpdateServiceContractRequest {
                            waives_withdrawal_fee_until: Some(Some(date("2026-12-20"))),
                            ..patch(&contract)
                        }
                    )
                    .await
            ),
            "invalid:waives_withdrawal_fee_until"
        );
        let on = usecase
            .handle(
                &kit.owner(),
                UpdateServiceContractRequest {
                    waives_withdrawal_fee: Some(true),
                    waives_withdrawal_fee_until: Some(Some(date("2026-12-20"))),
                    ..patch(&contract)
                },
            )
            .await
            .unwrap()
            .data
            .contract;
        let moved = usecase
            .handle(
                &kit.owner(),
                UpdateServiceContractRequest {
                    delivery_until: Some(date("2026-12-31")),
                    ..patch(&on)
                },
            )
            .await
            .unwrap()
            .data
            .contract;
        assert_eq!(moved.waiver_until(), Some(date("2026-12-20")));
        let off = usecase
            .handle(
                &kit.owner(),
                UpdateServiceContractRequest {
                    waives_withdrawal_fee: Some(false),
                    ..patch(&moved)
                },
            )
            .await
            .unwrap()
            .data
            .contract;
        assert_eq!(off.waiver_until(), None);
        let action = kit.store.actions().pop().unwrap();
        assert_eq!(
            action.before.unwrap()["waives_withdrawal_fee_until"],
            "2026-12-20"
        );
        assert!(action.after.unwrap()["waives_withdrawal_fee_until"].is_null());
    }

    #[tokio::test]
    async fn a_closed_contract_takes_the_number_and_the_waiver_and_echoed_fields() {
        let kit = Kit::new();
        let contract = registered(&kit).await;
        close(&kit, contract.id());
        let closed = stored(&kit, contract.id());
        let usecase = usecase(&kit);

        let renumbered = usecase
            .handle(
                &kit.owner(),
                UpdateServiceContractRequest {
                    number: Some(Some("CT-1".to_string())),
                    waives_withdrawal_fee: Some(true),
                    waives_withdrawal_fee_until: Some(Some(date("2026-12-20"))),
                    ..echo(&closed)
                },
            )
            .await
            .unwrap()
            .data
            .contract;
        assert_eq!(renumbered.number().as_str(), "CT-1");
        assert!(renumbered.waives_withdrawal_fee());

        for (refused, field) in [
            (
                UpdateServiceContractRequest {
                    notes: Some(Some("outra".to_string())),
                    ..patch(&renumbered)
                },
                "notes",
            ),
            (
                UpdateServiceContractRequest {
                    delivery_until: Some(date("2026-12-31")),
                    ..echo(&renumbered)
                },
                "delivery_until",
            ),
            (
                UpdateServiceContractRequest {
                    lines: Some(vec![cleaning_line()]),
                    ..patch(&renumbered)
                },
                "lines",
            ),
        ] {
            assert_eq!(
                code_of(usecase.handle(&kit.owner(), refused).await),
                format!("service_contract_closed:{field}")
            );
        }
    }

    #[tokio::test]
    async fn with_links_the_client_and_product_stay_and_with_a_statement_only_some_fields_change() {
        let kit = Kit::new();
        let contract = registered(&kit).await;
        let linked_ticket = ticket(&kit);
        linked(&kit, &contract, &linked_ticket);
        let usecase = usecase(&kit);

        assert_eq!(
            code_of(
                usecase
                    .handle(
                        &kit.owner(),
                        UpdateServiceContractRequest {
                            partner_id: Some(kit.buyer),
                            ..patch(&contract)
                        }
                    )
                    .await
            ),
            "service_contract_in_use:partner_id"
        );
        assert_eq!(
            code_of(
                usecase
                    .handle(
                        &kit.owner(),
                        UpdateServiceContractRequest {
                            product_id: Some(kit.corn.id),
                            harvest_id: Some(kit.corn_harvest.id),
                            ..patch(&contract)
                        }
                    )
                    .await
            ),
            "service_contract_in_use:product_id"
        );
        confirmed(&kit, &contract, &[linked_ticket.id]).await;
        let billed = stored(&kit, contract.id());
        assert_eq!(
            code_of(
                usecase
                    .handle(
                        &kit.owner(),
                        UpdateServiceContractRequest {
                            lines: Some(vec![cleaning_line()]),
                            ..patch(&billed)
                        }
                    )
                    .await
            ),
            "service_contract_billed:lines"
        );
        let allowed = usecase
            .handle(
                &kit.owner(),
                UpdateServiceContractRequest {
                    notes: Some(Some("ok".to_string())),
                    delivery_until: Some(date("2026-12-31")),
                    estimated_quantity: Some(None),
                    number: Some(Some("CT-2".to_string())),
                    ..patch(&billed)
                },
            )
            .await;
        assert!(allowed.is_ok());
    }

    #[tokio::test]
    async fn the_client_and_number_are_checked() {
        let kit = Kit::new();
        let other = Kit::new();
        let first = registered(&kit).await;
        let contract = registered(&kit).await;
        let usecase = usecase(&kit);

        assert_eq!(
            code_of(
                usecase
                    .handle(
                        &kit.owner(),
                        UpdateServiceContractRequest {
                            partner_id: Some(other.producer),
                            ..patch(&contract)
                        }
                    )
                    .await
            ),
            "not_found:partner"
        );
        assert_eq!(
            code_of(
                usecase
                    .handle(
                        &kit.owner(),
                        UpdateServiceContractRequest {
                            number: Some(Some(first.number().as_str().to_lowercase())),
                            ..patch(&contract)
                        }
                    )
                    .await
            ),
            "service_contract_number_in_use"
        );
        assert_eq!(
            code_of(
                usecase
                    .handle(
                        &kit.owner(),
                        UpdateServiceContractRequest {
                            number: Some(None),
                            ..patch(&contract)
                        }
                    )
                    .await
            ),
            "invalid:number"
        );
        let mut trading = patch(&contract);
        trading.trading_field = Some("premium");
        assert_eq!(
            code_of(usecase.handle(&kit.owner(), trading).await),
            "invalid:premium"
        );
    }

    #[tokio::test]
    async fn needs_service_contract_update_and_the_companys_contract() {
        let kit = Kit::new();
        let other = Kit::new();
        let contract = registered(&kit).await;
        let foreign = registered(&other).await;

        assert_eq!(
            code_of(
                usecase(&kit)
                    .handle(&kit.member(&["contract:update"]), patch(&contract))
                    .await
            ),
            "forbidden:service_contract:update"
        );
        assert_eq!(
            code_of(usecase(&kit).handle(&kit.owner(), patch(&foreign)).await),
            "not_found:service_contract"
        );
    }
}
