use std::sync::Arc;

use serde_json::json;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Caller, UseCaseError};
use uuid::Uuid;

use super::super::require_system;
use super::{BATCH_SIZE, Rewritten, anonymize_changes, anonymize_requests, clear_sign_in_requests};
use crate::application::repositories::traits::change_record_repository::ChangeRecordRepository;
use crate::application::repositories::traits::purged_subject_repository::{
    GroupedSubject, PurgedSubjectRepository,
};
use crate::application::repositories::traits::request_record_repository::RequestRecordRepository;
use crate::enterprise::entities::PurgedSubject;
use crate::enterprise::value_objects::SubjectKind;

const SUBJECTS_PER_ROUND: i64 = 100;

#[derive(Debug, Default, PartialEq, Eq)]
pub struct UngroupPurgedUsersResponse {
    pub users: u64,
    pub partners: u64,
    pub request_records: u64,
    pub change_records: u64,
    pub skipped: u64,
    pub truncated_request_records: u64,
    pub truncated_change_records: u64,
}

pub struct UngroupPurgedUsersUseCase {
    request_record_repository: Arc<dyn RequestRecordRepository>,
    change_record_repository: Arc<dyn ChangeRecordRepository>,
    purged_subject_repository: Arc<dyn PurgedSubjectRepository>,
}

impl UngroupPurgedUsersUseCase {
    pub(crate) fn new(
        request_record_repository: Arc<dyn RequestRecordRepository>,
        change_record_repository: Arc<dyn ChangeRecordRepository>,
        purged_subject_repository: Arc<dyn PurgedSubjectRepository>,
    ) -> Self {
        Self {
            request_record_repository,
            change_record_repository,
            purged_subject_repository,
        }
    }

    pub async fn handle(
        &self,
        caller: &Caller,
    ) -> Result<UngroupPurgedUsersResponse, UseCaseError> {
        require_system(caller)?;
        let mut response = UngroupPurgedUsersResponse::default();
        let mut last: Option<GroupedSubject> = None;
        loop {
            let grouped = self
                .purged_subject_repository
                .grouped(last.as_ref(), SUBJECTS_PER_ROUND)
                .await?;
            let Some(next) = grouped.last().cloned() else {
                break;
            };
            for group in &grouped {
                self.ungroup(caller, group, &mut response).await?;
            }
            last = Some(next);
        }
        self.truncate_anonymized_at(caller, &mut response).await?;
        Ok(response)
    }

    async fn truncate_anonymized_at(
        &self,
        caller: &Caller,
        response: &mut UngroupPurgedUsersResponse,
    ) -> Result<(), UseCaseError> {
        loop {
            let saved = self
                .request_record_repository
                .truncate_anonymized_at(BATCH_SIZE)
                .await?;
            if saved == 0 {
                break;
            }
            response.truncated_request_records += saved;
        }
        loop {
            let saved = self
                .change_record_repository
                .truncate_anonymized_at(BATCH_SIZE)
                .await?;
            if saved == 0 {
                break;
            }
            response.truncated_change_records += saved;
        }
        if response.truncated_request_records + response.truncated_change_records == 0 {
            return Ok(());
        }
        let action = ActionPerformed::new(
            caller,
            "audit.records.truncate_anonymized_at",
            "audit_record",
            Uuid::now_v7(),
        )
        .after(json!({
            "request_records": response.truncated_request_records,
            "change_records": response.truncated_change_records,
        }));
        self.purged_subject_repository
            .record_action(&action)
            .await?;
        Ok(())
    }

