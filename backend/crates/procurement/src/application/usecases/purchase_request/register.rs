use chrono::{DateTime, Datelike, NaiveDate, Utc};
use rust_decimal::Decimal;
use shared_kernel::events::ActionPerformed;
use shared_kernel::idempotency::{Attempt, Outcome, RequestKey, once, record_removed};
use shared_kernel::{Actor, DomainError, UseCaseError};
use uuid::Uuid;

use crate::application::usecases::{
    Access, Labels, Ports, Repositories, authorize, check_product, check_replay, check_task,
    labels, personal_fields, request_json,
};
use crate::enterprise::entities::purchase_request::{
    PurchaseRequest, RequestInput, TASK_REQUEST_LIMIT, TASK_REQUESTS_FULL, rule,
};
use crate::enterprise::entities::quote::{Quote, QuoteDetails};
use crate::enterprise::value_objects::calendar::date_of;
use crate::enterprise::value_objects::request_number::RequestNumber;

pub struct FirstQuote {
    pub store_name: Option<String>,
    pub product_unit_price: i64,
    pub service_unit_price: i64,
    pub details: QuoteDetails,
}

pub struct RegisterPurchaseRequestRequest {
    pub task_id: Option<Uuid>,
    pub requested_on: Option<NaiveDate>,
    pub item: Option<String>,
    pub product_id: Option<Uuid>,
    pub quantity: Option<Decimal>,
    pub unit: Option<String>,
    pub requested_by: Option<String>,
    pub notes: Option<String>,
    pub quote: Option<FirstQuote>,
    pub retry: Option<RequestKey>,
}

pub struct RegisterPurchaseRequestResponse {
    pub data: PurchaseRequest,
    pub labels: Labels,
    /// The request an earlier one with the same key saved; this one saved nothing.
    pub replayed: bool,
}

pub struct RegisterPurchaseRequestUseCase {
    repositories: Repositories,
    ports: Ports,
}

fn on_first_quote(error: DomainError) -> DomainError {
    match error {
        DomainError::Invalid { field, message } => DomainError::Invalid {
            field: match field {
                "store_name" => "quote.store_name",
                "product_unit_price" => "quote.product_unit_price",
                "service_unit_price" => "quote.service_unit_price",
                "link" => "quote.link",
                "model" => "quote.model",
                "quantity" => "quote.quantity",
                "freight" => "quote.freight",
                "notes" => "quote.notes",
                other => other,
            },
            message,
        },
        other => other,
    }
}

fn add_first_quote(
    draft: &mut PurchaseRequest,
    quote: FirstQuote,
    registered_by: Option<Uuid>,
    now: DateTime<Utc>,
) -> Result<(), DomainError> {
    let quote = Quote::new(
        quote.store_name.as_deref(),
        quote.product_unit_price,
        quote.service_unit_price,
        now,
    )?
    .with_details(quote.details)?
    .with_registered_by(registered_by);
    draft.add_quote(quote)
}

fn registration(actor: &Actor, request: &PurchaseRequest) -> ActionPerformed {
    ActionPerformed::new(
        actor,
        "procurement.purchase_request.register",
        "purchase_request",
        request.id(),
    )
    .after(request_json(request))
    .personal_fields(personal_fields(&[request]))
}

