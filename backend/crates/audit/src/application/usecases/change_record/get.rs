use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::super::actor_names;
use crate::application::ports::actor_directory::ActorDirectory;

use crate::application::repositories::traits::change_record_repository::ChangeRecordRepository;
use crate::enterprise::entities::ChangeRecord;

pub(crate) struct GetChangeRecordRequest {
    pub(crate) id: Uuid,
}

pub(crate) struct GetChangeRecordResponse {
    pub(crate) data: ChangeRecord,
    pub(crate) actor_name: Option<String>,
}

pub(crate) struct GetChangeRecordUseCase {
    change_record_repository: Arc<dyn ChangeRecordRepository>,
    actor_directory: Arc<dyn ActorDirectory>,
}

impl GetChangeRecordUseCase {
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
        request: GetChangeRecordRequest,
    ) -> Result<GetChangeRecordResponse, UseCaseError> {
        actor.require("change_record:read")?;

        let record = self
            .change_record_repository
            .find(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("change_record"))?;

        let actor_name = actor_names(
            self.actor_directory.as_ref(),
            [(
                record.company_id().unwrap_or(actor.company_id()),
                record.actor_kind(),
                record.actor_id(),
            )],
        )
        .await?
        .into_values()
        .next();
        let data = if actor.is_owner() {
            record
        } else {
            record.masked()
        };

        Ok(GetChangeRecordResponse { data, actor_name })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::ports::fakes::FakeActorDirectory;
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

        let response = GetChangeRecordUseCase::new(fake, FakeActorDirectory::new())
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
        let usecase = GetChangeRecordUseCase::new(fake, FakeActorDirectory::new());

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

        let result = GetChangeRecordUseCase::new(FakeAudit::new(), FakeActorDirectory::new())
            .handle(
                &restricted(company_id, &["request_record:read"]),
                GetChangeRecordRequest { id: Uuid::now_v7() },
            )
            .await;

        assert!(is_forbidden(&result));
    }

    #[tokio::test]
    async fn names_the_actor_and_masks_for_a_reader_who_is_not_the_owner() {
        let fake = FakeAudit::new();
        let directory = FakeActorDirectory::new();
        let company_id = Uuid::now_v7();
        let user_id = Uuid::now_v7();
        directory.add_user(company_id, user_id, "Ana Souza");
        let record = ChangeRecord::new(ChangeRecordFields {
            company_id: Some(company_id),
            ..fields(ActorKind::User, Some(user_id))
        })
        .unwrap();
        fake.state().changes.push(record.clone());
        let usecase = GetChangeRecordUseCase::new(fake, directory);

        let restricted = usecase
            .handle(
                &restricted(company_id, &["change_record:read"]),
                GetChangeRecordRequest { id: record.id() },
            )
            .await
            .unwrap();
        let owner = usecase
            .handle(
                &owner(company_id),
                GetChangeRecordRequest { id: record.id() },
            )
            .await
            .unwrap();

        assert_eq!(restricted.actor_name.as_deref(), Some("Ana Souza"));
        assert_eq!(restricted.data.before().unwrap()["phone"], "[masked]");
        assert_eq!(restricted.data.actor_id(), Some(user_id));
        assert_eq!(owner.data, record);
        assert_eq!(owner.actor_name.as_deref(), Some("Ana Souza"));
    }

    #[tokio::test]
    async fn the_system_and_unknown_actors_have_no_name() {
        let fake = FakeAudit::new();
        let company_id = Uuid::now_v7();
        let system = record(Some(company_id));
        let unknown = ChangeRecord::new(ChangeRecordFields {
            company_id: Some(company_id),
            ..fields(ActorKind::User, Some(Uuid::now_v7()))
        })
        .unwrap();
        fake.state()
            .changes
            .extend([system.clone(), unknown.clone()]);
        let usecase = GetChangeRecordUseCase::new(fake, FakeActorDirectory::new());

        for id in [system.id(), unknown.id()] {
            let response = usecase
                .handle(&owner(company_id), GetChangeRecordRequest { id })
                .await
                .unwrap();
            assert_eq!(response.actor_name, None);
        }
    }

    #[tokio::test]
    async fn names_the_actor_of_a_transfer_among_the_origin_companys_members() {
        let fake = FakeAudit::new();
        let directory = FakeActorDirectory::new();
        let origin = Uuid::now_v7();
        let destination = Uuid::now_v7();
        let user_id = Uuid::now_v7();
        directory.add_user(origin, user_id, "Ana Souza");
        let transfer = ChangeRecord::new(ChangeRecordFields {
            company_id: Some(origin),
            other_company_id: Some(destination),
            ..fields(ActorKind::User, Some(user_id))
        })
        .unwrap();
        fake.state().changes.push(transfer.clone());

        let response = GetChangeRecordUseCase::new(fake, directory.clone())
            .handle(
                &restricted(destination, &["change_record:read"]),
                GetChangeRecordRequest { id: transfer.id() },
            )
            .await
            .unwrap();

        assert_eq!(response.actor_name.as_deref(), Some("Ana Souza"));
        assert_eq!(directory.calls()[0].2, origin);
    }
}
