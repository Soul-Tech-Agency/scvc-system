use std::sync::Arc;

use chrono::Utc;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::list_connections::{CompanyNames, ConnectionEntry, company_names};
use super::{remove_row, revoke};
use crate::application::ports::assistant_companies::AssistantCompanyDirectory;
use crate::application::repositories::traits::assistant_repository::{
    AssistantRepository, RowRemoval,
};
use crate::application::usecases::conflict;
use crate::enterprise::entities::assistant_connection::{
    CompanyRemoval, CompanyRemovalReason, RevokeReason,
};

pub struct RemoveConnectionRequest {
    pub id: Uuid,
}

pub struct RemoveConnectionResponse {
    pub data: ConnectionEntry,
    pub names: CompanyNames,
}

pub struct RemoveConnectionUseCase {
    assistant_repository: Arc<dyn AssistantRepository>,
    companies: Arc<dyn AssistantCompanyDirectory>,
}

impl RemoveConnectionUseCase {
    pub fn new(
        assistant_repository: Arc<dyn AssistantRepository>,
        companies: Arc<dyn AssistantCompanyDirectory>,
    ) -> Self {
        Self {
            assistant_repository,
            companies,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RemoveConnectionRequest,
    ) -> Result<RemoveConnectionResponse, UseCaseError> {
        let user_id = actor.caller().require_user()?;
        let assistant = actor.caller().assistant_connection_id();
        let connection = self
            .assistant_repository
            .find_connection(request.id)
            .await?
            .filter(|connection| {
                !connection.is_revoked() && assistant.is_none_or(|own| own == connection.id)
            })
            .ok_or(UseCaseError::NotFound("assistant_connection"))?;
        let now = Utc::now();

        if connection.user_id == user_id {
            let reason = if assistant.is_some() {
                RevokeReason::Assistant
            } else {
                RevokeReason::Member
            };
            if !revoke(
                self.assistant_repository.as_ref(),
                actor,
                "auth.assistant_connection.remove",
                &connection,
                reason,
                now,
            )
            .await?
            {
                return Err(conflict(
                    "conflict",
                    "Esse assistente já tinha sido revogado.",
                ));
            }
            let mut revoked = connection;
            revoked.revoke(reason, now);
            let names = company_names(self.companies.as_ref(), [&revoked]).await?;
            return Ok(RemoveConnectionResponse {
                data: ConnectionEntry::Own(revoked),
                names,
            });
        }

        let company_id = actor.company_id();
        let row = connection
            .active_company(company_id)
            .ok_or(UseCaseError::NotFound("assistant_connection"))?
            .id;
        actor.require_owner()?;
        let removal = RowRemoval {
            connection_id: connection.id,
            row_id: row,
            only_company: Some(company_id),
            reason: CompanyRemovalReason::Owner,
            removed_by: Some(user_id),
            removed_at: now,
        };
        if remove_row(
            self.assistant_repository.as_ref(),
            actor,
            &connection,
            removal,
        )
        .await?
            == CompanyRemoval::NotActive
        {
            return Err(conflict(
                "conflict",
                "Esse assistente já tinha sido revogado.",
            ));
        }
        let mut removed = connection;
        removed.remove_company(
            row,
            Some(company_id),
            CompanyRemovalReason::Owner,
            Some(user_id),
            now,
        );
        Ok(RemoveConnectionResponse {
            data: ConnectionEntry::company(removed, company_id)
                .ok_or(UseCaseError::NotFound("assistant_connection"))?,
            names: CompanyNames::new(),
        })
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::*;
    use crate::application::ports::fakes::assistant_companies::FakeAssistantCompanyDirectory;
    use crate::application::repositories::fakes::assistant_repository::FakeAssistantRepository;
    use crate::application::usecases::fixtures::{connection, connection_in, integration};
    use crate::enterprise::entities::assistant_connection::AssistantConnection;
    use crate::enterprise::value_objects::assistant_scope::AssistantScope;

    fn member(user_id: Uuid, company_id: Uuid, owner: bool) -> Actor {
        Actor::user(None, user_id, company_id, owner, BTreeSet::new())
    }

    fn setup(
        stored: &[AssistantConnection],
    ) -> (Arc<FakeAssistantRepository>, RemoveConnectionUseCase) {
        let repository = Arc::new(FakeAssistantRepository::with(
            vec![],
            stored.to_vec(),
            vec![],
        ));
        (
            repository.clone(),
            RemoveConnectionUseCase::new(
                repository,
                Arc::new(FakeAssistantCompanyDirectory::default()),
            ),
        )
    }

    #[tokio::test]
    async fn a_member_revokes_his_whole_connection_with_one_action_per_company() {
        let (farm, merchant) = (Uuid::now_v7(), Uuid::now_v7());
        let stored = connection_in(
            Uuid::now_v7(),
            &[
                (farm, AssistantScope::Full),
                (merchant, AssistantScope::Read),
            ],
        );
        let (repository, usecase) = setup(std::slice::from_ref(&stored));

        let removed = usecase
            .handle(
                &member(stored.user_id, merchant, false),
                RemoveConnectionRequest { id: stored.id },
            )
            .await
            .unwrap()
            .data;

        assert!(matches!(removed, ConnectionEntry::Own(ref connection) if connection.is_revoked()));
        let after = repository.connection(stored.id).unwrap();
        assert_eq!(after.revoked_reason, Some(RevokeReason::Member));
        let actions: Vec<(String, Option<Uuid>)> = repository
            .actions()
            .into_iter()
            .map(|action| (action.action, action.company_id))
            .collect();
        assert_eq!(
            actions,
            [
                ("auth.assistant_connection.remove".to_string(), Some(farm)),
                (
                    "auth.assistant_connection.remove".to_string(),
                    Some(merchant)
                ),
            ]
        );
    }

    #[tokio::test]
    async fn the_assistant_revokes_only_its_own_connection() {
        let stored = connection(Uuid::now_v7(), Uuid::now_v7());
        let other = connection(stored.user_id, stored.companies[0].company_id);
        let (repository, usecase) = setup(&[stored.clone(), other.clone()]);
        let assistant = member(stored.user_id, stored.companies[0].company_id, false)
            .with_assistant_connection(stored.id);

        assert!(matches!(
            usecase
                .handle(&assistant, RemoveConnectionRequest { id: other.id })
                .await,
            Err(UseCaseError::NotFound("assistant_connection"))
        ));
        usecase
            .handle(&assistant, RemoveConnectionRequest { id: stored.id })
            .await
            .unwrap();

        assert_eq!(
            repository.connection(stored.id).unwrap().revoked_reason,
            Some(RevokeReason::Assistant)
        );
        assert!(!repository.connection(other.id).unwrap().is_revoked());
    }

    #[tokio::test]
    async fn the_owner_of_b_removes_only_bs_row_and_the_member_keeps_a() {
        let (farm, merchant) = (Uuid::now_v7(), Uuid::now_v7());
        let stored = connection_in(
            Uuid::now_v7(),
            &[
                (farm, AssistantScope::Full),
                (merchant, AssistantScope::Read),
            ],
        );
        let (repository, usecase) = setup(std::slice::from_ref(&stored));

        let removed = usecase
            .handle(
                &member(Uuid::now_v7(), merchant, true),
                RemoveConnectionRequest { id: stored.id },
            )
            .await
            .unwrap()
            .data;

        let ConnectionEntry::Company(found) = removed else {
            panic!("company view");
        };
        assert_eq!(found.connection.companies.len(), 1);
        assert_eq!(found.connection.companies[0].company_id, merchant);
        assert_eq!(found.other_companies, 1);
        let after = repository.connection(stored.id).unwrap();
        assert!(!after.is_revoked());
        assert!(after.active_company(farm).is_some());
        assert!(after.active_company(merchant).is_none());
        let actions = repository.actions();
        assert_eq!(actions.len(), 1);
        assert_eq!(
            actions[0].action,
            "auth.assistant_connection.remove_company"
        );
        assert_eq!(actions[0].company_id, Some(merchant));
        assert!(!format!("{:?}", actions[0]).contains(&farm.to_string()));
    }

    #[tokio::test]
    async fn the_owner_removing_the_last_row_revokes_the_connection() {
        let stored = connection(Uuid::now_v7(), Uuid::now_v7());
        let (repository, usecase) = setup(std::slice::from_ref(&stored));

        usecase
            .handle(
                &member(Uuid::now_v7(), stored.companies[0].company_id, true),
                RemoveConnectionRequest { id: stored.id },
            )
            .await
            .unwrap();

        assert_eq!(
            repository.connection(stored.id).unwrap().revoked_reason,
            Some(RevokeReason::NoCompany)
        );
    }

    #[tokio::test]
    async fn another_member_cannot_remove_it() {
        let stored = connection(Uuid::now_v7(), Uuid::now_v7());
        let (repository, usecase) = setup(std::slice::from_ref(&stored));

        assert!(matches!(
            usecase
                .handle(
                    &member(Uuid::now_v7(), stored.companies[0].company_id, false),
                    RemoveConnectionRequest { id: stored.id },
                )
                .await,
            Err(UseCaseError::Forbidden("owner"))
        ));
        assert!(matches!(
            usecase
                .handle(
                    &integration(stored.companies[0].company_id, &[]),
                    RemoveConnectionRequest { id: stored.id },
                )
                .await,
            Err(UseCaseError::Forbidden("user"))
        ));
        assert!(!repository.connection(stored.id).unwrap().is_revoked());
    }

    #[tokio::test]
    async fn an_owner_of_another_company_or_a_revoked_connection_is_not_found() {
        let stored = connection(Uuid::now_v7(), Uuid::now_v7());
        let (_, usecase) = setup(std::slice::from_ref(&stored));
        let owner_elsewhere = member(Uuid::now_v7(), Uuid::now_v7(), true);
        let the_member = member(stored.user_id, stored.companies[0].company_id, false);

        assert!(matches!(
            usecase
                .handle(&owner_elsewhere, RemoveConnectionRequest { id: stored.id })
                .await,
            Err(UseCaseError::NotFound("assistant_connection"))
        ));
        usecase
            .handle(&the_member, RemoveConnectionRequest { id: stored.id })
            .await
            .unwrap();
        assert!(matches!(
            usecase
                .handle(&the_member, RemoveConnectionRequest { id: stored.id })
                .await,
            Err(UseCaseError::NotFound("assistant_connection"))
        ));
    }
}