    async fn ungroup(
        &self,
        caller: &Caller,
        group: &GroupedSubject,
        response: &mut UngroupPurgedUsersResponse,
    ) -> Result<(), UseCaseError> {
        let subject = PurgedSubject::restore(group.replacement_id, group.kind, group.purged_at);
        let mut requests = Rewritten::default();
        if group.kind == SubjectKind::User {
            requests +=
                anonymize_requests(self.request_record_repository.as_ref(), &subject).await?;
            requests += clear_sign_in_requests(
                self.request_record_repository.as_ref(),
                group.replacement_id,
            )
            .await?;
        }
        if requests.stuck {
            response.skipped += 1;
            return Ok(());
        }
        let changes = anonymize_changes(self.change_record_repository.as_ref(), &subject).await?;
        if changes.stuck {
            response.skipped += 1;
            return Ok(());
        }
        let action = ActionPerformed::new(
            caller,
            "audit.records.anonymize",
            "purged_subject",
            Uuid::now_v7(),
        )
        .after(json!({
            "kind": group.kind.as_str(),
            "request_records": requests.records,
            "change_records": changes.records,
        }));
        if self
            .purged_subject_repository
            .ungroup(group, &action)
            .await?
        {
            if group.kind == SubjectKind::User {
                response.users += 1;
            } else {
                response.partners += 1;
            }
            response.request_records += requests.records;
            response.change_records += changes.records;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use chrono::{TimeZone, Utc};
    use shared_kernel::CallerKind;

    use super::*;
    use crate::application::repositories::fakes::FakeAudit;
    use crate::application::usecases::support::{is_forbidden, user_caller};
    use crate::enterprise::entities::change_record::tests::{change_fields_of, record_about};
    use crate::enterprise::entities::request_record::tests::{fields, record_by};
    use crate::enterprise::entities::{
        ChangeRecord, ChangeRecordFields, RequestRecord, RequestRecordFields,
    };
    use crate::enterprise::value_objects::ActorKind;

    fn usecase(fake: &Arc<FakeAudit>) -> UngroupPurgedUsersUseCase {
        UngroupPurgedUsersUseCase::new(fake.clone(), fake.clone(), fake.clone())
    }

    fn group(replacement_id: Uuid) -> GroupedSubject {
        GroupedSubject {
            subject_hash: format!("hash-{replacement_id}"),
            kind: SubjectKind::User,
            replacement_id,
            purged_at: Utc::now(),
        }
    }

    #[tokio::test]
    async fn records_grouped_under_one_id_get_one_new_id_each() {
        let fake = FakeAudit::new();
        let grouped = Uuid::now_v7();
        let other = Uuid::now_v7();
        fake.state().grouped.push(group(grouped));
        fake.state()
            .requests
            .extend([record_by(grouped), record_by(grouped), record_by(other)]);
        fake.state().changes.extend([
            record_about(&[grouped], other),
            record_about(&[grouped], grouped),
            record_about(&[], grouped),
            record_about(&[other], other),
        ]);

        let response = usecase(&fake).handle(&Caller::system(None)).await.unwrap();

        assert_eq!(
            response,
            UngroupPurgedUsersResponse {
                users: 1,
                request_records: 2,
                change_records: 3,
                ..UngroupPurgedUsersResponse::default()
            }
        );
        let state = fake.state();
        let mut ids = vec![
            state.requests[0].actor_id().unwrap(),
            state.requests[1].actor_id().unwrap(),
            state.changes[0].subject_ids()[0],
            state.changes[1].actor_id().unwrap(),
            state.changes[2].actor_id().unwrap(),
        ];
        assert_eq!(
            state.changes[1].subject_ids(),
            &[state.changes[1].actor_id().unwrap()]
        );
        assert!(!ids.contains(&grouped));
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), 5);
        assert_eq!(state.requests[2].actor_id(), Some(other));
        assert_eq!(state.changes[3].subject_ids(), &[other]);
        assert!(state.grouped.is_empty());
    }

