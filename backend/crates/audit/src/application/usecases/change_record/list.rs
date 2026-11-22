use std::collections::HashMap;
use std::sync::Arc;

use chrono::Utc;
use shared_kernel::{Actor, PageMeta, PageRequest, UseCaseError};
use uuid::Uuid;

use super::super::{actor_names, default_from};
use crate::application::ports::actor_directory::ActorDirectory;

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
    pub(crate) actor_names: HashMap<Uuid, String>,
}

pub(crate) struct ListChangeRecordsUseCase {
    change_record_repository: Arc<dyn ChangeRecordRepository>,
    actor_directory: Arc<dyn ActorDirectory>,
}

impl ListChangeRecordsUseCase {
    pub(crate) fn new(
        change_record_repository: Arc<dyn ChangeRecordRepository>,
        actor_directory: Arc<dyn ActorDirectory>,
    ) -> Self {
        Self {
            change_record_repository,
            actor_directory,
        }
    }

    pub(crate) async fn handle(
        &self,
        actor: &Actor,
        request: ListChangeRecordsRequest,
    ) -> Result<ListChangeRecordsResponse, UseCaseError> {
        actor.require("change_record:read")?;

        let mut filter = request.filter;
        filter.from = default_from(filter.from, filter.to, Utc::now());
        let page = self
            .change_record_repository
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
            page.items.iter().map(ChangeRecord::masked).collect()
        };

