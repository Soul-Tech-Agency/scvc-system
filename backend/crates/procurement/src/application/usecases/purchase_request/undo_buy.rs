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

    #[tokio::test]
    async fn a_request_of_another_company_is_not_found() {
        let kit = Kit::new();
        let other = Kit::new();
        let (foreign, _) = other.bought();
        kit.adopt(&other);

        let result = usecase(&kit).handle(&kit.owner(), undo(foreign.id())).await;

        assert!(matches!(
            result,
            Err(UseCaseError::NotFound("purchase_request"))
        ));
        assert_eq!(
            kit.stored(foreign.id()).status(),
            PurchaseRequestStatus::Bought
        );
        assert!(kit.store.actions().is_empty());
    }

    #[tokio::test]
    async fn a_stale_version_is_a_conflict() {
        let kit = Kit::new();
        let (stored, _) = kit.bought();

        let result = usecase(&kit)
            .handle(
                &kit.owner(),
                UndoBuyRequest {
                    version: Some(stored.version() + 1),
                    ..undo(stored.id())
                },
            )
            .await;

        assert!(matches!(
            result,
            Err(UseCaseError::Repository(
                shared_kernel::RepositoryError::Conflict(_)
            ))
        ));
        assert!(kit.store.actions().is_empty());
    }

    #[tokio::test]
    async fn an_approved_purchase_goes_back_to_approved_and_is_audited() {
        let kit = Kit::new();
        kit.require_approval();
        let (mut stored, [_, _, c]) = kit.quoted_request();
        stored
            .choose(
                &crate::application::usecases::fixtures::pick(c, Some("Entrega")),
                true,
                None,
                Utc::now(),
            )
            .unwrap();
        stored.approve(None, kit.owner_id, Utc::now()).unwrap();
        stored
            .buy(
                &crate::enterprise::entities::purchase_request::Purchase {
                    selection: Default::default(),
                    bought_on: None,
                    bought_by: Some("Marquinho".to_string()),
                },
                true,
                None,
                crate::application::usecases::today(),
                Utc::now(),
            )
            .unwrap();
        kit.seed(&stored);

        let undone = usecase(&kit)
            .handle(&kit.owner(), undo(stored.id()))
            .await
            .unwrap()
            .data;

        assert_eq!(undone.status(), PurchaseRequestStatus::Approved);
        assert!(undone.bought().is_none());
        assert!(undone.choice().is_some() && undone.approval().is_some());
        let action = &kit.store.actions()[0];
        assert_eq!(action.before.as_ref().unwrap()["status"], "bought");
        assert_eq!(action.after.as_ref().unwrap()["status"], "approved");
        assert!(action.after.as_ref().unwrap()["bought"].is_null());
        assert!(action.subject_ids.is_empty());
    }

    #[tokio::test]
    async fn a_request_without_quotes_goes_back_to_waiting() {
        let kit = Kit::new();
        let mut stored = kit.new_request(13, "Areia");
        stored
            .buy(
                &crate::enterprise::entities::purchase_request::Purchase {
                    selection: crate::enterprise::entities::purchase_request::Selection {
                        store_name: Some("Agropecuária São José".to_string()),
                        amount: Some(38_000),
                        ..Default::default()
                    },
                    bought_on: None,
                    bought_by: Some("Marquinho".to_string()),
                },
                false,
                None,
                crate::application::usecases::today(),
                Utc::now(),
            )
            .unwrap();
        kit.seed(&stored);

        let undone = usecase(&kit)
            .handle(&kit.owner(), undo(stored.id()))
            .await
            .unwrap()
            .data;

        assert_eq!(undone.status(), PurchaseRequestStatus::Waiting);
        assert!(undone.choice().is_none() && undone.bought().is_none());
    }
}
