use std::sync::Arc;

use chrono::{DateTime, Utc};
use serde_json::json;
use shared_kernel::events::{ActionPerformed, CertificateExpiryDetected, EventEnvelope};
use shared_kernel::{Actor, Caller, CallerKind, UseCaseError};
use uuid::Uuid;

use crate::application::ports::company_directory::CompanyDirectory;
use crate::application::repositories::traits::fiscal_profile_repository::{
    CertificateExpiry, FiscalProfileRepository,
};
use crate::enterprise::entities::certificate::{brasilia_date, warning_due};

pub struct AlertExpiringCertificatesRequest {
    pub now: DateTime<Utc>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ExpiryWarned {
    pub company_id: Uuid,
    pub days_left: i64,
}

pub struct AlertExpiringCertificatesResponse {
    pub data: Vec<ExpiryWarned>,
    /// The failures the run went on after.
    pub failures: Vec<UseCaseError>,
}

pub struct AlertExpiringCertificatesUseCase {
    profile_repository: Arc<dyn FiscalProfileRepository>,
    companies: Arc<dyn CompanyDirectory>,
}

impl AlertExpiringCertificatesUseCase {
    pub fn new(
        profile_repository: Arc<dyn FiscalProfileRepository>,
        companies: Arc<dyn CompanyDirectory>,
    ) -> Self {
        Self {
            profile_repository,
            companies,
        }
    }

    pub async fn handle(
        &self,
        caller: &Caller,
        request: AlertExpiringCertificatesRequest,
    ) -> Result<AlertExpiringCertificatesResponse, UseCaseError> {
        if *caller.kind() != CallerKind::System {
            return Err(UseCaseError::Forbidden("system"));
        }
        let today = brasilia_date(request.now);

        let expiries = self.profile_repository.certificate_expiries().await?;
        let ids: Vec<Uuid> = expiries.iter().map(|expiry| expiry.company_id).collect();
        let active = if ids.is_empty() {
            Default::default()
        } else {
            self.companies.documents(&ids).await?
        };

        let mut warned = Vec::new();
        let mut failures = Vec::new();
        for expiry in expiries {
            if !active.contains_key(&expiry.company_id) {
                continue;
            }
            let Some(warning) = warning_due(expiry.expires_at, expiry.last_warned_days, today)
            else {
                continue;
            };
            let previous = expiry.last_warned_days;
            let expires_at = expiry.expires_at;
            let company_id = expiry.company_id;

            let actor = Actor::system(caller.request_id(), company_id);
            let event = EventEnvelope::new(
                &actor,
                &CertificateExpiryDetected {
                    company_id,
                    company_name: expiry.company_name.clone(),
                    expires_at,
                    days_left: warning.days_left,
                },
            );
            let action = ActionPerformed::new(
                &actor,
                "fiscal.certificate.warn_expiry",
                "certificate",
                company_id,
            )
            .before(json!({ "expires_at": expires_at, "last_warned_days": previous }))
            .after(json!({
                "expires_at": expires_at,
                "last_warned_days": warning.threshold,
                "days_left": warning.days_left,
            }));
            let warned_expiry = CertificateExpiry {
                last_warned_days: Some(warning.threshold),
                ..expiry
            };
            match self
                .profile_repository
                .warn(&warned_expiry, previous, &event, &action)
                .await
            {
                Ok(true) => warned.push(ExpiryWarned {
                    company_id,
                    days_left: warning.days_left,
                }),
                Ok(false) => {}
                Err(error) => {
                    tracing::error!(
                        company_id = %company_id,
                        error = %error,
                        "certificate expiry warning failed"
                    );
                    failures.push(error.into());
                }
            }
        }

        Ok(AlertExpiringCertificatesResponse {
            data: warned,
            failures,
        })
    }
}

#[cfg(test)]
mod tests {
    use chrono::TimeZone;
    use chrono_tz::America::Sao_Paulo;

    use super::*;
    use crate::application::ports::fakes::company_directory::FakeCompanyDirectory;
    use crate::application::repositories::fakes::fiscal_profile_repository::FakeFiscalProfileRepository;
    use crate::application::usecases::fixtures::{
        COMPANY_CNPJ, decode, profile, profile_data, sealed,
    };
    use crate::enterprise::entities::certificate::{Certificate, CertificateRecord};
    use crate::enterprise::entities::fiscal_profile::{FiscalProfile, ProfileData};