    #[tokio::test]
    async fn runs_once_and_records_one_action_per_user_with_counts_only() {
        let fake = FakeAudit::new();
        let grouped = Uuid::now_v7();
        fake.state()
            .grouped
            .extend([group(grouped), group(Uuid::now_v7())]);
        fake.state().requests.push(record_by(grouped));
        let usecase = usecase(&fake);

        let first = usecase.handle(&Caller::system(None)).await.unwrap();
        let again = usecase.handle(&Caller::system(None)).await.unwrap();

        assert_eq!(first.users, 2);
        assert_eq!(again, UngroupPurgedUsersResponse::default());
        let state = fake.state();
        assert_eq!(state.actions.len(), 2);
        let action = &state.actions[0];
        assert_eq!(action.action, "audit.records.anonymize");
        assert_eq!(action.actor, CallerKind::System);
        assert!(action.personal_fields.is_empty());
        assert!(action.subject_ids.is_empty());
        assert_ne!(action.entity_id, grouped);
        assert!(
            !action
                .after
                .as_ref()
                .unwrap()
                .to_string()
                .contains(&grouped.to_string())
        );
    }

    #[tokio::test]
    async fn the_sign_up_and_login_requests_of_a_grouped_user_lose_ip_and_browser() {
        let fake = FakeAudit::new();
        let grouped = Uuid::now_v7();
        let sign_up = RequestRecord::new(fields(ActorKind::Anonymous, None)).unwrap();
        let unrelated = RequestRecord::new(fields(ActorKind::Anonymous, None)).unwrap();
        let change = record_about(&[grouped], Uuid::now_v7());
        let change = ChangeRecord::restore(ChangeRecordFields {
            request_id: Some(sign_up.request_id()),
            ..change_fields_of(&change)
        })
        .unwrap();
        fake.state().grouped.push(group(grouped));
        fake.state()
            .requests
            .extend([sign_up.clone(), unrelated.clone()]);
        fake.state().changes.push(change);

        let response = usecase(&fake).handle(&Caller::system(None)).await.unwrap();

        assert_eq!(response.request_records, 1);
        let state = fake.state();
        assert!(state.requests[0].ip().is_none());
        assert!(state.requests[0].user_agent().is_none());
        assert!(state.requests[0].anonymized_at().is_some());
        assert_eq!(state.requests[1].ip(), unrelated.ip());
        assert!(!state.changes[0].subject_ids().contains(&grouped));
    }

    #[tokio::test]
    async fn a_subject_whose_batch_rewrites_nothing_is_skipped_and_the_next_ones_go_on() {
        let fake = FakeAudit::new();
        let stuck_id = Uuid::now_v7();
        let next_id = Uuid::now_v7();
        let stuck_group = group(stuck_id);
        let next_group = group(next_id);
        let stuck_record = record_by(stuck_id);
        fake.state().stuck.insert(stuck_record.id());
        fake.state()
            .grouped
            .extend([stuck_group.clone(), next_group]);
        fake.state()
            .requests
            .extend([stuck_record.clone(), record_by(next_id)]);
        let usecase = usecase(&fake);

        let first = usecase.handle(&Caller::system(None)).await.unwrap();
        let again = usecase.handle(&Caller::system(None)).await.unwrap();

        assert_eq!(first.users, 1);
        assert_eq!(first.skipped, 1);
        assert_eq!(again.users, 0);
        assert_eq!(again.skipped, 1);
        let state = fake.state();
        assert_eq!(state.grouped, vec![stuck_group]);
        assert_eq!(state.requests[0], stuck_record);
        assert_ne!(state.requests[1].actor_id(), Some(next_id));
        assert_eq!(state.actions.len(), 1);
    }

    #[tokio::test]
    async fn ungroups_more_users_than_one_round() {
        let fake = FakeAudit::new();
        let groups: Vec<GroupedSubject> = (0..SUBJECTS_PER_ROUND + 1)
            .map(|_| group(Uuid::now_v7()))
            .collect();
        fake.state().grouped.extend(groups);

        let response = usecase(&fake).handle(&Caller::system(None)).await.unwrap();

        assert_eq!(response.users, 101);
        assert!(fake.state().grouped.is_empty());
    }

