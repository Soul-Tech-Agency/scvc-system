use std::sync::Arc;

use chrono::{DateTime, Utc};
use shared_kernel::events::{ActionPerformed, InboxEntry};
use shared_kernel::{Caller, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::traits::change_record_repository::ChangeRecordRepository;
use crate::application::usecases::require_system;
use crate::enterprise::entities::change_record::{ChangeRecord, ChangeRecordFields};

pub struct RegisterChangeRecordRequest {
    pub event_id: Uuid,
    pub occurred_at: DateTime<Utc>,
    pub performed: ActionPerformed,
    pub inbox: InboxEntry,
}

pub struct RegisterChangeRecordResponse {
    pub data: Option<ChangeRecord>,
}

pub struct RegisterChangeRecordUseCase {
    change_record_repository: Arc<dyn ChangeRecordRepository>,
}

impl RegisterChangeRecordUseCase {
    pub fn new(change_record_repository: Arc<dyn ChangeRecordRepository>) -> Self {
        Self {
            change_record_repository,
        }
    }

    pub async fn handle(
        &self,
        caller: &Caller,
        request: RegisterChangeRecordRequest,
    ) -> Result<RegisterChangeRecordResponse, UseCaseError> {
        require_system(caller)?;
        let performed = request.performed;

        let record = ChangeRecord::new(ChangeRecordFields {
            id: request.event_id,
            request_id: performed.request_id,
            company_id: performed.company_id,
            actor: performed.actor,
            action: performed.action,
            entity: performed.entity,
            entity_id: performed.entity_id,
            before: performed.before,
            after: performed.after,
            personal_fields: performed.personal_fields,
            subject_ids: performed.subject_ids,
            read_permission: performed.read_permission,
            assistant_connection_id: performed.assistant_connection_id,
            occurred_at: request.occurred_at,
        })?;

        let data = self
            .change_record_repository
            .register(record, Utc::now(), &request.inbox)
            .await?;

        Ok(RegisterChangeRecordResponse { data })
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use serde_json::json;
    use shared_kernel::{Actor, CallerKind};

    use super::*;
    use crate::application::repositories::fakes::change_record_repository::FakeChangeRecordRepository;
    use crate::application::usecases::fixtures::inbox;
    use crate::enterprise::entities::change_record::ANONYMIZED;
    use crate::enterprise::value_objects::actor_kind::ActorKind;
    use crate::enterprise::value_objects::purged_subject::PurgedSubject;

    fn performed(user_id: Uuid, company_id: Uuid, partner_id: Uuid) -> ActionPerformed {
        let actor = Actor::user(
            Some(Uuid::now_v7()),
            user_id,
            company_id,
            true,
            BTreeSet::new(),
        );
        ActionPerformed::new(&actor, "party.partner.update", "partner", partner_id)
            .before(json!({ "name": "João", "phone": "+5514999999999" }))
            .after(json!({ "name": "João Silva", "phone": "+5514999999999" }))
            .personal_fields(["/name", "/phone"])
            .subject_ids([partner_id])
    }

    fn request(performed: ActionPerformed) -> RegisterChangeRecordRequest {
        RegisterChangeRecordRequest {
            event_id: Uuid::now_v7(),
            occurred_at: Utc::now(),
            performed,
            inbox: inbox(),
        }
    }

    #[tokio::test]
    async fn registers_the_change_with_the_event_id_and_time() {
        let repository = Arc::new(FakeChangeRecordRepository::default());
        let (user_id, company_id, partner_id) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
        let action = performed(user_id, company_id, partner_id);
        let request = request(action.clone());
        let (event_id, occurred_at, entry) = (request.event_id, request.occurred_at, request.inbox);

        RegisterChangeRecordUseCase::new(repository.clone())
            .handle(&Caller::system(action.request_id), request)
            .await
            .unwrap();

        let records = repository.all();
        assert_eq!(records.len(), 1);
        let record = &records[0];
        assert_eq!(record.id(), event_id);
        assert_eq!(record.occurred_at(), occurred_at);
        assert_eq!(record.request_id(), action.request_id);
        assert_eq!(record.company_id(), Some(company_id));
        assert_eq!(record.actor_kind(), ActorKind::User);
        assert_eq!(record.actor_id(), Some(user_id));
        assert_eq!(record.action(), "party.partner.update");
        assert_eq!(record.entity(), "partner");
        assert_eq!(record.entity_id(), partner_id);
        assert_eq!(record.before(), action.before.as_ref());
        assert_eq!(record.after(), action.after.as_ref());
        assert_eq!(record.personal_fields(), ["/name", "/phone"]);
        assert_eq!(record.subject_ids(), [partner_id]);
        assert_eq!(record.read_permission(), None);
        assert_eq!(record.assistant_connection_id(), None);
        assert_eq!(record.anonymized_at(), None);
        assert!(repository.inbox_has(&entry));
    }

    #[tokio::test]
    async fn keeps_the_assistant_connection_the_action_carries() {
        let repository = Arc::new(FakeChangeRecordRepository::default());
        let connection_id = Uuid::now_v7();
        let mut action = performed(Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
        action.assistant_connection_id = Some(connection_id);

        RegisterChangeRecordUseCase::new(repository.clone())
            .handle(&Caller::system(None), request(action))
            .await
            .unwrap();

        assert_eq!(
            repository.all()[0].assistant_connection_id(),
            Some(connection_id)
        );
    }

    #[tokio::test]
    async fn keeps_the_permission_the_action_needs_to_show_its_personal_values() {
        let repository = Arc::new(FakeChangeRecordRepository::default());
        let action = performed(Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7())
            .read_permission("partner_payment_account:read");

        RegisterChangeRecordUseCase::new(repository.clone())
            .handle(&Caller::system(None), request(action))
            .await
            .unwrap();

        assert_eq!(
            repository.all()[0].read_permission(),
            Some("partner_payment_account:read")
        );
    }

    #[tokio::test]
    async fn a_change_by_the_system_outside_a_company_is_registered_too() {
        let repository = Arc::new(FakeChangeRecordRepository::default());
        let action = ActionPerformed::new(
            &Caller::system(None),
            "party.user.purge_unconfirmed",
            "user",
            Uuid::now_v7(),
        );

        RegisterChangeRecordUseCase::new(repository.clone())
            .handle(&Caller::system(None), request(action))
            .await
            .unwrap();

        let record = &repository.all()[0];
        assert_eq!(record.actor_kind(), ActorKind::System);
        assert_eq!(record.company_id(), None);
        assert_eq!(record.request_id(), None);
    }

    #[tokio::test]
    async fn the_same_event_twice_creates_one_record() {
        let repository = Arc::new(FakeChangeRecordRepository::default());
        let usecase = RegisterChangeRecordUseCase::new(repository.clone());
        let action = performed(Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
        let first = request(action.clone());
        let again = RegisterChangeRecordRequest {
            event_id: first.event_id,
            occurred_at: first.occurred_at,
            performed: action,
            inbox: first.inbox,
        };

        assert!(
            usecase
                .handle(&Caller::system(None), first)
                .await
                .unwrap()
                .data
                .is_some()
        );
        assert!(
            usecase
                .handle(&Caller::system(None), again)
                .await
                .unwrap()
                .data
                .is_none()
        );
        assert_eq!(repository.all().len(), 1);
    }

    #[tokio::test]
    async fn a_change_about_a_partner_already_purged_arrives_anonymized() {
        let repository = Arc::new(FakeChangeRecordRepository::default());
        let partner_id = Uuid::now_v7();
        let purged = PurgedSubject::partner(partner_id);
        repository.anonymize(&purged, Utc::now());

        let record = RegisterChangeRecordUseCase::new(repository)
            .handle(
                &Caller::system(None),
                request(performed(Uuid::now_v7(), Uuid::now_v7(), partner_id)),
            )
            .await
            .unwrap()
            .data
            .unwrap();

        assert_eq!(record.after().unwrap()["name"], ANONYMIZED);
        assert_eq!(record.before().unwrap()["phone"], ANONYMIZED);
        assert_eq!(record.subject_ids(), [purged.replacement_id().unwrap()]);
        assert!(record.anonymized_at().is_some());
    }

    #[tokio::test]
    async fn a_late_protected_change_about_a_purged_partner_keeps_its_read_permission() {
        let repository = Arc::new(FakeChangeRecordRepository::default());
        let partner_id = Uuid::now_v7();
        repository.anonymize(&PurgedSubject::partner(partner_id), Utc::now());
        let action = performed(Uuid::now_v7(), Uuid::now_v7(), partner_id)
            .read_permission("partner_payment_account:read");

        let record = RegisterChangeRecordUseCase::new(repository)
            .handle(&Caller::system(None), request(action))
            .await
            .unwrap()
            .data
            .unwrap();

        assert_eq!(record.after().unwrap()["name"], ANONYMIZED);
        assert_eq!(
            record.read_permission(),
            Some("partner_payment_account:read")
        );
    }

    fn performed_with_notes(subject_id: Uuid) -> ActionPerformed {
        ActionPerformed::new(
            &Caller::system(None),
            "party.partner.update",
            "partner",
            Uuid::now_v7(),
        )
        .before(json!({ "name": "João", "notes": null }))
        .after(json!({ "name": "João Silva", "notes": "Cliente antigo" }))
        .personal_fields(["/name", "/notes"])
        .subject_ids([subject_id])
    }

    #[tokio::test]
    async fn a_late_change_about_a_purged_partner_keeps_the_nulls_at_its_marked_paths() {
        let repository = Arc::new(FakeChangeRecordRepository::default());
        let partner_id = Uuid::now_v7();
        repository.anonymize(&PurgedSubject::partner(partner_id), Utc::now());

        let record = RegisterChangeRecordUseCase::new(repository)
            .handle(
                &Caller::system(None),
                request(performed_with_notes(partner_id)),
            )
            .await
            .unwrap()
            .data
            .unwrap();

        assert_eq!(
            record.before(),
            Some(&json!({ "name": ANONYMIZED, "notes": null }))
        );
        assert_eq!(
            record.after(),
            Some(&json!({ "name": ANONYMIZED, "notes": ANONYMIZED }))
        );
        assert!(record.anonymized_at().is_some());
    }

    #[tokio::test]
    async fn a_late_change_about_a_purged_user_keeps_the_nulls_at_its_marked_paths() {
        let repository = Arc::new(FakeChangeRecordRepository::default());
        let user_id = Uuid::now_v7();
        let purged = PurgedSubject::user(user_id);
        repository.anonymize(&purged, Utc::now());

        let record = RegisterChangeRecordUseCase::new(repository)
            .handle(
                &Caller::system(None),
                request(performed_with_notes(user_id)),
            )
            .await
            .unwrap()
            .data
            .unwrap();

        assert_eq!(
            record.before(),
            Some(&json!({ "name": ANONYMIZED, "notes": null }))
        );
        assert_eq!(
            record.after(),
            Some(&json!({ "name": ANONYMIZED, "notes": ANONYMIZED }))
        );
        assert_eq!(record.subject_ids(), [purged.replacement_id().unwrap()]);
    }

    #[tokio::test]
    async fn a_change_by_a_user_already_purged_arrives_with_the_replacement_id() {
        let repository = Arc::new(FakeChangeRecordRepository::default());
        let user_id = Uuid::now_v7();
        let purged = PurgedSubject::user(user_id);
        repository.anonymize(&purged, Utc::now());

        let record = RegisterChangeRecordUseCase::new(repository)
            .handle(
                &Caller::system(None),
                request(performed(user_id, Uuid::now_v7(), Uuid::now_v7())),
            )
            .await
            .unwrap()
            .data
            .unwrap();

        assert_eq!(record.actor_id(), purged.replacement_id());
        assert_eq!(record.after().unwrap()["name"], "João Silva");
    }

    #[tokio::test]
    async fn a_change_of_a_company_already_purged_arrives_without_its_data() {
        let repository = Arc::new(FakeChangeRecordRepository::default());
        let company_id = Uuid::now_v7();
        repository.anonymize(&PurgedSubject::company(company_id), Utc::now());

        let record = RegisterChangeRecordUseCase::new(repository)
            .handle(
                &Caller::system(None),
                request(performed(Uuid::now_v7(), company_id, Uuid::now_v7())),
            )
            .await
            .unwrap()
            .data
            .unwrap();

        assert_eq!(record.before(), None);
        assert_eq!(record.after(), None);
        assert_eq!(record.action(), "party.partner.update");
    }

    #[tokio::test]
    async fn only_the_system_registers_a_change() {
        let repository = Arc::new(FakeChangeRecordRepository::default());

        assert!(matches!(
            RegisterChangeRecordUseCase::new(repository.clone())
                .handle(
                    &Caller::new(None, CallerKind::User(Uuid::now_v7())),
                    request(performed(Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7()))
                )
                .await,
            Err(UseCaseError::Forbidden("system"))
        ));
        assert!(repository.all().is_empty());
    }

    #[tokio::test]
    async fn an_action_without_a_name_registers_nothing() {
        let repository = Arc::new(FakeChangeRecordRepository::default());
        let mut action = performed(Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
        action.action = String::new();

        assert!(matches!(
            RegisterChangeRecordUseCase::new(repository.clone())
                .handle(&Caller::system(None), request(action))
                .await,
            Err(UseCaseError::Domain(shared_kernel::DomainError::Invalid {
                field: "action",
                ..
            }))
        ));
        assert!(repository.all().is_empty());
    }
}
