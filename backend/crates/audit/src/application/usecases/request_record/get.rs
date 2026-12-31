use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use crate::application::ports::actor_directory::ActorDirectory;
use crate::application::repositories::traits::request_record_repository::RequestRecordRepository;
use crate::application::usecases::{Named, name_actors};
use crate::enterprise::entities::request_record::RequestRecord;

pub struct GetRequestRecordRequest {
    pub id: Uuid,
}

pub struct GetRequestRecordResponse {
    pub data: Named<RequestRecord>,
}

pub struct GetRequestRecordUseCase {
    request_record_repository: Arc<dyn RequestRecordRepository>,
    actor_directory: Arc<dyn ActorDirectory>,
}

impl GetRequestRecordUseCase {
    pub fn new(
        request_record_repository: Arc<dyn RequestRecordRepository>,
        actor_directory: Arc<dyn ActorDirectory>,
    ) -> Self {
        Self {
            request_record_repository,
            actor_directory,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: GetRequestRecordRequest,
    ) -> Result<GetRequestRecordResponse, UseCaseError> {
        actor.require("request_record:read")?;

        let record = self
            .request_record_repository
            .find_by_id(actor.company_id(), request.id)
            .await?
            .filter(|record| {
                actor.caller().assistant_connection_id().is_none() || !record.is_about_a_document()
            })
            .ok_or(UseCaseError::NotFound("request_record"))?;

        let data = name_actors(
            self.actor_directory.as_ref(),
            actor.company_id(),
            vec![record],
            RequestRecord::actor,
        )
        .await?
        .pop()
        .ok_or(UseCaseError::NotFound("request_record"))?;

        Ok(GetRequestRecordResponse { data })
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::CallerKind;

    use super::*;
    use crate::application::ports::fakes::actor_directory::FakeActorDirectory;
    use crate::application::repositories::fakes::request_record_repository::FakeRequestRecordRepository;
    use crate::application::usecases::fixtures::{
        minutes_ago, owner_of, request_record, request_record_fields, restricted_in,
    };

    fn usecase(
        records: Vec<RequestRecord>,
        directory: FakeActorDirectory,
    ) -> GetRequestRecordUseCase {
        GetRequestRecordUseCase::new(
            Arc::new(FakeRequestRecordRepository::with(records)),
            Arc::new(directory),
        )
    }

    #[tokio::test]
    async fn returns_the_record_with_the_name_of_the_user_who_made_it() {
        let (company_id, user_id) = (Uuid::now_v7(), Uuid::now_v7());
        let record = request_record(Some(company_id), CallerKind::User(user_id), minutes_ago(1));
        let id = record.id();

        let response = usecase(
            vec![record.clone()],
            FakeActorDirectory::default().with_user(user_id, "Ana Souza"),
        )
        .handle(&owner_of(company_id), GetRequestRecordRequest { id })
        .await
        .unwrap();

        assert_eq!(response.data.record, record);
        assert_eq!(response.data.actor_name.as_deref(), Some("Ana Souza"));
    }

    #[tokio::test]
    async fn the_name_of_an_integration_key_comes_from_the_company() {
        let (company_id, key_id) = (Uuid::now_v7(), Uuid::now_v7());
        let record = request_record(
            Some(company_id),
            CallerKind::Integration(key_id),
            minutes_ago(1),
        );
        let id = record.id();

        let response = usecase(
            vec![record],
            FakeActorDirectory::default().with_key(company_id, key_id, "Automação da balança"),
        )
        .handle(&owner_of(company_id), GetRequestRecordRequest { id })
        .await
        .unwrap();

        assert_eq!(
            response.data.actor_name.as_deref(),
            Some("Automação da balança")
        );
    }

    #[tokio::test]
    async fn an_anonymous_request_has_no_name_and_asks_nobody() {
        let company_id = Uuid::now_v7();
        let record = request_record(Some(company_id), CallerKind::Anonymous, minutes_ago(1));
        let id = record.id();
        let directory = Arc::new(FakeActorDirectory::default());

        let response = GetRequestRecordUseCase::new(
            Arc::new(FakeRequestRecordRepository::with(vec![record])),
            directory.clone(),
        )
        .handle(&owner_of(company_id), GetRequestRecordRequest { id })
        .await
        .unwrap();

        assert_eq!(response.data.actor_name, None);
        assert!(directory.calls().is_empty());
    }

    #[tokio::test]
    async fn a_record_of_another_company_is_not_found() {
        let record = request_record(Some(Uuid::now_v7()), CallerKind::Anonymous, minutes_ago(1));
        let id = record.id();

        assert!(matches!(
            usecase(vec![record], FakeActorDirectory::default())
                .handle(&owner_of(Uuid::now_v7()), GetRequestRecordRequest { id })
                .await,
            Err(UseCaseError::NotFound("request_record"))
        ));
    }

    #[tokio::test]
    async fn a_record_without_a_company_is_not_found() {
        let record = request_record(None, CallerKind::Anonymous, minutes_ago(1));
        let id = record.id();

        assert!(matches!(
            usecase(vec![record], FakeActorDirectory::default())
                .handle(&owner_of(Uuid::now_v7()), GetRequestRecordRequest { id })
                .await,
            Err(UseCaseError::NotFound("request_record"))
        ));
    }

    #[tokio::test]
    async fn a_member_with_request_record_read_reads_it() {
        let company_id = Uuid::now_v7();
        let record = request_record(Some(company_id), CallerKind::Anonymous, minutes_ago(1));
        let id = record.id();

        assert!(
            usecase(vec![record], FakeActorDirectory::default())
                .handle(
                    &restricted_in(company_id, &["request_record:read"]),
                    GetRequestRecordRequest { id }
                )
                .await
                .is_ok()
        );
    }

    #[tokio::test]
    async fn requires_request_record_read() {
        let company_id = Uuid::now_v7();
        let record = request_record(Some(company_id), CallerKind::Anonymous, minutes_ago(1));
        let id = record.id();

        assert!(matches!(
            usecase(vec![record], FakeActorDirectory::default())
                .handle(
                    &restricted_in(company_id, &["change_record:read"]),
                    GetRequestRecordRequest { id }
                )
                .await,
            Err(UseCaseError::Forbidden("request_record:read"))
        ));
    }

    #[tokio::test]
    async fn a_documents_record_is_not_found_through_an_assistant_connection() {
        let company_id = Uuid::now_v7();
        let mut fields = request_record_fields(
            Some(company_id),
            CallerKind::User(Uuid::now_v7()),
            minutes_ago(1),
        );
        fields.route = "/documents/{id}".to_owned();
        let id = fields.id;
        let usecase = usecase(
            vec![RequestRecord::new(fields).unwrap()],
            FakeActorDirectory::default(),
        );
        let owner = owner_of(company_id);
        let request = || GetRequestRecordRequest { id };
        assert!(usecase.handle(&owner, request()).await.is_ok());
        let through_assistant = owner.with_assistant_connection(Uuid::now_v7());
        assert!(matches!(
            usecase.handle(&through_assistant, request()).await,
            Err(UseCaseError::NotFound("request_record"))
        ));
    }
}