impl RegisterPurchaseRequestUseCase {
    pub fn new(repositories: Repositories, ports: Ports) -> Self {
        Self {
            repositories,
            ports,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        mut request: RegisterPurchaseRequestRequest,
    ) -> Result<RegisterPurchaseRequestResponse, UseCaseError> {
        let permissions: &[&'static str] = if request.quote.is_some() {
            &["purchase_request:create", "quote:create"]
        } else {
            &["purchase_request:create"]
        };
        let access = authorize(&*self.ports.tasks, actor, permissions, request.task_id).await?;
        if let Some(task_id) = request.task_id {
            check_task(&self.ports, actor, task_id).await?;
        }
        let attempt = request
            .retry
            .take()
            .map(|retry| Attempt::new(actor, retry))
            .transpose()?;

        let outcome = once(
            attempt.as_ref(),
            |attempt| self.repositories.requests.find_attempt(attempt),
            self.save(actor, access, request, attempt.as_ref()),
        )
        .await?;
        let (purchase_request, replayed) = match outcome {
            Outcome::Saved(saved) => (saved, false),
            Outcome::Replayed(id) => {
                let stored = self
                    .repositories
                    .requests
                    .find(actor.company_id(), id)
                    .await?
                    .ok_or_else(record_removed)?;
                if stored.version() > 0 {
                    check_replay(&self.ports, actor, &stored).await?;
                }
                (stored, true)
            }
        };

        let labels = labels(&self.ports, actor, &[&purchase_request]).await?;
        Ok(RegisterPurchaseRequestResponse {
            data: purchase_request,
            labels,
            replayed,
        })
    }

    async fn save(
        &self,
        actor: &Actor,
        access: Access,
        request: RegisterPurchaseRequestRequest,
        attempt: Option<&Attempt>,
    ) -> Result<PurchaseRequest, UseCaseError> {
        let now = Utc::now();
        let today = date_of(now);
        let mut draft = PurchaseRequest::new(
            actor.company_id(),
            RequestNumber::following(0, today.year()),
            RequestInput {
                task_id: request.task_id,
                requested_on: request.requested_on,
                item: request.item,
                product_id: request.product_id,
                quantity: request.quantity,
                unit: request.unit,
                requested_by: request.requested_by,
                notes: request.notes,
            },
            today,
            now,
        )?;
        if let Some(quote) = request.quote {
            add_first_quote(&mut draft, quote, actor.user_id(), now).map_err(on_first_quote)?;
        }
        if let Some(product_id) = draft.product_id() {
            check_product(&self.ports, actor.company_id(), product_id).await?;
        }

        let task_limit = (access == Access::TaskResponsible).then_some(TASK_REQUEST_LIMIT);
        let requests = &self.repositories.requests;
        let audit = |numbered: &PurchaseRequest| registration(actor, numbered);
        let registered = match attempt {
            Some(attempt) => {
                requests
                    .register_attempt(&draft, task_limit, &audit, attempt)
                    .await?
            }
            None => requests.register(&draft, task_limit, &audit).await?,
        };
        registered.ok_or_else(|| rule(TASK_REQUESTS_FULL).into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::fixtures::{Kit, year};
    use crate::application::usecases::today;
    use crate::enterprise::value_objects::request_status::PurchaseRequestStatus;

    fn request() -> RegisterPurchaseRequestRequest {
        RegisterPurchaseRequestRequest {
            task_id: None,
            requested_on: None,
            item: Some("Cimento CP-II 50 kg".to_string()),
            product_id: None,
            quantity: Some(Decimal::from(10)),
            unit: Some("bag".to_string()),
            requested_by: Some("Zé (oficina)".to_string()),
            notes: None,
            quote: None,
            retry: None,
        }
    }

    fn usecase(kit: &Kit) -> RegisterPurchaseRequestUseCase {
        RegisterPurchaseRequestUseCase::new(kit.repositories.clone(), kit.ports.clone())
    }

    #[tokio::test]
    async fn the_twelfth_request_of_the_year_is_number_012_and_waiting() {
        let kit = Kit::new();
        for sequence in 1..=11 {
            kit.seed(&kit.new_request(sequence, "Prego"));
        }

        let registered = usecase(&kit)
            .handle(&kit.member(&["purchase_request:create"]), request())
            .await
            .unwrap()
            .data;

        assert_eq!(registered.number().to_string(), format!("012/{}", year()));
        assert_eq!(registered.status(), PurchaseRequestStatus::Waiting);
        assert_eq!(registered.requested_on(), today());
        assert_eq!(kit.stored(registered.id()), registered);
    }

    #[tokio::test]
    async fn the_numbers_start_at_one_each_year_and_per_company() {
        let kit = Kit::new();
        let other = Kit::new();
        let mut last_year = kit.new_request(40, "Prego");
        last_year.renumber(RequestNumber::new(year() - 1, 40).unwrap());
        kit.seed(&last_year);
        other.seed(&other.new_request(7, "Prego"));
        kit.adopt(&other);

        let registered = usecase(&kit)
            .handle(&kit.owner(), request())
            .await
            .unwrap()
            .data;

        assert_eq!(registered.number().sequence(), 1);
    }

    #[tokio::test]
    async fn the_audit_names_the_number_given_when_saved() {
        let kit = Kit::new();
        kit.seed(&kit.new_request(1, "Prego"));

        let registered = usecase(&kit)
            .handle(&kit.owner(), request())
            .await
            .unwrap()
            .data;

        let number = format!("002/{}", year());
        assert_eq!(registered.number().to_string(), number);
        assert_eq!(
            kit.store.actions()[0].after.as_ref().unwrap()["number"],
            number
        );
    }

    #[tokio::test]
    async fn records_the_registration_with_its_personal_fields() {
        let kit = Kit::new();

        let registered = usecase(&kit)
            .handle(&kit.owner(), request())
            .await
            .unwrap()
            .data;

        let actions = kit.store.actions();
        assert_eq!(actions.len(), 1);
        assert_eq!(actions[0].action, "procurement.purchase_request.register");
        assert_eq!(actions[0].entity_id, registered.id());
        assert!(actions[0].before.is_none());
        assert_eq!(actions[0].personal_fields, ["/item", "/requested_by"]);
        assert!(actions[0].subject_ids.is_empty());
    }

    #[tokio::test]
    async fn rejects_a_request_without_the_item() {
        let kit = Kit::new();

        let result = usecase(&kit)
            .handle(
                &kit.owner(),
                RegisterPurchaseRequestRequest {
                    item: None,
                    ..request()
                },
            )
            .await;

        assert!(matches!(
            result,
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "item",
                ..
            }))
        ));
        assert!(kit.store.state().requests.is_empty());
    }

