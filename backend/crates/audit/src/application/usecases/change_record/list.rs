use std::sync::Arc;

use chrono::{DateTime, Utc};
use shared_kernel::{Actor, PageMeta, PageRequest, UseCaseError};
use uuid::Uuid;

use super::as_read_by;
use crate::application::ports::actor_directory::ActorDirectory;
use crate::application::ports::pay_directory::PayDirectory;
use crate::application::repositories::traits::change_record_repository::{
    ChangeRecordFilter, ChangeRecordRepository,
};
use crate::application::usecases::{Named, name_actors};
use crate::enterprise::entities::change_record::ChangeRecord;
use crate::enterprise::value_objects::filter;
use crate::enterprise::value_objects::period::Period;

pub struct ListChangeRecordsRequest {
    pub page: Option<u32>,
    pub per_page: Option<u32>,
    pub from: Option<DateTime<Utc>>,
    pub to: Option<DateTime<Utc>>,
    pub actor_id: Option<Uuid>,
    pub action: Option<String>,
    pub entity: Option<String>,
    pub entity_id: Option<Uuid>,
    pub request_id: Option<Uuid>,
    pub assistant_connection_id: Option<Uuid>,
}

pub struct ListChangeRecordsResponse {
    pub data: Vec<Named<ChangeRecord>>,
    pub meta: PageMeta,
}

pub struct ListChangeRecordsUseCase {
    change_record_repository: Arc<dyn ChangeRecordRepository>,
    actor_directory: Arc<dyn ActorDirectory>,
    pay_directory: Arc<dyn PayDirectory>,
}

