use chrono::{DateTime, Utc};
use shared_kernel::DomainError;
use shared_kernel::value_objects::Channel;
use uuid::Uuid;

use crate::enterprise::value_objects::company_purge_request::status::CompanyPurgeStatus;

/// How many a person asks for in 24 hours, the canceled ones included.
pub const PURGE_REQUESTS_A_DAY: i64 = 3;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompanyPurgeRequest {
    id: Uuid,
    company_id: Uuid,
    requested_by: Uuid,
    requested_by_name: Option<String>,
    channel: Channel,
    status: CompanyPurgeStatus,
    purge_at: Option<DateTime<Utc>>,
    canceled_by: Option<Uuid>,
    owner_ids: Vec<Uuid>,
    created_at: DateTime<Utc>,
}

pub struct CompanyPurgeRequestRecord {
    pub id: Uuid,
    pub company_id: Uuid,
    pub requested_by: Uuid,
    pub requested_by_name: Option<String>,
    pub channel: Channel,
    pub status: CompanyPurgeStatus,
    pub purge_at: Option<DateTime<Utc>>,
    pub canceled_by: Option<Uuid>,
    pub owner_ids: Vec<Uuid>,
    pub created_at: DateTime<Utc>,
}

impl CompanyPurgeRequest {
    pub(super) fn new(
        company_id: Uuid,
        requested_by: Uuid,
        channel: Channel,
        owner_ids: Vec<Uuid>,
    ) -> Result<Self, DomainError> {
        Ok(Self {
            id: Uuid::now_v7(),
            company_id,
            requested_by,
            requested_by_name: None,
            channel,
            status: CompanyPurgeStatus::AwaitingCode,
            purge_at: None,
            canceled_by: None,
            owner_ids,
            created_at: shared_kernel::now(),
        })
    }

    pub fn restore(record: CompanyPurgeRequestRecord) -> Result<Self, DomainError> {
        check_state(record.status, record.purge_at, record.canceled_by)?;
        Ok(Self {
            id: record.id,
            company_id: record.company_id,
            requested_by: record.requested_by,
            requested_by_name: record.requested_by_name,
            channel: record.channel,
            status: record.status,
            purge_at: record.purge_at,
            canceled_by: record.canceled_by,
            owner_ids: record.owner_ids,
            created_at: record.created_at,
        })
    }

    pub fn id(&self) -> Uuid {
        self.id
    }

    pub fn company_id(&self) -> Uuid {
        self.company_id
    }

    pub fn requested_by(&self) -> Uuid {
        self.requested_by
    }

    pub fn requested_by_name(&self) -> Option<&str> {
        self.requested_by_name.as_deref()
    }

    pub fn channel(&self) -> Channel {
        self.channel
    }

    pub fn status(&self) -> CompanyPurgeStatus {
        self.status
    }

    pub fn purge_at(&self) -> Option<DateTime<Utc>> {
        self.purge_at
    }

    pub fn canceled_by(&self) -> Option<Uuid> {
        self.canceled_by
    }

    pub fn owner_ids(&self) -> &[Uuid] {
        &self.owner_ids
    }

    pub fn created_at(&self) -> DateTime<Utc> {
        self.created_at
    }

    pub fn blocks_a_new_request(&self) -> bool {
        matches!(
            self.status,
            CompanyPurgeStatus::Scheduled | CompanyPurgeStatus::Exporting
        )
    }

    pub fn is_due(&self, now: DateTime<Utc>) -> bool {
        self.status == CompanyPurgeStatus::Scheduled
            && self.purge_at.is_some_and(|purge_at| purge_at <= now)
    }

    pub(super) fn forget_owner(&mut self, user_id: Uuid) {
        self.owner_ids.retain(|owner_id| *owner_id != user_id);
    }

    pub(super) fn schedule(&mut self, purge_at: DateTime<Utc>) -> bool {
        if self.status != CompanyPurgeStatus::AwaitingCode {
            return false;
        }
        self.status = CompanyPurgeStatus::Scheduled;
        self.purge_at = Some(purge_at);
        true
    }

    pub(super) fn cancel(&mut self, canceled_by: Option<Uuid>) -> Option<CompanyPurgeStatus> {
        let previous = self.status;
        if !matches!(
            previous,
            CompanyPurgeStatus::AwaitingCode | CompanyPurgeStatus::Scheduled
        ) {
            return None;
        }
        self.status = CompanyPurgeStatus::Canceled;
        self.canceled_by = canceled_by;
        Some(previous)
    }

    pub(super) fn start(&mut self) -> bool {
        if self.status != CompanyPurgeStatus::Scheduled {
            return false;
        }
        self.status = CompanyPurgeStatus::Exporting;
        true
    }
}

fn check_state(
    status: CompanyPurgeStatus,
    purge_at: Option<DateTime<Utc>>,
    canceled_by: Option<Uuid>,
) -> Result<(), DomainError> {
    let consistent = match status {
        CompanyPurgeStatus::AwaitingCode => purge_at.is_none() && canceled_by.is_none(),
        CompanyPurgeStatus::Scheduled | CompanyPurgeStatus::Exporting => {
            purge_at.is_some() && canceled_by.is_none()
        }
        CompanyPurgeStatus::Canceled => true,
    };

    if consistent {
        Ok(())
    } else {
        Err(DomainError::Invalid {
            field: "status",
            message: "Pedido para apagar a companhia inconsistente.".to_string(),
        })
    }
}

#[cfg(test)]
mod tests {
    use chrono::TimeDelta;

    use super::*;

    fn awaiting() -> CompanyPurgeRequest {
        let owner_id = Uuid::now_v7();
        CompanyPurgeRequest::new(Uuid::now_v7(), owner_id, Channel::Email, vec![owner_id]).unwrap()
    }

