use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::traits::change_record_repository::ChangeRecordRepository;
use crate::enterprise::entities::ChangeRecord;

pub(crate) struct GetChangeRecordRequest {
    pub(crate) id: Uuid,
}

pub(crate) struct GetChangeRecordResponse {
    pub(crate) data: ChangeRecord,
}

pub(crate) struct GetChangeRecordUseCase {
    change_record_repository: Arc<dyn ChangeRecordRepository>,
}

impl GetChangeRecordUseCase {
    pub(crate) fn new(change_record_repository: Arc<dyn ChangeRecordRepository>) -> Self {
        Self {
            change_record_repository,
        }
    }

    pub(crate) async fn handle(
        &self,
        actor: &Actor,
        request: GetChangeRecordRequest,
    ) -> Result<GetChangeRecordResponse, UseCaseError> {
        actor.require("change_record:read")?;

        let record = self
            .change_record_repository
            .find(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("change_record"))?;

        Ok(GetChangeRecordResponse { data: record })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::repositories::fakes::FakeAudit;
    use crate::application::usecases::support::{is_forbidden, is_not_found, owner, restricted};
    use crate::enterprise::entities::ChangeRecordFields;
    use crate::enterprise::entities::change_record::tests::fields;
    use crate::enterprise::value_objects::ActorKind;

    fn record(company_id: Option<Uuid>) -> ChangeRecord {
        ChangeRecord::new(ChangeRecordFields {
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
        fake.state().changes.push(record.clone());

        let response = GetChangeRecordUseCase::new(fake)
            .handle(
                &restricted(company_id, &["change_record:read"]),
                GetChangeRecordRequest { id: record.id() },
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
            .changes
            .extend([other.clone(), without.clone()]);
        let usecase = GetChangeRecordUseCase::new(fake);

        for id in [other.id(), without.id()] {
            let result = usecase
                .handle(&owner(company_id), GetChangeRecordRequest { id })
                .await;
            assert!(is_not_found(&result));
        }
    }

    #[tokio::test]
    async fn requires_the_read_permission() {
        let company_id = Uuid::now_v7();

        let result = GetChangeRecordUseCase::new(FakeAudit::new())
            .handle(
                &restricted(company_id, &["request_record:read"]),
                GetChangeRecordRequest { id: Uuid::now_v7() },
            )
            .await;

        assert!(is_forbidden(&result));
    }
}
