use std::fmt;

use chrono::{DateTime, NaiveDate, TimeDelta, Utc};
use sha2::{Digest, Sha256};
use shared_kernel::DomainError;
use uuid::Uuid;

use crate::application::repositories::traits::unit_of_work::SalaryMonthGuard;

pub const PREVIEW_MINUTES: i64 = 15;
pub const SESSION_CHANNEL: &str = "session";
const VERSION: &str = "v1";
const SALARY_MONTH: &str = "salary-month.v1";
const BLOCK: usize = 64;
const MIN_KEY_BYTES: usize = 32;
const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";

#[derive(Clone)]
pub struct PreviewKey([u8; BLOCK]);

impl fmt::Debug for PreviewKey {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("PreviewKey(..)")
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TitleBinding {
    pub id: Uuid,
    pub version: i64,
    pub open_amount: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommissionBinding {
    pub id: Uuid,
    pub status: &'static str,
    pub value: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PreviewClaims {
    pub company_id: Uuid,
    pub actor_id: Uuid,
    pub channel: &'static str,
    pub titles: Vec<TitleBinding>,
    pub amount: i64,
    pub settled_on: NaiveDate,
    pub reason: String,
    pub reverse_commission: bool,
    pub commissions: Vec<CommissionBinding>,
    /// The broker's bill of each commission, with its version.
    pub broker_payables: Vec<(Uuid, i64)>,
    /// The brokers whose debits it confirms.
    pub charged_brokers: Vec<Uuid>,
}

fn put_text(message: &mut Vec<u8>, text: &str) {
    message.extend_from_slice(&(text.len() as u64).to_be_bytes());
    message.extend_from_slice(text.as_bytes());
}

fn canonical(claims: &PreviewClaims, expires_at: i64) -> Vec<u8> {
    let mut titles = claims.titles.clone();
    titles.sort_by_key(|title| title.id);
    let mut message = Vec::with_capacity(256);
    put_text(&mut message, VERSION);
    message.extend_from_slice(claims.company_id.as_bytes());
    message.extend_from_slice(claims.actor_id.as_bytes());
    put_text(&mut message, claims.channel);
    message.extend_from_slice(&(titles.len() as u64).to_be_bytes());
    for title in &titles {
        message.extend_from_slice(title.id.as_bytes());
        message.extend_from_slice(&title.version.to_be_bytes());
        message.extend_from_slice(&title.open_amount.to_be_bytes());
    }
    message.extend_from_slice(&claims.amount.to_be_bytes());
    put_text(&mut message, &claims.settled_on.to_string());
    put_text(&mut message, &claims.reason);
    message.push(u8::from(claims.reverse_commission));
    let mut commissions = claims.commissions.clone();
    commissions.sort_by_key(|commission| commission.id);
    message.extend_from_slice(&(commissions.len() as u64).to_be_bytes());
    for commission in &commissions {
        message.extend_from_slice(commission.id.as_bytes());
        put_text(&mut message, commission.status);
        message.push(u8::from(commission.value.is_some()));
        message.extend_from_slice(&commission.value.unwrap_or_default().to_be_bytes());
    }
    let mut broker_payables = claims.broker_payables.clone();
    broker_payables.sort();
    message.extend_from_slice(&(broker_payables.len() as u64).to_be_bytes());
    for (id, version) in &broker_payables {
        message.extend_from_slice(id.as_bytes());
        message.extend_from_slice(&version.to_be_bytes());
    }
    if !claims.charged_brokers.is_empty() {
        let mut brokers = claims.charged_brokers.clone();
        brokers.sort_unstable();
        message.extend_from_slice(&(brokers.len() as u64).to_be_bytes());
        for id in &brokers {
            message.extend_from_slice(id.as_bytes());
        }
    }
    message.extend_from_slice(&expires_at.to_be_bytes());
    message
}

impl PreviewKey {
    pub fn new(secret: &[u8]) -> Result<Self, DomainError> {
        if secret.len() < MIN_KEY_BYTES {
            return Err(DomainError::Invalid {
                field: "not_charged_preview_key",
                message: "A chave da prévia de não cobrar deve ter pelo menos 32 bytes."
                    .to_string(),
            });
        }
        let mut block = [0u8; BLOCK];
        if secret.len() > BLOCK {
            block[..32].copy_from_slice(&Sha256::digest(secret));
        } else {
            block[..secret.len()].copy_from_slice(secret);
        }
        Ok(Self(block))
    }

    fn mac(&self, message: &[u8]) -> [u8; 32] {
        hmac_sha256(&self.0, message)
    }

    fn signature(&self, claims: &PreviewClaims, expires_at: i64) -> String {
        base64url(&self.mac(&canonical(claims, expires_at)))
    }

    pub fn sign(&self, claims: &PreviewClaims, expires_at: DateTime<Utc>) -> String {
        let expires_at = expires_at.timestamp();
        format!(
            "{VERSION}.{expires_at}.{}",
            self.signature(claims, expires_at)
        )
    }

    pub fn sign_now(&self, claims: &PreviewClaims, now: DateTime<Utc>) -> String {
        self.sign(claims, now + TimeDelta::minutes(PREVIEW_MINUTES))
    }

    pub fn verify(&self, token: &str, claims: &PreviewClaims, now: DateTime<Utc>) -> bool {
        let mut parts = token.split('.');
        let (Some(version), Some(expires_at), Some(signature), None) =
            (parts.next(), parts.next(), parts.next(), parts.next())
        else {
            return false;
        };
        let Ok(expires_at_value) = expires_at.parse::<i64>() else {
            return false;
        };
        if expires_at_value.to_string() != expires_at {
            return false;
        }
        let expires_at = expires_at_value;
        let now = now.timestamp();
        if version != VERSION
            || expires_at < now
            || expires_at - now > TimeDelta::minutes(PREVIEW_MINUTES).num_seconds()
        {
            return false;
        }
        constant_time_eq(
            self.signature(claims, expires_at).as_bytes(),
            signature.as_bytes(),
        )
    }

    /// What a person was shown of an employee's month. It holds no amount, and without the key it
    /// can't be told from any other.
    pub fn seal_month(&self, month: &SalaryMonthGuard) -> String {
        base64url(&self.mac(&salary_month(month)))
    }

    pub fn is_month(&self, seal: &str, month: &SalaryMonthGuard) -> bool {
        constant_time_eq(self.seal_month(month).as_bytes(), seal.as_bytes())
    }
}

fn salary_month(month: &SalaryMonthGuard) -> Vec<u8> {
    let mut message = Vec::with_capacity(256);
    put_text(&mut message, SALARY_MONTH);
    message.extend_from_slice(month.company_id.as_bytes());
    message.extend_from_slice(month.employee_id.as_bytes());
    put_text(&mut message, &month.reference_month.to_string());
    for payments in [&month.scheduled, &month.advances] {
        message.extend_from_slice(&(payments.len() as u64).to_be_bytes());
        for (id, version) in payments {
            message.extend_from_slice(id.as_bytes());
            message.extend_from_slice(&version.to_be_bytes());
        }
    }
    message.push(u8::from(month.manual_registered));
    message
}

fn hmac_sha256(key: &[u8; BLOCK], message: &[u8]) -> [u8; 32] {
    let mut inner_pad = [0x36u8; BLOCK];
    let mut outer_pad = [0x5cu8; BLOCK];
    for (index, byte) in key.iter().enumerate() {
        inner_pad[index] ^= byte;
        outer_pad[index] ^= byte;
    }
    let mut inner = Sha256::new();
    inner.update(inner_pad);
    inner.update(message);
    let inner = inner.finalize();
    let mut outer = Sha256::new();
    outer.update(outer_pad);
    outer.update(inner);
    let mut out = [0u8; 32];
    out.copy_from_slice(&outer.finalize());
    out
}

fn base64url(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let triple = chunk.iter().enumerate().fold(0u32, |acc, (index, byte)| {
            acc | (u32::from(*byte) << (16 - 8 * index))
        });
        let chars = chunk.len() + 1;
        for index in 0..chars {
            let sextet = (triple >> (18 - 6 * index)) & 0x3f;
            out.push(char::from(ALPHABET[sextet as usize]));
        }
    }
    out
}

fn constant_time_eq(left: &[u8], right: &[u8]) -> bool {
    if left.len() != right.len() {
        return false;
    }
    let difference = left
        .iter()
        .zip(right)
        .fold(0u8, |acc, (a, b)| acc | (a ^ b));
    std::hint::black_box(difference) == 0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key() -> PreviewKey {
        PreviewKey::new(&[7u8; 32]).unwrap()
    }

    #[test]
    fn the_key_never_shows_its_bytes_in_debug() {
        assert_eq!(
            format!("{:?}", PreviewKey::new(&[7u8; 32]).unwrap()),
            "PreviewKey(..)"
        );
    }

    fn claims() -> PreviewClaims {
        PreviewClaims {
            company_id: Uuid::now_v7(),
            actor_id: Uuid::now_v7(),
            channel: SESSION_CHANNEL,
            titles: vec![TitleBinding {
                id: Uuid::now_v7(),
                version: 3,
                open_amount: 120_000,
            }],
            amount: 120_000,
            settled_on: "2026-12-14".parse().unwrap(),
            reason: "Combinado com o dono.".to_string(),
            reverse_commission: false,
            commissions: vec![CommissionBinding {
                id: Uuid::now_v7(),
                status: "earned",
                value: Some(5_000),
            }],
            broker_payables: vec![(Uuid::now_v7(), 2)],
            charged_brokers: vec![Uuid::now_v7()],
        }
    }

    fn hex(bytes: &[u8]) -> String {
        bytes.iter().map(|byte| format!("{byte:02x}")).collect()
    }

    #[test]
    fn hmac_matches_rfc_4231_test_case_1() {
        let mut key = [0u8; BLOCK];
        key[..20].copy_from_slice(&[0x0b; 20]);

        assert_eq!(
            hex(&hmac_sha256(&key, b"Hi There")),
            "b0344c61d8db38535ca8afceaf0bf12b881dc200c9833da726e9376c2e32cff7"
        );
    }

    #[test]
    fn hmac_matches_rfc_4231_test_case_2() {
        let mut key = [0u8; BLOCK];
        key[..4].copy_from_slice(b"Jefe");

        assert_eq!(
            hex(&hmac_sha256(&key, b"what do ya want for nothing?")),
            "5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843"
        );
    }

    #[test]
    fn a_key_longer_than_the_block_is_hashed_first() {
        let long = PreviewKey::new(&[0xaa; 131]).unwrap();

        assert_eq!(
            hex(&long.mac(b"Test Using Larger Than Block-Size Key - Hash Key First")),
            "60e431591ee0b67f0d8a26aacbf5b77f8e0bc6213728c5140546040f0ee37f54"
        );
    }

    #[test]
    fn base64url_has_no_padding() {
        assert_eq!(base64url(b"f"), "Zg");
        assert_eq!(base64url(b"fo"), "Zm8");
        assert_eq!(base64url(b"foo"), "Zm9v");
        assert_eq!(base64url(&[0xfb, 0xff]), "-_8");
    }

    #[test]
    fn rejects_a_key_under_32_bytes() {
        assert!(PreviewKey::new(&[1u8; 31]).is_err());
    }

    #[test]
    fn a_token_verifies_for_the_same_claims_within_15_minutes() {
        let now = Utc::now();
        let token = key().sign_now(&claims(), now);
        let claims = claims();
        let token_for_claims = key().sign_now(&claims, now);

        assert!(key().verify(&token_for_claims, &claims, now + TimeDelta::minutes(14)));
        assert!(!key().verify(&token, &claims, now));
    }

    #[test]
    fn rejects_an_expired_token() {
        let now = Utc::now();
        let claims = claims();
        let token = key().sign_now(&claims, now);

        assert!(!key().verify(&token, &claims, now + TimeDelta::minutes(16)));
    }

    #[test]
    fn rejects_a_token_whose_expiry_was_pushed_beyond_15_minutes() {
        let now = Utc::now();
        let claims = claims();
        let token = key().sign(&claims, now + TimeDelta::hours(2));

        assert!(!key().verify(&token, &claims, now));
    }

    #[test]
    fn rejects_a_token_after_any_bound_value_changes() {
        let now = Utc::now();
        let claims = claims();
        let token = key().sign_now(&claims, now);
        let changes: [fn(&mut PreviewClaims); 16] = [
            |c| c.amount -= 1,
            |c| c.actor_id = Uuid::now_v7(),
            |c| c.company_id = Uuid::now_v7(),
            |c| c.channel = "assistant",
            |c| c.titles[0].version += 1,
            |c| c.titles[0].open_amount -= 1,
            |c| c.settled_on = "2026-12-13".parse().unwrap(),
            |c| c.reason.push('!'),
            |c| c.reverse_commission = true,
            |c| c.commissions.clear(),
            |c| c.commissions[0].status = "reversed",
            |c| c.commissions[0].value = Some(4_999),
            |c| c.broker_payables.clear(),
            |c| c.broker_payables[0].1 += 1,
            |c| c.charged_brokers.clear(),
            |c| c.titles[0].id = Uuid::now_v7(),
        ];

        for change in changes {
            let mut changed = claims.clone();
            change(&mut changed);
            assert!(!key().verify(&token, &changed, now));
        }
    }

    #[test]
    fn rejects_a_token_signed_with_another_key_or_tampered() {
        let now = Utc::now();
        let claims = claims();
        let other = PreviewKey::new(&[8u8; 32]).unwrap().sign_now(&claims, now);
        let token = key().sign_now(&claims, now);
        let last = if token.ends_with('A') { 'B' } else { 'A' };
        let tampered = format!("{}{last}", &token[..token.len() - 1]);

        assert!(!key().verify(&other, &claims, now));
        assert!(!key().verify(&tampered, &claims, now));
        assert!(!key().verify("garbage", &claims, now));
    }

    #[test]
    fn rejects_an_expiry_written_another_way() {
        let now = Utc::now();
        let claims = claims();
        let token = key().sign_now(&claims, now);
        let (version, rest) = token.split_once('.').unwrap();
        let (expires_at, signature) = rest.split_once('.').unwrap();

        for written in [format!("0{expires_at}"), format!("+{expires_at}")] {
            let changed = format!("{version}.{written}.{signature}");
            assert!(!key().verify(&changed, &claims, now));
        }
        assert!(key().verify(&token, &claims, now));
    }
}