    fn record(
        status: CompanyPurgeStatus,
        purge_at: Option<DateTime<Utc>>,
        canceled_by: Option<Uuid>,
    ) -> CompanyPurgeRequestRecord {
        CompanyPurgeRequestRecord {
            id: Uuid::now_v7(),
            company_id: Uuid::now_v7(),
            requested_by: Uuid::now_v7(),
            requested_by_name: None,
            channel: Channel::WhatsApp,
            status,
            purge_at,
            canceled_by,
            owner_ids: Vec::new(),
            created_at: Utc::now(),
        }
    }

    #[test]
    fn a_new_request_awaits_its_code_without_a_date() {
        let request = awaiting();

        assert_eq!(request.status(), CompanyPurgeStatus::AwaitingCode);
        assert!(request.purge_at().is_none());
        assert!(request.canceled_by().is_none());
        assert!(!request.blocks_a_new_request());
    }

    #[test]
    fn scheduling_sets_the_date_only_once() {
        let mut request = awaiting();
        let purge_at = Utc::now() + TimeDelta::hours(24);

        assert!(request.schedule(purge_at));
        assert!(!request.schedule(purge_at + TimeDelta::hours(1)));
        assert_eq!(request.status(), CompanyPurgeStatus::Scheduled);
        assert_eq!(request.purge_at(), Some(purge_at));
        assert!(request.blocks_a_new_request());
    }

    #[test]
    fn a_request_awaiting_its_code_or_scheduled_can_be_canceled() {
        let owner = Uuid::now_v7();
        let mut awaiting_code = awaiting();
        let mut scheduled = awaiting();
        scheduled.schedule(Utc::now());

        assert_eq!(
            awaiting_code.cancel(Some(owner)),
            Some(CompanyPurgeStatus::AwaitingCode)
        );
        assert_eq!(scheduled.cancel(None), Some(CompanyPurgeStatus::Scheduled));
        assert_eq!(awaiting_code.status(), CompanyPurgeStatus::Canceled);
        assert_eq!(awaiting_code.canceled_by(), Some(owner));
        assert!(scheduled.canceled_by().is_none());
        assert_eq!(scheduled.status(), CompanyPurgeStatus::Canceled);
    }

    #[test]
    fn an_exporting_or_canceled_request_cannot_be_canceled() {
        let mut exporting = awaiting();
        exporting.schedule(Utc::now());
        exporting.start();
        let mut canceled = awaiting();
        canceled.cancel(None);

        assert_eq!(exporting.cancel(Some(Uuid::now_v7())), None);
        assert_eq!(canceled.cancel(Some(Uuid::now_v7())), None);
        assert_eq!(exporting.status(), CompanyPurgeStatus::Exporting);
        assert!(canceled.canceled_by().is_none());
    }

    #[test]
    fn only_a_scheduled_request_starts() {
        let mut request = awaiting();

        assert!(!request.start());
        request.schedule(Utc::now());
        assert!(request.start());
        assert_eq!(request.status(), CompanyPurgeStatus::Exporting);
        assert!(request.blocks_a_new_request());
    }

    #[test]
    fn is_due_only_when_scheduled_and_its_date_has_passed() {
        let now = Utc::now();
        let mut request = awaiting();
        assert!(!request.is_due(now));

        request.schedule(now + TimeDelta::minutes(1));
        assert!(!request.is_due(now));
        assert!(request.is_due(now + TimeDelta::minutes(1)));
    }

    #[test]
    fn restore_keeps_the_stored_values() {
        let mut request = awaiting();
        request.schedule(Utc::now());

        let restored = CompanyPurgeRequest::restore(CompanyPurgeRequestRecord {
            id: request.id(),
            company_id: request.company_id(),
            requested_by: request.requested_by(),
            requested_by_name: None,
            channel: request.channel(),
            status: request.status(),
            purge_at: request.purge_at(),
            canceled_by: request.canceled_by(),
            owner_ids: request.owner_ids().to_vec(),
            created_at: request.created_at(),
        })
        .unwrap();

        assert_eq!(restored, request);
    }

    #[test]
    fn the_name_of_whoever_asked_comes_only_from_the_stored_users() {
        let restored = CompanyPurgeRequest::restore(CompanyPurgeRequestRecord {
            requested_by_name: Some("Ana".to_string()),
            ..record(CompanyPurgeStatus::Scheduled, Some(Utc::now()), None)
        })
        .unwrap();

        assert_eq!(restored.requested_by_name(), Some("Ana"));
        assert_eq!(awaiting().requested_by_name(), None);
    }

    #[test]
    fn restore_rejects_a_date_that_does_not_fit_the_status() {
        for (status, purge_at) in [
            (CompanyPurgeStatus::AwaitingCode, Some(Utc::now())),
            (CompanyPurgeStatus::Scheduled, None),
            (CompanyPurgeStatus::Exporting, None),
        ] {
            assert!(matches!(
                CompanyPurgeRequest::restore(record(status, purge_at, None)),
                Err(DomainError::Invalid {
                    field: "status",
                    ..
                })
            ));
        }
    }

    #[test]
    fn restore_rejects_who_canceled_on_a_request_not_canceled() {
        assert!(matches!(
            CompanyPurgeRequest::restore(record(
                CompanyPurgeStatus::Scheduled,
                Some(Utc::now()),
                Some(Uuid::now_v7())
            )),
            Err(DomainError::Invalid {
                field: "status",
                ..
            })
        ));
        assert!(
            CompanyPurgeRequest::restore(record(
                CompanyPurgeStatus::Canceled,
                None,
                Some(Uuid::now_v7())
            ))
            .is_ok()
        );
    }
}
