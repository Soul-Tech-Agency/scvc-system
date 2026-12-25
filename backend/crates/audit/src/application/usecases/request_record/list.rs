use std::sync::Arc;

use chrono::{DateTime, Utc};
use shared_kernel::{Actor, PageMeta, PageRequest, UseCaseError};
use uuid::Uuid;

use crate::application::ports::actor_directory::ActorDirectory;
use crate::application::repositories::traits::request_record_repository::{
    RequestRecordFilter, RequestRecordRepository,
};
use crate::application::usecases::{Named, name_actors};
use crate::enterprise::entities::request_record::RequestRecord;
use crate::enterprise::value_objects::filter;
use crate::enterprise::value_objects::period::Period;

pub struct ListRequestRecordsRequest {
    pub page: Option<u32>,
    pub per_page: Option<u32>,
    pub from: Option<DateTime<Utc>>,
    pub to: Option<DateTime<Utc>>,
    pub actor_id: Option<Uuid>,
    pub route: Option<String>,
    pub method: Option<String>,
    pub status: Option<u16>,
    pub assistant_connection_id: Option<Uuid>,
}

pub struct ListRequestRecordsResponse {
    pub data: Vec<Named<RequestRecord>>,
    pub meta: PageMeta,
}

pub struct ListRequestRecordsUseCase {
    request_record_repository: Arc<dyn RequestRecordRepository>,
    actor_directory: Arc<dyn ActorDirectory>,
}

impl ListRequestRecordsUseCase {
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
        request: ListRequestRecordsRequest,
    ) -> Result<ListRequestRecordsResponse, UseCaseError> {
        actor.require("request_record:read")?;
        let page = PageRequest::new(request.page, request.per_page)?;
        let filter = RequestRecordFilter {
            period: Period::new(request.from, request.to)?,
            actor_id: request.actor_id,
            route: filter::text("route", request.route.as_deref())?,
            method: filter::method(request.method.as_deref())?,
            status: filter::status(request.status)?,
            assistant_connection_id: request.assistant_connection_id,
            without_documents: actor.caller().assistant_connection_id().is_some(),
        };

        let records = self
            .request_record_repository
            .list(actor.company_id(), &filter, &page)
            .await?;
        let data = name_actors(
            self.actor_directory.as_ref(),
            actor.company_id(),
            records.items,
            RequestRecord::actor,
        )
        .await?;

        Ok(ListRequestRecordsResponse {
            data,
            meta: PageMeta::new(&page, records.total),
        })
    }
}

#[cfg(test)]
mod tests {
    use chrono::TimeDelta;
    use shared_kernel::{CallerKind, DomainError};

    use super::*;
    use crate::application::ports::fakes::actor_directory::FakeActorDirectory;
    use crate::application::repositories::fakes::request_record_repository::FakeRequestRecordRepository;
    use crate::application::usecases::fixtures::{
        minutes_ago, owner_of, request_record, request_record_fields, restricted_in,
    };

    fn everything() -> ListRequestRecordsRequest {
        ListRequestRecordsRequest {
            page: None,
            per_page: None,
            from: None,
            to: None,
            actor_id: None,
            route: None,
            method: None,
            status: None,
            assistant_connection_id: None,
        }
    }

    fn usecase(
        records: Vec<RequestRecord>,
        directory: FakeActorDirectory,
    ) -> ListRequestRecordsUseCase {
        ListRequestRecordsUseCase::new(
            Arc::new(FakeRequestRecordRepository::with(records)),
            Arc::new(directory),
        )
    }

    async fn ids(
        usecase: &ListRequestRecordsUseCase,
        actor: &Actor,
        request: ListRequestRecordsRequest,
    ) -> Vec<Uuid> {
        usecase
            .handle(actor, request)
            .await
            .unwrap()
            .data
            .iter()
            .map(|named| named.record.id())
            .collect()
    }