    fn at(text: &str) -> DateTime<Utc> {
        let date: chrono::NaiveDate = text.parse().unwrap();
        Sao_Paulo
            .from_local_datetime(&date.and_hms_opt(8, 0, 0).unwrap())
            .unwrap()
            .with_timezone(&Utc)
    }

    fn with_certificate(company_id: Uuid, expires_on: &str, warned: Option<i16>) -> FiscalProfile {
        let mut profile = profile(company_id);
        profile.set_certificate(Certificate::restore(CertificateRecord {
            pfx: sealed(b"pfx"),
            password: sealed(b"senha"),
            owner: "BOA SAFRA".to_string(),
            expires_at: at(expires_on),
            last_warned_days: warned,
        }));
        profile
    }

    struct Setup {
        profiles: Arc<FakeFiscalProfileRepository>,
        usecase: AlertExpiringCertificatesUseCase,
    }

    fn setup(profiles: Vec<FiscalProfile>, active: &[Uuid]) -> Setup {
        let companies = active
            .iter()
            .fold(FakeCompanyDirectory::default(), |fake, id| {
                fake.with(*id, COMPANY_CNPJ)
            });
        let profiles = Arc::new(FakeFiscalProfileRepository::with(profiles));
        Setup {
            profiles: profiles.clone(),
            usecase: AlertExpiringCertificatesUseCase::new(profiles, Arc::new(companies)),
        }
    }

    async fn run(setup: &Setup, on: &str) -> Vec<i64> {
        setup
            .usecase
            .handle(
                &Caller::system(Some(Uuid::now_v7())),
                AlertExpiringCertificatesRequest { now: at(on) },
            )
            .await
            .unwrap()
            .data
            .iter()
            .map(|warned| warned.days_left)
            .collect()
    }

    #[tokio::test]
    async fn thirty_days_before_publishes_the_warning_with_the_company_name() {
        let company_id = Uuid::now_v7();
        let setup = setup(
            vec![with_certificate(company_id, "2026-11-13", None)],
            &[company_id],
        );

        assert_eq!(run(&setup, "2026-10-14").await, [30]);

        let event: CertificateExpiryDetected = decode(&setup.profiles.events()[0]);
        assert_eq!(event.company_id, company_id);
        assert_eq!(event.company_name, "Boa Safra");
        assert_eq!(event.days_left, 30);
        assert_eq!(event.expires_at, at("2026-11-13"));
        let action = &setup.profiles.actions()[0];
        assert_eq!(action.action, "fiscal.certificate.warn_expiry");
        assert_eq!(action.company_id, Some(company_id));
        assert_eq!(action.actor, CallerKind::System);
        assert_eq!(
            setup
                .profiles
                .stored(company_id)
                .unwrap()
                .certificate()
                .unwrap()
                .last_warned_days(),
            Some(30)
        );
    }

    #[tokio::test]
    async fn the_legal_name_is_the_company_name_without_a_trade_name() {
        let company_id = Uuid::now_v7();
        let mut stored = with_certificate(company_id, "2026-11-13", None);
        stored
            .change(ProfileData {
                trade_name: None,
                ..profile_data()
            })
            .unwrap();
        let setup = setup(vec![stored], &[company_id]);

        run(&setup, "2026-10-14").await;

        let event: CertificateExpiryDetected = decode(&setup.profiles.events()[0]);
        assert_eq!(event.company_name, "Cerealista Boa Safra Ltda");
    }

    #[tokio::test]
    async fn runs_on_the_same_day_warn_once() {
        let company_id = Uuid::now_v7();
        let setup = setup(
            vec![with_certificate(company_id, "2026-11-13", None)],
            &[company_id],
        );

        assert_eq!(run(&setup, "2026-10-14").await, [30]);
        assert_eq!(run(&setup, "2026-10-14").await, Vec::<i64>::new());
        assert_eq!(setup.profiles.events().len(), 1);
    }

    #[tokio::test]
    async fn every_threshold_and_a_missed_day_are_warned_once_each() {
        let company_id = Uuid::now_v7();
        let setup = setup(
            vec![with_certificate(company_id, "2026-11-13", None)],
            &[company_id],
        );
        let mut all = Vec::new();
        for day in [
            "2026-10-15",
            "2026-10-16",
            "2026-10-29",
            "2026-11-06",
            "2026-11-12",
            "2026-11-13",
            "2026-11-14",
        ] {
            all.extend(run(&setup, day).await);
        }

        assert_eq!(all, [29, 15, 7, 1, 0]);
    }