    #[tokio::test]
    async fn takes_a_stock_product_outside_grain() {
        let kit = Kit::new();

        let registered = usecase(&kit)
            .handle(
                &kit.owner(),
                RegisterPurchaseRequestRequest {
                    item: Some("Óleo 15W40".to_string()),
                    product_id: Some(kit.oil),
                    ..request()
                },
            )
            .await
            .unwrap();

        assert_eq!(registered.data.product_id(), Some(kit.oil));
        assert_eq!(registered.labels.product(kit.oil), Some("Óleo 15W40"));
    }

    #[tokio::test]
    async fn rejects_a_grain_product() {
        let kit = Kit::new();

        let result = usecase(&kit)
            .handle(
                &kit.owner(),
                RegisterPurchaseRequestRequest {
                    product_id: Some(kit.soybean),
                    ..request()
                },
            )
            .await;

        assert!(matches!(
            result,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "product_is_grain",
                ..
            }))
        ));
    }

    #[tokio::test]
    async fn a_product_of_another_company_is_not_found() {
        let kit = Kit::new();
        let other = Kit::new();

        let result = usecase(&kit)
            .handle(
                &kit.owner(),
                RegisterPurchaseRequestRequest {
                    product_id: Some(other.oil),
                    ..request()
                },
            )
            .await;

        assert!(matches!(result, Err(UseCaseError::NotFound("product"))));
    }

    #[tokio::test]
    async fn needs_purchase_request_create() {
        let kit = Kit::new();

        let result = usecase(&kit)
            .handle(&kit.member(&["purchase_request:read"]), request())
            .await;

        assert!(matches!(
            result,
            Err(UseCaseError::Forbidden("purchase_request:create"))
        ));
    }

    #[tokio::test]
    async fn a_conflict_while_saving_answers_conflict_and_writes_nothing() {
        let kit = Kit::new();
        kit.store.seed(|state| state.register_conflicts = 1);

        let result = usecase(&kit).handle(&kit.owner(), request()).await;

        assert!(matches!(
            result,
            Err(UseCaseError::Repository(
                shared_kernel::RepositoryError::Conflict(_)
            ))
        ));
        assert!(kit.store.state().requests.is_empty());
        assert!(kit.store.actions().is_empty());
    }

    #[tokio::test]
    async fn a_past_date_is_kept_and_a_future_one_is_invalid() {
        let kit = Kit::new();
        let past = today() - chrono::Duration::days(3);

        let registered = usecase(&kit)
            .handle(
                &kit.owner(),
                RegisterPurchaseRequestRequest {
                    requested_on: Some(past),
                    ..request()
                },
            )
            .await
            .unwrap()
            .data;
        let future = usecase(&kit)
            .handle(
                &kit.owner(),
                RegisterPurchaseRequestRequest {
                    requested_on: Some(today() + chrono::Duration::days(1)),
                    ..request()
                },
            )
            .await;

        assert_eq!(registered.requested_on(), past);
        assert!(matches!(
            future,
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "requested_on",
                ..
            }))
        ));
        assert_eq!(kit.store.state().requests.len(), 1);
    }

    #[tokio::test]
    async fn a_member_without_quote_read_registers_and_gets_no_prices_back() {
        let kit = Kit::new();

        let response = usecase(&kit)
            .handle(&kit.member(&["purchase_request:create"]), request())
            .await
            .unwrap();

        assert!(!response.labels.shows_prices(&response.data));
    }

    fn first_quote() -> FirstQuote {
        FirstQuote {
            store_name: Some("Loja A".to_string()),
            product_unit_price: 25_000,
            service_unit_price: 0,
            details: QuoteDetails {
                link: Some("https://loja-a.example/modelo-1".to_string()),
                model: Some("Modelo 1".to_string()),
                quantity: Some(Decimal::from(8)),
                freight: Some(8_000),
                notes: Some("Entrega em 5 dias".to_string()),
            },
        }
    }

    #[tokio::test]
    async fn a_first_quote_is_saved_with_the_request_and_audited_once() {
        let kit = Kit::new();

        let registered = usecase(&kit)
            .handle(
                &kit.member(&["purchase_request:create", "quote:create"]),
                RegisterPurchaseRequestRequest {
                    quote: Some(first_quote()),
                    ..request()
                },
            )
            .await
            .unwrap()
            .data;

        assert_eq!(registered.status(), PurchaseRequestStatus::Quoting);
        assert_eq!(registered.lowest_total(), Some(208_000));
        assert_eq!(
            kit.store.action_names(),
            ["procurement.purchase_request.register"]
        );
        let action = &kit.store.actions()[0];
        let quote = &action.after.as_ref().unwrap()["quotes"][0];
        assert_eq!(quote["freight"], 8_000);
        assert_eq!(quote["quantity"], "8");
        for field in ["store_name", "link", "model", "notes"] {
            assert!(
                action
                    .personal_fields
                    .contains(&format!("/quotes/0/{field}")),
                "{field}"
            );
        }
    }

    #[tokio::test]
    async fn a_first_quote_needs_quote_create_too() {
        let kit = Kit::new();

        for (permissions, missing) in [
            (&["purchase_request:create"][..], "quote:create"),
            (&["quote:create"][..], "purchase_request:create"),
        ] {
            let result = usecase(&kit)
                .handle(
                    &kit.member(permissions),
                    RegisterPurchaseRequestRequest {
                        quote: Some(first_quote()),
                        ..request()
                    },
                )
                .await;
            assert!(matches!(result, Err(UseCaseError::Forbidden(found)) if found == missing));
        }
        assert!(kit.store.state().requests.is_empty());
    }

    #[tokio::test]
    async fn a_refused_first_quote_leaves_no_request_and_names_its_field() {
        let kit = Kit::new();
        let details = |change: fn(&mut QuoteDetails)| {
            let mut quote = first_quote();
            change(&mut quote.details);
            quote
        };
        let cases = [
            (
                "quote.store_name",
                FirstQuote {
                    store_name: None,
                    ..first_quote()
                },
            ),
            (
                "quote.product_unit_price",
                FirstQuote {
                    product_unit_price: 0,
                    ..first_quote()
                },
            ),
            (
                "quote.service_unit_price",
                FirstQuote {
                    service_unit_price: -1,
                    ..first_quote()
                },
            ),
            (
                "quote.link",
                details(|details| details.link = Some("loja".to_string())),
            ),
            (
                "quote.model",
                details(|details| details.model = Some("a".repeat(201))),
            ),
            (
                "quote.quantity",
                details(|details| details.quantity = Some(Decimal::ZERO)),
            ),
            (
                "quote.freight",
                details(|details| details.freight = Some(-1)),
            ),
            (
                "quote.notes",
                details(|details| details.notes = Some("a".repeat(10_001))),
            ),
        ];

        for (expected, quote) in cases {
            let result = usecase(&kit)
                .handle(
                    &kit.owner(),
                    RegisterPurchaseRequestRequest {
                        quote: Some(quote),
                        ..request()
                    },
                )
                .await;
            assert!(
                matches!(
                    result,
                    Err(UseCaseError::Domain(DomainError::Invalid { field, .. }))
                        if field == expected
                ),
                "{expected}"
            );
        }
        assert!(kit.store.state().requests.is_empty());
        assert!(kit.store.actions().is_empty());
    }
}