impl ListChangeRecordsUseCase {
    pub fn new(
        change_record_repository: Arc<dyn ChangeRecordRepository>,
        actor_directory: Arc<dyn ActorDirectory>,
        pay_directory: Arc<dyn PayDirectory>,
    ) -> Self {
        Self {
            change_record_repository,
            actor_directory,
            pay_directory,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ListChangeRecordsRequest,
    ) -> Result<ListChangeRecordsResponse, UseCaseError> {
        actor.require("change_record:read")?;
        let page = PageRequest::new(request.page, request.per_page)?;
        let filter = ChangeRecordFilter {
            period: Period::new(request.from, request.to)?,
            actor_id: request.actor_id,
            action: filter::text("action", request.action.as_deref())?,
            entity: filter::text("entity", request.entity.as_deref())?,
            entity_id: request.entity_id,
            request_id: request.request_id,
            assistant_connection_id: request.assistant_connection_id,
            without_documents: actor.caller().assistant_connection_id().is_some(),
        };

        let records = self
            .change_record_repository
            .list(actor.company_id(), &filter, &page)
            .await?;
        let data = name_actors(
            self.actor_directory.as_ref(),
            actor.company_id(),
            as_read_by(actor, self.pay_directory.as_ref(), records.items).await?,
            ChangeRecord::actor,
        )
        .await?;

        Ok(ListChangeRecordsResponse {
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
    use crate::application::ports::fakes::pay_directory::FakePayDirectory;
    use crate::application::repositories::fakes::change_record_repository::FakeChangeRecordRepository;
    use crate::application::usecases::fixtures::{
        change_record, change_record_fields, minutes_ago, movement_line, movement_record, owner_of,
        payment_account_record, restricted_in,
    };
    use crate::enterprise::entities::change_record::RESTRICTED;

    fn everything() -> ListChangeRecordsRequest {
        ListChangeRecordsRequest {
            page: None,
            per_page: None,
            from: None,
            to: None,
            actor_id: None,
            action: None,
            entity: None,
            entity_id: None,
            request_id: None,
            assistant_connection_id: None,
        }
    }

    fn usecase(
        records: Vec<ChangeRecord>,
        directory: FakeActorDirectory,
    ) -> ListChangeRecordsUseCase {
        ListChangeRecordsUseCase::new(
            Arc::new(FakeChangeRecordRepository::with(records)),
            Arc::new(directory),
            Arc::new(FakePayDirectory::default()),
        )
    }

    async fn ids(
        usecase: &ListChangeRecordsUseCase,
        actor: &Actor,
        request: ListChangeRecordsRequest,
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

    #[tokio::test]
    async fn lists_only_the_records_of_the_company_newest_first() {
        let company_id = Uuid::now_v7();
        let older = change_record(Some(company_id), CallerKind::System, minutes_ago(10));
        let newer = change_record(Some(company_id), CallerKind::System, minutes_ago(1));
        let elsewhere = change_record(Some(Uuid::now_v7()), CallerKind::System, minutes_ago(1));
        let without_company = change_record(None, CallerKind::System, minutes_ago(1));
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
    async fn embeds_the_names_of_the_users_and_keys_who_made_the_changes() {
        let (company_id, ana, key) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
        let records = vec![
            change_record(Some(company_id), CallerKind::User(ana), minutes_ago(3)),
            change_record(
                Some(company_id),
                CallerKind::Integration(key),
                minutes_ago(2),
            ),
            change_record(Some(company_id), CallerKind::System, minutes_ago(1)),
        ];

        let response = usecase(
            records,
            FakeActorDirectory::default()
                .with_user(ana, "Ana Souza")
                .with_key(company_id, key, "Automação da balança"),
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
            [None, Some("Automação da balança"), Some("Ana Souza")]
        );
    }

    #[tokio::test]
    async fn filters_by_a_period_with_both_ends_included() {
        let company_id = Uuid::now_v7();
        let (start, end) = (minutes_ago(30), minutes_ago(10));
        let records = vec![
            change_record(
                Some(company_id),
                CallerKind::System,
                start - TimeDelta::seconds(1),
            ),
            change_record(Some(company_id), CallerKind::System, start),
            change_record(Some(company_id), CallerKind::System, end),
            change_record(
                Some(company_id),
                CallerKind::System,
                end + TimeDelta::seconds(1),
            ),
        ];
        let expected = vec![records[2].id(), records[1].id()];
        let usecase = usecase(records, FakeActorDirectory::default());

        assert_eq!(
            ids(
                &usecase,
                &owner_of(company_id),
                ListChangeRecordsRequest {
                    from: Some(start),
                    to: Some(end),
                    ..everything()
                }
            )
            .await,
            expected
        );
    }

    #[tokio::test]
    async fn filters_by_the_assistant_connection_that_made_the_change() {
        let (company_id, connection_id) = (Uuid::now_v7(), Uuid::now_v7());
        let mut fields = change_record_fields(
            Some(company_id),
            CallerKind::User(Uuid::now_v7()),
            minutes_ago(1),
        );
        fields.assistant_connection_id = Some(connection_id);
        let target = ChangeRecord::new(fields).unwrap();
        let by_hand = change_record(
            Some(company_id),
            CallerKind::User(Uuid::now_v7()),
            minutes_ago(2),
        );
        let mut fields = change_record_fields(
            Some(company_id),
            CallerKind::User(Uuid::now_v7()),
            minutes_ago(3),
        );
        fields.assistant_connection_id = Some(Uuid::now_v7());
        let other_connection = ChangeRecord::new(fields).unwrap();
        let expected = vec![target.id()];
        let usecase = usecase(
            vec![target, by_hand, other_connection],
            FakeActorDirectory::default(),
        );

        let found = ids(
            &usecase,
            &owner_of(company_id),
            ListChangeRecordsRequest {
                assistant_connection_id: Some(connection_id),
                ..everything()
            },
        )
        .await;

        assert_eq!(found, expected);
    }

    #[tokio::test]
    async fn filters_by_actor_action_entity_record_and_request() {
        let (company_id, ana) = (Uuid::now_v7(), Uuid::now_v7());
        let mut fields =
            change_record_fields(Some(company_id), CallerKind::User(ana), minutes_ago(1));
        fields.action = "inventory.product.register".to_string();
        fields.entity = "product".to_string();
        let target = ChangeRecord::new(fields).unwrap();
        let other = change_record(
            Some(company_id),
            CallerKind::User(Uuid::now_v7()),
            minutes_ago(2),
        );
        let expected = vec![target.id()];
        let (entity_id, request_id) = (target.entity_id(), target.request_id());
        let usecase = usecase(vec![target, other], FakeActorDirectory::default());
        let actor = owner_of(company_id);

        for request in [
            ListChangeRecordsRequest {
                actor_id: Some(ana),
                ..everything()
            },
            ListChangeRecordsRequest {
                action: Some(" inventory.product.register ".to_string()),
                ..everything()
            },
            ListChangeRecordsRequest {
                entity: Some("product".to_string()),
                ..everything()
            },
            ListChangeRecordsRequest {
                entity_id: Some(entity_id),
                ..everything()
            },
            ListChangeRecordsRequest {
                request_id,
                ..everything()
            },
        ] {
            assert_eq!(ids(&usecase, &actor, request).await, expected);
        }
    }

    #[tokio::test]
    async fn paginates_without_repeating_or_losing_rows() {
        let company_id = Uuid::now_v7();
        let records: Vec<ChangeRecord> = (0..5)
            .map(|minutes| {
                change_record(Some(company_id), CallerKind::System, minutes_ago(minutes))
            })
            .collect();
        let expected: Vec<Uuid> = records.iter().map(ChangeRecord::id).collect();
        let usecase = usecase(records, FakeActorDirectory::default());
        let mut seen = Vec::new();

        for page in 1..=3 {
            let response = usecase
                .handle(
                    &owner_of(company_id),
                    ListChangeRecordsRequest {
                        page: Some(page),
                        per_page: Some(2),
                        ..everything()
                    },
                )
                .await
                .unwrap();
            assert_eq!(response.meta.total, 5);
            seen.extend(response.data.iter().map(|named| named.record.id()));
        }

        assert_eq!(seen, expected);
    }

    #[tokio::test]
    async fn rejects_an_invalid_page_period_or_filter() {
        let usecase = usecase(Vec::new(), FakeActorDirectory::default());
        let actor = owner_of(Uuid::now_v7());

        for (request, field) in [
            (
                ListChangeRecordsRequest {
                    per_page: Some(0),
                    ..everything()
                },
                "per_page",
            ),
            (
                ListChangeRecordsRequest {
                    from: Some(minutes_ago(1)),
                    to: Some(minutes_ago(2)),
                    ..everything()
                },
                "to",
            ),
            (
                ListChangeRecordsRequest {
                    action: Some("a".repeat(201)),
                    ..everything()
                },
                "action",
            ),
            (
                ListChangeRecordsRequest {
                    entity: Some("partner\u{7}".to_string()),
                    ..everything()
                },
                "entity",
            ),
        ] {
            match usecase.handle(&actor, request).await {
                Err(UseCaseError::Domain(DomainError::Invalid { field: found, .. })) => {
                    assert_eq!(found, field)
                }
                Err(other) => panic!("expected invalid {field}, got {other:?}"),
                Ok(_) => panic!("expected invalid {field}, got a list"),
            }
        }
    }

    #[tokio::test]
    async fn requires_change_record_read_before_anything_else() {
        let company_id = Uuid::now_v7();

        assert!(matches!(
            usecase(Vec::new(), FakeActorDirectory::default())
                .handle(
                    &restricted_in(company_id, &["request_record:read"]),
                    ListChangeRecordsRequest {
                        page: Some(0),
                        ..everything()
                    }
                )
                .await,
            Err(UseCaseError::Forbidden("change_record:read"))
        ));
    }

    #[tokio::test]
    async fn hides_the_personal_values_only_of_the_records_the_member_cannot_read() {
        let company_id = Uuid::now_v7();
        let protected = payment_account_record(company_id, Some("partner_payment_account:read"));
        let older = payment_account_record(company_id, None);
        let partner = change_record(Some(company_id), CallerKind::System, minutes_ago(5));
        let usecase = usecase(
            vec![protected.clone(), older.clone(), partner.clone()],
            FakeActorDirectory::default(),
        );

        let listed: Vec<ChangeRecord> = usecase
            .handle(
                &restricted_in(company_id, &["change_record:read"]),
                everything(),
            )
            .await
            .unwrap()
            .data
            .into_iter()
            .map(|named| named.record)
            .collect();

        let find = |id: Uuid| listed.iter().find(|record| record.id() == id).unwrap();
        let hidden = find(protected.id());
        assert_eq!(hidden.before().unwrap()["pix_key"], RESTRICTED);
        assert_eq!(hidden.after().unwrap()["pix_key"], RESTRICTED);
        assert_eq!(hidden.before().unwrap()["holder"]["document"], RESTRICTED);
        assert_eq!(hidden.after().unwrap()["method"], "pix");
        assert_eq!(find(older.id()), &older);
        assert_eq!(find(partner.id()), &partner);
    }

    #[tokio::test]
    async fn a_member_with_the_records_read_permission_lists_it_as_stored() {
        let company_id = Uuid::now_v7();
        let protected = payment_account_record(company_id, Some("partner_payment_account:read"));

        let response = usecase(vec![protected.clone()], FakeActorDirectory::default())
            .handle(
                &restricted_in(
                    company_id,
                    &["change_record:read", "partner_payment_account:read"],
                ),
                everything(),
            )
            .await
            .unwrap();

        assert_eq!(response.data[0].record, protected);
    }

    #[tokio::test]
    async fn hiding_the_values_keeps_the_pages_the_total_and_the_order() {
        let company_id = Uuid::now_v7();
        let records: Vec<ChangeRecord> = (0..3)
            .map(|minutes| {
                let mut fields = change_record_fields(
                    Some(company_id),
                    CallerKind::System,
                    minutes_ago(minutes),
                );
                fields.after = Some(serde_json::json!({ "pix_key": "52998224725" }));
                fields.personal_fields = vec!["/pix_key".to_string()];
                fields.read_permission = Some("partner_payment_account:read".to_string());
                ChangeRecord::new(fields).unwrap()
            })
            .collect();
        let expected: Vec<Uuid> = records.iter().map(ChangeRecord::id).collect();
        let usecase = usecase(records, FakeActorDirectory::default());
        let actor = restricted_in(company_id, &["change_record:read"]);
        let mut seen = Vec::new();

        for page in 1..=2 {
            let response = usecase
                .handle(
                    &actor,
                    ListChangeRecordsRequest {
                        page: Some(page),
                        per_page: Some(2),
                        ..everything()
                    },
                )
                .await
                .unwrap();
            assert_eq!(response.meta.total, 3);
            for named in &response.data {
                assert_eq!(named.record.after().unwrap()["pix_key"], RESTRICTED);
                seen.push(named.record.id());
            }
        }

        assert_eq!(seen, expected);
    }

    #[tokio::test]
    async fn lists_old_and_new_movements_without_the_ids_of_the_other_company() {
        let (matriz, filial) = (Uuid::now_v7(), Uuid::now_v7());

        for (company_id, other) in [(matriz, filial), (filial, matriz)] {
            let records: Vec<ChangeRecord> = [1, 60 * 24 * 400]
                .map(|minutes| {
                    movement_record(
                        company_id,
                        serde_json::json!([movement_line(company_id), movement_line(other)]),
                        minutes_ago(minutes),
                    )
                })
                .into();
            let repository = Arc::new(FakeChangeRecordRepository::with(records.clone()));
            let usecase = ListChangeRecordsUseCase::new(
                repository.clone(),
                Arc::new(FakeActorDirectory::default()),
                Arc::new(FakePayDirectory::default()),
            );

            let response = usecase
                .handle(&owner_of(company_id), everything())
                .await
                .unwrap();

            assert_eq!(response.data.len(), 2);
            for (named, stored) in response.data.iter().zip(&records) {
                let lines = &named.record.after().unwrap()["lines"];
                assert_eq!(lines[0], stored.after().unwrap()["lines"][0]);
                assert_eq!(lines[1]["company_id"], other.to_string());
                assert_eq!(lines[1]["quantity"], 400);
                for field in ["product_id", "owner_id", "harvest_id"] {
                    assert_eq!(lines[1][field], RESTRICTED);
                }
            }
            assert_eq!(repository.all(), records);
        }
    }

    #[tokio::test]
    async fn listing_never_rewrites_the_stored_records() {
        let company_id = Uuid::now_v7();
        let protected = payment_account_record(company_id, Some("partner_payment_account:read"));
        let repository = Arc::new(FakeChangeRecordRepository::with(vec![protected.clone()]));

        ListChangeRecordsUseCase::new(
            repository.clone(),
            Arc::new(FakeActorDirectory::default()),
            Arc::new(FakePayDirectory::default()),
        )
        .handle(
            &restricted_in(company_id, &["change_record:read"]),
            everything(),
        )
        .await
        .unwrap();

        assert_eq!(repository.all(), [protected]);
    }

    #[tokio::test]
    async fn the_filters_of_a_protected_entity_still_return_its_hidden_records() {
        let company_id = Uuid::now_v7();
        let protected = payment_account_record(company_id, Some("partner_payment_account:read"));
        let other = change_record(Some(company_id), CallerKind::System, minutes_ago(2));
        let entity_id = protected.entity_id();
        let usecase = usecase(
            vec![protected.clone(), other],
            FakeActorDirectory::default(),
        );

        let response = usecase
            .handle(
                &restricted_in(company_id, &["change_record:read"]),
                ListChangeRecordsRequest {
                    entity: Some("partner_payment_account".to_string()),
                    entity_id: Some(entity_id),
                    ..everything()
                },
            )
            .await
            .unwrap();

        assert_eq!(response.meta.total, 1);
        assert_eq!(response.data[0].record.id(), protected.id());
        assert_eq!(
            response.data[0].record.before().unwrap()["holder"]["document"],
            RESTRICTED
        );
    }

    #[tokio::test]
    async fn a_member_with_change_record_read_lists_them() {
        assert!(
            usecase(Vec::new(), FakeActorDirectory::default())
                .handle(
                    &restricted_in(Uuid::now_v7(), &["change_record:read"]),
                    everything()
                )
                .await
                .is_ok()
        );
    }
}
