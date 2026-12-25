use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::change_action;
use crate::application::usecases::{Labels, Ports, Repositories, find_for_quoting, labels};
use crate::enterprise::entities::purchase_request::PurchaseRequest;

pub struct UnmarkQuoteRequest {
    pub id: Uuid,
    pub version: Option<i64>,
}

pub struct UnmarkQuoteResponse {
    pub data: PurchaseRequest,
    pub labels: Labels,
}

pub struct UnmarkQuoteUseCase {
    repositories: Repositories,
    ports: Ports,
}

impl UnmarkQuoteUseCase {
    pub fn new(repositories: Repositories, ports: Ports) -> Self {
        Self {
            repositories,
            ports,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: UnmarkQuoteRequest,
    ) -> Result<UnmarkQuoteResponse, UseCaseError> {
        let (mut purchase_request, _) = find_for_quoting(
            &self.repositories,
            &self.ports,
            actor,
            "quote:update",
            request.id,
            request.version,
        )
        .await?;
        let before = purchase_request.clone();
        let changed = purchase_request.unmark()?;
        if changed {
            let action = change_action(actor, "unmark", &before, &purchase_request)
                .read_permission("quote:read");
            self.repositories
                .requests
                .save(&purchase_request, &action, &[])
                .await?;
            purchase_request.saved();
        }

        let labels = labels(&self.ports, actor, &[&purchase_request]).await?;
        Ok(UnmarkQuoteResponse {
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

    fn usecase(kit: &Kit) -> UnmarkQuoteUseCase {
        UnmarkQuoteUseCase::new(kit.repositories.clone(), kit.ports.clone())
    }

    fn unmark(id: Uuid) -> UnmarkQuoteRequest {
        UnmarkQuoteRequest { id, version: None }
    }

    fn marked(kit: &Kit) -> PurchaseRequest {
        let (mut request, [_, b, _]) = kit.quoted_request();
        request
            .mark_quote(b, Some("Entrega"), None, chrono::Utc::now())
            .unwrap();
        kit.seed(&request);
        request
    }

    #[tokio::test]
    async fn takes_the_mark_off_and_audits_it_behind_quote_read() {
        let kit = Kit::new();
        let stored = marked(&kit);

        let unmarked = usecase(&kit)
            .handle(&kit.member(&["quote:update"]), unmark(stored.id()))
            .await
            .unwrap()
            .data;

        assert!(unmarked.mark().is_none());
        assert_eq!(unmarked.quotes().len(), 3);
        let action = &kit.store.actions()[0];
        assert_eq!(action.action, "procurement.purchase_request.unmark");
        assert_eq!(action.read_permission.as_deref(), Some("quote:read"));
        assert!(action.personal_fields.contains(&"/mark/reason".to_string()));
    }

    #[tokio::test]
    async fn without_a_mark_writes_nothing() {
        let kit = Kit::new();
        let (stored, _) = kit.quoted();

        usecase(&kit)
            .handle(&kit.owner(), unmark(stored.id()))
            .await
            .unwrap();

        assert!(kit.store.actions().is_empty());
        assert_eq!(kit.stored(stored.id()).version(), stored.version());
    }

    #[tokio::test]
    async fn needs_quote_update() {
        let kit = Kit::new();
        let stored = marked(&kit);

        let result = usecase(&kit)
            .handle(&kit.member(&["quote:delete"]), unmark(stored.id()))
            .await;

        assert!(matches!(
            result,
            Err(UseCaseError::Forbidden("quote:update"))
        ));
        assert!(kit.stored(stored.id()).mark().is_some());
    }

    #[tokio::test]
    async fn another_company_a_stale_version_and_a_chosen_request_are_refused() {
        let kit = Kit::new();
        let stored = marked(&kit);
        let other = Kit::new();
        let foreign = marked(&other);
        kit.adopt(&other);
        let (chosen, _) = kit.awaiting(None);

        let not_found = usecase(&kit)
            .handle(&kit.owner(), unmark(foreign.id()))
            .await;
        let stale = usecase(&kit)
            .handle(
                &kit.owner(),
                UnmarkQuoteRequest {
                    id: stored.id(),
                    version: Some(stored.version() + 1),
                },
            )
            .await;
        let locked = usecase(&kit)
            .handle(&kit.owner(), unmark(chosen.id()))
            .await;

        assert!(matches!(
            not_found,
            Err(UseCaseError::NotFound("purchase_request"))
        ));
        assert!(matches!(
            stale,
            Err(UseCaseError::Repository(RepositoryError::Conflict(_)))
        ));
        assert!(matches!(
            locked,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "purchase_request_choice_made",
                ..
            }))
        ));
        assert!(kit.store.actions().is_empty());
    }
}
