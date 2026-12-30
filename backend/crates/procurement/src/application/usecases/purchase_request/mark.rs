use chrono::Utc;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::change_action;
use crate::application::usecases::{
    Labels, Ports, Repositories, find_for_quoting, labels, quote_known,
};
use crate::enterprise::entities::purchase_request::PurchaseRequest;

pub struct MarkQuoteRequest {
    pub id: Uuid,
    pub version: Option<i64>,
    pub quote_id: Uuid,
    pub reason: Option<String>,
}

pub struct MarkQuoteResponse {
    pub data: PurchaseRequest,
    pub labels: Labels,
}

pub struct MarkQuoteUseCase {
    repositories: Repositories,
    ports: Ports,
}

impl MarkQuoteUseCase {
    pub fn new(repositories: Repositories, ports: Ports) -> Self {
        Self {
            repositories,
            ports,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: MarkQuoteRequest,
    ) -> Result<MarkQuoteResponse, UseCaseError> {
        let (mut purchase_request, _) = find_for_quoting(
            &self.repositories,
            &self.ports,
            actor,
            "quote:update",
            request.id,
            request.version,
        )
        .await?;
        purchase_request.check_open()?;
        quote_known(&purchase_request, Some(request.quote_id))?;
        let before = purchase_request.clone();
        let changed = purchase_request.mark_quote(
            request.quote_id,
            request.reason.as_deref(),
            actor.user_id(),
            Utc::now(),
        )?;
        if changed {
            let action = change_action(actor, "mark", &before, &purchase_request)
                .read_permission("quote:read");
            self.repositories
                .requests
                .save(&purchase_request, &action, &[])
                .await?;
            purchase_request.saved();
        }

        let labels = labels(&self.ports, actor, &[&purchase_request]).await?;
        Ok(MarkQuoteResponse {
            data: purchase_request,
            labels,
        })
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::{DomainError, RepositoryError};

    use super::*;
    use crate::application::usecases::fixtures::Kit;

    fn usecase(kit: &Kit) -> MarkQuoteUseCase {
        MarkQuoteUseCase::new(kit.repositories.clone(), kit.ports.clone())
    }

    fn mark(id: Uuid, quote_id: Uuid, reason: Option<&str>) -> MarkQuoteRequest {
        MarkQuoteRequest {
            id,
            version: None,
            quote_id,
            reason: reason.map(str::to_string),
        }
    }

    #[tokio::test]
    async fn marks_a_quote_and_audits_it_behind_quote_read() {
        let kit = Kit::new();
        let (stored, [_, b, _]) = kit.quoted();
        let ana = Uuid::now_v7();
        kit.members.named(ana, "Ana");

        let response = usecase(&kit)
            .handle(
                &kit.user(ana, &["quote:update", "quote:read"]),
                mark(stored.id(), b, Some("Entrega no mesmo dia")),
            )
            .await
            .unwrap();

        let marked = response.data.mark().unwrap();
        assert_eq!(marked.quote_id(), b);
        assert_eq!(marked.reason(), Some("Entrega no mesmo dia"));
        assert_eq!(marked.marked_by(), Some(ana));
        assert_eq!(response.labels.user(ana), Some("Ana"));
        assert_eq!(response.data.status(), stored.status());
        assert_eq!(response.data.version(), stored.version() + 1);
        let action = &kit.store.actions()[0];
        assert_eq!(action.action, "procurement.purchase_request.mark");
        assert_eq!(action.entity, "purchase_request");
        assert_eq!(action.read_permission.as_deref(), Some("quote:read"));
        assert_eq!(
            action.before.as_ref().unwrap()["mark"],
            serde_json::Value::Null
        );
        assert_eq!(
            action.after.as_ref().unwrap()["mark"]["quote_id"],
            b.to_string()
        );
        assert!(action.personal_fields.contains(&"/mark/reason".to_string()));
        assert!(kit.store.events().is_empty());
    }

    #[tokio::test]
    async fn the_same_mark_writes_nothing() {
        let kit = Kit::new();
        let (stored, [_, b, _]) = kit.quoted();
        for _ in 0..2 {
            usecase(&kit)
                .handle(&kit.owner(), mark(stored.id(), b, None))
                .await
                .unwrap();
        }

        assert_eq!(kit.store.actions().len(), 1);
        assert_eq!(kit.stored(stored.id()).version(), stored.version() + 1);
    }

    #[tokio::test]
    async fn an_integration_key_marks_without_a_name() {
        let kit = Kit::new();
        let (stored, [a, ..]) = kit.quoted();

        let marked = usecase(&kit)
            .handle(
                &kit.integration(&["quote:update"]),
                mark(stored.id(), a, None),
            )
            .await
            .unwrap()
            .data;

        assert_eq!(marked.mark().unwrap().marked_by(), None);
    }

    #[tokio::test]
    async fn needs_quote_update() {
        let kit = Kit::new();
        let (stored, [a, ..]) = kit.quoted();

        for id in [stored.id(), Uuid::now_v7()] {
            let result = usecase(&kit)
                .handle(
                    &kit.member(&["quote:create", "quote:read", "purchase_request:read"]),
                    mark(id, a, None),
                )
                .await;
            assert!(matches!(
                result,
                Err(UseCaseError::Forbidden("quote:update"))
            ));
        }
        assert!(kit.store.actions().is_empty());
    }

    #[tokio::test]
    async fn a_quote_of_another_request_or_company_is_not_found() {
        let kit = Kit::new();
        let (stored, _) = kit.quoted();
        let (sibling, [own_foreign, ..]) = kit.quoted_request();
        kit.seed(&sibling);
        let other = Kit::new();
        let (foreign, [theirs, ..]) = other.quoted();
        kit.adopt(&other);

        for quote_id in [own_foreign, theirs, Uuid::now_v7()] {
            let result = usecase(&kit)
                .handle(&kit.owner(), mark(stored.id(), quote_id, None))
                .await;
            assert!(matches!(result, Err(UseCaseError::NotFound("quote"))));
        }
        let result = usecase(&kit)
            .handle(&kit.owner(), mark(foreign.id(), theirs, None))
            .await;
        assert!(matches!(
            result,
            Err(UseCaseError::NotFound("purchase_request"))
        ));
        assert!(kit.store.actions().is_empty());
    }

    #[tokio::test]
    async fn the_version_comes_before_the_status_and_the_status_before_the_quote() {
        let kit = Kit::new();
        let (stored, _) = kit.awaiting(None);
        let unknown = Uuid::now_v7();

        let stale = usecase(&kit)
            .handle(
                &kit.owner(),
                MarkQuoteRequest {
                    version: Some(stored.version() + 1),
                    ..mark(stored.id(), unknown, None)
                },
            )
            .await;
        let chosen = usecase(&kit)
            .handle(&kit.owner(), mark(stored.id(), unknown, None))
            .await;

        assert!(matches!(
            stale,
            Err(UseCaseError::Repository(RepositoryError::Conflict(_)))
        ));
        assert!(matches!(
            chosen,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "purchase_request_choice_made",
                ..
            }))
        ));
    }

    #[tokio::test]
    async fn a_reason_too_long_is_invalid() {
        let kit = Kit::new();
        let (stored, [a, ..]) = kit.quoted();

        let result = usecase(&kit)
            .handle(
                &kit.owner(),
                mark(stored.id(), a, Some(&"a".repeat(10_001))),
            )
            .await;

        assert!(matches!(
            result,
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "reason",
                ..
            }))
        ));
    }
}
