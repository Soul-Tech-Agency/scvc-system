use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::quote_action;
use crate::application::usecases::{Labels, Ports, Repositories, find_for_change, labels};
use crate::enterprise::entities::purchase_request::PurchaseRequest;
use crate::enterprise::entities::quote::QuoteChanges;

pub struct UpdateQuoteRequest {
    pub request_id: Uuid,
    pub quote_id: Uuid,
    pub version: Option<i64>,
    pub store_name: Option<String>,
    pub product_unit_price: Option<i64>,
    pub service_unit_price: Option<i64>,
}

pub struct UpdateQuoteResponse {
    pub data: PurchaseRequest,
    pub labels: Labels,
}

pub struct UpdateQuoteUseCase {
    repositories: Repositories,
    ports: Ports,
}

impl UpdateQuoteUseCase {
    pub fn new(repositories: Repositories, ports: Ports) -> Self {
        Self {
            repositories,
            ports,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: UpdateQuoteRequest,
    ) -> Result<UpdateQuoteResponse, UseCaseError> {
        actor.require("quote:update")?;

        let mut purchase_request = find_for_change(
            &self.repositories,
            actor,
            request.request_id,
            request.version,
        )
        .await?;
        purchase_request.check_open()?;
        purchase_request
            .quote(request.quote_id)
            .ok_or(UseCaseError::NotFound("quote"))?;
        let before = purchase_request.clone();
        let changed = purchase_request.change_quote(
            request.quote_id,
            &QuoteChanges {
                store_name: request.store_name,
                product_unit_price: request.product_unit_price,
                service_unit_price: request.service_unit_price,
            },
        )?;
        if changed {
            let action = quote_action(
                actor,
                "update",
                request.quote_id,
                &before,
                &purchase_request,
            );
            self.repositories
                .requests
                .save(&purchase_request, &action, &[])
                .await?;
            purchase_request.saved();
        }

        let labels = labels(&self.ports, actor, &[&purchase_request]).await?;
        Ok(UpdateQuoteResponse {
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

    fn usecase(kit: &Kit) -> UpdateQuoteUseCase {
        UpdateQuoteUseCase::new(kit.repositories.clone(), kit.ports.clone())
    }

    fn change(request_id: Uuid, quote_id: Uuid, price: Option<i64>) -> UpdateQuoteRequest {
        UpdateQuoteRequest {
            request_id,
            quote_id,
            version: None,
            store_name: None,
            product_unit_price: price,
            service_unit_price: None,
        }
    }

    #[tokio::test]
    async fn fixes_a_quote_and_moves_the_lowest() {
        let kit = Kit::new();
        let (stored, [a, _, _]) = kit.quoted();

        let updated = usecase(&kit)
            .handle(
                &kit.member(&["quote:update"]),
                change(stored.id(), a, Some(3_000)),
            )
            .await
            .unwrap()
            .data;

        assert_eq!(updated.lowest_total(), Some(35_000));
        assert!(updated.is_lowest(updated.quote(a).unwrap()));
        assert_eq!(kit.store.action_names(), ["procurement.quote.update"]);
    }

    #[tokio::test]
    async fn a_change_to_the_same_values_writes_nothing() {
        let kit = Kit::new();
        let (stored, [a, _, _]) = kit.quoted();

        usecase(&kit)
            .handle(&kit.owner(), change(stored.id(), a, Some(3_800)))
            .await
            .unwrap();

        assert!(kit.store.actions().is_empty());
    }

    #[tokio::test]
    async fn a_quote_not_of_the_request_is_not_found() {
        let kit = Kit::new();
        let (stored, _) = kit.quoted();

        let result = usecase(&kit)
            .handle(&kit.owner(), change(stored.id(), Uuid::now_v7(), Some(1)))
            .await;

        assert!(matches!(result, Err(UseCaseError::NotFound("quote"))));
    }

    #[tokio::test]
    async fn the_quotes_of_a_chosen_or_bought_request_do_not_change() {
        let kit = Kit::new();
        let (awaiting, [a, _, _]) = kit.awaiting(None);
        let other = Kit::new();
        let (bought, [a2, _, _]) = other.bought();

        let chosen = usecase(&kit)
            .handle(&kit.owner(), change(awaiting.id(), a, Some(1)))
            .await;
        let after_buy = usecase(&other)
            .handle(&other.owner(), change(bought.id(), a2, Some(1)))
            .await;

        assert!(matches!(
            chosen,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "purchase_request_choice_made",
                ..
            }))
        ));
        assert!(matches!(
            after_buy,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "purchase_request_bought",
                ..
            }))
        ));
    }

    #[tokio::test]
    async fn needs_quote_update() {
        let kit = Kit::new();
        let (stored, [a, _, _]) = kit.quoted();

        let result = usecase(&kit)
            .handle(
                &kit.member(&["quote:create"]),
                change(stored.id(), a, Some(1)),
            )
            .await;

        assert!(matches!(
            result,
            Err(UseCaseError::Forbidden("quote:update"))
        ));
    }
}
