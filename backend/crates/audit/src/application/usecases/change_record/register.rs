use std::sync::Arc;

use chrono::{DateTime, Utc};
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Caller, CallerKind, UseCaseError};
use uuid::Uuid;

use super::super::{MAX_REGISTER_ATTEMPTS, purged_while_registering, require_system};
use crate::application::repositories::traits::change_record_repository::ChangeRecordRepository;
use crate::application::repositories::traits::purged_subject_repository::PurgedSubjectRepository;
use crate::application::repositories::traits::{LateCheck, RegisterOutcome};
use crate::enterprise::entities::{ChangeRecord, ChangeRecordFields};
use crate::enterprise::value_objects::ActorKind;

pub(crate) struct RegisterChangeRecordRequest {
    pub(crate) id: Uuid,
    pub(crate) occurred_at: DateTime<Utc>,
    pub(crate) actor: CallerKind,
    pub(crate) event: ActionPerformed,
}

pub(crate) struct RegisterChangeRecordResponse {
    pub(crate) data: ChangeRecord,
    pub(crate) registered: bool,
}

pub(crate) struct RegisterChangeRecordUseCase {
    change_record_repository: Arc<dyn ChangeRecordRepository>,
    purged_subject_repository: Arc<dyn PurgedSubjectRepository>,
}

impl RegisterChangeRecordUseCase {
    pub(crate) fn new(
        change_record_repository: Arc<dyn ChangeRecordRepository>,
        purged_subject_repository: Arc<dyn PurgedSubjectRepository>,
    ) -> Self {
        Self {
            change_record_repository,
            purged_subject_repository,
        }
    }

