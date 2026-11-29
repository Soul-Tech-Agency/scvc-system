use std::fmt;

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use chrono::{DateTime, TimeDelta, Utc};
use hmac::{Hmac, KeyInit, Mac};
use serde::{Deserialize, Serialize};
use sha2::Sha256;
use shared_kernel::DomainError;
use uuid::Uuid;

pub const TOKEN_SECONDS: i64 = 60;
pub const SESSION_SECONDS: i64 = 900;
const SKEW_SECONDS: i64 = 5;
const VERSION: &str = "v1";
const MIN_KEY_BYTES: usize = 32;
pub const READ: &str = "read";

#[derive(Clone)]
pub struct ViewerKey(Hmac<Sha256>);

impl ViewerKey {
    pub fn new(secret: &[u8]) -> Result<Self, DomainError> {
        let invalid = || DomainError::Invalid {
            field: "viewer_token_secret",
            message: "O segredo dos tokens de visualização deve ter pelo menos 32 bytes."
                .to_string(),
        };
        if secret.len() < MIN_KEY_BYTES {
            return Err(invalid());
        }
        Hmac::<Sha256>::new_from_slice(secret)
            .map(Self)
            .map_err(|_| invalid())
    }

    fn mac(&self, signed: &str) -> Hmac<Sha256> {
        let mut mac = self.0.clone();
        mac.update(signed.as_bytes());
        mac
    }

    pub fn sign(&self, claims: &ViewerClaims) -> String {
        let payload = Payload {
            cam: claims.camera_id,
            co: claims.company_id,
            sub: claims.user_id,
            act: claims.action.clone(),
            iat: claims.issued_at.timestamp(),
            exp: claims.expires_at.timestamp(),
        };
        let json = serde_json::to_vec(&payload).unwrap_or_default();
        let signed = format!("{VERSION}.{}", URL_SAFE_NO_PAD.encode(json));
        let signature = URL_SAFE_NO_PAD.encode(self.mac(&signed).finalize().into_bytes());
        format!("{signed}.{signature}")
    }

    pub fn verify(&self, token: &str, now: DateTime<Utc>) -> Option<ViewerClaims> {
        let (signed, signature) = token.rsplit_once('.')?;
        let (version, payload) = signed.split_once('.')?;
        if version != VERSION || payload.contains('.') {
            return None;
        }
        let signature = URL_SAFE_NO_PAD.decode(signature).ok()?;
        self.mac(signed).verify_slice(&signature).ok()?;
        let payload: Payload =
            serde_json::from_slice(&URL_SAFE_NO_PAD.decode(payload).ok()?).ok()?;
        let issued_at = DateTime::from_timestamp(payload.iat, 0)?;
        let expires_at = DateTime::from_timestamp(payload.exp, 0)?;
        let skew = TimeDelta::seconds(SKEW_SECONDS);
        if now > expires_at + skew
            || issued_at > now + skew
            || expires_at - issued_at > TimeDelta::seconds(TOKEN_SECONDS)
        {
            return None;
        }
        Some(ViewerClaims {
            camera_id: payload.cam,
            company_id: payload.co,
            user_id: payload.sub,
            action: payload.act,
            issued_at,
            expires_at,
        })
    }
}

impl fmt::Debug for ViewerKey {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("[redacted]")
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ViewerClaims {
    pub camera_id: Uuid,
    pub company_id: Uuid,
    pub user_id: Uuid,
    pub action: String,
    pub issued_at: DateTime<Utc>,
    pub expires_at: DateTime<Utc>,
}

impl ViewerClaims {
    pub fn read(camera_id: Uuid, company_id: Uuid, user_id: Uuid, now: DateTime<Utc>) -> Self {
        let issued_at = DateTime::from_timestamp(now.timestamp(), 0).unwrap_or(now);
        Self {
            camera_id,
            company_id,
            user_id,
            action: READ.to_string(),
            issued_at,
            expires_at: issued_at + TimeDelta::seconds(TOKEN_SECONDS),
        }
    }
}

#[derive(Serialize, Deserialize)]
struct Payload {
    cam: Uuid,
    co: Uuid,
    sub: Uuid,
    act: String,
    iat: i64,
    exp: i64,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(byte: u8) -> ViewerKey {
        ViewerKey::new(&[byte; 32]).unwrap()
    }

    fn claims(now: DateTime<Utc>) -> ViewerClaims {
        ViewerClaims::read(Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7(), now)
    }

    fn now() -> DateTime<Utc> {
        DateTime::from_timestamp(1_800_000_000, 0).unwrap()
    }

    #[test]
    fn needs_a_key_of_at_least_32_bytes() {
        assert!(ViewerKey::new(&[1; 31]).is_err());
        assert!(ViewerKey::new(&[1; 32]).is_ok());
    }

    #[test]
    fn a_signed_token_verifies_with_its_claims_and_lasts_60_seconds() {
        let claims = claims(now());
        let token = key(1).sign(&claims);

        assert!(token.starts_with("v1."));
        assert_eq!(token.split('.').count(), 3);
        assert_eq!(key(1).verify(&token, now()), Some(claims.clone()));
        assert_eq!(claims.expires_at - claims.issued_at, TimeDelta::seconds(60));
    }

    #[test]
    fn accepts_5_seconds_of_clock_skew_and_no_more() {
        let claims = claims(now());
        let token = key(1).sign(&claims);

        assert!(
            key(1)
                .verify(&token, now() + TimeDelta::seconds(65))
                .is_some()
        );
        assert!(
            key(1)
                .verify(&token, now() + TimeDelta::seconds(66))
                .is_none()
        );
        assert!(
            key(1)
                .verify(&token, now() - TimeDelta::seconds(5))
                .is_some()
        );
        assert!(
            key(1)
                .verify(&token, now() - TimeDelta::seconds(6))
                .is_none()
        );
    }

    #[test]
    fn refuses_another_key_a_changed_payload_and_garbage() {
        let token = key(1).sign(&claims(now()));
        let (version_and_payload, signature) = token.rsplit_once('.').unwrap();
        let other = key(2).sign(&claims(now()));
        let (other_payload, _) = other.rsplit_once('.').unwrap();

        assert!(key(2).verify(&token, now()).is_none());
        assert!(
            key(1)
                .verify(&format!("{other_payload}.{signature}"), now())
                .is_none()
        );
        assert!(
            key(1)
                .verify(&format!("v2{}", &token[2..]), now())
                .is_none()
        );
        assert!(key(1).verify(version_and_payload, now()).is_none());
        for garbage in ["", "v1", "v1..", "v1.a.b", "a.b.c.d"] {
            assert!(key(1).verify(garbage, now()).is_none(), "{garbage}");
        }
    }

    #[test]
    fn refuses_a_signed_token_that_lives_longer_than_60_seconds() {
        let mut claims = claims(now());
        claims.expires_at = claims.issued_at + TimeDelta::seconds(61);

        assert!(key(1).verify(&key(1).sign(&claims), now()).is_none());
    }

    #[test]
    fn debug_hides_the_key() {
        assert_eq!(format!("{:?}", key(1)), "[redacted]");
    }
}
