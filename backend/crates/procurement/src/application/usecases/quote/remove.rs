use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::quote_action;
use crate::application::usecases::{Labels, Ports, Repositories, find_for_change, labels};
use crate::enterprise::entities::purchase_request::PurchaseRequest;

pub struct RemoveQuoteRequest {
    pub request_id: Uuid,
    pub quote_id: Uuid,
    pub version: Option<i64>,
}

pub struct RemoveQuoteResponse {
    pub data: PurchaseRequest,
    pub labels: Labels,
}

pub struct RemoveQuoteUseCase {
    repositories: Repositories,
    ports: Ports,
}

impl RemoveQuoteUseCase {
    pub fn new(repositories: Repositories, ports: Ports) -> Self {
        Self {
            repositories,
            ports,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RemoveQuoteRequest,
    ) -> Result<RemoveQuoteResponse, UseCaseError> {
        actor.require("quote:delete")?;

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
        purchase_request.remove_quote(request.quote_id)?;
        let action = quote_action(
            actor,
            "remove",
            request.quote_id,
            &before,
            &purchase_request,
        );
        self.repositories
            .requests
            .save(&purchase_request, &action, &[])
            .await?;
        purchase_request.saved();

        let labels = labels(&self.ports, actor, &[&purchase_request]).await?;
        Ok(RemoveQuoteResponse {
            data: purchase_request,
            labels,
        })
    }
}

#[cfg(test)]
mod tests {
    use chrono::Utc;
    use shared_kernel::DomainError;

    use super::*;
    use crate::application::usecases::fixtures::Kit;
    use crate::enterprise::entities::quote::Quote;
    use crate::enterprise::value_objects::request_status::PurchaseRequestStatus;

    fn usecase(kit: &Kit) -> RemoveQuoteUseCase {
        RemoveQuoteUseCase::new(kit.repositories.clone(), kit.ports.clone())
    }

    fn remove(request_id: Uuid, quote_id: Uuid) -> RemoveQuoteRequest {
        RemoveQuoteRequest {
            request_id,
            quote_id,
            version: None,
        }
    }

    #[tokio::test]
    async fn removing_the_only_quote_brings_the_request_back_to_waiting() {
        let kit = Kit::new();
        let mut stored = kit.new_request(12, "Cimento");
        let only = Quote::new(Some("Loja A"), 3_800, 0, Utc::now()).unwrap();
        let quote_id = only.id();
        stored.add_quote(only).unwrap();
        kit.seed(&stored);

        let removed = usecase(&kit)
            .handle(
                &kit.member(&["quote:delete"]),
                remove(stored.id(), quote_id),
            )
            .await
            .unwrap()
            .data;

        assert_eq!(removed.status(), PurchaseRequestStatus::Waiting);
        assert!(removed.quotes().is_empty());
        let action = &kit.store.actions()[0];
        assert_eq!(action.action, "procurement.quote.remove");
        assert_eq!(
            action.before.as_ref().unwrap()["quotes"][0]["store_name"],
            "Loja A"
        );
        assert!(
            action
                .personal_fields
                .contains(&"/quotes/0/store_name".to_string())
        );
    }

    #[tokio::test]
    async fn a_bought_request_keeps_its_quotes() {
        let kit = Kit::new();
        let (stored, [a, _, _]) = kit.bought();

        let result = usecase(&kit)
            .handle(&kit.owner(), remove(stored.id(), a))
            .await;

        assert!(matches!(
            result,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "purchase_request_bought",
                ..
            }))
        ));
    }

    #[tokio::test]
    async fn a_quote_not_of_the_request_is_not_found() {
        let kit = Kit::new();
        let (stored, _) = kit.quoted();

        let result = usecase(&kit)
            .handle(&kit.owner(), remove(stored.id(), Uuid::now_v7()))
            .await;

        assert!(matches!(result, Err(UseCaseError::NotFound("quote"))));
    }

    #[tokio::test]
    async fn needs_quote_delete() {
        let kit = Kit::new();
        let (stored, [a, _, _]) = kit.quoted();

        let result = usecase(&kit)
            .handle(&kit.member(&["quote:update"]), remove(stored.id(), a))
            .await;

        assert!(matches!(
            result,
            Err(UseCaseError::Forbidden("quote:delete"))
        ));
    }
}
