use chrono::{DateTime, TimeDelta, Utc};
use uuid::Uuid;

use crate::enterprise::value_objects::assistant_scope::AssistantScope;
use crate::enterprise::value_objects::secret::{Secret, SecretHash};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TokenKind {
    Access,
    Refresh,
}

impl TokenKind {
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "access" => Some(Self::Access),
            "refresh" => Some(Self::Refresh),
            _ => None,
        }
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Access => "access",
            Self::Refresh => "refresh",
        }
    }

    pub fn prefix(&self) -> &'static str {
        match self {
            Self::Access => "sca_",
            Self::Refresh => "scr_",
        }
    }

    pub fn lifetime(&self) -> TimeDelta {
        match self {
            Self::Access => TimeDelta::hours(1),
            Self::Refresh => TimeDelta::days(30),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AssistantToken {
    pub id: Uuid,
    pub connection_id: Uuid,
    pub kind: TokenKind,
    pub token_hash: SecretHash,
    pub created_at: DateTime<Utc>,
    pub expires_at: DateTime<Utc>,
    pub spent_at: Option<DateTime<Utc>>,
}

impl AssistantToken {
    pub fn issue(
        connection_id: Uuid,
        kind: TokenKind,
        secret: &Secret,
        now: DateTime<Utc>,
    ) -> (String, Self) {
        let token = format!("{}{}", kind.prefix(), secret.as_str());
        let issued = Self {
            id: Uuid::now_v7(),
            connection_id,
            kind,
            token_hash: SecretHash::of(&token),
            created_at: now,
            expires_at: now + kind.lifetime(),
            spent_at: None,
        };
        (token, issued)
    }

    pub fn is_live(&self, now: DateTime<Utc>) -> bool {
        self.spent_at.is_none() && now < self.expires_at
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AssistantConnection {
    pub id: Uuid,
    pub user_id: Uuid,
    pub company_id: Uuid,
    pub client_id: String,
    pub client_name: String,
    pub scope: AssistantScope,
    pub resource: String,
    pub created_at: DateTime<Utc>,
    pub last_used_at: Option<DateTime<Utc>>,
    pub last_refreshed_at: Option<DateTime<Utc>>,
    pub revoked_at: Option<DateTime<Utc>>,
}

#[cfg(test)]
mod tests {
    use std::convert::Infallible;

    use super::*;

    fn secret() -> Secret {
        Secret::generate(|bytes| {
            bytes.fill(9);
            Ok::<_, Infallible>(())
        })
        .unwrap()
    }

    #[test]
    fn an_access_token_is_prefixed_and_lives_one_hour() {
        let now = Utc::now();

        let (token, issued) =
            AssistantToken::issue(Uuid::now_v7(), TokenKind::Access, &secret(), now);

        assert!(token.starts_with("sca_"));
        assert_eq!(issued.expires_at, now + TimeDelta::hours(1));
        assert!(issued.token_hash.matches(&token));
        assert!(!issued.token_hash.matches(secret().as_str()));
    }

    #[test]
    fn a_refresh_token_is_prefixed_and_lives_thirty_days() {
        let now = Utc::now();

        let (token, issued) =
            AssistantToken::issue(Uuid::now_v7(), TokenKind::Refresh, &secret(), now);

        assert!(token.starts_with("scr_"));
        assert_eq!(issued.expires_at, now + TimeDelta::days(30));
    }

    #[test]
    fn a_token_is_live_until_spent_or_expired() {
        let now = Utc::now();
        let (_, mut issued) =
            AssistantToken::issue(Uuid::now_v7(), TokenKind::Refresh, &secret(), now);

        assert!(issued.is_live(now));
        assert!(!issued.is_live(issued.expires_at));
        issued.spent_at = Some(now);
        assert!(!issued.is_live(now));
    }

    #[test]
    fn kinds_round_trip_through_their_text() {
        for kind in [TokenKind::Access, TokenKind::Refresh] {
            assert_eq!(TokenKind::parse(kind.as_str()), Some(kind));
        }
        assert_eq!(TokenKind::parse("other"), None);
    }
}