    #[tokio::test]
    async fn each_new_id_is_random_without_a_timestamp() {
        let fake = FakeAudit::new();
        let grouped = Uuid::now_v7();
        fake.state().grouped.push(group(grouped));
        fake.state().requests.push(record_by(grouped));
        fake.state().changes.push(record_about(&[grouped], grouped));

        usecase(&fake).handle(&Caller::system(None)).await.unwrap();

        let state = fake.state();
        assert_eq!(state.requests[0].actor_id().unwrap().get_version_num(), 4);
        assert_eq!(state.changes[0].actor_id().unwrap().get_version_num(), 4);
        assert_eq!(state.changes[0].subject_ids()[0].get_version_num(), 4);
    }

    #[tokio::test]
    async fn a_grouped_partner_gets_one_new_id_per_record_and_keeps_the_requests() {
        let fake = FakeAudit::new();
        let grouped = Uuid::now_v7();
        fake.state().grouped.push(GroupedSubject {
            kind: SubjectKind::Partner,
            ..group(grouped)
        });
        let request = RequestRecord::new(fields(ActorKind::Anonymous, None)).unwrap();
        fake.state().requests.push(request.clone());
        fake.state().changes.extend([
            record_about(&[grouped], Uuid::now_v7()),
            record_about(&[grouped], Uuid::now_v7()),
        ]);

        let response = usecase(&fake).handle(&Caller::system(None)).await.unwrap();

        assert_eq!(response.partners, 1);
        assert_eq!(response.users, 0);
        assert_eq!(response.change_records, 2);
        let state = fake.state();
        let first = state.changes[0].subject_ids()[0];
        let second = state.changes[1].subject_ids()[0];
        assert_ne!(first, grouped);
        assert_ne!(second, grouped);
        assert_ne!(first, second);
        assert_eq!(state.requests[0], request);
        assert_eq!(state.actions[0].after.as_ref().unwrap()["kind"], "partner");
        assert!(state.grouped.is_empty());
    }

    #[tokio::test]
    async fn keeps_only_the_month_of_each_anonymization_time_once() {
        let fake = FakeAudit::new();
        let exact = Utc.with_ymd_and_hms(2026, 11, 22, 15, 42, 7).unwrap();
        let month = Utc.with_ymd_and_hms(2026, 11, 1, 0, 0, 0).unwrap();
        let request = RequestRecord::restore(RequestRecordFields {
            anonymized_at: Some(exact),
            ..fields(ActorKind::Anonymous, None)
        })
        .unwrap();
        let change = ChangeRecord::restore(ChangeRecordFields {
            anonymized_at: Some(exact),
            ..change_fields_of(&record_about(&[], Uuid::now_v7()))
        })
        .unwrap();
        let untouched = record_about(&[], Uuid::now_v7());
        fake.state().requests.push(request);
        fake.state().changes.extend([change, untouched.clone()]);
        let usecase = usecase(&fake);

        let first = usecase.handle(&Caller::system(None)).await.unwrap();
        let again = usecase.handle(&Caller::system(None)).await.unwrap();

        assert_eq!(first.truncated_request_records, 1);
        assert_eq!(first.truncated_change_records, 1);
        assert_eq!(again, UngroupPurgedUsersResponse::default());
        let state = fake.state();
        assert_eq!(state.requests[0].anonymized_at(), Some(month));
        assert_eq!(state.changes[0].anonymized_at(), Some(month));
        assert_eq!(state.changes[1], untouched);
        assert_eq!(state.actions.len(), 1);
        assert_eq!(
            state.actions[0].action,
            "audit.records.truncate_anonymized_at"
        );
    }

    #[tokio::test]
    async fn only_the_system_ungroups() {
        let result = usecase(&FakeAudit::new()).handle(&user_caller()).await;

        assert!(is_forbidden(&result));
    }
}
