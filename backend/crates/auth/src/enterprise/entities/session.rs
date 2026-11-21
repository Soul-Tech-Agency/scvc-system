use std::fmt;

use chrono::{DateTime, Duration, SubsecRound, Utc};
use shared_kernel::DomainError;
use uuid::Uuid;

pub(crate) const SESSION_LIFETIME_DAYS: i64 = 30;
pub(crate) const MAX_USER_AGENT_LENGTH: usize = 512;

#[derive(Clone, PartialEq, Eq)]
pub struct Session {
    id: Uuid,
    user_id: Uuid,
    token_hash: String,
    ip: Option<String>,
    user_agent: Option<String>,
    created_at: DateTime<Utc>,
    expires_at: DateTime<Utc>,
    ended_at: Option<DateTime<Utc>>,
}

impl fmt::Debug for Session {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Session")
            .field("id", &self.id)
            .field("user_id", &self.user_id)
            .field("created_at", &self.created_at)
            .field("expires_at", &self.expires_at)
            .field("ended_at", &self.ended_at)
            .finish_non_exhaustive()
    }
}

pub struct SessionFields {
    pub id: Uuid,
    pub user_id: Uuid,
    pub token_hash: String,
    pub ip: Option<String>,
    pub user_agent: Option<String>,
    pub created_at: DateTime<Utc>,
    pub expires_at: DateTime<Utc>,
    pub ended_at: Option<DateTime<Utc>>,
}

impl Session {
    pub fn new(
        user_id: Uuid,
        token_hash: String,
        ip: Option<String>,
        user_agent: Option<String>,
        now: DateTime<Utc>,
    ) -> Result<Self, DomainError> {
        let now = now.trunc_subsecs(6);
        let user_agent =
            user_agent.map(|value| value.chars().take(MAX_USER_AGENT_LENGTH).collect());
        Self::restore(SessionFields {
            id: Uuid::now_v7(),
            user_id,
            token_hash,
            ip,
            user_agent,
            created_at: now,
            expires_at: now + Duration::days(SESSION_LIFETIME_DAYS),
            ended_at: None,
        })
    }

    pub fn restore(fields: SessionFields) -> Result<Self, DomainError> {
        if fields.token_hash.is_empty() {
            return Err(DomainError::invalid("token_hash", "Sessão inválida."));
        }
        if fields
            .user_agent
            .as_ref()
            .is_some_and(|value| value.chars().count() > MAX_USER_AGENT_LENGTH)
        {
            return Err(DomainError::invalid("user_agent", "Navegador inválido."));
        }
        Ok(Self {
            id: fields.id,
            user_id: fields.user_id,
            token_hash: fields.token_hash,
            ip: fields.ip,
            user_agent: fields.user_agent,
            created_at: fields.created_at,
            expires_at: fields.expires_at,
            ended_at: fields.ended_at,
        })
    }

    pub fn id(&self) -> Uuid {
        self.id
    }

    pub fn user_id(&self) -> Uuid {
        self.user_id
    }

    pub fn token_hash(&self) -> &str {
        &self.token_hash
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
            self.ended_at = Some(now.trunc_subsecs(6));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn session(user_agent: Option<String>, now: DateTime<Utc>) -> Session {
        Session::new(
            Uuid::now_v7(),
            "hash".into(),
            Some("10.0.0.1".into()),
            user_agent,
            now,
        )
        .unwrap()
    }

    #[test]
    fn new_session_lasts_thirty_days() {
        let now = Utc::now().trunc_subsecs(6);
        let session = session(None, now);

        assert_eq!(session.created_at(), now);
        assert_eq!(session.expires_at(), now + Duration::days(30));
        assert_eq!(session.ended_at(), None);
        assert!(session.is_active(now));
    }

    #[test]
    fn truncates_user_agent_to_512_characters() {
        let session = session(Some("á".repeat(600)), Utc::now());

        assert_eq!(
            session.user_agent().map(|value| value.chars().count()),
            Some(512)
        );
    }

    #[test]
    fn keeps_short_user_agent() {
        let session = session(Some("Mozilla/5.0".into()), Utc::now());

        assert_eq!(session.user_agent(), Some("Mozilla/5.0"));
    }

    #[test]
    fn rejects_empty_token_hash() {
        let result = Session::new(Uuid::now_v7(), String::new(), None, None, Utc::now());

        assert!(matches!(
            result,
            Err(DomainError::Invalid {
                field: "token_hash",
                ..
            })
        ));
    }

    #[test]
    fn expired_session_is_not_active() {
        let now = Utc::now().trunc_subsecs(6);
        let session = session(None, now - Duration::days(30));

        assert!(!session.is_active(now));
    }

    #[test]
    fn ended_session_is_not_active() {
        let now = Utc::now().trunc_subsecs(6);
        let mut session = session(None, now);

        session.end(now);

        assert_eq!(session.ended_at(), Some(now));
        assert!(!session.is_active(now));
    }

    #[test]
    fn ending_twice_keeps_the_first_time() {
        let now = Utc::now().trunc_subsecs(6);
        let mut session = session(None, now);

        session.end(now);
        session.end(now + Duration::minutes(1));

        assert_eq!(session.ended_at(), Some(now));
    }

    #[test]
    fn debug_hides_the_hash_the_ip_and_the_user_agent() {
        let session = session(Some("Firefox".into()), Utc::now());

        let output = format!("{session:?}");

        assert!(output.contains(&session.id().to_string()));
        assert!(!output.contains("10.0.0.1"));
        assert!(!output.contains("Firefox"));
        assert!(!output.contains("hash"));
    }
}
