use chrono::Utc;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{change_action, decision_notice};
use crate::application::usecases::{Labels, Ports, Repositories, find_for_change, labels};
use crate::enterprise::entities::purchase_request::PurchaseRequest;
use crate::enterprise::value_objects::approval::ApprovalDecision;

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
        let choice = purchase_request.reject(request.note.as_deref(), decided_by, Utc::now())?;
        let events = decision_notice(
            &self.ports,
            actor,
            &purchase_request,
            &choice,
            ApprovalDecision::Rejected,
            decided_by,
        )
        .await?;
        let action = change_action(actor, "reject", &before, &purchase_request);
        self.repositories
            .requests
            .save(&purchase_request, &action, &events)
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
    use shared_kernel::events::PurchaseApprovalDecided;

    use super::*;
    use crate::application::usecases::fixtures::{Kit, year};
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
    async fn rejecting_keeps_the_decision_and_tells_whoever_chose() {
        let kit = Kit::new();
        let ana = Uuid::now_v7();
        let (stored, _) = kit.awaiting(Some(ana));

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
        let notice: PurchaseApprovalDecided = kit.store.events()[0].decode().unwrap();
        assert_eq!(notice.decision, "rejected");
        assert_eq!(notice.recipient_id, ana);
        assert_eq!(notice.decided_by, kit.owner_id);
        assert_eq!(notice.note.as_deref(), Some("Compre na Loja B"));
        assert_eq!(notice.number, format!("012/{}", year()));
        assert_eq!(notice.company_name, "Fazenda Boa Vista");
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
    async fn rejecting_ones_own_choice_tells_nobody() {
        let kit = Kit::new();
        let (stored, _) = kit.awaiting(Some(kit.owner_id));

        let rejected = usecase(&kit)
            .handle(&kit.owner(), reject(stored.id(), Some("Mudei de ideia")))
            .await
            .unwrap()
            .data;

        assert_eq!(rejected.status(), PurchaseRequestStatus::Rejected);
        assert!(kit.store.events().is_empty());
    }

    #[tokio::test]
    async fn a_choice_without_a_user_tells_nobody() {
        let kit = Kit::new();
        let (stored, _) = kit.awaiting(None);

        usecase(&kit)
            .handle(&kit.owner(), reject(stored.id(), None))
            .await
            .unwrap();

        assert!(kit.store.events().is_empty());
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
        assert!(kit.store.events().is_empty());
    }

    #[tokio::test]
    async fn without_the_company_name_the_decision_is_saved_and_nobody_is_told() {
        let kit = Kit::new();
        let (stored, _) = kit.awaiting(Some(Uuid::now_v7()));
        let ports = Ports {
            companies: std::sync::Arc::new(
                crate::application::ports::fakes::company_directory::FakeCompanyDirectory::default(
                ),
            ),
            ..kit.ports.clone()
        };

        let rejected = RejectPurchaseRequestUseCase::new(kit.repositories.clone(), ports)
            .handle(&kit.owner(), reject(stored.id(), None))
            .await
            .unwrap()
            .data;

        assert_eq!(rejected.status(), PurchaseRequestStatus::Rejected);
        assert!(kit.store.events().is_empty());
    }
}
