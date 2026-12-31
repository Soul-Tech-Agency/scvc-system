use chrono::{DateTime, TimeDelta, Utc};
use shared_kernel::DomainError;
use uuid::Uuid;

use crate::enterprise::value_objects::secret::SecretHash;

pub const LIFETIME: TimeDelta = TimeDelta::days(30);
const MAX_TEXT_LENGTH: usize = 500;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Session {
    id: Uuid,
    user_id: Uuid,
    token_hash: SecretHash,
    device_hash: Option<SecretHash>,
    ip: Option<String>,
    user_agent: Option<String>,
    created_at: DateTime<Utc>,
    expires_at: DateTime<Utc>,
    ended_at: Option<DateTime<Utc>>,
}

pub struct SessionRecord {
    pub id: Uuid,
    pub user_id: Uuid,
    pub token_hash: SecretHash,
    pub device_hash: Option<SecretHash>,
    pub ip: Option<String>,
    pub user_agent: Option<String>,
    pub created_at: DateTime<Utc>,
    pub expires_at: DateTime<Utc>,
    pub ended_at: Option<DateTime<Utc>>,
}

impl Session {
    pub fn new(
        user_id: Uuid,
        token_hash: SecretHash,
        ip: Option<&str>,
        user_agent: Option<&str>,
    ) -> Result<Self, DomainError> {
        let created_at = shared_kernel::now();

        Ok(Self {
            id: Uuid::now_v7(),
            user_id,
            token_hash,
            device_hash: None,
            ip: clean(ip, MAX_TEXT_LENGTH),
            user_agent: clean(user_agent, MAX_TEXT_LENGTH),
            created_at,
            expires_at: created_at + LIFETIME,
            ended_at: None,
        })
    }

    pub fn with_device(mut self, device_hash: SecretHash) -> Self {
        self.device_hash = Some(device_hash);
        self
    }

    pub fn restore(record: SessionRecord) -> Result<Self, DomainError> {
        if record.expires_at < record.created_at {
            return Err(DomainError::Invalid {
                field: "expires_at",
                message: "A sessão expira antes de começar.".to_string(),
            });
        }

        Ok(Self {
            id: record.id,
            user_id: record.user_id,
            token_hash: record.token_hash,
            device_hash: record.device_hash,
            ip: record.ip,
            user_agent: record.user_agent,
            created_at: record.created_at,
            expires_at: record.expires_at,
            ended_at: record.ended_at,
        })
    }

    pub fn id(&self) -> Uuid {
        self.id
    }

    pub fn user_id(&self) -> Uuid {
        self.user_id
    }

    pub fn token_hash(&self) -> &SecretHash {
        &self.token_hash
    }

    /// The hash of the browser's cookie. It never leaves `auth`: not even the audit carries it.
    pub fn device_hash(&self) -> Option<&SecretHash> {
        self.device_hash.as_ref()
    }

    pub fn ip(&self) -> Option<&str> {
        self.ip.as_deref()
    }

    pub fn user_agent(&self) -> Option<&str> {
        self.user_agent.as_deref()
    }

    pub fn created_at(&self) -> DateTime<Utc> {
        self.created_at
    }

    pub fn expires_at(&self) -> DateTime<Utc> {
        self.expires_at
    }

    pub fn ended_at(&self) -> Option<DateTime<Utc>> {
        self.ended_at
    }

    pub fn is_active(&self, now: DateTime<Utc>) -> bool {
        self.ended_at.is_none() && now < self.expires_at
    }

    pub fn end(&mut self, now: DateTime<Utc>) {
        if self.ended_at.is_none() {
            self.ended_at = Some(now);
        }
    }
}

fn clean(value: Option<&str>, max_length: usize) -> Option<String> {
    value
        .map(|value| {
            value
                .trim()
                .chars()
                .filter(|character| !character.is_control())
                .take(max_length)
                .collect::<String>()
        })
        .filter(|value| !value.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn session(ip: Option<&str>, user_agent: Option<&str>) -> Session {
        Session::new(Uuid::now_v7(), SecretHash::of("token"), ip, user_agent).unwrap()
    }

    #[test]
    fn lasts_thirty_days_from_creation() {
        let session = session(None, None);

        assert_eq!(
            session.expires_at() - session.created_at(),
            TimeDelta::days(30)
        );
        assert!(session.is_active(session.created_at()));
        assert!(!session.is_active(session.expires_at()));
    }

    #[test]
    fn keeps_the_ip_and_the_user_agent() {
        let session = session(Some("203.0.113.7"), Some(" Mozilla/5.0 "));

        assert_eq!(session.ip(), Some("203.0.113.7"));
        assert_eq!(session.user_agent(), Some("Mozilla/5.0"));
    }

    #[test]
    fn a_blank_user_agent_is_none() {
        assert_eq!(session(None, Some("  ")).user_agent(), None);
    }

    #[test]
    fn a_long_user_agent_is_cut_at_500_characters() {
        let long = "a".repeat(600);

        assert_eq!(session(None, Some(&long)).user_agent().unwrap().len(), 500);
    }

    #[test]
    fn the_user_agent_is_cut_at_500_characters_not_at_500_bytes() {
        let long = "ã".repeat(600);

        let cut = session(None, Some(&long)).user_agent().unwrap().to_string();

        assert_eq!(cut.chars().count(), 500);
        assert_eq!(cut, "ã".repeat(500));
    }

    #[test]
    fn control_characters_never_reach_the_ip_or_the_user_agent() {
        let session = session(
            Some("203.0.113.7\r\n"),
            Some("Mozilla\u{0}/5.0\nInjected: 1"),
        );

        assert_eq!(session.ip(), Some("203.0.113.7"));
        assert_eq!(session.user_agent(), Some("Mozilla/5.0Injected: 1"));
    }

    #[test]
    fn a_blank_ip_is_none() {
        assert_eq!(session(Some(" \t"), None).ip(), None);
    }

    #[test]
    fn ending_keeps_the_first_end() {
        let mut session = session(None, None);
        let first = Utc::now();
        session.end(first);

        session.end(first + TimeDelta::minutes(1));

        assert_eq!(session.ended_at(), Some(first));
        assert!(!session.is_active(first));
    }

    #[test]
    fn restore_keeps_every_field() {
        let mut session = session(Some("203.0.113.7"), Some("Mozilla/5.0"))
            .with_device(SecretHash::of("browser"));
        session.end(Utc::now());

        let restored = Session::restore(SessionRecord {
            id: session.id(),
            user_id: session.user_id(),
            token_hash: session.token_hash().clone(),
            device_hash: session.device_hash().cloned(),
            ip: session.ip().map(str::to_string),
            user_agent: session.user_agent().map(str::to_string),
            created_at: session.created_at(),
            expires_at: session.expires_at(),
            ended_at: session.ended_at(),
        })
        .unwrap();

        assert_eq!(restored, session);
    }

    #[test]
    fn restore_rejects_a_session_that_expires_before_it_starts() {
        let now = Utc::now();

        assert!(
            Session::restore(SessionRecord {
                id: Uuid::now_v7(),
                user_id: Uuid::now_v7(),
                token_hash: SecretHash::of("token"),
                device_hash: None,
                ip: None,
                user_agent: None,
                created_at: now,
                expires_at: now - TimeDelta::seconds(1),
                ended_at: None,
            })
            .is_err()
        );
    }
}
