use chrono::Utc;
use shared_kernel::idempotency::{Attempt, Outcome, RequestKey, once, record_removed};
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::quote_action;
use crate::application::usecases::{
    Access, Labels, Ports, Repositories, check_replay, check_version, find_allowed, find_request,
    labels,
};
use crate::enterprise::entities::purchase_request::PurchaseRequest;
use crate::enterprise::entities::quote::{Quote, QuoteDetails};

pub struct RegisterQuoteRequest {
    pub request_id: Uuid,
    pub version: Option<i64>,
    pub store_name: Option<String>,
    pub product_unit_price: i64,
    pub service_unit_price: i64,
    pub details: QuoteDetails,
    pub retry: Option<RequestKey>,
}

pub struct RegisterQuoteResponse {
    pub data: PurchaseRequest,
    pub labels: Labels,
    /// The quote an earlier request with the same key saved; this one saved nothing.
    pub replayed: bool,
}

pub struct RegisterQuoteUseCase {
    repositories: Repositories,
    ports: Ports,
}

impl RegisterQuoteUseCase {
    pub fn new(repositories: Repositories, ports: Ports) -> Self {
        Self {
            repositories,
            ports,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        mut request: RegisterQuoteRequest,
    ) -> Result<RegisterQuoteResponse, UseCaseError> {
        let request_id = request.request_id;
        let (found, access) = find_allowed(
            &self.repositories,
            &self.ports,
            actor,
            "quote:create",
            request_id,
        )
        .await?;
        let attempt = request
            .retry
            .take()
            .map(|retry| Attempt::new(actor, retry))
            .transpose()?;

        let outcome = once(
            attempt.as_ref(),
            |attempt| self.repositories.requests.find_attempt(attempt),
            self.save(actor, found, access, request, attempt.as_ref()),
        )
        .await?;
        let (purchase_request, replayed) = match outcome {
            Outcome::Saved(saved) => (saved, false),
            Outcome::Replayed(quote_id) => {
                let stored = find_request(&self.repositories, actor, request_id).await?;
                check_replay(&self.ports, actor, &stored).await?;
                if stored.quote(quote_id).is_none() {
                    return Err(record_removed());
                }
                (stored, true)
            }
        };

        let labels = labels(&self.ports, actor, &[&purchase_request]).await?;
        Ok(RegisterQuoteResponse {
            data: purchase_request,
            labels,
            replayed,
        })
    }

    async fn save(
        &self,
        actor: &Actor,
        mut purchase_request: PurchaseRequest,
        access: Access,
        request: RegisterQuoteRequest,
        attempt: Option<&Attempt>,
    ) -> Result<PurchaseRequest, UseCaseError> {
        check_version(&purchase_request, request.version)?;
        purchase_request.check_open()?;
        if access == Access::TaskResponsible {
            purchase_request.check_room_for_quote()?;
        }
        let quote = Quote::new(
            request.store_name.as_deref(),
            request.product_unit_price,
            request.service_unit_price,
            Utc::now(),
        )?
        .with_details(request.details)?
        .with_registered_by(actor.user_id());
        let quote_id = quote.id();
        let before = purchase_request.clone();
        purchase_request.add_quote(quote)?;
        let action = quote_action(actor, "register", quote_id, &before, &purchase_request);
        let requests = &self.repositories.requests;
        match attempt {
            Some(attempt) => {
                requests
                    .save_attempt(&purchase_request, &action, attempt, quote_id)
                    .await?
            }
            None => requests.save(&purchase_request, &action, &[]).await?,
        }
        purchase_request.saved();
        Ok(purchase_request)
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::DomainError;

    use super::*;
    use crate::application::usecases::fixtures::Kit;
    use crate::enterprise::value_objects::request_status::PurchaseRequestStatus;

    fn usecase(kit: &Kit) -> RegisterQuoteUseCase {
        RegisterQuoteUseCase::new(kit.repositories.clone(), kit.ports.clone())
    }

    fn quote(request_id: Uuid, store: &str, product: i64, service: i64) -> RegisterQuoteRequest {
        RegisterQuoteRequest {
            request_id,
            version: None,
            store_name: Some(store.to_string()),
            product_unit_price: product,
            service_unit_price: service,
            details: QuoteDetails::default(),
            retry: None,
        }
    }

    #[tokio::test]
    async fn the_first_quote_moves_the_request_to_quoting() {
        let kit = Kit::new();
        let stored = kit.waiting();

        let quoted = usecase(&kit)
            .handle(
                &kit.member(&["quote:create"]),
                quote(stored.id(), "Casa do Construtor", 3_800, 500),
            )
            .await
            .unwrap()
            .data;

        assert_eq!(quoted.status(), PurchaseRequestStatus::Quoting);
        assert_eq!(quoted.total_of(&quoted.quotes()[0]), Some(43_000));
        let action = &kit.store.actions()[0];
        assert_eq!(action.action, "procurement.quote.register");
        assert_eq!(action.entity, "quote");
        assert_eq!(action.entity_id, quoted.quotes()[0].id());
        assert!(
            action
                .personal_fields
                .contains(&"/quotes/0/store_name".to_string())
        );
    }

    #[tokio::test]
    async fn there_is_no_limit_of_stores() {
        let kit = Kit::new();
        let stored = kit.waiting();

        for store in 1..=10 {
            usecase(&kit)
                .handle(
                    &kit.owner(),
                    quote(stored.id(), &format!("Loja {store}"), 1_000, 0),
                )
                .await
                .unwrap();
        }

        assert_eq!(kit.stored(stored.id()).quotes().len(), 10);
    }

    #[tokio::test]
    async fn an_invalid_quote_is_refused() {
        let kit = Kit::new();
        let stored = kit.waiting();

        let result = usecase(&kit)
            .handle(&kit.owner(), quote(stored.id(), "Loja A", 0, 0))
            .await;

        assert!(matches!(
            result,
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "product_unit_price",
                ..
            }))
        ));
    }

    #[tokio::test]
    async fn a_chosen_request_takes_no_quote() {
        let kit = Kit::new();
        let (stored, _) = kit.awaiting(None);

        let result = usecase(&kit)
            .handle(&kit.owner(), quote(stored.id(), "Loja D", 1_000, 0))
            .await;

        assert!(matches!(
            result,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "purchase_request_choice_made",
                ..
            }))
        ));
    }

    #[tokio::test]
    async fn needs_quote_create() {
        let kit = Kit::new();
        let stored = kit.waiting();

        let result = usecase(&kit)
            .handle(
                &kit.member(&["purchase_request:create", "purchase_request:read"]),
                quote(stored.id(), "Loja A", 1_000, 0),
            )
            .await;

        assert!(matches!(
            result,
            Err(UseCaseError::Forbidden("quote:create"))
        ));
    }

    #[tokio::test]
    async fn a_request_of_another_company_is_not_found() {
        let kit = Kit::new();
        let other = Kit::new();
        let foreign = other.waiting();
        kit.adopt(&other);

        let result = usecase(&kit)
            .handle(&kit.owner(), quote(foreign.id(), "Loja A", 1_000, 0))
            .await;

        assert!(matches!(
            result,
            Err(UseCaseError::NotFound("purchase_request"))
        ));
        assert!(kit.stored(foreign.id()).quotes().is_empty());
        assert!(kit.store.actions().is_empty());
    }

    #[tokio::test]
    async fn a_stale_version_is_a_conflict() {
        let kit = Kit::new();
        let stored = kit.waiting();

        let result = usecase(&kit)
            .handle(
                &kit.owner(),
                RegisterQuoteRequest {
                    version: Some(stored.version() + 1),
                    ..quote(stored.id(), "Loja A", 1_000, 0)
                },
            )
            .await;

        assert!(matches!(
            result,
            Err(UseCaseError::Repository(
                shared_kernel::RepositoryError::Conflict(_)
            ))
        ));
        assert!(kit.stored(stored.id()).quotes().is_empty());
    }

    #[tokio::test]
    async fn the_store_the_prices_and_the_negative_price_are_validated_on_their_field() {
        let kit = Kit::new();
        let stored = kit.waiting();
        let cases = [
            (quote(stored.id(), " ", 1_000, 0), "store_name"),
            (quote(stored.id(), "Loja A", -1, 0), "product_unit_price"),
            (
                quote(stored.id(), "Loja A", 1_000, -1),
                "service_unit_price",
            ),
            (quote(stored.id(), "Loja A", 0, 0), "product_unit_price"),
        ];

        for (request, field) in cases {
            let result = usecase(&kit).handle(&kit.owner(), request).await;

            assert!(
                matches!(
                    result,
                    Err(UseCaseError::Domain(DomainError::Invalid { field: found, .. })) if found == field
                ),
                "{field}"
            );
        }
        assert!(kit.stored(stored.id()).quotes().is_empty());
        assert!(kit.store.actions().is_empty());
    }

    #[tokio::test]
    async fn a_labor_only_quote_is_accepted() {
        let kit = Kit::new();
        let stored = kit.waiting();

        let quoted = usecase(&kit)
            .handle(&kit.owner(), quote(stored.id(), "Oficina do Zé", 0, 15_000))
            .await
            .unwrap()
            .data;

        assert_eq!(quoted.total_of(&quoted.quotes()[0]), Some(150_000));
    }

    #[tokio::test]
    async fn a_rejected_request_takes_a_quote_and_stays_rejected() {
        let kit = Kit::new();
        let (mut stored, [_, _, c]) = kit.quoted_request();
        stored
            .choose(
                &crate::application::usecases::fixtures::pick(c, Some("Entrega")),
                true,
                None,
                chrono::Utc::now(),
            )
            .unwrap();
        stored
            .reject(None, kit.owner_id, chrono::Utc::now())
            .unwrap();
        kit.seed(&stored);

        let quoted = usecase(&kit)
            .handle(&kit.owner(), quote(stored.id(), "Loja D", 3_000, 0))
            .await
            .unwrap()
            .data;

        assert_eq!(quoted.status(), PurchaseRequestStatus::Rejected);
        assert_eq!(quoted.quotes().len(), 4);
    }

    #[tokio::test]
    async fn a_bought_and_a_canceled_request_take_no_quote() {
        let kit = Kit::new();
        let (bought, _) = kit.bought();
        let mut canceled = kit.new_request(30, "Areia");
        canceled
            .cancel(Some("Não precisa mais"), chrono::Utc::now())
            .unwrap();
        kit.seed(&canceled);

        let on_bought = usecase(&kit)
            .handle(&kit.owner(), quote(bought.id(), "Loja D", 1_000, 0))
            .await;
        let on_canceled = usecase(&kit)
            .handle(&kit.owner(), quote(canceled.id(), "Loja D", 1_000, 0))
            .await;

        assert!(matches!(
            on_bought,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "purchase_request_bought",
                ..
            }))
        ));
        assert!(matches!(
            on_canceled,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "purchase_request_canceled",
                ..
            }))
        ));
    }

    #[tokio::test]
    async fn the_quote_is_audited_with_the_request_before_and_after_and_publishes_no_event() {
        let kit = Kit::new();
        let stored = kit.waiting();

        usecase(&kit)
            .handle(
                &kit.owner(),
                quote(stored.id(), "Casa do Construtor", 3_800, 500),
            )
            .await
            .unwrap();

        let action = &kit.store.actions()[0];
        assert_eq!(action.before.as_ref().unwrap()["status"], "waiting");
        assert_eq!(action.after.as_ref().unwrap()["status"], "quoting");
        assert_eq!(
            action.after.as_ref().unwrap()["quotes"][0]["store_name"],
            "Casa do Construtor"
        );
        assert!(action.subject_ids.is_empty());
        assert!(kit.store.events().is_empty());
    }

    fn invalid(result: Result<RegisterQuoteResponse, UseCaseError>) -> (&'static str, String) {
        match result {
            Err(UseCaseError::Domain(DomainError::Invalid { field, message })) => (field, message),
            Err(other) => panic!("unexpected {other:?}"),
            Ok(_) => panic!("unexpected success"),
        }
    }

    #[tokio::test]
    async fn a_total_that_does_not_fit_in_cents_is_refused_on_the_price() {
        let kit = Kit::new();
        let mut stored = kit.new_request(1, "Areia");
        stored
            .update(
                crate::enterprise::entities::purchase_request::RequestChanges {
                    quantity: Some(rust_decimal::Decimal::from(1_000_000_000)),
                    ..Default::default()
                },
                crate::application::usecases::today(),
            )
            .unwrap();
        kit.seed(&stored);

        let result = usecase(&kit)
            .handle(&kit.owner(), quote(stored.id(), "Loja A", 9_999_999_999, 0))
            .await;

        assert_eq!(
            invalid(result),
            (
                "product_unit_price",
                "O total desta cotação passa do limite. Confira a quantidade e os preços."
                    .to_string()
            )
        );
        assert!(kit.store.actions().is_empty());
        assert!(kit.stored(stored.id()).quotes().is_empty());
    }

    #[tokio::test]
    async fn a_price_of_one_hundred_million_reais_or_more_is_refused() {
        let kit = Kit::new();
        let stored = kit.waiting();

        let result = usecase(&kit)
            .handle(
                &kit.owner(),
                quote(stored.id(), "Loja A", 1, 10_000_000_000),
            )
            .await;

        assert_eq!(
            invalid(result),
            (
                "service_unit_price",
                "O preço deve ser menor que R$ 100.000.000,00.".to_string()
            )
        );
    }

    #[tokio::test]
    async fn a_total_that_rounds_to_zero_cents_is_refused() {
        let kit = Kit::new();
        let mut stored = kit.new_request(1, "Parafuso");
        stored
            .update(
                crate::enterprise::entities::purchase_request::RequestChanges {
                    quantity: Some(rust_decimal::Decimal::new(1, 3)),
                    ..Default::default()
                },
                crate::application::usecases::today(),
            )
            .unwrap();
        kit.seed(&stored);

        let result = usecase(&kit)
            .handle(&kit.owner(), quote(stored.id(), "Loja A", 1, 0))
            .await;

        assert_eq!(
            invalid(result),
            (
                "product_unit_price",
                "O total desta cotação fica em R$ 0,00. Confira a quantidade e os preços."
                    .to_string()
            )
        );
    }
}
