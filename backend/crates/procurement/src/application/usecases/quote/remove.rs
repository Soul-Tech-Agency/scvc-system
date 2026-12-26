use std::sync::Arc;

use serde_json::Value;
use shared_kernel::storage::FileStorage;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::quote_action;
use crate::application::usecases::quote_file::{PRICES, delete_objects, file_state};
use crate::application::usecases::{Labels, Ports, Repositories, find_for_change, labels};
use crate::enterprise::entities::purchase_request::PurchaseRequest;
use crate::enterprise::entities::quote_file::QuoteFile;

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
    file_storage: Arc<dyn FileStorage>,
}

impl RemoveQuoteUseCase {
    pub fn new(
        repositories: Repositories,
        ports: Ports,
        file_storage: Arc<dyn FileStorage>,
    ) -> Self {
        Self {
            repositories,
            ports,
            file_storage,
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
        let audit = |files: &[QuoteFile]| {
            let mut action = quote_action(
                actor,
                "remove",
                request.quote_id,
                &before,
                &purchase_request,
            );
            if let (false, Some(state)) = (files.is_empty(), action.before.as_mut()) {
                state["files"] = Value::Array(files.iter().map(file_state).collect());
                action
                    .personal_fields
                    .extend((0..files.len()).map(|index| format!("/files/{index}/original_name")));
                return action.read_permission(PRICES);
            }
            action
        };
        let files = self
            .repositories
            .requests
            .save_without_quote(&purchase_request, request.quote_id, &audit)
            .await?;
        for file in &files {
            delete_objects(&*self.file_storage, file).await;
        }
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
    use shared_kernel::storage::InMemoryFileStorage;

    use super::*;
    use crate::application::usecases::fixtures::Kit;
    use crate::enterprise::entities::quote::Quote;
    use crate::enterprise::value_objects::request_status::PurchaseRequestStatus;

    fn usecase(kit: &Kit) -> RemoveQuoteUseCase {
        RemoveQuoteUseCase::new(
            kit.repositories.clone(),
            kit.ports.clone(),
            Arc::new(InMemoryFileStorage::default()),
        )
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

    #[tokio::test]
    async fn a_request_of_another_company_is_not_found() {
        let kit = Kit::new();
        let other = Kit::new();
        let (foreign, [a, _, _]) = other.quoted();
        kit.adopt(&other);

        let result = usecase(&kit)
            .handle(&kit.owner(), remove(foreign.id(), a))
            .await;

        assert!(matches!(
            result,
            Err(UseCaseError::NotFound("purchase_request"))
        ));
        assert_eq!(kit.stored(foreign.id()).quotes().len(), 3);
        assert!(kit.store.actions().is_empty());
    }

    #[tokio::test]
    async fn a_stale_version_is_a_conflict() {
        let kit = Kit::new();
        let (stored, [a, _, _]) = kit.quoted();

        let result = usecase(&kit)
            .handle(
                &kit.owner(),
                RemoveQuoteRequest {
                    version: Some(stored.version() + 1),
                    ..remove(stored.id(), a)
                },
            )
            .await;

        assert!(matches!(
            result,
            Err(UseCaseError::Repository(
                shared_kernel::RepositoryError::Conflict(_)
            ))
        ));
        assert_eq!(kit.stored(stored.id()).quotes().len(), 3);
    }

    #[tokio::test]
    async fn removing_one_of_three_quotes_keeps_the_request_quoting() {
        let kit = Kit::new();
        let (stored, [a, _, _]) = kit.quoted();

        let removed = usecase(&kit)
            .handle(&kit.owner(), remove(stored.id(), a))
            .await
            .unwrap()
            .data;

        assert_eq!(removed.status(), PurchaseRequestStatus::Quoting);
        assert_eq!(removed.quotes().len(), 2);
        assert!(removed.quote(a).is_none());
    }

    #[tokio::test]
    async fn a_chosen_request_keeps_its_quotes() {
        let kit = Kit::new();
        let (stored, [a, _, _]) = kit.awaiting(None);

        let result = usecase(&kit)
            .handle(&kit.owner(), remove(stored.id(), a))
            .await;

        assert!(matches!(
            result,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "purchase_request_choice_made",
                ..
            }))
        ));
        assert_eq!(kit.stored(stored.id()).quotes().len(), 3);
    }

    #[tokio::test]
    async fn a_removed_quote_stays_in_the_audit_record() {
        let kit = Kit::new();
        let (stored, [a, _, _]) = kit.quoted();

        usecase(&kit)
            .handle(&kit.owner(), remove(stored.id(), a))
            .await
            .unwrap();

        let action = &kit.store.actions()[0];
        assert_eq!(action.action, "procurement.quote.remove");
        assert_eq!(action.entity, "quote");
        assert_eq!(action.entity_id, a);
        assert_eq!(
            action.before.as_ref().unwrap()["quotes"]
                .as_array()
                .unwrap()
                .len(),
            3
        );
        assert_eq!(
            action.after.as_ref().unwrap()["quotes"]
                .as_array()
                .unwrap()
                .len(),
            2
        );
        assert!(
            action
                .personal_fields
                .contains(&"/quotes/0/store_name".to_string())
        );
        assert!(action.subject_ids.is_empty());
        assert!(kit.store.events().is_empty());
    }
}
