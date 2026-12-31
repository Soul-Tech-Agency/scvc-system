use chrono::Utc;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{change_action, decision_notice};
use crate::application::usecases::{Labels, Ports, Repositories, find_for_change, labels};
use crate::enterprise::entities::purchase_request::PurchaseRequest;
use crate::enterprise::value_objects::approval::ApprovalDecision;

pub struct ApprovePurchaseRequestRequest {
    pub id: Uuid,
    pub version: Option<i64>,
    pub note: Option<String>,
}

pub struct ApprovePurchaseRequestResponse {
    pub data: PurchaseRequest,
    pub labels: Labels,
}

pub struct ApprovePurchaseRequestUseCase {
    repositories: Repositories,
    ports: Ports,
}

impl ApprovePurchaseRequestUseCase {
    pub fn new(repositories: Repositories, ports: Ports) -> Self {
        Self {
            repositories,
            ports,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ApprovePurchaseRequestRequest,
    ) -> Result<ApprovePurchaseRequestResponse, UseCaseError> {
        actor.require("purchase_approval:create")?;
        let decided_by = actor.caller().require_user()?;

        let mut purchase_request =
            find_for_change(&self.repositories, actor, request.id, request.version).await?;
        let before = purchase_request.clone();
        let choice = purchase_request.approve(request.note.as_deref(), decided_by, Utc::now())?;
        let events = decision_notice(
            &self.ports,
            actor,
            &purchase_request,
            &choice,
            ApprovalDecision::Approved,
            decided_by,
        )
        .await?;
        let action = change_action(actor, "approve", &before, &purchase_request);
        self.repositories
            .requests
            .save(&purchase_request, &action, &events)
            .await?;
        purchase_request.saved();

        let labels = labels(&self.ports, actor, &[&purchase_request]).await?;
        Ok(ApprovePurchaseRequestResponse {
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
    use crate::application::usecases::fixtures::Kit;
    use crate::enterprise::value_objects::request_status::PurchaseRequestStatus;

    fn usecase(kit: &Kit) -> ApprovePurchaseRequestUseCase {
        ApprovePurchaseRequestUseCase::new(kit.repositories.clone(), kit.ports.clone())
    }

    fn approve(id: Uuid) -> ApprovePurchaseRequestRequest {
        ApprovePurchaseRequestRequest {
            id,
            version: None,
            note: None,
        }
    }

    #[tokio::test]
    async fn approving_tells_whoever_chose() {
        let kit = Kit::new();
        let ana = Uuid::now_v7();
        let (stored, _) = kit.awaiting(Some(ana));

        let approved = usecase(&kit)
            .handle(
                &kit.member(&["purchase_approval:create"]),
                approve(stored.id()),
            )
            .await
            .unwrap()
            .data;

        assert_eq!(approved.status(), PurchaseRequestStatus::Approved);
        let notice: PurchaseApprovalDecided = kit.store.events()[0].decode().unwrap();
        assert_eq!(notice.decision, "approved");
        assert_eq!(notice.recipient_id, ana);
        assert_eq!(notice.store_name, "Loja C");
        assert_eq!(notice.amount, 44_500);
        assert_eq!(notice.note, None);
        assert_eq!(
            kit.store.action_names(),
            ["procurement.purchase_request.approve"]
        );
    }

    #[tokio::test]
    async fn approving_ones_own_choice_tells_nobody() {
        let kit = Kit::new();
        let (stored, _) = kit.awaiting(Some(kit.owner_id));

        usecase(&kit)
            .handle(&kit.owner(), approve(stored.id()))
            .await
            .unwrap();

        assert!(kit.store.events().is_empty());
    }

    #[tokio::test]
    async fn a_choice_without_a_user_tells_nobody() {
        let kit = Kit::new();
        let (stored, _) = kit.awaiting(None);

        usecase(&kit)
            .handle(&kit.owner(), approve(stored.id()))
            .await
            .unwrap();

        assert!(kit.store.events().is_empty());
    }

    #[tokio::test]
    async fn only_a_request_awaiting_approval_is_approved() {
        let kit = Kit::new();
        let (stored, _) = kit.quoted();

        let result = usecase(&kit)
            .handle(&kit.owner(), approve(stored.id()))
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
    async fn needs_purchase_approval_create() {
        let kit = Kit::new();
        let (stored, _) = kit.awaiting(None);

        let result = usecase(&kit)
            .handle(&kit.member(&["quote:update"]), approve(stored.id()))
            .await;

        assert!(matches!(
            result,
            Err(UseCaseError::Forbidden("purchase_approval:create"))
        ));
    }

    #[tokio::test]
    async fn an_integration_key_never_decides() {
        let kit = Kit::new();
        let (stored, _) = kit.awaiting(None);

        let result = usecase(&kit)
            .handle(
                &kit.integration(&["purchase_approval:create"]),
                approve(stored.id()),
            )
            .await;

        assert!(matches!(result, Err(UseCaseError::Forbidden(_))));
        assert!(kit.store.actions().is_empty());
    }

    #[tokio::test]
    async fn a_request_of_another_company_is_not_found() {
        let kit = Kit::new();
        let other = Kit::new();
        let (foreign, _) = other.awaiting(None);
        kit.adopt(&other);

        let result = usecase(&kit)
            .handle(&kit.owner(), approve(foreign.id()))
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
                ApprovePurchaseRequestRequest {
                    version: Some(stored.version() + 1),
                    ..approve(stored.id())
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
    async fn the_approver_still_decides_after_the_company_stops_requiring_approval() {
        let kit = Kit::new();
        let ana = Uuid::now_v7();
        let (stored, _) = kit.awaiting(Some(ana));

        let approved = usecase(&kit)
            .handle(
                &kit.member(&["purchase_approval:create"]),
                approve(stored.id()),
            )
            .await
            .unwrap()
            .data;

        assert_eq!(approved.status(), PurchaseRequestStatus::Approved);
        assert_eq!(kit.store.events().len(), 1);
    }

    #[tokio::test]
    async fn the_note_is_kept_and_is_a_personal_field() {
        let kit = Kit::new();
        let (stored, _) = kit.awaiting(None);

        let approved = usecase(&kit)
            .handle(
                &kit.owner(),
                ApprovePurchaseRequestRequest {
                    note: Some("  Pode comprar  ".to_string()),
                    ..approve(stored.id())
                },
            )
            .await
            .unwrap()
            .data;

        let approval = approved.approval().unwrap();
        assert_eq!(approval.note(), Some("Pode comprar"));
        assert_eq!(approval.decided_by(), kit.owner_id);
        let action = &kit.store.actions()[0];
        assert!(
            action
                .personal_fields
                .contains(&"/approval/note".to_string())
        );
        assert!(action.before.as_ref().unwrap()["approval"].is_null());
        assert_eq!(
            action.after.as_ref().unwrap()["approval"]["decision"],
            "approved"
        );
        assert!(action.subject_ids.is_empty());
    }

    #[tokio::test]
    async fn a_note_above_the_limit_is_invalid() {
        let kit = Kit::new();
        let (stored, _) = kit.awaiting(None);

        let result = usecase(&kit)
            .handle(
                &kit.owner(),
                ApprovePurchaseRequestRequest {
                    note: Some("a".repeat(10_001)),
                    ..approve(stored.id())
                },
            )
            .await;

        assert!(matches!(
            result,
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "note",
                ..
            }))
        ));
        assert_eq!(
            kit.stored(stored.id()).status(),
            PurchaseRequestStatus::AwaitingApproval
        );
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

        let approved = ApprovePurchaseRequestUseCase::new(kit.repositories.clone(), ports)
            .handle(&kit.owner(), approve(stored.id()))
            .await
            .unwrap()
            .data;

        assert_eq!(approved.status(), PurchaseRequestStatus::Approved);
        assert!(kit.store.events().is_empty());
        assert_eq!(kit.store.actions().len(), 1);
    }

    #[tokio::test]
    async fn a_canceled_request_cannot_be_decided() {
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
        stored.cancel(Some("Não precisa mais"), Utc::now()).unwrap();
        kit.seed(&stored);

        let result = usecase(&kit)
            .handle(&kit.owner(), approve(stored.id()))
            .await;

        assert!(matches!(
            result,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "purchase_request_canceled",
                ..
            }))
        ));
    }
}
