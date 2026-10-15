use chrono::{DateTime, NaiveDate, Utc};
use chrono_tz::America::Sao_Paulo;
use shared_kernel::DomainError;

use crate::enterprise::value_objects::sealed_secret::SealedSecret;

pub const WARNING_THRESHOLDS: [i16; 5] = [30, 15, 7, 1, 0];

pub fn brasilia_date(moment: DateTime<Utc>) -> NaiveDate {
    moment.with_timezone(&Sao_Paulo).date_naive()
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Certificate {
    pfx: SealedSecret,
    password: SealedSecret,
    owner: String,
    expires_at: DateTime<Utc>,
    last_warned_days: Option<i16>,
}

pub struct CertificateRecord {
    pub pfx: SealedSecret,
    pub password: SealedSecret,
    pub owner: String,
    pub expires_at: DateTime<Utc>,
    pub last_warned_days: Option<i16>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ExpiryWarning {
    pub days_left: i64,
    pub threshold: i16,
}

pub fn days_left(expires_at: DateTime<Utc>, today: NaiveDate) -> i64 {
    (brasilia_date(expires_at) - today).num_days()
}

pub fn warning_due(
    expires_at: DateTime<Utc>,
    last_warned_days: Option<i16>,
    today: NaiveDate,
) -> Option<ExpiryWarning> {
    let days_left = days_left(expires_at, today);
    if days_left < 0 {
        return None;
    }
    let threshold = WARNING_THRESHOLDS
        .iter()
        .rev()
        .copied()
        .find(|threshold| i64::from(*threshold) >= days_left)?;
    match last_warned_days {
        Some(warned) if warned <= threshold => None,
        _ => Some(ExpiryWarning {
            days_left,
            threshold,
        }),
    }
}

fn owner_text(owner: &str) -> String {
    let owner: String = owner
        .trim()
        .chars()
        .filter(|character| !character.is_control())
        .take(200)
        .collect();
    if owner.is_empty() {
        "Titular não informado no certificado".to_string()
    } else {
        owner
    }
}

impl Certificate {
    pub fn new(
        pfx: SealedSecret,
        password: SealedSecret,
        owner: &str,
        expires_at: DateTime<Utc>,
        now: DateTime<Utc>,
    ) -> Result<Self, DomainError> {
        if expires_at <= now {
            return Err(DomainError::Invalid {
                field: "file",
                message: format!(
                    "O certificado venceu em {}. Envie um certificado válido.",
                    brasilia_date(expires_at).format("%d/%m/%Y")
                ),
            });
        }
        Ok(Self {
            pfx,
            password,
            owner: owner_text(owner),
            expires_at,
            last_warned_days: None,
        })
    }

    pub fn restore(record: CertificateRecord) -> Self {
        Self {
            pfx: record.pfx,
            password: record.password,
            owner: record.owner,
            expires_at: record.expires_at,
            last_warned_days: record.last_warned_days,
        }
    }

    pub fn pfx(&self) -> &SealedSecret {
        &self.pfx
    }

    pub fn password(&self) -> &SealedSecret {
        &self.password
    }

    pub fn owner(&self) -> &str {
        &self.owner
    }

    pub fn expires_at(&self) -> DateTime<Utc> {
        self.expires_at
    }

    pub fn last_warned_days(&self) -> Option<i16> {
        self.last_warned_days
    }

    pub fn is_valid_at(&self, now: DateTime<Utc>) -> bool {
        now < self.expires_at
    }

    #[cfg(test)]
    pub fn warned(&mut self, threshold: i16) {
        self.last_warned_days = Some(threshold);
    }
}

#[cfg(test)]
mod tests {
    use chrono::TimeZone;

    use super::*;

    fn expiring_on(year: i32, month: u32, day: u32) -> Certificate {
        let expires_at = Sao_Paulo
            .with_ymd_and_hms(year, month, day, 23, 59, 59)
            .unwrap()
            .with_timezone(&Utc);
        Certificate::restore(CertificateRecord {
            pfx: SealedSecret::new(vec![1]),
            password: SealedSecret::new(vec![2]),
            owner: "AGRO BOA SAFRA LTDA".to_string(),
            expires_at,
            last_warned_days: None,
        })
    }

    fn date(text: &str) -> NaiveDate {
        text.parse().unwrap()
    }

    fn run(certificate: &mut Certificate, on: &str) -> Option<i64> {
        let warning = warning_due(
            certificate.expires_at(),
            certificate.last_warned_days(),
            date(on),
        )?;
        certificate.warned(warning.threshold);
        Some(warning.days_left)
    }

    #[test]
    fn counts_the_days_left_on_the_brasilia_calendar() {
        let certificate = expiring_on(2026, 11, 13);

        assert_eq!(days_left(certificate.expires_at(), date("2026-10-14")), 30);
        assert_eq!(days_left(certificate.expires_at(), date("2026-11-13")), 0);
    }

    #[test]
    fn a_certificate_expiring_late_at_night_in_brasilia_counts_that_day() {
        let expires_at = Utc.with_ymd_and_hms(2026, 11, 14, 1, 0, 0).unwrap();
        let certificate = Certificate::restore(CertificateRecord {
            pfx: SealedSecret::new(vec![1]),
            password: SealedSecret::new(vec![2]),
            owner: "X".to_string(),
            expires_at,
            last_warned_days: None,
        });

        assert_eq!(days_left(certificate.expires_at(), date("2026-11-13")), 0);
    }

    #[test]
    fn warns_at_thirty_fifteen_seven_one_and_zero_days_once_each() {
        let mut certificate = expiring_on(2026, 11, 13);
        let mut warnings = Vec::new();
        let mut day = date("2026-10-01");
        while day <= date("2026-11-20") {
            if let Some(days_left) = run(&mut certificate, &day.to_string()) {
                warnings.push(days_left);
            }
            day = day.succ_opt().unwrap();
        }

        assert_eq!(warnings, [30, 15, 7, 1, 0]);
    }

    #[test]
    fn a_second_run_on_the_same_day_warns_nothing() {
        let mut certificate = expiring_on(2026, 11, 13);

        assert_eq!(run(&mut certificate, "2026-10-14"), Some(30));
        assert_eq!(run(&mut certificate, "2026-10-14"), None);
    }

    #[test]
    fn a_missed_day_is_made_up_with_the_real_days_left() {
        let mut certificate = expiring_on(2026, 11, 13);

        assert_eq!(run(&mut certificate, "2026-10-15"), Some(29));
        assert_eq!(run(&mut certificate, "2026-10-16"), None);
    }

    #[test]
    fn a_certificate_uploaded_with_ten_days_left_is_warned_at_once_then_at_seven_one_and_zero() {
        let mut certificate = expiring_on(2026, 11, 13);
        let mut warnings = Vec::new();
        let mut day = date("2026-11-03");
        while day <= date("2026-11-13") {
            if let Some(days_left) = run(&mut certificate, &day.to_string()) {
                warnings.push(days_left);
            }
            day = day.succ_opt().unwrap();
        }

        assert_eq!(warnings, [10, 7, 1, 0]);
    }

    #[test]
    fn nothing_is_warned_more_than_thirty_days_before_or_after_the_day() {
        let certificate = expiring_on(2026, 11, 13);

        for day in ["2026-10-13", "2026-11-14"] {
            assert!(warning_due(certificate.expires_at(), None, date(day)).is_none());
        }
    }

    #[test]
    fn an_expired_certificate_is_refused() {
        let now = Utc::now();

        assert!(matches!(
            Certificate::new(
                SealedSecret::new(vec![1]),
                SealedSecret::new(vec![2]),
                "X",
                now - chrono::TimeDelta::days(1),
                now
            ),
            Err(DomainError::Invalid { field: "file", .. })
        ));
    }

    #[test]
    fn a_new_certificate_starts_without_warnings_and_with_its_owner() {
        let now = Utc::now();
        let certificate = Certificate::new(
            SealedSecret::new(vec![1]),
            SealedSecret::new(vec![2]),
            "  JOAO DA SILVA ",
            now + chrono::TimeDelta::days(300),
            now,
        )
        .unwrap();

        assert_eq!(certificate.last_warned_days(), None);
        assert_eq!(certificate.owner(), "JOAO DA SILVA");
        assert!(certificate.is_valid_at(now));
    }
}
