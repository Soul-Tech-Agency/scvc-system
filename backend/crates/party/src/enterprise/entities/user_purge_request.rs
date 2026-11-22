use chrono::{DateTime, Duration, SubsecRound, Utc};
use shared_kernel::DomainError;
use shared_kernel::value_objects::Channel;
use uuid::Uuid;

use crate::enterprise::value_objects::UserPurgeStatus;

pub(crate) const PURGE_DELAY_HOURS: i64 = 24;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct UserPurgeRequest {
    id: Uuid,
    user_id: Uuid,
    channel: Channel,
    status: UserPurgeStatus,
    purge_at: Option<DateTime<Utc>>,
    created_at: DateTime<Utc>,
}

impl UserPurgeRequest {
    pub(crate) fn new(user_id: Uuid, channel: Channel) -> Self {
        Self {
            id: Uuid::now_v7(),
            user_id,
            channel,
            status: UserPurgeStatus::AwaitingCode,
            purge_at: None,
            created_at: Utc::now().trunc_subsecs(6),
        }
    }

    pub(crate) fn restore(
        id: Uuid,
        user_id: Uuid,
        channel: Channel,
        status: UserPurgeStatus,
        purge_at: Option<DateTime<Utc>>,
        created_at: DateTime<Utc>,
    ) -> Result<Self, DomainError> {
        let consistent = match status {
            UserPurgeStatus::AwaitingCode => purge_at.is_none(),
            UserPurgeStatus::Scheduled => purge_at.is_some(),
            UserPurgeStatus::Canceled => true,
        };
        if !consistent {
            return Err(DomainError::invalid(
                "purge_at",
                "Data da exclusão inválida para a situação do pedido.",
            ));
        }
        Ok(Self {
            id,
            user_id,
            channel,
            status,
            purge_at,
            created_at,
        })
    }

    pub(crate) fn id(&self) -> Uuid {
        self.id
    }

    pub(crate) fn user_id(&self) -> Uuid {
        self.user_id
    }

    pub(crate) fn channel(&self) -> Channel {
        self.channel
    }

    pub(crate) fn status(&self) -> UserPurgeStatus {
        self.status
    }

    pub(crate) fn purge_at(&self) -> Option<DateTime<Utc>> {
        self.purge_at
    }

    pub(crate) fn created_at(&self) -> DateTime<Utc> {
        self.created_at
    }

    pub(crate) fn is_open(&self) -> bool {
        matches!(
            self.status,
            UserPurgeStatus::AwaitingCode | UserPurgeStatus::Scheduled
        )
    }

    pub(crate) fn is_due(&self, now: DateTime<Utc>) -> bool {
        self.status == UserPurgeStatus::Scheduled && self.purge_at.is_some_and(|at| at <= now)
    }

    pub(crate) fn schedule(&mut self, confirmed_at: DateTime<Utc>) -> bool {
        if self.status != UserPurgeStatus::AwaitingCode {
            return false;
        }
        self.status = UserPurgeStatus::Scheduled;
        self.purge_at = Some(confirmed_at.trunc_subsecs(6) + Duration::hours(PURGE_DELAY_HOURS));
        true
    }

    pub(crate) fn cancel(&mut self) -> bool {
        if !self.is_open() {
            return false;
        }
        self.status = UserPurgeStatus::Canceled;
        true
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn scheduled(user_id: Uuid, purge_at: DateTime<Utc>) -> UserPurgeRequest {
        UserPurgeRequest::restore(
            Uuid::now_v7(),
            user_id,
            Channel::Email,
            UserPurgeStatus::Scheduled,
            Some(purge_at.trunc_subsecs(6)),
            Utc::now().trunc_subsecs(6),
        )
        .unwrap()
    }

    #[test]
    fn a_new_request_awaits_the_code() {
        let user_id = Uuid::now_v7();

        let request = UserPurgeRequest::new(user_id, Channel::WhatsApp);

        assert_eq!(request.user_id(), user_id);
        assert_eq!(request.channel(), Channel::WhatsApp);
        assert_eq!(request.status(), UserPurgeStatus::AwaitingCode);
        assert_eq!(request.purge_at(), None);
        assert!(request.is_open());
    }

    #[test]
    fn schedule_sets_the_purge_24_hours_after_the_confirmation() {
        let mut request = UserPurgeRequest::new(Uuid::now_v7(), Channel::Email);
        let confirmed_at = Utc::now().trunc_subsecs(6);

        assert!(request.schedule(confirmed_at));

        assert_eq!(request.status(), UserPurgeStatus::Scheduled);
        assert_eq!(request.purge_at(), Some(confirmed_at + Duration::hours(24)));
        assert!(request.is_open());
    }

    #[test]
    fn only_a_request_awaiting_the_code_can_be_scheduled() {
        let mut request = scheduled(Uuid::now_v7(), Utc::now());
        let purge_at = request.purge_at();

        assert!(!request.schedule(Utc::now()));
        assert_eq!(request.purge_at(), purge_at);

        let mut canceled = UserPurgeRequest::new(Uuid::now_v7(), Channel::Email);
        canceled.cancel();
        assert!(!canceled.schedule(Utc::now()));
        assert_eq!(canceled.status(), UserPurgeStatus::Canceled);
    }

    #[test]
    fn cancel_works_while_awaiting_the_code_or_scheduled() {
        let mut awaiting = UserPurgeRequest::new(Uuid::now_v7(), Channel::Email);
        let mut scheduled = scheduled(Uuid::now_v7(), Utc::now());

        assert!(awaiting.cancel());
        assert!(scheduled.cancel());

        assert_eq!(awaiting.status(), UserPurgeStatus::Canceled);
        assert_eq!(scheduled.status(), UserPurgeStatus::Canceled);
        assert!(!scheduled.is_open());
    }

    #[test]
    fn a_canceled_request_cannot_be_canceled_again() {
        let mut request = UserPurgeRequest::new(Uuid::now_v7(), Channel::Email);
        request.cancel();

        assert!(!request.cancel());
    }

    #[test]
    fn is_due_only_when_scheduled_and_its_time_has_passed() {
        let now = Utc::now();
        let due = scheduled(Uuid::now_v7(), now - Duration::minutes(1));
        let later = scheduled(Uuid::now_v7(), now + Duration::minutes(1));
        let awaiting = UserPurgeRequest::new(Uuid::now_v7(), Channel::Email);

        assert!(due.is_due(now));
        assert!(!later.is_due(now));
        assert!(!awaiting.is_due(now));
    }

    #[test]
    fn restore_rejects_a_scheduled_request_without_purge_at() {
        let result = UserPurgeRequest::restore(
            Uuid::now_v7(),
            Uuid::now_v7(),
            Channel::Email,
            UserPurgeStatus::Scheduled,
            None,
            Utc::now(),
        );

        assert!(matches!(
            result,
            Err(DomainError::Invalid {
                field: "purge_at",
                ..
            })
        ));
    }

    #[test]
    fn restore_rejects_a_request_awaiting_the_code_with_purge_at() {
        let result = UserPurgeRequest::restore(
            Uuid::now_v7(),
            Uuid::now_v7(),
            Channel::Email,
            UserPurgeStatus::AwaitingCode,
            Some(Utc::now()),
            Utc::now(),
        );

        assert!(result.is_err());
    }
}