        Ok(ListChangeRecordsResponse {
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

        let response = ListChangeRecordsUseCase::new(fake, FakeActorDirectory::new())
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

        let response = ListChangeRecordsUseCase::new(fake, FakeActorDirectory::new())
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
        let result = ListChangeRecordsUseCase::new(FakeAudit::new(), FakeActorDirectory::new())
            .handle(
                &restricted(Uuid::now_v7(), &["request_record:read"]),
                request(ChangeRecordFilter::default()),
            )
            .await;

        assert!(is_forbidden(&result));
    }

    #[tokio::test]
    async fn without_a_period_lists_the_last_ninety_days() {
        let fake = FakeAudit::new();
        let company_id = Uuid::now_v7();
        let recent = record(Some(company_id), "partner", 60 * 24 * 89);
        let old = record(Some(company_id), "partner", 60 * 24 * 91);
        fake.state().changes.extend([recent.clone(), old.clone()]);
        let usecase = ListChangeRecordsUseCase::new(fake, FakeActorDirectory::new());

        let response = usecase
            .handle(&owner(company_id), request(ChangeRecordFilter::default()))
            .await
            .unwrap();
        assert_eq!(response.data.len(), 1);
        assert_eq!(response.data[0].id(), recent.id());

        let only_to = usecase
            .handle(
                &owner(company_id),
                request(ChangeRecordFilter {
                    to: Some(Utc::now()),
                    ..ChangeRecordFilter::default()
                }),
            )
            .await
            .unwrap();
        assert_eq!(only_to.data.len(), 2);

        let only_from = usecase
            .handle(
                &owner(company_id),
                request(ChangeRecordFilter {
                    from: Some(Utc::now() - Duration::days(365)),
                    ..ChangeRecordFilter::default()
                }),
            )
            .await
            .unwrap();
        assert_eq!(only_from.data.len(), 2);
    }

    #[tokio::test]
    async fn masks_the_personal_fields_for_a_reader_who_is_not_the_owner() {
        let fake = FakeAudit::new();
        let company_id = Uuid::now_v7();
        let stored = record(Some(company_id), "partner", 1);
        fake.state().changes.push(stored.clone());
        let usecase = ListChangeRecordsUseCase::new(fake, FakeActorDirectory::new());

        let restricted = usecase
            .handle(
                &restricted(company_id, &["change_record:read"]),
                request(ChangeRecordFilter::default()),
            )
            .await
            .unwrap();
        let owner = usecase
            .handle(&owner(company_id), request(ChangeRecordFilter::default()))
            .await
            .unwrap();

        assert_eq!(
            restricted.data[0].before(),
            Some(&serde_json::json!({
                "name": "[masked]", "phone": "[masked]", "types": ["producer"]
            }))
        );
        assert_eq!(
            restricted.data[0].after(),
            Some(&serde_json::json!({ "name": "[masked]", "types": ["producer"] }))
        );
        assert_eq!(owner.data[0], stored);
    }

    #[tokio::test]
    async fn names_the_users_and_keys_with_one_call_per_page() {
        let fake = FakeAudit::new();
        let directory = FakeActorDirectory::new();
        let company_id = Uuid::now_v7();
        let user_id = Uuid::now_v7();
        let key_id = Uuid::now_v7();
        let purged = Uuid::now_v7();
        directory.add_user(company_id, user_id, "Ana Souza");
        directory.add_key(company_id, key_id, "ERP");
        let by = |kind, id| {
            ChangeRecord::new(ChangeRecordFields {
                company_id: Some(company_id),
                ..fields(kind, id)
            })
            .unwrap()
        };
        fake.state().changes.extend([
            by(ActorKind::User, Some(user_id)),
            by(ActorKind::User, Some(user_id)),
            by(ActorKind::Integration, Some(key_id)),
            by(ActorKind::User, Some(purged)),
            by(ActorKind::System, None),
        ]);

        let response = ListChangeRecordsUseCase::new(fake, directory.clone())
            .handle(
                &restricted(company_id, &["change_record:read"]),
                request(ChangeRecordFilter::default()),
            )
            .await
            .unwrap();

        assert_eq!(response.actor_names.len(), 2);
        assert_eq!(response.actor_names[&user_id], "Ana Souza");
        assert_eq!(response.actor_names[&key_id], "ERP");
        assert!(!response.actor_names.contains_key(&purged));
        let calls = directory.calls();
        assert_eq!(calls.len(), 1);
        assert_eq!(calls[0].0.len(), 2);
        assert_eq!(calls[0].1, vec![key_id]);
        assert_eq!(calls[0].2, company_id);
    }

    #[tokio::test]
    async fn a_page_without_users_or_keys_does_not_call_the_directory() {
        let fake = FakeAudit::new();
        let directory = FakeActorDirectory::new();
        let company_id = Uuid::now_v7();
        fake.state()
            .changes
            .push(record(Some(company_id), "partner", 1));

        let response = ListChangeRecordsUseCase::new(fake, directory.clone())
            .handle(&owner(company_id), request(ChangeRecordFilter::default()))
            .await
            .unwrap();

        assert!(response.actor_names.is_empty());
        assert!(directory.calls().is_empty());
    }

    #[tokio::test]
    async fn a_transfer_between_companies_reaches_the_destination_too() {
        let fake = FakeAudit::new();
        let origin = Uuid::now_v7();
        let destination = Uuid::now_v7();
        let transfer = ChangeRecord::new(ChangeRecordFields {
            company_id: Some(origin),
            other_company_id: Some(destination),
            ..fields(ActorKind::System, None)
        })
        .unwrap();
        fake.state()
            .changes
            .extend([transfer.clone(), record(Some(origin), "movement", 1)]);
        let usecase = ListChangeRecordsUseCase::new(fake, FakeActorDirectory::new());

        let at_destination = usecase
            .handle(
                &restricted(destination, &["change_record:read"]),
                request(ChangeRecordFilter::default()),
            )
            .await
            .unwrap();
        let at_origin = usecase
            .handle(&owner(origin), request(ChangeRecordFilter::default()))
            .await
            .unwrap();

        assert_eq!(at_destination.data.len(), 1);
        assert_eq!(at_destination.data[0].id(), transfer.id());
        assert_eq!(
            at_destination.data[0].before().unwrap()["name"],
            serde_json::json!("[masked]")
        );
        assert_eq!(at_origin.data.len(), 2);
    }

    #[tokio::test]
    async fn names_each_actor_among_the_members_of_the_records_own_company() {
        let fake = FakeAudit::new();
        let directory = FakeActorDirectory::new();
        let origin = Uuid::now_v7();
        let destination = Uuid::now_v7();
        let origin_user = Uuid::now_v7();
        let destination_user = Uuid::now_v7();
        directory.add_user(origin, origin_user, "Ana Souza");
        directory.add_user(destination, origin_user, "Outro Nome");
        directory.add_user(destination, destination_user, "Bruno Lima");
        let transfer = ChangeRecord::new(ChangeRecordFields {
            company_id: Some(origin),
            other_company_id: Some(destination),
            ..fields(ActorKind::User, Some(origin_user))
        })
        .unwrap();
        let own = ChangeRecord::new(ChangeRecordFields {
            company_id: Some(destination),
            ..fields(ActorKind::User, Some(destination_user))
        })
        .unwrap();
        fake.state().changes.extend([transfer, own]);

        let response = ListChangeRecordsUseCase::new(fake, directory.clone())
            .handle(
                &restricted(destination, &["change_record:read"]),
                request(ChangeRecordFilter::default()),
            )
            .await
            .unwrap();

        assert_eq!(response.actor_names[&origin_user], "Ana Souza");
        assert_eq!(response.actor_names[&destination_user], "Bruno Lima");
        let mut companies: Vec<Uuid> = directory.calls().iter().map(|call| call.2).collect();
        companies.sort();
        let mut expected = vec![origin, destination];
        expected.sort();
        assert_eq!(companies, expected);
    }
}
