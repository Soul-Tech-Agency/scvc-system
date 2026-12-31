use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::change_action;
use crate::application::usecases::{Labels, Ports, Repositories, find_for_change, labels};
use crate::enterprise::entities::purchase_request::PurchaseRequest;

pub struct UndoChoiceRequest {
    pub id: Uuid,
    pub version: Option<i64>,
}

pub struct UndoChoiceResponse {
    pub data: PurchaseRequest,
    pub labels: Labels,
}

pub struct UndoChoiceUseCase {
    repositories: Repositories,
    ports: Ports,
}

impl UndoChoiceUseCase {
    pub fn new(repositories: Repositories, ports: Ports) -> Self {
        Self {
            repositories,
            ports,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: UndoChoiceRequest,
    ) -> Result<UndoChoiceResponse, UseCaseError> {
        actor.require("quote:update")?;

        let mut purchase_request =
            find_for_change(&self.repositories, actor, request.id, request.version).await?;
        let before = purchase_request.clone();
        purchase_request.undo_choice()?;
        let action = change_action(actor, "undo_choice", &before, &purchase_request);
        self.repositories
            .requests
            .save(&purchase_request, &action, &[])
            .await?;
        purchase_request.saved();

        let labels = labels(&self.ports, actor, &[&purchase_request]).await?;
        Ok(UndoChoiceResponse {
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
    use crate::enterprise::entities::purchase_request::Selection;
    use crate::enterprise::value_objects::request_status::PurchaseRequestStatus;

    fn usecase(kit: &Kit) -> UndoChoiceUseCase {
        UndoChoiceUseCase::new(kit.repositories.clone(), kit.ports.clone())
    }

    fn undo(id: Uuid) -> UndoChoiceRequest {
        UndoChoiceRequest { id, version: None }
    }

    #[tokio::test]
    async fn brings_a_quoted_request_back_to_quoting() {
        let kit = Kit::new();
        let (stored, _) = kit.awaiting(None);

        let undone = usecase(&kit)
            .handle(&kit.member(&["quote:update"]), undo(stored.id()))
            .await
            .unwrap()
            .data;

        assert_eq!(undone.status(), PurchaseRequestStatus::Quoting);
        assert!(undone.choice().is_none());
        assert_eq!(
            kit.store.action_names(),
            ["procurement.purchase_request.undo_choice"]
        );
    }

    #[tokio::test]
    async fn brings_a_request_without_quotes_back_to_waiting() {
        let kit = Kit::new();
        let mut stored = kit.new_request(1, "Areia");
        stored
            .choose(
                &Selection {
                    store_name: Some("Agropecuária São José".to_string()),
                    amount: Some(38_000),
                    ..Selection::default()
                },
                true,
                None,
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
    }

    #[tokio::test]
    async fn a_request_without_a_choice_is_refused() {
        let kit = Kit::new();
        let (stored, _) = kit.quoted();

        let result = usecase(&kit).handle(&kit.owner(), undo(stored.id())).await;

        assert!(matches!(
            result,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "purchase_request_no_choice",
                ..
            }))
        ));
    }

    #[tokio::test]
    async fn needs_quote_update() {
        let kit = Kit::new();
        let (stored, _) = kit.awaiting(None);

        let result = usecase(&kit)
            .handle(&kit.member(&["quote:read"]), undo(stored.id()))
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
        let (foreign, _) = other.awaiting(None);
        kit.adopt(&other);

        let result = usecase(&kit).handle(&kit.owner(), undo(foreign.id())).await;

        assert!(matches!(
            result,
            Err(UseCaseError::NotFound("purchase_request"))
        ));
        assert_eq!(
            kit.stored(foreign.id()).status(),
            PurchaseRequestStatus::AwaitingApproval
        );
        assert!(kit.store.actions().is_empty());
    }

    #[tokio::test]
    async fn a_stale_version_is_a_conflict() {
        let kit = Kit::new();
        let (stored, _) = kit.awaiting(None);

        let result = usecase(&kit)
            .handle(
                &kit.owner(),
                UndoChoiceRequest {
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
    async fn an_approved_request_loses_its_choice_and_its_approval() {
        let kit = Kit::new();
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
        kit.seed(&stored);

        let undone = usecase(&kit)
            .handle(&kit.owner(), undo(stored.id()))
            .await
            .unwrap()
            .data;

        assert_eq!(undone.status(), PurchaseRequestStatus::Quoting);
        assert!(undone.choice().is_none());
        assert!(undone.approval().is_none());
        let action = &kit.store.actions()[0];
        assert_eq!(action.before.as_ref().unwrap()["status"], "approved");
        assert_eq!(action.after.as_ref().unwrap()["status"], "quoting");
        assert!(action.subject_ids.is_empty());
        assert!(kit.store.events().is_empty());
    }

    #[tokio::test]
    async fn a_bought_request_keeps_its_choice() {
        let kit = Kit::new();
        let (stored, _) = kit.bought();

        let result = usecase(&kit).handle(&kit.owner(), undo(stored.id())).await;

        assert!(matches!(
            result,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "purchase_request_bought",
                ..
            }))
        ));
        assert!(kit.stored(stored.id()).choice().is_some());
    }
}
