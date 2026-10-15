use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use crate::application::ports::actor_directory::ActorDirectory;
use crate::application::repositories::traits::change_record_repository::ChangeRecordRepository;
use crate::application::usecases::{Named, name_actors};
use crate::enterprise::entities::change_record::ChangeRecord;

pub struct GetChangeRecordRequest {
    pub id: Uuid,
}

pub struct GetChangeRecordResponse {
    pub data: Named<ChangeRecord>,
}

pub struct GetChangeRecordUseCase {
    change_record_repository: Arc<dyn ChangeRecordRepository>,
    actor_directory: Arc<dyn ActorDirectory>,
}

impl GetChangeRecordUseCase {
    pub fn new(
        change_record_repository: Arc<dyn ChangeRecordRepository>,
        actor_directory: Arc<dyn ActorDirectory>,
    ) -> Self {
        Self {
            change_record_repository,
            actor_directory,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: GetChangeRecordRequest,
    ) -> Result<GetChangeRecordResponse, UseCaseError> {
        actor.require("change_record:read")?;

        let record = self
            .change_record_repository
            .find_by_id(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("change_record"))?;

        let data = name_actors(
            self.actor_directory.as_ref(),
            actor.company_id(),
            vec![record],
            ChangeRecord::actor,
        )
        .await?
        .pop()
        .ok_or(UseCaseError::NotFound("change_record"))?;

        Ok(GetChangeRecordResponse { data })
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::CallerKind;

    use super::*;
    use crate::application::ports::fakes::actor_directory::FakeActorDirectory;
    use crate::application::repositories::fakes::change_record_repository::FakeChangeRecordRepository;
    use crate::application::usecases::fixtures::{
        change_record, minutes_ago, owner_of, restricted_in,
    };

    fn usecase(
        records: Vec<ChangeRecord>,
        directory: FakeActorDirectory,
    ) -> GetChangeRecordUseCase {
        GetChangeRecordUseCase::new(
            Arc::new(FakeChangeRecordRepository::with(records)),
            Arc::new(directory),
        )
    }

    #[tokio::test]
    async fn returns_the_record_with_the_name_of_the_user_who_made_it() {
        let (company_id, user_id) = (Uuid::now_v7(), Uuid::now_v7());
        let record = change_record(Some(company_id), CallerKind::User(user_id), minutes_ago(1));
        let id = record.id();

        let response = usecase(
            vec![record.clone()],
            FakeActorDirectory::default().with_user(user_id, "Ana Souza"),
        )
        .handle(
            &restricted_in(company_id, &["change_record:read"]),
            GetChangeRecordRequest { id },
        )
        .await
        .unwrap();

        assert_eq!(response.data.record, record);
        assert_eq!(response.data.actor_name.as_deref(), Some("Ana Souza"));
    }

    #[tokio::test]
    async fn a_change_by_the_system_has_no_name() {
        let company_id = Uuid::now_v7();
        let record = change_record(Some(company_id), CallerKind::System, minutes_ago(1));
        let id = record.id();

        let response = usecase(vec![record], FakeActorDirectory::default())
            .handle(&owner_of(company_id), GetChangeRecordRequest { id })
            .await
            .unwrap();

        assert_eq!(response.data.actor_name, None);
    }

    #[tokio::test]
    async fn a_record_of_another_company_or_without_one_is_not_found() {
        let elsewhere = change_record(Some(Uuid::now_v7()), CallerKind::System, minutes_ago(1));
        let without_company = change_record(None, CallerKind::System, minutes_ago(1));
        let ids = [elsewhere.id(), without_company.id()];
        let usecase = usecase(
            vec![elsewhere, without_company],
            FakeActorDirectory::default(),
        );

        for id in ids {
            assert!(matches!(
                usecase
                    .handle(&owner_of(Uuid::now_v7()), GetChangeRecordRequest { id })
                    .await,
                Err(UseCaseError::NotFound("change_record"))
            ));
        }
    }

    #[tokio::test]
    async fn requires_change_record_read() {
        let company_id = Uuid::now_v7();
        let record = change_record(Some(company_id), CallerKind::System, minutes_ago(1));
        let id = record.id();

        assert!(matches!(
            usecase(vec![record], FakeActorDirectory::default())
                .handle(
                    &restricted_in(company_id, &["request_record:read"]),
                    GetChangeRecordRequest { id }
                )
                .await,
            Err(UseCaseError::Forbidden("change_record:read"))
        ));
    }
}
