use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::change_action;
use crate::application::usecases::{Labels, Ports, Repositories, find_for_change, labels};
use crate::enterprise::entities::purchase_request::PurchaseRequest;

pub struct UndoBuyRequest {
    pub id: Uuid,
    pub version: Option<i64>,
}

pub struct UndoBuyResponse {
    pub data: PurchaseRequest,
    pub labels: Labels,
}

pub struct UndoBuyUseCase {
    repositories: Repositories,
    ports: Ports,
}

impl UndoBuyUseCase {
    pub fn new(repositories: Repositories, ports: Ports) -> Self {
        Self {
            repositories,
            ports,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: UndoBuyRequest,
    ) -> Result<UndoBuyResponse, UseCaseError> {
        actor.require("quote:update")?;

        let mut purchase_request =
            find_for_change(&self.repositories, actor, request.id, request.version).await?;
        let before = purchase_request.clone();
        purchase_request.undo_buy()?;
        let action = change_action(actor, "undo_buy", &before, &purchase_request);
        self.repositories
            .requests
            .save(&purchase_request, &action, &[])
            .await?;
        purchase_request.saved();

        let labels = labels(&self.ports, actor, &[&purchase_request]).await?;
        Ok(UndoBuyResponse {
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
    use crate::enterprise::value_objects::expense_link::{ExpenseLink, ExpenseOrigin};
    use crate::enterprise::value_objects::request_status::PurchaseRequestStatus;

    fn usecase(kit: &Kit) -> UndoBuyUseCase {
        UndoBuyUseCase::new(kit.repositories.clone(), kit.ports.clone())
    }

    fn undo(id: Uuid) -> UndoBuyRequest {
        UndoBuyRequest { id, version: None }
    }

    #[tokio::test]
    async fn a_purchase_without_approval_goes_back_to_quoting() {
        let kit = Kit::new();
        let (stored, _) = kit.bought();

        let undone = usecase(&kit)
            .handle(&kit.member(&["quote:update"]), undo(stored.id()))
            .await
            .unwrap()
            .data;

        assert_eq!(undone.status(), PurchaseRequestStatus::Quoting);
        assert!(undone.choice().is_none() && undone.bought().is_none());
        assert_eq!(
            kit.store.action_names(),
            ["procurement.purchase_request.undo_buy"]
        );
    }

    #[tokio::test]
    async fn a_request_with_its_expense_recorded_is_refused() {
        let kit = Kit::new();
        let (mut stored, _) = kit.quoted_request();
        let quote_id = stored.quotes()[1].id();
        stored
            .buy(
                &crate::enterprise::entities::purchase_request::Purchase {
                    selection: crate::application::usecases::fixtures::pick(quote_id, None),
                    bought_on: None,
                    bought_by: Some("Marquinho".to_string()),
                },
                false,
                None,
                crate::application::usecases::today(),
                Utc::now(),
            )
            .unwrap();
        stored.record_expense(ExpenseLink::new(
            ExpenseOrigin::Title,
            Uuid::now_v7(),
            41_000,
            true,
            Utc::now(),
        ));
        kit.seed(&stored);

        let result = usecase(&kit).handle(&kit.owner(), undo(stored.id())).await;

        assert!(matches!(
            result,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "purchase_request_has_expense",
                ..
            }))
        ));
    }

    #[tokio::test]
    async fn a_request_not_bought_is_refused() {
        let kit = Kit::new();
        let stored = kit.waiting();

        let result = usecase(&kit).handle(&kit.owner(), undo(stored.id())).await;

        assert!(matches!(
            result,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "purchase_request_not_bought",
                ..
            }))
        ));
    }

    #[tokio::test]
    async fn needs_quote_update() {
        let kit = Kit::new();
        let (stored, _) = kit.bought();

        let result = usecase(&kit)
            .handle(&kit.member(&["quote:delete"]), undo(stored.id()))
            .await;

        assert!(matches!(
            result,
            Err(UseCaseError::Forbidden("quote:update"))
        ));
    }
}
