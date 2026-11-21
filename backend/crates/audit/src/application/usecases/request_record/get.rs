use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::traits::request_record_repository::RequestRecordRepository;
use crate::enterprise::entities::RequestRecord;

pub(crate) struct GetRequestRecordRequest {
    pub(crate) id: Uuid,
}

pub(crate) struct GetRequestRecordResponse {
    pub(crate) data: RequestRecord,
}

pub(crate) struct GetRequestRecordUseCase {
    request_record_repository: Arc<dyn RequestRecordRepository>,
}

impl GetRequestRecordUseCase {
    pub(crate) fn new(request_record_repository: Arc<dyn RequestRecordRepository>) -> Self {
        Self {
            request_record_repository,
        }
    }

    pub(crate) async fn handle(
        &self,
        actor: &Actor,
        request: GetRequestRecordRequest,
    ) -> Result<GetRequestRecordResponse, UseCaseError> {
        actor.require("request_record:read")?;

        let record = self
            .request_record_repository
            .find(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("request_record"))?;

        Ok(GetRequestRecordResponse { data: record })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::repositories::fakes::FakeAudit;
    use crate::application::usecases::support::{is_forbidden, is_not_found, owner, restricted};
    use crate::enterprise::entities::RequestRecordFields;
    use crate::enterprise::entities::request_record::tests::fields;
    use crate::enterprise::value_objects::ActorKind;

    fn record(company_id: Option<Uuid>) -> RequestRecord {
        RequestRecord::new(RequestRecordFields {
            company_id,
            ..fields(ActorKind::Anonymous, None)
        })
        .unwrap()
    }

    #[tokio::test]
    async fn returns_a_record_of_the_company() {
        let fake = FakeAudit::new();
        let company_id = Uuid::now_v7();
        let record = record(Some(company_id));
        fake.state().requests.push(record.clone());

        let response = GetRequestRecordUseCase::new(fake)
            .handle(
                &restricted(company_id, &["request_record:read"]),
                GetRequestRecordRequest { id: record.id() },
            )
            .await
            .unwrap();

        assert_eq!(response.data.id(), record.id());
    }

    #[tokio::test]
    async fn a_record_of_another_company_or_without_one_is_not_found() {
        let fake = FakeAudit::new();
        let company_id = Uuid::now_v7();
        let other = record(Some(Uuid::now_v7()));
        let without = record(None);
        fake.state()
            .requests
            .extend([other.clone(), without.clone()]);
        let usecase = GetRequestRecordUseCase::new(fake);

        for id in [other.id(), without.id()] {
            let result = usecase
                .handle(&owner(company_id), GetRequestRecordRequest { id })
                .await;
            assert!(is_not_found(&result));
        }
    }

    #[tokio::test]
    async fn requires_the_read_permission() {
        let company_id = Uuid::now_v7();

        let result = GetRequestRecordUseCase::new(FakeAudit::new())
            .handle(
                &restricted(company_id, &["change_record:read"]),
                GetRequestRecordRequest { id: Uuid::now_v7() },
            )
            .await;

        assert!(is_forbidden(&result));
    }
}
