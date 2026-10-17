use chrono::Utc;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::change_action;
use crate::application::usecases::{Labels, Ports, Repositories, find_for_change, labels};
use crate::enterprise::entities::purchase_request::PurchaseRequest;

pub struct CancelPurchaseRequestRequest {
    pub id: Uuid,
    pub version: Option<i64>,
    pub reason: Option<String>,
}

pub struct CancelPurchaseRequestResponse {
    pub data: PurchaseRequest,
    pub labels: Labels,
}

pub struct CancelPurchaseRequestUseCase {
    repositories: Repositories,
    ports: Ports,
}

impl CancelPurchaseRequestUseCase {
    pub fn new(repositories: Repositories, ports: Ports) -> Self {
        Self {
            repositories,
            ports,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: CancelPurchaseRequestRequest,
    ) -> Result<CancelPurchaseRequestResponse, UseCaseError> {
        actor.require("purchase_request:delete")?;

        let mut purchase_request =
            find_for_change(&self.repositories, actor, request.id, request.version).await?;
        let before = purchase_request.clone();
        purchase_request.cancel(request.reason.as_deref(), Utc::now())?;
        let action = change_action(actor, "cancel", &before, &purchase_request);
        self.repositories
            .requests
            .save(&purchase_request, &action, &[])
            .await?;
        purchase_request.saved();

        let labels = labels(&self.ports, actor, &[&purchase_request]).await?;
        Ok(CancelPurchaseRequestResponse {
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

    fn usecase(kit: &Kit) -> CancelPurchaseRequestUseCase {
        CancelPurchaseRequestUseCase::new(kit.repositories.clone(), kit.ports.clone())
    }

    fn cancel(id: Uuid, reason: Option<&str>) -> CancelPurchaseRequestRequest {
        CancelPurchaseRequestRequest {
            id,
            version: None,
            reason: reason.map(str::to_string),
        }
    }

    #[tokio::test]
    async fn cancels_with_the_reason_and_keeps_the_quotes() {
        let kit = Kit::new();
        let (stored, _) = kit.quoted();

        let canceled = usecase(&kit)
            .handle(
                &kit.member(&["purchase_request:delete"]),
                cancel(stored.id(), Some("Não precisa mais")),
            )
            .await
            .unwrap()
            .data;

        assert_eq!(canceled.status(), PurchaseRequestStatus::Canceled);
        assert_eq!(canceled.quotes().len(), 3);
        let action = &kit.store.actions()[0];
        assert_eq!(action.action, "procurement.purchase_request.cancel");
        assert!(
            action
                .personal_fields
                .contains(&"/cancellation/reason".to_string())
        );
    }

    #[tokio::test]
    async fn the_reason_is_required() {
        let kit = Kit::new();
        let stored = kit.waiting();

        let result = usecase(&kit)
            .handle(&kit.owner(), cancel(stored.id(), None))
            .await;

        assert!(matches!(
            result,
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "reason",
                ..
            }))
        ));
    }

    #[tokio::test]
    async fn a_bought_request_is_not_canceled() {
        let kit = Kit::new();
        let (stored, _) = kit.bought();

        let result = usecase(&kit)
            .handle(&kit.owner(), cancel(stored.id(), Some("x")))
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
    async fn needs_purchase_request_delete() {
        let kit = Kit::new();
        let stored = kit.waiting();

        let result = usecase(&kit)
            .handle(
                &kit.member(&["purchase_request:update"]),
                cancel(stored.id(), Some("x")),
            )
            .await;

        assert!(matches!(
            result,
            Err(UseCaseError::Forbidden("purchase_request:delete"))
        ));
    }

    #[tokio::test]
    async fn a_request_of_another_company_is_not_found() {
        let kit = Kit::new();
        let other = Kit::new();
        let foreign = other.waiting();
        kit.adopt(&other);

        let result = usecase(&kit)
            .handle(&kit.owner(), cancel(foreign.id(), Some("x")))
            .await;

        assert!(matches!(
            result,
            Err(UseCaseError::NotFound("purchase_request"))
        ));
        assert_eq!(
            kit.stored(foreign.id()).status(),
            PurchaseRequestStatus::Waiting
        );
        assert!(kit.store.actions().is_empty());
    }

    #[tokio::test]
    async fn a_stale_version_is_a_conflict() {
        let kit = Kit::new();
        let stored = kit.waiting();

        let result = usecase(&kit)
            .handle(
                &kit.owner(),
                CancelPurchaseRequestRequest {
                    version: Some(stored.version() + 1),
                    ..cancel(stored.id(), Some("x"))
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
    async fn a_request_awaiting_approval_is_canceled_with_its_choice() {
        let kit = Kit::new();
        let (stored, _) = kit.awaiting(Some(Uuid::now_v7()));

        let canceled = usecase(&kit)
            .handle(&kit.owner(), cancel(stored.id(), Some("Não precisa mais")))
            .await
            .unwrap()
            .data;

        assert_eq!(canceled.status(), PurchaseRequestStatus::Canceled);
        assert!(canceled.choice().is_some());
        assert_eq!(
            canceled.cancellation().unwrap().reason(),
            "Não precisa mais"
        );
        assert!(kit.store.events().is_empty());
    }

    #[tokio::test]
    async fn an_approved_request_is_canceled_with_its_choice_and_approval() {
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
            .approve(None, kit.owner_id, chrono::Utc::now())
            .unwrap();
        kit.seed(&stored);

        let canceled = usecase(&kit)
            .handle(&kit.owner(), cancel(stored.id(), Some("Não precisa mais")))
            .await
            .unwrap()
            .data;

        assert_eq!(canceled.status(), PurchaseRequestStatus::Canceled);
        assert!(canceled.choice().is_some());
        assert!(canceled.approval().is_some());
        assert_eq!(canceled.quotes().len(), 3);
    }

    #[tokio::test]
    async fn a_rejected_request_is_canceled_with_its_rejection() {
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
            .reject(Some("Compre na Loja B"), kit.owner_id, chrono::Utc::now())
            .unwrap();
        kit.seed(&stored);

        let canceled = usecase(&kit)
            .handle(&kit.owner(), cancel(stored.id(), Some("Não precisa mais")))
            .await
            .unwrap()
            .data;

        assert_eq!(canceled.status(), PurchaseRequestStatus::Canceled);
        assert!(canceled.choice().is_none());
        assert_eq!(
            canceled.approval().unwrap().note(),
            Some("Compre na Loja B")
        );
    }

    #[tokio::test]
    async fn a_canceled_request_is_not_canceled_again() {
        let kit = Kit::new();
        let stored = kit.waiting();
        usecase(&kit)
            .handle(&kit.owner(), cancel(stored.id(), Some("Não precisa mais")))
            .await
            .unwrap();

        let again = usecase(&kit)
            .handle(&kit.owner(), cancel(stored.id(), Some("De novo")))
            .await;

        assert!(matches!(
            again,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "purchase_request_canceled",
                ..
            }))
        ));
        assert_eq!(kit.store.actions().len(), 1);
    }
}