    fn invalid_field(result: Result<ListRequestRecordsResponse, UseCaseError>) -> &'static str {
        match result {
            Err(UseCaseError::Domain(DomainError::Invalid { field, .. })) => field,
            Err(other) => panic!("expected invalid, got {other:?}"),
            Ok(_) => panic!("expected invalid, got a list"),
        }
    }

    #[tokio::test]
    async fn lists_only_the_records_of_the_company_newest_first() {
        let company_id = Uuid::now_v7();
        let older = request_record(Some(company_id), CallerKind::Anonymous, minutes_ago(10));
        let newer = request_record(Some(company_id), CallerKind::Anonymous, minutes_ago(1));
        let elsewhere = request_record(Some(Uuid::now_v7()), CallerKind::Anonymous, minutes_ago(1));
        let without_company = request_record(None, CallerKind::Anonymous, minutes_ago(1));
        let expected = vec![newer.id(), older.id()];
        let usecase = usecase(
            vec![older, newer, elsewhere, without_company],
            FakeActorDirectory::default(),
        );

        let response = usecase
            .handle(&owner_of(company_id), everything())
            .await
            .unwrap();

        let listed: Vec<Uuid> = response
            .data
            .iter()
            .map(|named| named.record.id())
            .collect();
        assert_eq!(listed, expected);
        assert_eq!(response.meta.total, 2);
    }

    #[tokio::test]
    async fn records_at_the_same_instant_are_ordered_by_id() {
        let company_id = Uuid::now_v7();
        let at = minutes_ago(1);
        let first = request_record(Some(company_id), CallerKind::Anonymous, at);
        let second = request_record(Some(company_id), CallerKind::Anonymous, at);
        let expected = vec![second.id(), first.id()];

        assert_eq!(
            ids(
                &usecase(vec![first, second], FakeActorDirectory::default()),
                &owner_of(company_id),
                everything()
            )
            .await,
            expected
        );
    }

    #[tokio::test]
    async fn embeds_the_names_of_users_and_keys_asking_each_directory_once() {
        let (company_id, ana, key) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
        let records = vec![
            request_record(Some(company_id), CallerKind::User(ana), minutes_ago(4)),
            request_record(Some(company_id), CallerKind::User(ana), minutes_ago(3)),
            request_record(
                Some(company_id),
                CallerKind::Integration(key),
                minutes_ago(2),
            ),
            request_record(Some(company_id), CallerKind::Anonymous, minutes_ago(1)),
        ];
        let directory = Arc::new(
            FakeActorDirectory::default()
                .with_user(ana, "Ana Souza")
                .with_key(company_id, key, "Automação da balança"),
        );

        let response = ListRequestRecordsUseCase::new(
            Arc::new(FakeRequestRecordRepository::with(records)),
            directory.clone(),
        )
        .handle(&owner_of(company_id), everything())
        .await
        .unwrap();

        let names: Vec<Option<&str>> = response
            .data
            .iter()
            .map(|named| named.actor_name.as_deref())
            .collect();
        assert_eq!(
            names,
            [
                None,
                Some("Automação da balança"),
                Some("Ana Souza"),
                Some("Ana Souza")
            ]
        );
        assert_eq!(directory.calls(), [vec![ana], vec![key]]);
    }

    #[tokio::test]
    async fn a_user_the_directory_does_not_know_has_no_name() {
        let company_id = Uuid::now_v7();
        let records = vec![request_record(
            Some(company_id),
            CallerKind::User(Uuid::now_v7()),
            minutes_ago(1),
        )];

        let response = usecase(records, FakeActorDirectory::default())
            .handle(&owner_of(company_id), everything())
            .await
            .unwrap();

        assert_eq!(response.data[0].actor_name, None);
    }

    #[tokio::test]
    async fn filters_by_a_period_with_both_ends_included() {
        let company_id = Uuid::now_v7();
        let (start, end) = (minutes_ago(30), minutes_ago(10));
        let before = request_record(
            Some(company_id),
            CallerKind::Anonymous,
            start - TimeDelta::seconds(1),
        );
        let at_start = request_record(Some(company_id), CallerKind::Anonymous, start);
        let at_end = request_record(Some(company_id), CallerKind::Anonymous, end);
        let after = request_record(
            Some(company_id),
            CallerKind::Anonymous,
            end + TimeDelta::seconds(1),
        );
        let expected = vec![at_end.id(), at_start.id()];
        let usecase = usecase(
            vec![before, at_start, at_end, after],
            FakeActorDirectory::default(),
        );

        let mut request = everything();
        request.from = Some(start);
        request.to = Some(end);

        assert_eq!(
            ids(&usecase, &owner_of(company_id), request).await,
            expected
        );
    }

    #[tokio::test]
    async fn filters_by_the_assistant_connection_that_made_the_request() {
        let (company_id, connection_id) = (Uuid::now_v7(), Uuid::now_v7());
        let mut fields = request_record_fields(
            Some(company_id),
            CallerKind::User(Uuid::now_v7()),
            minutes_ago(1),
        );
        fields.assistant_connection_id = Some(connection_id);
        let target = RequestRecord::new(fields).unwrap();
        let by_hand = request_record(
            Some(company_id),
            CallerKind::User(Uuid::now_v7()),
            minutes_ago(2),
        );
        let expected = vec![target.id()];
        let usecase = usecase(vec![target, by_hand], FakeActorDirectory::default());

        let found = ids(
            &usecase,
            &owner_of(company_id),
            ListRequestRecordsRequest {
                assistant_connection_id: Some(connection_id),
                ..everything()
            },
        )
        .await;

        assert_eq!(found, expected);
    }

    #[tokio::test]
    async fn filters_by_actor_route_method_and_status() {
        let (company_id, ana) = (Uuid::now_v7(), Uuid::now_v7());
        let mut fields =
            request_record_fields(Some(company_id), CallerKind::User(ana), minutes_ago(1));
        fields.method = "DELETE".to_string();
        fields.route = "/partners/{id}".to_string();
        fields.status = 403;
        let target = RequestRecord::new(fields).unwrap();
        let other_actor = request_record(
            Some(company_id),
            CallerKind::User(Uuid::now_v7()),
            minutes_ago(2),
        );
        let other_route = request_record(Some(company_id), CallerKind::User(ana), minutes_ago(3));
        let expected = vec![target.id()];
        let usecase = usecase(
            vec![target, other_actor, other_route],
            FakeActorDirectory::default(),
        );
        let actor = owner_of(company_id);

        for request in [
            ListRequestRecordsRequest {
                actor_id: Some(ana),
                route: Some(" /partners/{id} ".to_string()),
                ..everything()
            },
            ListRequestRecordsRequest {
                method: Some("delete".to_string()),
                ..everything()
            },
            ListRequestRecordsRequest {
                status: Some(403),
                ..everything()
            },
        ] {
            assert_eq!(ids(&usecase, &actor, request).await, expected);
        }
    }

    #[tokio::test]
    async fn paginates_without_repeating_or_losing_rows() {
        let company_id = Uuid::now_v7();
        let records: Vec<RequestRecord> = (0..5)
            .map(|minutes| {
                request_record(
                    Some(company_id),
                    CallerKind::Anonymous,
                    minutes_ago(minutes),
                )
            })
            .collect();
        let expected: Vec<Uuid> = records.iter().map(RequestRecord::id).collect();
        let usecase = usecase(records, FakeActorDirectory::default());
        let mut seen = Vec::new();

        for page in 1..=3 {
            let response = usecase
                .handle(
                    &owner_of(company_id),
                    ListRequestRecordsRequest {
                        page: Some(page),
                        per_page: Some(2),
                        ..everything()
                    },
                )
                .await
                .unwrap();
            assert_eq!(response.meta.total, 5);
            assert_eq!(response.meta.page, page);
            seen.extend(response.data.iter().map(|named| named.record.id()));
        }

        assert_eq!(seen, expected);
    }

    #[tokio::test]
    async fn rejects_an_invalid_page_period_or_filter() {
        let company_id = Uuid::now_v7();
        let usecase = usecase(Vec::new(), FakeActorDirectory::default());
        let actor = owner_of(company_id);

        for (request, field) in [
            (
                ListRequestRecordsRequest {
                    page: Some(0),
                    ..everything()
                },
                "page",
            ),
            (
                ListRequestRecordsRequest {
                    per_page: Some(101),
                    ..everything()
                },
                "per_page",
            ),
            (
                ListRequestRecordsRequest {
                    from: Some(minutes_ago(1)),
                    to: Some(minutes_ago(2)),
                    ..everything()
                },
                "to",
            ),
            (
                ListRequestRecordsRequest {
                    route: Some("/a".repeat(101)),
                    ..everything()
                },
                "route",
            ),
            (
                ListRequestRecordsRequest {
                    method: Some("GET /".to_string()),
                    ..everything()
                },
                "method",
            ),
            (
                ListRequestRecordsRequest {
                    status: Some(700),
                    ..everything()
                },
                "status",
            ),
        ] {
            assert_eq!(invalid_field(usecase.handle(&actor, request).await), field);
        }
    }

    #[tokio::test]
    async fn a_member_with_request_record_read_lists_them() {
        let company_id = Uuid::now_v7();

        assert!(
            usecase(Vec::new(), FakeActorDirectory::default())
                .handle(
                    &restricted_in(company_id, &["request_record:read"]),
                    everything()
                )
                .await
                .is_ok()
        );
    }

    #[tokio::test]
    async fn requires_request_record_read_before_anything_else() {
        let company_id = Uuid::now_v7();

        assert!(matches!(
            usecase(Vec::new(), FakeActorDirectory::default())
                .handle(
                    &restricted_in(company_id, &["change_record:read"]),
                    ListRequestRecordsRequest {
                        page: Some(0),
                        ..everything()
                    }
                )
                .await,
            Err(UseCaseError::Forbidden("request_record:read"))
        ));
    }
}
