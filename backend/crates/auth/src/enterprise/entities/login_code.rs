use chrono::{DateTime, TimeDelta, Utc};
use shared_kernel::DomainError;
use shared_kernel::value_objects::{Channel, LoginCodePurpose};
use uuid::Uuid;

use super::login_activity::LoginActivity;
use crate::enterprise::value_objects::login_code::code_secret::CodeSecret;

pub const LIFETIME: TimeDelta = TimeDelta::minutes(10);
pub const MAX_ATTEMPTS: i16 = 5;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LimitScope {
    Destination,
    /// The codes of one user, of the purposes that `capped_per_user` gives.
    User,
    /// Every `SignUp` code by the same channel, whoever it goes to; it neither counts nor holds
    /// back any other code.
    SignUps,
    /// Every `ContactChange` code, by any channel and whoever it goes to; it neither counts nor
    /// holds back any other code.
    ContactChanges,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SendLimit {
    pub scope: LimitScope,
    pub window: TimeDelta,
    pub max: i64,
}

pub const SEND_LIMITS: [SendLimit; 6] = [
    SendLimit {
        scope: LimitScope::Destination,
        window: TimeDelta::minutes(1),
        max: 1,
    },
    SendLimit {
        scope: LimitScope::Destination,
        window: TimeDelta::hours(1),
        max: 5,
    },
    SendLimit {
        scope: LimitScope::User,
        window: TimeDelta::hours(24),
        max: 20,
    },
    SendLimit {
        scope: LimitScope::SignUps,
        window: TimeDelta::hours(1),
        max: 100,
    },
    SendLimit {
        scope: LimitScope::SignUps,
        window: TimeDelta::hours(24),
        max: 300,
    },
    SendLimit {
        scope: LimitScope::ContactChanges,
        window: TimeDelta::hours(24),
        max: 100,
    },
];

/// The purposes whose codes count in the cap per user and are held back by it: all of them, or,
/// with the lock-out protection on, the ones that only a signed-in person can ask for.
pub fn capped_per_user(lockout_protection: bool) -> &'static [LoginCodePurpose] {
    if lockout_protection {
        &[
            LoginCodePurpose::ContactChange,
            LoginCodePurpose::CompanyPurge,
        ]
    } else {
        LoginCodePurpose::ALL
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TryLimit {
    pub window: TimeDelta,
    pub max: i64,
}

pub const FAILED_TRY_LIMIT: TryLimit = TryLimit {
    window: TimeDelta::hours(24),
    max: 20,
};

pub fn invalid_code() -> DomainError {
    DomainError::Rule {
        code: "invalid_code",
        message: "Código incorreto ou vencido. Confira os números ou peça um novo código."
            .to_string(),
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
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
    counted_try: Option<LoginActivity>,
}

pub struct LoginCodeRecord {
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
        destination: &str,
        code_hash: String,
    ) -> Result<Self, DomainError> {
        check_purge_request(purpose, purge_request_id)?;
        let destination = required_destination(destination)?;
        let created_at = shared_kernel::now();

        Ok(Self {
            id: Uuid::now_v7(),
            user_id,
            purpose,
            purge_request_id,
            channel,
            destination,
            code_hash,
            attempts: 0,
            expires_at: created_at + LIFETIME,
            used_at: None,
            created_at,
            counted_try: None,
        })
    }

    pub fn restore(record: LoginCodeRecord) -> Result<Self, DomainError> {
        check_purge_request(record.purpose, record.purge_request_id)?;
        let destination = required_destination(&record.destination)?;
        if record.attempts < 0 {
            return Err(DomainError::Invalid {
                field: "attempts",
                message: "Número de tentativas inválido.".to_string(),
            });
        }

        Ok(Self {
            id: record.id,
            user_id: record.user_id,
            purpose: record.purpose,
            purge_request_id: record.purge_request_id,
            channel: record.channel,
            destination,
            code_hash: record.code_hash,
            attempts: record.attempts,
            expires_at: record.expires_at,
            used_at: record.used_at,
            created_at: record.created_at,
            counted_try: None,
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

    /// The try that the lock-out protection counted for the request confirming this code. It isn't
    /// stored with the code: whoever marks the code as used forgets it.
    pub fn counted_try(&self) -> Option<&LoginActivity> {
        self.counted_try.as_ref()
    }

    pub fn tried_by(mut self, counted_try: Option<LoginActivity>) -> Self {
        self.counted_try = counted_try;
        self
    }

    pub fn requested_at(mut self, at: DateTime<Utc>) -> Self {
        if at < self.created_at {
            self.created_at = at;
        }
        self
    }

    #[cfg(test)]
    pub fn expire(&mut self, at: DateTime<Utc>) {
        self.expires_at = self.expires_at.min(at);
    }

    pub fn is_usable(&self, now: DateTime<Utc>) -> bool {
        self.used_at.is_none() && self.attempts < MAX_ATTEMPTS && now < self.expires_at
    }

    pub fn take_try(&mut self, now: DateTime<Utc>) -> bool {
        if !self.is_usable(now) {
            return false;
        }
        self.attempts += 1;
        true
    }

    pub fn confirm(&mut self, secret: &CodeSecret, input: &str, now: DateTime<Utc>) -> bool {
        let tried = self.used_at.is_none()
            && (1..=MAX_ATTEMPTS).contains(&self.attempts)
            && now < self.expires_at;
        if !tried || !secret.matches(input, &self.code_hash) {
            return false;
        }
        self.used_at = Some(now);
        true
    }
}

fn check_purge_request(
    purpose: LoginCodePurpose,
    purge_request_id: Option<Uuid>,
) -> Result<(), DomainError> {
    if (purpose == LoginCodePurpose::CompanyPurge) == purge_request_id.is_some() {
        Ok(())
    } else {
        Err(DomainError::Invalid {
            field: "purge_request_id",
            message: "Só o código para apagar a companhia tem um pedido.".to_string(),
        })
    }
}

fn required_destination(destination: &str) -> Result<String, DomainError> {
    let destination = destination.trim();
    if destination.is_empty() || destination.chars().any(char::is_control) {
        return Err(DomainError::Invalid {
            field: "destination",
            message: "Informe um e-mail ou telefone válido.".to_string(),
        });
    }
    Ok(destination.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::enterprise::value_objects::login_code::code::Code;

    fn secret() -> CodeSecret {
        CodeSecret::new(&[7; 32]).unwrap()
    }

    fn login_code(code: &str) -> LoginCode {
        LoginCode::new(
            Uuid::now_v7(),
            LoginCodePurpose::Login,
            None,
            Channel::Email,
            "ana@example.com",
            secret().hash(&Code::parse(code).unwrap()),
        )
        .unwrap()
    }

    fn record(code: &LoginCode) -> LoginCodeRecord {
        LoginCodeRecord {
            id: code.id(),
            user_id: code.user_id(),
            purpose: code.purpose(),
            purge_request_id: code.purge_request_id(),
            channel: code.channel(),
            destination: code.destination().to_string(),
            code_hash: code.code_hash().to_string(),
            attempts: code.attempts(),
            expires_at: code.expires_at(),
            used_at: code.used_at(),
            created_at: code.created_at(),
        }
    }

    #[test]
    fn expires_ten_minutes_after_creation_unused_and_without_attempts() {
        let code = login_code("123456");

        assert_eq!(
            code.expires_at() - code.created_at(),
            TimeDelta::minutes(10)
        );
        assert_eq!(code.attempts(), 0);
        assert_eq!(code.used_at(), None);
        assert!(code.is_usable(code.created_at()));
    }

    #[test]
    fn a_code_asked_earlier_dates_from_the_request_and_still_lasts_ten_minutes_from_now() {
        let code = login_code("123456");
        let asked = code.created_at() - TimeDelta::minutes(3);

        let requested = code.clone().requested_at(asked);

        assert_eq!(requested.created_at(), asked);
        assert_eq!(requested.expires_at(), code.expires_at());
        assert!(requested.is_usable(code.created_at() + TimeDelta::minutes(9)));
    }

    #[test]
    fn a_request_time_after_the_creation_never_moves_the_code_forward() {
        let code = login_code("123456");

        let requested = code
            .clone()
            .requested_at(code.created_at() + TimeDelta::seconds(1));

        assert_eq!(requested.created_at(), code.created_at());
        assert_eq!(requested.expires_at(), code.expires_at());
    }

    #[test]
    fn the_right_code_is_accepted_once() {
        let mut code = login_code("123456");
        let now = Utc::now();

        assert!(code.take_try(now));
        assert!(code.confirm(&secret(), "123456", now));
        assert_eq!(code.used_at(), Some(now));
        assert!(!code.take_try(now));
        assert!(!code.confirm(&secret(), "123456", now));
    }

    #[test]
    fn every_try_counts_before_the_code_is_compared() {
        let mut code = login_code("123456");
        let now = Utc::now();

        assert!(code.take_try(now));
        assert_eq!(code.attempts(), 1);
        assert!(!code.confirm(&secret(), "654321", now));
        assert_eq!(code.attempts(), 1);
        assert_eq!(code.used_at(), None);
    }

    #[test]
    fn a_code_is_never_confirmed_without_a_try() {
        let mut code = login_code("123456");

        assert!(!code.confirm(&secret(), "123456", Utc::now()));
        assert_eq!(code.used_at(), None);
    }

    #[test]
    fn five_wrong_tries_invalidate_the_code() {
        let mut code = login_code("123456");
        let now = Utc::now();
        for _ in 0..5 {
            assert!(code.take_try(now));
            assert!(!code.confirm(&secret(), "000000", now));
        }

        assert!(!code.take_try(now));
        assert_eq!(code.attempts(), 5);
    }

    #[test]
    fn the_right_code_on_the_fifth_try_is_accepted() {
        let mut code = login_code("123456");
        let now = Utc::now();
        for _ in 0..4 {
            code.take_try(now);
            code.confirm(&secret(), "000000", now);
        }

        assert!(code.take_try(now));
        assert!(code.confirm(&secret(), "123456", now));
    }

    #[test]
    fn an_expired_code_takes_no_try_and_is_never_confirmed() {
        let mut code = login_code("123456");
        let later = code.expires_at();

        assert!(!code.take_try(later));
        assert_eq!(code.attempts(), 0);
        assert!(!code.confirm(&secret(), "123456", later));
    }

    #[test]
    fn only_a_company_purge_code_has_a_purge_request() {
        let new = |purpose, purge_request_id| {
            LoginCode::new(
                Uuid::now_v7(),
                purpose,
                purge_request_id,
                Channel::Email,
                "ana@example.com",
                "hash".to_string(),
            )
        };

        assert!(new(LoginCodePurpose::CompanyPurge, Some(Uuid::now_v7())).is_ok());
        for (purpose, purge_request_id) in [
            (LoginCodePurpose::CompanyPurge, None),
            (LoginCodePurpose::Login, Some(Uuid::now_v7())),
            (LoginCodePurpose::SignUp, Some(Uuid::now_v7())),
        ] {
            assert!(matches!(
                new(purpose, purge_request_id),
                Err(DomainError::Invalid {
                    field: "purge_request_id",
                    ..
                })
            ));
        }
    }

    #[test]
    fn needs_a_destination() {
        for destination in ["", "  ", "ana\n@example.com"] {
            assert!(matches!(
                LoginCode::new(
                    Uuid::now_v7(),
                    LoginCodePurpose::Login,
                    None,
                    Channel::Email,
                    destination,
                    "hash".to_string(),
                ),
                Err(DomainError::Invalid {
                    field: "destination",
                    ..
                })
            ));
        }
    }

    #[test]
    fn restore_keeps_every_field() {
        let mut code = login_code("123456");
        code.take_try(Utc::now());

        assert_eq!(LoginCode::restore(record(&code)).unwrap(), code);
    }

    #[test]
    fn restore_rejects_negative_attempts() {
        let mut record = record(&login_code("123456"));
        record.attempts = -1;

        assert!(matches!(
            LoginCode::restore(record),
            Err(DomainError::Invalid {
                field: "attempts",
                ..
            })
        ));
    }

    #[test]
    fn invalid_code_is_a_rule_with_a_pt_br_message() {
        match invalid_code() {
            DomainError::Rule { code, message } => {
                assert_eq!(code, "invalid_code");
                assert_eq!(
                    message,
                    "Código incorreto ou vencido. Confira os números ou peça um novo código."
                );
            }
            other => panic!("expected a rule, got {other:?}"),
        }
    }

    #[test]
    fn at_most_one_code_per_minute_and_five_per_hour_per_destination_and_twenty_a_day_per_user() {
        assert_eq!(
            SEND_LIMITS[..3],
            [
                SendLimit {
                    scope: LimitScope::Destination,
                    window: TimeDelta::minutes(1),
                    max: 1
                },
                SendLimit {
                    scope: LimitScope::Destination,
                    window: TimeDelta::hours(1),
                    max: 5
                },
                SendLimit {
                    scope: LimitScope::User,
                    window: TimeDelta::hours(24),
                    max: 20
                },
            ]
        );
    }

    #[test]
    fn at_most_100_sign_up_codes_an_hour_and_300_a_day_by_each_channel_in_the_whole_system() {
        assert_eq!(
            SEND_LIMITS[3..5],
            [
                SendLimit {
                    scope: LimitScope::SignUps,
                    window: TimeDelta::hours(1),
                    max: 100
                },
                SendLimit {
                    scope: LimitScope::SignUps,
                    window: TimeDelta::hours(24),
                    max: 300
                },
            ]
        );
    }

    #[test]
    fn at_most_100_contact_change_codes_in_24_hours_in_the_whole_system() {
        assert_eq!(
            SEND_LIMITS[5..],
            [SendLimit {
                scope: LimitScope::ContactChanges,
                window: TimeDelta::hours(24),
                max: 100
            }]
        );
    }

    #[test]
    fn with_the_protection_on_only_what_a_signed_in_person_asks_for_is_capped_per_user() {
        assert_eq!(capped_per_user(false), LoginCodePurpose::ALL);
        assert_eq!(
            capped_per_user(true),
            [
                LoginCodePurpose::ContactChange,
                LoginCodePurpose::CompanyPurge
            ]
        );
    }

    #[test]
    fn at_most_twenty_failed_tries_per_user_in_24_hours() {
        assert_eq!(
            FAILED_TRY_LIMIT,
            TryLimit {
                window: TimeDelta::hours(24),
                max: 20
            }
        );
    }
}