    pub(crate) async fn handle(
        &self,
        caller: &Caller,
        request: RegisterChangeRecordRequest,
    ) -> Result<RegisterChangeRecordResponse, UseCaseError> {
        require_system(caller)?;

        let (actor_kind, actor_id) = ActorKind::of(&request.actor);
        let event = request.event;
        let record = ChangeRecord::new(ChangeRecordFields {
            id: request.id,
            request_id: event.request_id,
            company_id: event.company_id,
            actor_kind,
            actor_id,
            action: event.action,
            entity: event.entity,
            entity_id: event.entity_id,
            before: event.before,
            after: event.after,
            personal_fields: event.personal_fields,
            subject_ids: event.subject_ids,
            other_company_id: event.other_company_id,
            occurred_at: request.occurred_at,
            anonymized_at: None,
        })?;
        let ids = record.checked_ids();

        for _ in 0..MAX_REGISTER_ATTEMPTS {
            let purged = self.purged_subject_repository.find(&ids).await?;
            let mut candidate = record.clone();
            candidate.apply_purged(&purged, Utc::now());
            let outcome = self
                .change_record_repository
                .register(
                    &candidate,
                    LateCheck {
                        ids: &ids,
                        purged: purged.len(),
                    },
                )
                .await?;
            match outcome {
                RegisterOutcome::Inserted | RegisterOutcome::Duplicate => {
                    return Ok(RegisterChangeRecordResponse {
                        data: candidate,
                        registered: outcome == RegisterOutcome::Inserted,
                    });
                }
                RegisterOutcome::Stale => continue,
            }
        }
        Err(purged_while_registering())
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;
    use shared_kernel::RepositoryError;

    use super::*;
    use crate::application::repositories::fakes::FakeAudit;
    use crate::application::usecases::support::{is_forbidden, user_caller};
    use crate::enterprise::entities::PurgedSubject;
    use crate::enterprise::value_objects::SubjectKind;

    fn request(actor: CallerKind, subject_ids: Vec<Uuid>) -> RegisterChangeRecordRequest {
        RegisterChangeRecordRequest {
            id: Uuid::now_v7(),
            occurred_at: Utc::now(),
            actor,
            event: ActionPerformed {
                request_id: Some(Uuid::now_v7()),
                actor,
                company_id: Some(Uuid::now_v7()),
                action: "party.partner.register".into(),
                entity: "partner".into(),
                entity_id: Uuid::now_v7(),
                before: None,
                after: Some(json!({ "name": "Ana", "types": ["producer"] })),
                personal_fields: vec!["/name".into()],
                subject_ids,
                other_company_id: None,
            },
        }
    }

    fn usecase(fake: &Arc<FakeAudit>) -> RegisterChangeRecordUseCase {
        RegisterChangeRecordUseCase::new(fake.clone(), fake.clone())
    }

    #[tokio::test]
    async fn registers_the_change_without_an_action_of_its_own() {
        let fake = FakeAudit::new();
        let user_id = Uuid::now_v7();
        let partner_id = Uuid::now_v7();
        let request = request(CallerKind::User(user_id), vec![partner_id]);
        let id = request.id;

        let response = usecase(&fake)
            .handle(&Caller::system(None), request)
            .await
            .unwrap();

        assert!(response.registered);
        let state = fake.state();
        let stored = &state.changes[0];
        assert_eq!(stored.id(), id);
        assert_eq!(stored.actor_kind(), ActorKind::User);
        assert_eq!(stored.actor_id(), Some(user_id));
        assert_eq!(stored.subject_ids(), &[partner_id]);
        assert_eq!(
            stored.after(),
            Some(&json!({ "name": "Ana", "types": ["producer"] }))
        );
        assert!(state.actions.is_empty());
    }

    #[tokio::test]
    async fn a_system_change_has_no_actor_id() {
        let fake = FakeAudit::new();

        usecase(&fake)
            .handle(&Caller::system(None), request(CallerKind::System, vec![]))
            .await
            .unwrap();

        let state = fake.state();
        assert_eq!(state.changes[0].actor_kind(), ActorKind::System);
        assert!(state.changes[0].actor_id().is_none());
    }

    #[tokio::test]
    async fn the_same_event_twice_registers_once() {
        let fake = FakeAudit::new();
        let first = request(CallerKind::System, vec![]);
        let again = RegisterChangeRecordRequest {
            id: first.id,
            occurred_at: first.occurred_at,
            actor: first.actor,
            event: first.event.clone(),
        };

        usecase(&fake)
            .handle(&Caller::system(None), first)
            .await
            .unwrap();
        let response = usecase(&fake)
            .handle(&Caller::system(None), again)
            .await
            .unwrap();

        assert!(!response.registered);
        assert_eq!(fake.state().changes.len(), 1);
    }

    #[tokio::test]
    async fn keeps_the_other_company_of_a_transfer_between_companies() {
        let fake = FakeAudit::new();
        let destination = Uuid::now_v7();
        let mut request = request(CallerKind::User(Uuid::now_v7()), vec![]);
        request.event.other_company_id = Some(destination);

        let response = usecase(&fake)
            .handle(&Caller::system(None), request)
            .await
            .unwrap();

        assert_eq!(response.data.other_company_id(), Some(destination));
        assert_eq!(
            fake.state().changes[0].other_company_id(),
            Some(destination)
        );
    }

    #[tokio::test]
    async fn a_late_change_about_a_purged_partner_arrives_anonymized() {
        let fake = FakeAudit::new();
        let partner_id = Uuid::now_v7();
        let subject = PurgedSubject::new(SubjectKind::Partner, partner_id, Utc::now());
        fake.state().purged.push(subject.clone());

        usecase(&fake)
            .handle(
                &Caller::system(None),
                request(CallerKind::User(Uuid::now_v7()), vec![partner_id]),
            )
            .await
            .unwrap();

        let state = fake.state();
        let stored = &state.changes[0];
        assert_eq!(stored.subject_ids().len(), 1);
        assert_ne!(stored.subject_ids()[0], partner_id);
        assert_eq!(
            stored.after(),
            Some(&json!({ "name": "[anonymized]", "types": ["producer"] }))
        );
        assert!(stored.anonymized_at().is_some());
    }

    #[tokio::test]
    async fn a_late_change_by_a_purged_user_gets_a_new_replacement_of_its_own() {
        let fake = FakeAudit::new();
        let user_id = Uuid::now_v7();
        let subject = PurgedSubject::new(SubjectKind::User, user_id, Utc::now());
        fake.state().purged.push(subject.clone());

        let usecase = usecase(&fake);
        for _ in 0..2 {
            usecase
                .handle(
                    &Caller::system(None),
                    request(CallerKind::User(user_id), vec![user_id]),
                )
                .await
                .unwrap();
        }

        let state = fake.state();
        let first = state.changes[0].actor_id().unwrap();
        assert_ne!(first, user_id);
        assert_eq!(state.changes[0].subject_ids(), &[first]);
        assert_ne!(state.changes[1].actor_id(), Some(first));
        assert_ne!(state.changes[1].actor_id(), Some(user_id));
    }

    #[tokio::test]
    async fn a_late_change_of_a_purged_company_arrives_without_before_and_after() {
        let fake = FakeAudit::new();
        let request = request(CallerKind::User(Uuid::now_v7()), vec![]);
        let company = PurgedSubject::new(
            SubjectKind::Company,
            request.event.company_id.unwrap(),
            Utc::now(),
        );
        fake.state().purged.push(company);

        usecase(&fake)
            .handle(&Caller::system(None), request)
            .await
            .unwrap();

        let state = fake.state();
        assert!(state.changes[0].before().is_none());
        assert!(state.changes[0].after().is_none());
    }

    #[tokio::test]
    async fn a_purge_that_lands_during_the_check_is_applied_on_the_retry() {
        let fake = FakeAudit::new();
        let partner_id = Uuid::now_v7();
        let subject = PurgedSubject::new(SubjectKind::Partner, partner_id, Utc::now());
        fake.state().purge_between_check_and_insert = Some(subject.clone());

        usecase(&fake)
            .handle(
                &Caller::system(None),
                request(CallerKind::System, vec![partner_id]),
            )
            .await
            .unwrap();

        assert_ne!(fake.state().changes[0].subject_ids(), &[partner_id]);
    }

    #[tokio::test]
    async fn gives_up_after_three_stale_checks_so_the_event_is_retried() {
        let fake = FakeAudit::new();
        fake.state().stale = 3;

        let result = usecase(&fake)
            .handle(&Caller::system(None), request(CallerKind::System, vec![]))
            .await;

        assert!(matches!(
            result,
            Err(UseCaseError::Repository(RepositoryError::Conflict(_)))
        ));
    }

    #[tokio::test]
    async fn only_the_system_registers() {
        let result = usecase(&FakeAudit::new())
            .handle(&user_caller(), request(CallerKind::System, vec![]))
            .await;

        assert!(is_forbidden(&result));
    }
}
