use std::collections::HashMap;
use std::sync::Arc;

use chrono::Utc;
use shared_kernel::{Actor, PageMeta, PageRequest, UseCaseError};
use uuid::Uuid;

use super::super::{actor_names, default_from};
use crate::application::ports::actor_directory::ActorDirectory;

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
    pub(crate) actor_names: HashMap<Uuid, String>,
}

pub(crate) struct ListRequestRecordsUseCase {
    request_record_repository: Arc<dyn RequestRecordRepository>,
    actor_directory: Arc<dyn ActorDirectory>,
}

impl ListRequestRecordsUseCase {
    pub(crate) fn new(
        request_record_repository: Arc<dyn RequestRecordRepository>,
        actor_directory: Arc<dyn ActorDirectory>,
    ) -> Self {
        Self {
            request_record_repository,
            actor_directory,
        }
    }

    pub(crate) async fn handle(
        &self,
        actor: &Actor,
        request: ListRequestRecordsRequest,
    ) -> Result<ListRequestRecordsResponse, UseCaseError> {
        actor.require("request_record:read")?;

        let mut filter = request.filter;
        filter.from = default_from(filter.from, filter.to, Utc::now());
        let page = self
            .request_record_repository
            .list(actor.company_id(), &filter, &request.page)
            .await?;
        let actor_names = actor_names(
            self.actor_directory.as_ref(),
            page.items.iter().map(|record| {
                (
                    record.company_id().unwrap_or(actor.company_id()),
                    record.actor_kind(),
                    record.actor_id(),
                )
            }),
        )
        .await?;
        let data = if actor.is_owner() {
            page.items
        } else {
            page.items.iter().map(RequestRecord::masked).collect()
        };

        Ok(ListRequestRecordsResponse {
            data,
            meta: PageMeta::new(&request.page, page.total),
            actor_names,
        })
    }
}

#[cfg(test)]
mod tests {
    use chrono::{Duration, Utc};
    use uuid::Uuid;

    use super::*;
    use crate::application::ports::fakes::FakeActorDirectory;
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

        let response = ListRequestRecordsUseCase::new(fake, FakeActorDirectory::new())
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

        let response = ListRequestRecordsUseCase::new(fake, FakeActorDirectory::new())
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

        let response = ListRequestRecordsUseCase::new(fake, FakeActorDirectory::new())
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
        let result = ListRequestRecordsUseCase::new(FakeAudit::new(), FakeActorDirectory::new())
            .handle(
                &restricted(Uuid::now_v7(), &[]),
                request(RequestRecordFilter::default()),
            )
            .await;

        assert!(is_forbidden(&result));
    }

    #[tokio::test]
    async fn without_a_period_lists_the_last_ninety_days() {
        let fake = FakeAudit::new();
        let company_id = Uuid::now_v7();
        let recent = record(Some(company_id), 200, 60 * 24 * 89);
        let old = record(Some(company_id), 200, 60 * 24 * 91);
        fake.state().requests.extend([recent.clone(), old]);
        let usecase = ListRequestRecordsUseCase::new(fake, FakeActorDirectory::new());

        let response = usecase
            .handle(&owner(company_id), request(RequestRecordFilter::default()))
            .await
            .unwrap();
        let only_to = usecase
            .handle(
                &owner(company_id),
                request(RequestRecordFilter {
                    to: Some(Utc::now()),
                    ..RequestRecordFilter::default()
                }),
            )
            .await
            .unwrap();

        assert_eq!(response.data.len(), 1);
        assert_eq!(response.data[0].id(), recent.id());
        assert_eq!(only_to.data.len(), 2);
    }

    #[tokio::test]
    async fn masks_the_ip_and_the_browser_and_names_the_actor() {
        let fake = FakeAudit::new();
        let directory = FakeActorDirectory::new();
        let company_id = Uuid::now_v7();
        let user_id = Uuid::now_v7();
        directory.add_user(company_id, user_id, "Ana Souza");
        let stored = RequestRecord::new(RequestRecordFields {
            company_id: Some(company_id),
            ..fields(ActorKind::User, Some(user_id))
        })
        .unwrap();
        fake.state().requests.push(stored.clone());
        let usecase = ListRequestRecordsUseCase::new(fake, directory);

        let restricted = usecase
            .handle(
                &restricted(company_id, &["request_record:read"]),
                request(RequestRecordFilter::default()),
            )
            .await
            .unwrap();
        let owner = usecase
            .handle(&owner(company_id), request(RequestRecordFilter::default()))
            .await
            .unwrap();

        assert_eq!(restricted.data[0].ip(), Some("[masked]"));
        assert_eq!(restricted.data[0].user_agent(), Some("[masked]"));
        assert_eq!(restricted.actor_names[&user_id], "Ana Souza");
        assert_eq!(owner.data[0], stored);
        assert_eq!(owner.actor_names[&user_id], "Ana Souza");
    }
}