    #[tokio::test]
    async fn a_certificate_uploaded_with_ten_days_left_is_warned_at_once() {
        let company_id = Uuid::now_v7();
        let setup = setup(
            vec![with_certificate(company_id, "2026-11-13", None)],
            &[company_id],
        );

        assert_eq!(run(&setup, "2026-11-03").await, [10]);
        assert_eq!(run(&setup, "2026-11-04").await, Vec::<i64>::new());
        assert_eq!(run(&setup, "2026-11-06").await, [7]);
    }

    #[tokio::test]
    async fn a_removed_company_gets_nothing() {
        let company_id = Uuid::now_v7();
        let setup = setup(vec![with_certificate(company_id, "2026-11-13", None)], &[]);

        assert!(run(&setup, "2026-10-14").await.is_empty());
        assert!(setup.profiles.events().is_empty());
    }

    #[tokio::test]
    async fn homologation_profiles_are_warned_too_and_each_company_once() {
        let (first, second) = (Uuid::now_v7(), Uuid::now_v7());
        let setup = setup(
            vec![
                with_certificate(first, "2026-11-13", None),
                with_certificate(second, "2026-10-29", Some(15)),
                profile(Uuid::now_v7()),
            ],
            &[first, second],
        );

        assert_eq!(run(&setup, "2026-10-14").await, [30]);
        assert_eq!(setup.profiles.events().len(), 1);
    }

    #[tokio::test]
    async fn the_audit_of_a_warning_holds_the_expiry_and_the_thresholds_and_nothing_personal() {
        let company_id = Uuid::now_v7();
        let setup = setup(
            vec![with_certificate(company_id, "2026-11-13", None)],
            &[company_id],
        );

        run(&setup, "2026-10-15").await;

        let action = &setup.profiles.actions()[0];
        assert_eq!(action.entity, "certificate");
        assert_eq!(action.entity_id, company_id);
        let before = action.before.as_ref().unwrap();
        let after = action.after.as_ref().unwrap();
        assert_eq!(before["last_warned_days"], serde_json::Value::Null);
        assert_eq!(after["last_warned_days"], 30);
        assert_eq!(after["days_left"], 29);
        assert!(action.personal_fields.is_empty());
        assert!(action.subject_ids.is_empty());
        assert!(!after.to_string().contains("BOA SAFRA"));
    }

    #[tokio::test]
    async fn a_warning_that_cannot_be_saved_does_not_stop_the_others_and_is_tried_again() {
        let (failing, healthy) = (Uuid::now_v7(), Uuid::now_v7());
        let profiles = Arc::new(
            FakeFiscalProfileRepository::with(vec![
                with_certificate(failing, "2026-11-13", None),
                with_certificate(healthy, "2026-11-13", None),
            ])
            .failing_the_warning_of(failing),
        );
        let companies = FakeCompanyDirectory::default()
            .with(failing, COMPANY_CNPJ)
            .with(healthy, COMPANY_CNPJ);
        let usecase = AlertExpiringCertificatesUseCase::new(profiles.clone(), Arc::new(companies));

        let response = usecase
            .handle(
                &Caller::system(None),
                AlertExpiringCertificatesRequest {
                    now: at("2026-10-14"),
                },
            )
            .await
            .unwrap();

        assert_eq!(response.failures.len(), 1);
        assert_eq!(
            response
                .data
                .iter()
                .map(|warned| warned.company_id)
                .collect::<Vec<_>>(),
            [healthy]
        );
        assert_eq!(
            profiles
                .stored(failing)
                .unwrap()
                .certificate()
                .unwrap()
                .last_warned_days(),
            None
        );
        assert_eq!(profiles.events().len(), 1);
    }

    #[tokio::test]
    async fn only_the_system_runs_it() {
        let setup = setup(vec![], &[]);

        assert!(matches!(
            setup
                .usecase
                .handle(
                    &Caller::new(None, CallerKind::User(Uuid::now_v7())),
                    AlertExpiringCertificatesRequest { now: Utc::now() }
                )
                .await,
            Err(UseCaseError::Forbidden("system"))
        ));
    }
}
