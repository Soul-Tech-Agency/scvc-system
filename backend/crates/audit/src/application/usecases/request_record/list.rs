use std::sync::Arc;

use shared_kernel::{Actor, PageMeta, PageRequest, UseCaseError};

use crate::application::repositories::traits::request_record_repository::{
    RequestRecordFilter, RequestRecordRepository,
};
use crate::enterprise::entities::RequestRecord;

pub(crate) struct ListRequestRecordsRequest {
    pub(crate) filter: RequestRecordFilter,
    pub(crate) page: PageRequest,
}

pub(crate) struct ListRequestRecordsResponse {
    pub(crate) data: Vec<RequestRecord>,
    pub(crate) meta: PageMeta,
}

pub(crate) struct ListRequestRecordsUseCase {
    request_record_repository: Arc<dyn RequestRecordRepository>,
}

impl ListRequestRecordsUseCase {
    pub(crate) fn new(request_record_repository: Arc<dyn RequestRecordRepository>) -> Self {
        Self {
            request_record_repository,
        }
    }

    pub(crate) async fn handle(
        &self,
        actor: &Actor,
        request: ListRequestRecordsRequest,
    ) -> Result<ListRequestRecordsResponse, UseCaseError> {
        actor.require("request_record:read")?;

        let page = self
            .request_record_repository
            .list(actor.company_id(), &request.filter, &request.page)
            .await?;

        Ok(ListRequestRecordsResponse {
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
    use crate::enterprise::entities::RequestRecordFields;
    use crate::enterprise::entities::request_record::tests::fields;
    use crate::enterprise::value_objects::ActorKind;

    fn record(company_id: Option<Uuid>, status: i16, minutes_ago: i64) -> RequestRecord {
        RequestRecord::new(RequestRecordFields {
            company_id,
            status,
            occurred_at: Utc::now() - Duration::minutes(minutes_ago),
            ..fields(ActorKind::Anonymous, None)
        })
        .unwrap()
    }

    fn request(filter: RequestRecordFilter) -> ListRequestRecordsRequest {
        ListRequestRecordsRequest {
            filter,
            page: PageRequest::new(None, None).unwrap(),
        }
    }

    #[tokio::test]
    async fn lists_only_the_companys_records_newest_first() {
        let fake = FakeAudit::new();
        let company_id = Uuid::now_v7();
        let older = record(Some(company_id), 200, 10);
        let newer = record(Some(company_id), 200, 1);
        fake.state().requests.extend([
            older.clone(),
            newer.clone(),
            record(Some(Uuid::now_v7()), 200, 1),
            record(None, 200, 1),
        ]);

        let response = ListRequestRecordsUseCase::new(fake)
            .handle(
                &restricted(company_id, &["request_record:read"]),
                request(RequestRecordFilter::default()),
            )
            .await
            .unwrap();

        let ids: Vec<Uuid> = response.data.iter().map(RequestRecord::id).collect();
        assert_eq!(ids, vec![newer.id(), older.id()]);
        assert_eq!(response.meta.total, 2);
    }

    #[tokio::test]
    async fn passes_the_filters_to_the_repository() {
        let fake = FakeAudit::new();
        let company_id = Uuid::now_v7();
        let failed = record(Some(company_id), 500, 1);
        fake.state()
            .requests
            .extend([failed.clone(), record(Some(company_id), 200, 1)]);

        let response = ListRequestRecordsUseCase::new(fake)
            .handle(
                &owner(company_id),
                request(RequestRecordFilter {
                    status: Some(500),
                    from: Some(Utc::now() - Duration::minutes(5)),
                    ..RequestRecordFilter::default()
                }),
            )
            .await
            .unwrap();

        assert_eq!(response.data.len(), 1);
        assert_eq!(response.data[0].id(), failed.id());
    }

    #[tokio::test]
    async fn filters_by_request_id() {
        let fake = FakeAudit::new();
        let company_id = Uuid::now_v7();
        let wanted = record(Some(company_id), 200, 1);
        fake.state()
            .requests
            .extend([wanted.clone(), record(Some(company_id), 200, 2)]);

        let response = ListRequestRecordsUseCase::new(fake)
            .handle(
                &owner(company_id),
                request(RequestRecordFilter {
                    request_id: Some(wanted.request_id()),
                    ..RequestRecordFilter::default()
                }),
            )
            .await
            .unwrap();

        assert_eq!(response.data.len(), 1);
        assert_eq!(response.data[0].id(), wanted.id());
        assert_eq!(response.meta.total, 1);
    }

    #[tokio::test]
    async fn requires_the_read_permission() {
        let result = ListRequestRecordsUseCase::new(FakeAudit::new())
            .handle(
                &restricted(Uuid::now_v7(), &[]),
                request(RequestRecordFilter::default()),
            )
            .await;

        assert!(is_forbidden(&result));
    }
}
