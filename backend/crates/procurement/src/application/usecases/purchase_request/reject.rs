use chrono::Utc;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::change_action;
use crate::application::usecases::{Labels, Ports, Repositories, find_for_change, labels};
use crate::enterprise::entities::purchase_request::PurchaseRequest;

pub struct RejectPurchaseRequestRequest {
    pub id: Uuid,
    pub version: Option<i64>,
    pub note: Option<String>,
}

pub struct RejectPurchaseRequestResponse {
    pub data: PurchaseRequest,
    pub labels: Labels,
}

pub struct RejectPurchaseRequestUseCase {
    repositories: Repositories,
    ports: Ports,
}

impl RejectPurchaseRequestUseCase {
    pub fn new(repositories: Repositories, ports: Ports) -> Self {
        Self {
            repositories,
            ports,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RejectPurchaseRequestRequest,
    ) -> Result<RejectPurchaseRequestResponse, UseCaseError> {
        actor.require("purchase_approval:create")?;
        let decided_by = actor.caller().require_user()?;

        let mut purchase_request =
            find_for_change(&self.repositories, actor, request.id, request.version).await?;
        let before = purchase_request.clone();
        purchase_request.reject(request.note.as_deref(), decided_by, Utc::now())?;
        let action = change_action(actor, "reject", &before, &purchase_request);
        self.repositories
            .requests
            .save(&purchase_request, &action)
            .await?;
        purchase_request.saved();

        let labels = labels(&self.ports, actor, &[&purchase_request]).await?;
        Ok(RejectPurchaseRequestResponse {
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

    fn usecase(kit: &Kit) -> RejectPurchaseRequestUseCase {
        RejectPurchaseRequestUseCase::new(kit.repositories.clone(), kit.ports.clone())
    }

    fn reject(id: Uuid, note: Option<&str>) -> RejectPurchaseRequestRequest {
        RejectPurchaseRequestRequest {
            id,
            version: None,
            note: note.map(str::to_string),
        }
    }

    #[tokio::test]
    async fn rejecting_clears_the_choice_and_keeps_the_decision() {
        let kit = Kit::new();
        let (stored, _) = kit.awaiting(Some(Uuid::now_v7()));

        let response = usecase(&kit)
            .handle(&kit.owner(), reject(stored.id(), Some("Compre na Loja B")))
            .await
            .unwrap();

        let rejected = response.data;
        assert_eq!(rejected.status(), PurchaseRequestStatus::Rejected);
        assert!(rejected.choice().is_none());
        let approval = rejected.approval().unwrap();
        assert_eq!(approval.store_name(), "Loja C");
        assert_eq!(approval.amount(), 44_500);
        assert_eq!(approval.note(), Some("Compre na Loja B"));
        assert_eq!(approval.decided_by(), kit.owner_id);
        assert_eq!(response.labels.user(kit.owner_id), Some("Magno"));
    }

    #[tokio::test]
    async fn the_note_is_a_personal_field() {
        let kit = Kit::new();
        let (stored, _) = kit.awaiting(None);

        usecase(&kit)
            .handle(&kit.owner(), reject(stored.id(), Some("Compre na Loja B")))
            .await
            .unwrap();

        let action = &kit.store.actions()[0];
        assert_eq!(action.action, "procurement.purchase_request.reject");
        assert!(
            action
                .personal_fields
                .contains(&"/approval/note".to_string())
        );
        assert!(
            action
                .personal_fields
                .contains(&"/choice/reason".to_string())
        );
    }

    #[tokio::test]
    async fn only_a_request_awaiting_approval_is_rejected() {
        let kit = Kit::new();
        let (stored, _) = kit.bought();

        let result = usecase(&kit)
            .handle(&kit.owner(), reject(stored.id(), None))
            .await;

        assert!(matches!(
            result,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "purchase_request_not_awaiting_approval",
                ..
            }))
        ));
    }

    #[tokio::test]
    async fn an_integration_key_never_decides() {
        let kit = Kit::new();
        let (stored, _) = kit.awaiting(None);

        let result = usecase(&kit)
            .handle(
                &kit.integration(&["purchase_approval:create"]),
                reject(stored.id(), None),
            )
            .await;

        assert!(matches!(result, Err(UseCaseError::Forbidden(_))));
    }

    #[tokio::test]
    async fn needs_purchase_approval_create() {
        let kit = Kit::new();
        let (stored, _) = kit.awaiting(None);

        let result = usecase(&kit)
            .handle(&kit.member(&["quote:update"]), reject(stored.id(), None))
            .await;

        assert!(matches!(
            result,
            Err(UseCaseError::Forbidden("purchase_approval:create"))
        ));
    }

    #[tokio::test]
    async fn a_request_of_another_company_is_not_found() {
        let kit = Kit::new();
        let other = Kit::new();
        let (foreign, _) = other.awaiting(None);
        kit.adopt(&other);

        let result = usecase(&kit)
            .handle(&kit.owner(), reject(foreign.id(), None))
            .await;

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
                RejectPurchaseRequestRequest {
                    version: Some(stored.version() + 1),
                    ..reject(stored.id(), None)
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
    async fn whoever_chose_may_reject_his_own_choice() {
        let kit = Kit::new();
        let (stored, _) = kit.awaiting(Some(kit.owner_id));

        let rejected = usecase(&kit)
            .handle(&kit.owner(), reject(stored.id(), Some("Mudei de ideia")))
            .await
            .unwrap()
            .data;

        assert_eq!(rejected.status(), PurchaseRequestStatus::Rejected);
    }

    #[tokio::test]
    async fn a_rejected_request_is_rejected_only_once() {
        let kit = Kit::new();
        let (stored, _) = kit.awaiting(None);
        usecase(&kit)
            .handle(&kit.owner(), reject(stored.id(), None))
            .await
            .unwrap();

        let again = usecase(&kit)
            .handle(&kit.owner(), reject(stored.id(), None))
            .await;

        assert!(matches!(
            again,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "purchase_request_not_awaiting_approval",
                ..
            }))
        ));
        assert_eq!(kit.store.actions().len(), 1);
    }

    #[tokio::test]
    async fn a_note_above_the_limit_is_invalid() {
        let kit = Kit::new();
        let (stored, _) = kit.awaiting(None);

        let result = usecase(&kit)
            .handle(&kit.owner(), reject(stored.id(), Some(&"a".repeat(10_001))))
            .await;

        assert!(matches!(
            result,
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "note",
                ..
            }))
        ));
        assert!(kit.store.actions().is_empty());
    }
}
