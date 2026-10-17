use chrono::Utc;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::quote_action;
use crate::application::usecases::{Labels, Ports, Repositories, find_for_change, labels};
use crate::enterprise::entities::purchase_request::PurchaseRequest;
use crate::enterprise::entities::quote::Quote;

pub struct RegisterQuoteRequest {
    pub request_id: Uuid,
    pub version: Option<i64>,
    pub store_name: Option<String>,
    pub product_unit_price: i64,
    pub service_unit_price: i64,
}

pub struct RegisterQuoteResponse {
    pub data: PurchaseRequest,
    pub labels: Labels,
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
        request: RegisterQuoteRequest,
    ) -> Result<RegisterQuoteResponse, UseCaseError> {
        actor.require("quote:create")?;

        let mut purchase_request = find_for_change(
            &self.repositories,
            actor,
            request.request_id,
            request.version,
        )
        .await?;
        purchase_request.check_open()?;
        let quote = Quote::new(
            request.store_name.as_deref(),
            request.product_unit_price,
            request.service_unit_price,
            Utc::now(),
        )?;
        let quote_id = quote.id();
        let before = purchase_request.clone();
        purchase_request.add_quote(quote)?;
        let action = quote_action(actor, "register", quote_id, &before, &purchase_request);
        self.repositories
            .requests
            .save(&purchase_request, &action, &[])
            .await?;
        purchase_request.saved();

        let labels = labels(&self.ports, actor, &[&purchase_request]).await?;
        Ok(RegisterQuoteResponse {
            data: purchase_request,
            labels,
        })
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
        assert_eq!(quoted.total_of(&quoted.quotes()[0]), 43_000);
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
}
