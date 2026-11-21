use std::sync::Arc;

use shared_kernel::{Actor, PageMeta, PageRequest, UseCaseError};

use crate::application::repositories::traits::change_record_repository::{
    ChangeRecordFilter, ChangeRecordRepository,
};
use crate::enterprise::entities::ChangeRecord;

pub(crate) struct ListChangeRecordsRequest {
    pub(crate) filter: ChangeRecordFilter,
    pub(crate) page: PageRequest,
}

pub(crate) struct ListChangeRecordsResponse {
    pub(crate) data: Vec<ChangeRecord>,
    pub(crate) meta: PageMeta,
}

pub(crate) struct ListChangeRecordsUseCase {
    change_record_repository: Arc<dyn ChangeRecordRepository>,
}

impl ListChangeRecordsUseCase {
    pub(crate) fn new(change_record_repository: Arc<dyn ChangeRecordRepository>) -> Self {
        Self {
            change_record_repository,
        }
    }

    pub(crate) async fn handle(
        &self,
        actor: &Actor,
        request: ListChangeRecordsRequest,
    ) -> Result<ListChangeRecordsResponse, UseCaseError> {
        actor.require("change_record:read")?;

        let page = self
            .change_record_repository
            .list(actor.company_id(), &request.filter, &request.page)
            .await?;

        Ok(ListChangeRecordsResponse {
            data: page.items,
            meta: PageMeta::new(&request.page, page.total),
        })
    }
}

#[cfg(test)]
mod tests {
    use chrono::{Duration, Utc};
    use uuid::Uuid;

    use super::*;
    use crate::application::repositories::fakes::FakeAudit;
    use crate::application::usecases::support::{is_forbidden, owner, restricted};
    use crate::enterprise::entities::ChangeRecordFields;
    use crate::enterprise::entities::change_record::tests::fields;
    use crate::enterprise::value_objects::ActorKind;

    fn record(company_id: Option<Uuid>, entity: &str, minutes_ago: i64) -> ChangeRecord {
        ChangeRecord::new(ChangeRecordFields {
            company_id,
            entity: entity.into(),
            occurred_at: Utc::now() - Duration::minutes(minutes_ago),
            ..fields(ActorKind::System, None)
        })
        .unwrap()
    }

    fn request(filter: ChangeRecordFilter) -> ListChangeRecordsRequest {
        ListChangeRecordsRequest {
            filter,
            page: PageRequest::new(None, None).unwrap(),
        }
    }

    #[tokio::test]
    async fn lists_only_the_companys_records_newest_first() {
        let fake = FakeAudit::new();
        let company_id = Uuid::now_v7();
        let older = record(Some(company_id), "partner", 10);
        let newer = record(Some(company_id), "partner", 1);
        fake.state().changes.extend([
            older.clone(),
            newer.clone(),
            record(Some(Uuid::now_v7()), "partner", 1),
            record(None, "user", 1),
        ]);

        let response = ListChangeRecordsUseCase::new(fake)
            .handle(
                &restricted(company_id, &["change_record:read"]),
                request(ChangeRecordFilter::default()),
            )
            .await
            .unwrap();

        let ids: Vec<Uuid> = response.data.iter().map(ChangeRecord::id).collect();
        assert_eq!(ids, vec![newer.id(), older.id()]);
        assert_eq!(response.meta.total, 2);
    }

    #[tokio::test]
    async fn passes_the_filters_to_the_repository() {
        let fake = FakeAudit::new();
        let company_id = Uuid::now_v7();
        let movement = record(Some(company_id), "movement", 1);
        fake.state()
            .changes
            .extend([movement.clone(), record(Some(company_id), "partner", 1)]);

        let response = ListChangeRecordsUseCase::new(fake)
            .handle(
                &owner(company_id),
                request(ChangeRecordFilter {
                    entity: Some("movement".into()),
                    entity_id: Some(movement.entity_id()),
                    ..ChangeRecordFilter::default()
                }),
            )
            .await
            .unwrap();

        assert_eq!(response.data.len(), 1);
        assert_eq!(response.data[0].id(), movement.id());
    }

    #[tokio::test]
    async fn requires_the_read_permission() {
        let result = ListChangeRecordsUseCase::new(FakeAudit::new())
            .handle(
                &restricted(Uuid::now_v7(), &["request_record:read"]),
                request(ChangeRecordFilter::default()),
            )
            .await;

        assert!(is_forbidden(&result));
    }
}
