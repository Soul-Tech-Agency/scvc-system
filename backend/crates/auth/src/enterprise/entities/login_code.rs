use std::fmt;

use chrono::{DateTime, Duration, SubsecRound, Utc};
use shared_kernel::DomainError;
use shared_kernel::value_objects::{Channel, LoginCodePurpose};
use uuid::Uuid;

pub(crate) const CODE_LIFETIME_MINUTES: i64 = 10;
pub(crate) const MAX_ATTEMPTS: i16 = 5;

#[derive(Clone, PartialEq, Eq)]
pub struct LoginCode {
    id: Uuid,
    user_id: Uuid,
    purpose: LoginCodePurpose,
    purge_request_id: Option<Uuid>,
    channel: Channel,
    destination: String,
    code_hash: String,
    attempts: i16,
    expires_at: DateTime<Utc>,
    used_at: Option<DateTime<Utc>>,
    created_at: DateTime<Utc>,
}

impl fmt::Debug for LoginCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("LoginCode")
            .field("id", &self.id)
            .field("user_id", &self.user_id)
            .field("purpose", &self.purpose)
            .field("purge_request_id", &self.purge_request_id)
            .field("channel", &self.channel)
            .field("attempts", &self.attempts)
            .field("expires_at", &self.expires_at)
            .field("used_at", &self.used_at)
            .field("created_at", &self.created_at)
            .finish_non_exhaustive()
    }
}

pub struct LoginCodeFields {
    pub id: Uuid,
    pub user_id: Uuid,
    pub purpose: LoginCodePurpose,
    pub purge_request_id: Option<Uuid>,
    pub channel: Channel,
    pub destination: String,
    pub code_hash: String,
    pub attempts: i16,
    pub expires_at: DateTime<Utc>,
    pub used_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
}

impl LoginCode {
    pub fn new(
        user_id: Uuid,
        purpose: LoginCodePurpose,
        purge_request_id: Option<Uuid>,
        channel: Channel,
        destination: String,
        code_hash: String,
        now: DateTime<Utc>,
    ) -> Result<Self, DomainError> {
        let now = now.trunc_subsecs(6);
        Self::restore(LoginCodeFields {
            id: Uuid::now_v7(),
            user_id,
            purpose,
            purge_request_id,
            channel,
            destination,
            code_hash,
            attempts: 0,
            expires_at: now + Duration::minutes(CODE_LIFETIME_MINUTES),
            used_at: None,
            created_at: now,
        })
    }

    pub fn restore(fields: LoginCodeFields) -> Result<Self, DomainError> {
        let confirms_a_purge = matches!(
            fields.purpose,
            LoginCodePurpose::CompanyPurge | LoginCodePurpose::UserPurge
        );
        if confirms_a_purge != fields.purge_request_id.is_some() {
            return Err(DomainError::invalid(
                "purge_request_id",
                "Pedido de exclusão inválido para esta finalidade.",
            ));
        }
        if fields.destination.trim().is_empty() {
            return Err(DomainError::invalid("destination", "Informe o destino."));
        }
        if fields.code_hash.is_empty() {
            return Err(DomainError::invalid("code_hash", "Código inválido."));
        }
        if !(0..=MAX_ATTEMPTS).contains(&fields.attempts) {
            return Err(DomainError::invalid("attempts", "Tentativas inválidas."));
        }
        Ok(Self {
            id: fields.id,
            user_id: fields.user_id,
            purpose: fields.purpose,
            purge_request_id: fields.purge_request_id,
            channel: fields.channel,
            destination: fields.destination,
            code_hash: fields.code_hash,
            attempts: fields.attempts,
            expires_at: fields.expires_at,
            used_at: fields.used_at,
            created_at: fields.created_at,
        })
    }

    pub fn id(&self) -> Uuid {
        self.id
    }

    pub fn user_id(&self) -> Uuid {
        self.user_id
    }

    pub fn purpose(&self) -> LoginCodePurpose {
        self.purpose
    }

    pub fn purge_request_id(&self) -> Option<Uuid> {
        self.purge_request_id
    }

    pub fn channel(&self) -> Channel {
        self.channel
    }

    pub fn destination(&self) -> &str {
        &self.destination
    }

    pub fn code_hash(&self) -> &str {
        &self.code_hash
    }

    pub fn attempts(&self) -> i16 {
        self.attempts
    }

    pub fn expires_at(&self) -> DateTime<Utc> {
        self.expires_at
    }

    pub fn used_at(&self) -> Option<DateTime<Utc>> {
        self.used_at
    }

    pub fn created_at(&self) -> DateTime<Utc> {
        self.created_at
    }

    pub fn can_be_tried(&self, now: DateTime<Utc>) -> bool {
        self.used_at.is_none() && now < self.expires_at && self.attempts < MAX_ATTEMPTS
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn code(
        purpose: LoginCodePurpose,
        purge_request_id: Option<Uuid>,
    ) -> Result<LoginCode, DomainError> {
        LoginCode::new(
            Uuid::now_v7(),
            purpose,
            purge_request_id,
            Channel::Email,
            "ana@example.com".into(),
            "hash".into(),
            Utc::now(),
        )
    }

    fn fields(
        attempts: i16,
        used_at: Option<DateTime<Utc>>,
        expires_at: DateTime<Utc>,
    ) -> LoginCodeFields {
        LoginCodeFields {
            id: Uuid::now_v7(),
            user_id: Uuid::now_v7(),
            purpose: LoginCodePurpose::Login,
            purge_request_id: None,
            channel: Channel::WhatsApp,
            destination: "+5514999999999".into(),
            code_hash: "hash".into(),
            attempts,
            expires_at,
            used_at,
            created_at: Utc::now(),
        }
    }

    #[test]
    fn new_code_expires_in_ten_minutes_with_no_attempts() {
        let now = Utc::now().trunc_subsecs(6);
        let code = LoginCode::new(
            Uuid::now_v7(),
            LoginCodePurpose::Login,
            None,
            Channel::Email,
            "ana@example.com".into(),
            "hash".into(),
            now,
        )
        .unwrap();

        assert_eq!(code.expires_at(), now + Duration::minutes(10));
        assert_eq!(code.created_at(), now);
        assert_eq!(code.attempts(), 0);
        assert_eq!(code.used_at(), None);
        assert!(code.can_be_tried(now));
    }

    #[test]
    fn rejects_purge_request_on_a_login_code() {
        assert!(matches!(
            code(LoginCodePurpose::Login, Some(Uuid::now_v7())),
            Err(DomainError::Invalid {
                field: "purge_request_id",
                ..
            })
        ));
    }

    #[test]
    fn rejects_company_purge_code_without_purge_request() {
        assert!(matches!(
            code(LoginCodePurpose::CompanyPurge, None),
            Err(DomainError::Invalid {
                field: "purge_request_id",
                ..
            })
        ));
    }

    #[test]
    fn accepts_company_purge_code_with_purge_request() {
        assert!(code(LoginCodePurpose::CompanyPurge, Some(Uuid::now_v7())).is_ok());
    }

    #[test]
    fn rejects_user_purge_code_without_purge_request() {
        assert!(matches!(
            code(LoginCodePurpose::UserPurge, None),
            Err(DomainError::Invalid {
                field: "purge_request_id",
                ..
            })
        ));
    }

    #[test]
    fn accepts_user_purge_code_with_purge_request() {
        assert!(code(LoginCodePurpose::UserPurge, Some(Uuid::now_v7())).is_ok());
    }

    #[test]
    fn rejects_empty_destination() {
        let result = LoginCode::new(
            Uuid::now_v7(),
            LoginCodePurpose::SignUp,
            None,
            Channel::Email,
            "  ".into(),
            "hash".into(),
            Utc::now(),
        );

        assert!(matches!(
            result,
            Err(DomainError::Invalid {
                field: "destination",
                ..
            })
        ));
    }

    #[test]
    fn rejects_attempts_out_of_range() {
        let later = Utc::now() + Duration::minutes(5);

        assert!(matches!(
            LoginCode::restore(fields(6, None, later)),
            Err(DomainError::Invalid {
                field: "attempts",
                ..
            })
        ));
        assert!(matches!(
            LoginCode::restore(fields(-1, None, later)),
            Err(DomainError::Invalid {
                field: "attempts",
                ..
            })
        ));
    }

    #[test]
    fn expired_code_cannot_be_tried() {
        let now = Utc::now().trunc_subsecs(6);
        let code = LoginCode::restore(fields(0, None, now)).unwrap();

        assert!(!code.can_be_tried(now));
    }

    #[test]
    fn used_code_cannot_be_tried() {
        let now = Utc::now().trunc_subsecs(6);
        let code = LoginCode::restore(fields(0, Some(now), now + Duration::minutes(5))).unwrap();

        assert!(!code.can_be_tried(now));
    }

    #[test]
    fn code_with_five_attempts_cannot_be_tried() {
        let now = Utc::now().trunc_subsecs(6);
        let code = LoginCode::restore(fields(5, None, now + Duration::minutes(5))).unwrap();

        assert!(!code.can_be_tried(now));
    }

    #[test]
    fn code_with_four_attempts_can_still_be_tried() {
        let now = Utc::now().trunc_subsecs(6);
        let code = LoginCode::restore(fields(4, None, now + Duration::minutes(5))).unwrap();

        assert!(code.can_be_tried(now));
    }

    #[test]
    fn debug_hides_the_destination_and_the_hash() {
        let code = code(LoginCodePurpose::Login, None).unwrap();

        let output = format!("{code:?}");

        assert!(output.contains(&code.id().to_string()));
        assert!(!output.contains("ana@example.com"));
        assert!(!output.contains("hash"));
    }
}
