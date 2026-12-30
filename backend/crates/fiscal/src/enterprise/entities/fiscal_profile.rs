use chrono::{DateTime, Utc};
use shared_kernel::DomainError;
use shared_kernel::value_objects::Address;
use uuid::Uuid;

use crate::enterprise::entities::certificate::Certificate;
use crate::enterprise::value_objects::nfe_environment::NfeEnvironment;
use crate::enterprise::value_objects::payment_means::PaymentMeans;
use crate::enterprise::value_objects::state_registration::StateRegistration;
use crate::enterprise::value_objects::tax_regime::TaxRegime;
use crate::enterprise::value_objects::text::{LEGAL_NAME, TRADE_NAME};

pub const MAX_SERIES: i32 = 889;
pub const MAX_STORED_SERIES: i32 = 999;
pub const MAX_NUMBER: i64 = 999_999_999;
pub const MAX_LAST_NUMBER: i64 = MAX_NUMBER - 1;
pub const EXHAUSTED: i64 = MAX_NUMBER + 1;

pub const INCOMPLETE: &str =
    "Para emitir notas, complete o perfil fiscal e envie um certificado digital válido.";
pub const SERIES_INVALID: &str = "Informe uma série de 0 a 889.";
pub const LAST_NUMBER_INVALID: &str = "Informe um número de 0 a 999.999.998.";
pub const SERIES_EXHAUSTED: &str =
    "A série chegou ao último número. Mude a série no perfil fiscal.";
pub const SERIES_MISSING: &str =
    "Falta preencher a série da nota fiscal. Preencha no Perfil fiscal.";
pub const PRODUCTION_NUMBER_MISSING: &str = "Falta preencher o número da última nota emitida em produção. Preencha no Perfil fiscal antes de passar para produção.";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProfileData {
    pub legal_name: String,
    pub trade_name: Option<String>,
    pub state_registration: String,
    pub tax_regime: TaxRegime,
    pub address: Address,
    pub series: Option<i32>,
    pub next_number: Option<i64>,
    pub next_production_number: Option<i64>,
    pub payment_means: Option<PaymentMeans>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FiscalProfile {
    company_id: Uuid,
    legal_name: String,
    trade_name: Option<String>,
    state_registration: String,
    tax_regime: TaxRegime,
    address: Address,
    environment: NfeEnvironment,
    series: Option<i32>,
    next_number: Option<i64>,
    next_production_number: Option<i64>,
    payment_means: Option<PaymentMeans>,
    certificate: Option<Certificate>,
    updated_at: DateTime<Utc>,
}

pub struct FiscalProfileRecord {
    pub company_id: Uuid,
    pub data: ProfileData,
    pub environment: NfeEnvironment,
    pub certificate: Option<Certificate>,
    pub updated_at: DateTime<Utc>,
}

pub fn incomplete() -> DomainError {
    DomainError::Rule {
        code: "fiscal_profile_incomplete",
        message: INCOMPLETE.to_string(),
    }
}

pub fn typed_series(series: i32) -> Result<i32, DomainError> {
    if (0..=MAX_SERIES).contains(&series) {
        Ok(series)
    } else {
        Err(DomainError::Invalid {
            field: "series",
            message: SERIES_INVALID.to_string(),
        })
    }
}

pub fn next_after_last(field: &'static str, last_number: i64) -> Result<i64, DomainError> {
    if (0..=MAX_LAST_NUMBER).contains(&last_number) {
        Ok(last_number + 1)
    } else {
        Err(DomainError::Invalid {
            field,
            message: LAST_NUMBER_INVALID.to_string(),
        })
    }
}

fn counter_missing(environment: NfeEnvironment) -> String {
    let name = match environment {
        NfeEnvironment::Homologation => "homologação",
        NfeEnvironment::Production => "produção",
    };
    format!("Falta preencher o número da última nota emitida em {name}. Preencha no Perfil fiscal.")
}

fn stored_counter(field: &'static str, counter: Option<i64>) -> Result<(), DomainError> {
    match counter {
        Some(counter) if !(1..=EXHAUSTED).contains(&counter) => Err(DomainError::Invalid {
            field,
            message: "O próximo número deve ser um número inteiro de 1 a 1000000000.".to_string(),
        }),
        _ => Ok(()),
    }
}

fn check(data: ProfileData) -> Result<ProfileData, DomainError> {
    let legal_name = LEGAL_NAME.required(&data.legal_name)?;
    let trade_name = TRADE_NAME.optional(data.trade_name.as_deref())?;
    let state_registration = StateRegistration::numeric(&data.state_registration)?;
    if data
        .series
        .is_some_and(|series| !(0..=MAX_STORED_SERIES).contains(&series))
    {
        return Err(DomainError::Invalid {
            field: "series",
            message: SERIES_INVALID.to_string(),
        });
    }
    stored_counter("next_number", data.next_number)?;
    stored_counter("next_production_number", data.next_production_number)?;
    Ok(ProfileData {
        legal_name,
        trade_name,
        state_registration,
        ..data
    })
}

pub fn company_name<'a>(legal_name: &'a str, trade_name: Option<&'a str>) -> &'a str {
    trade_name.unwrap_or(legal_name)
}

impl FiscalProfile {
    pub fn new(company_id: Uuid, data: ProfileData) -> Result<Self, DomainError> {
        let data = check(data)?;
        Ok(Self {
            company_id,
            legal_name: data.legal_name,
            trade_name: data.trade_name,
            state_registration: data.state_registration,
            tax_regime: data.tax_regime,
            address: data.address,
            environment: NfeEnvironment::Homologation,
            series: data.series,
            next_number: data.next_number,
            next_production_number: data.next_production_number,
            payment_means: data.payment_means,
            certificate: None,
            updated_at: shared_kernel::now(),
        })
    }

    pub fn restore(record: FiscalProfileRecord) -> Result<Self, DomainError> {
        let data = check(record.data)?;
        Ok(Self {
            company_id: record.company_id,
            legal_name: data.legal_name,
            trade_name: data.trade_name,
            state_registration: data.state_registration,
            tax_regime: data.tax_regime,
            address: data.address,
            environment: record.environment,
            series: data.series,
            next_number: data.next_number,
            next_production_number: data.next_production_number,
            payment_means: data.payment_means,
            certificate: record.certificate,
            updated_at: record.updated_at,
        })
    }

    pub fn company_id(&self) -> Uuid {
        self.company_id
    }

    pub fn legal_name(&self) -> &str {
        &self.legal_name
    }

    pub fn trade_name(&self) -> Option<&str> {
        self.trade_name.as_deref()
    }

    #[cfg(test)]
    pub fn company_name(&self) -> &str {
        company_name(&self.legal_name, self.trade_name.as_deref())
    }

    pub fn state_registration(&self) -> &str {
        &self.state_registration
    }

    pub fn tax_regime(&self) -> TaxRegime {
        self.tax_regime
    }

    pub fn address(&self) -> &Address {
        &self.address
    }

    pub fn environment(&self) -> NfeEnvironment {
        self.environment
    }

    pub fn series(&self) -> Option<i32> {
        self.series
    }

    pub fn next_number(&self) -> Option<i64> {
        self.next_number
    }

    pub fn next_production_number(&self) -> Option<i64> {
        self.next_production_number
    }

    pub fn payment_means(&self) -> Option<PaymentMeans> {
        self.payment_means
    }

    pub fn next_number_for(&self, environment: NfeEnvironment) -> Option<i64> {
        match environment {
            NfeEnvironment::Homologation => self.next_number,
            NfeEnvironment::Production => self.next_production_number,
        }
    }

    pub fn numbering(&self, environment: NfeEnvironment) -> Result<(i32, i64), DomainError> {
        match (self.series, self.next_number_for(environment)) {
            (Some(_), Some(number)) if number > MAX_NUMBER => Err(DomainError::Rule {
                code: "series_exhausted",
                message: SERIES_EXHAUSTED.to_string(),
            }),
            (Some(series), Some(number)) => Ok((series, number)),
            (series, number) => {
                let missing = [
                    series.is_none().then(|| SERIES_MISSING.to_string()),
                    number.is_none().then(|| counter_missing(environment)),
                ];
                Err(DomainError::Rule {
                    code: "nfe_data_pending",
                    message: missing.into_iter().flatten().collect::<Vec<_>>().join("\n"),
                })
            }
        }
    }

    pub fn certificate(&self) -> Option<&Certificate> {
        self.certificate.as_ref()
    }

    pub fn updated_at(&self) -> DateTime<Utc> {
        self.updated_at
    }

    pub fn data(&self) -> ProfileData {
        ProfileData {
            legal_name: self.legal_name.clone(),
            trade_name: self.trade_name.clone(),
            state_registration: self.state_registration.clone(),
            tax_regime: self.tax_regime,
            address: self.address.clone(),
            series: self.series,
            next_number: self.next_number,
            next_production_number: self.next_production_number,
            payment_means: self.payment_means,
        }
    }

    pub fn change(&mut self, data: ProfileData) -> Result<(), DomainError> {
        let data = check(data)?;
        self.legal_name = data.legal_name;
        self.trade_name = data.trade_name;
        self.state_registration = data.state_registration;
        self.tax_regime = data.tax_regime;
        self.address = data.address;
        self.series = data.series;
        self.next_number = data.next_number;
        self.next_production_number = data.next_production_number;
        self.payment_means = data.payment_means;
        self.updated_at = Utc::now();
        Ok(())
    }

    pub fn set_certificate(&mut self, certificate: Certificate) {
        self.certificate = Some(certificate);
        self.updated_at = Utc::now();
    }

    #[cfg(test)]
    pub fn warn_certificate(&mut self, threshold: i16) {
        if let Some(certificate) = self.certificate.as_mut() {
            certificate.warned(threshold);
        }
    }

    pub fn ready_certificate(&self, now: DateTime<Utc>) -> Result<&Certificate, DomainError> {
        self.certificate
            .as_ref()
            .filter(|certificate| certificate.is_valid_at(now))
            .ok_or_else(incomplete)
    }

    pub fn set_environment(
        &mut self,
        environment: NfeEnvironment,
        now: DateTime<Utc>,
    ) -> Result<(), DomainError> {
        if environment == NfeEnvironment::Production {
            self.ready_certificate(now)?;
            if self.next_production_number.is_none() {
                return Err(DomainError::Rule {
                    code: "production_number_missing",
                    message: PRODUCTION_NUMBER_MISSING.to_string(),
                });
            }
        }
        self.environment = environment;
        self.updated_at = Utc::now();
        Ok(())
    }

    pub fn issued_number(&mut self, environment: NfeEnvironment) -> Result<i64, DomainError> {
        let (_, number) = self.numbering(environment)?;
        let next = Some(number + 1);
        match environment {
            NfeEnvironment::Homologation => self.next_number = next,
            NfeEnvironment::Production => self.next_production_number = next,
        }
        Ok(number)
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::value_objects::AddressFields;

    use super::*;
    use crate::enterprise::entities::certificate::CertificateRecord;
    use crate::enterprise::value_objects::sealed_secret::SealedSecret;

    pub fn address() -> Address {
        Address::new(AddressFields {
            street: "Rodovia PR 317".to_string(),
            number: "km 12".to_string(),
            complement: None,
            district: "Zona Rural".to_string(),
            city: "Toledo".to_string(),
            city_code: "4127700".to_string(),
            state: "PR".to_string(),
            zip: "85900000".to_string(),
        })
        .unwrap()
    }

    fn data() -> ProfileData {
        ProfileData {
            legal_name: "Cerealista Boa Safra Ltda".to_string(),
            trade_name: Some("Boa Safra".to_string()),
            state_registration: "90.123.456-78".to_string(),
            tax_regime: TaxRegime::Normal,
            address: address(),
            series: Some(1),
            next_number: Some(1),
            next_production_number: None,
            payment_means: None,
        }
    }

    fn empty() -> ProfileData {
        ProfileData {
            series: None,
            next_number: None,
            next_production_number: None,
            ..data()
        }
    }

    fn certificate(expires_at: DateTime<Utc>) -> Certificate {
        Certificate::restore(CertificateRecord {
            pfx: SealedSecret::new(vec![1]),
            password: SealedSecret::new(vec![2]),
            owner: "BOA SAFRA".to_string(),
            expires_at,
            last_warned_days: None,
        })
    }

    #[test]
    fn a_new_profile_starts_in_homologation_without_a_certificate() {
        let profile = FiscalProfile::new(Uuid::now_v7(), data()).unwrap();

        assert_eq!(profile.environment(), NfeEnvironment::Homologation);
        assert!(profile.certificate().is_none());
        assert_eq!(profile.state_registration(), "9012345678");
    }

    #[test]
    fn the_payment_means_starts_empty_and_a_change_fills_it() {
        let mut profile = FiscalProfile::new(Uuid::now_v7(), data()).unwrap();
        assert_eq!(profile.payment_means(), None);

        profile
            .change(ProfileData {
                payment_means: Some(PaymentMeans::BankSlip),
                ..profile.data()
            })
            .unwrap();

        assert_eq!(profile.payment_means(), Some(PaymentMeans::BankSlip));
    }

    #[test]
    fn the_company_name_is_the_trade_name_or_else_the_legal_name() {
        let mut profile = FiscalProfile::new(Uuid::now_v7(), data()).unwrap();
        assert_eq!(profile.company_name(), "Boa Safra");

        profile
            .change(ProfileData {
                trade_name: Some("  ".to_string()),
                ..data()
            })
            .unwrap();

        assert_eq!(profile.company_name(), "Cerealista Boa Safra Ltda");
    }

    #[test]
    fn a_new_profile_saves_with_the_series_and_both_counters_empty() {
        let profile = FiscalProfile::new(Uuid::now_v7(), empty()).unwrap();

        assert_eq!(profile.series(), None);
        assert_eq!(profile.next_number(), None);
        assert_eq!(profile.next_production_number(), None);
    }

    #[test]
    fn a_typed_series_goes_from_zero_to_889() {
        assert_eq!(typed_series(0).unwrap(), 0);
        assert_eq!(typed_series(MAX_SERIES).unwrap(), 889);
        for series in [-1, 890, 900, 999, 1000] {
            match typed_series(series) {
                Err(DomainError::Invalid { field, message }) => {
                    assert_eq!(field, "series");
                    assert_eq!(message, "Informe uma série de 0 a 889.");
                }
                other => panic!("expected invalid series for {series}, got {other:?}"),
            }
        }
    }

    #[test]
    fn the_last_number_typed_becomes_the_next_number() {
        assert_eq!(next_after_last("last_homologation_number", 0).unwrap(), 1);
        assert_eq!(
            next_after_last("last_production_number", MAX_LAST_NUMBER).unwrap(),
            MAX_NUMBER
        );
        for last in [-1, MAX_NUMBER] {
            match next_after_last("last_production_number", last) {
                Err(DomainError::Invalid { field, message }) => {
                    assert_eq!(field, "last_production_number");
                    assert_eq!(message, "Informe um número de 0 a 999.999.998.");
                }
                other => panic!("expected invalid last number for {last}, got {other:?}"),
            }
        }
    }

    #[test]
    fn a_stored_series_up_to_999_is_kept_and_one_above_is_refused() {
        for series in [0, 890, MAX_STORED_SERIES] {
            assert!(
                FiscalProfile::new(
                    Uuid::now_v7(),
                    ProfileData {
                        series: Some(series),
                        ..data()
                    }
                )
                .is_ok()
            );
        }
        for (series, next_number, field) in [
            (Some(1000), Some(1), "series"),
            (Some(-1), Some(1), "series"),
            (Some(1), Some(0), "next_number"),
        ] {
            match FiscalProfile::new(
                Uuid::now_v7(),
                ProfileData {
                    series,
                    next_number,
                    ..data()
                },
            ) {
                Err(DomainError::Invalid { field: got, .. }) => assert_eq!(got, field),
                other => panic!("expected invalid {field}, got {other:?}"),
            }
        }
    }

    fn pending_message(profile: &FiscalProfile, environment: NfeEnvironment) -> String {
        match profile.numbering(environment) {
            Err(DomainError::Rule {
                code: "nfe_data_pending",
                message,
            }) => message,
            other => panic!("expected nfe_data_pending, got {other:?}"),
        }
    }

    #[test]
    fn numbering_names_the_missing_series_and_the_missing_counter_of_the_note_environment() {
        let profile = FiscalProfile::new(Uuid::now_v7(), empty()).unwrap();
        assert_eq!(
            pending_message(&profile, NfeEnvironment::Homologation),
            "Falta preencher a série da nota fiscal. Preencha no Perfil fiscal.\nFalta preencher o número da última nota emitida em homologação. Preencha no Perfil fiscal."
        );

        let without_series = FiscalProfile::new(
            Uuid::now_v7(),
            ProfileData {
                series: None,
                ..data()
            },
        )
        .unwrap();
        assert_eq!(
            pending_message(&without_series, NfeEnvironment::Homologation),
            "Falta preencher a série da nota fiscal. Preencha no Perfil fiscal."
        );

        let profile = FiscalProfile::new(Uuid::now_v7(), data()).unwrap();
        assert_eq!(
            pending_message(&profile, NfeEnvironment::Production),
            "Falta preencher o número da última nota emitida em produção. Preencha no Perfil fiscal."
        );
        assert_eq!(
            profile.numbering(NfeEnvironment::Homologation).unwrap(),
            (1, 1)
        );
    }

    #[test]
    fn numbering_refuses_an_exhausted_counter_before_anything_is_built() {
        let profile = FiscalProfile::new(
            Uuid::now_v7(),
            ProfileData {
                next_number: Some(EXHAUSTED),
                ..data()
            },
        )
        .unwrap();

        match profile.numbering(NfeEnvironment::Homologation) {
            Err(DomainError::Rule { code, message }) => {
                assert_eq!(code, "series_exhausted");
                assert_eq!(message, SERIES_EXHAUSTED);
            }
            other => panic!("expected series_exhausted, got {other:?}"),
        }
    }

    #[test]
    fn an_empty_counter_takes_no_number() {
        let mut profile = FiscalProfile::new(Uuid::now_v7(), data()).unwrap();

        assert!(profile.issued_number(NfeEnvironment::Production).is_err());
        assert_eq!(profile.next_production_number(), None);
    }

    #[test]
    fn production_needs_its_counter_after_a_valid_certificate() {
        let now = Utc::now();
        let mut profile = FiscalProfile::new(Uuid::now_v7(), data()).unwrap();
        profile.set_certificate(certificate(now + chrono::TimeDelta::days(10)));

        match profile.set_environment(NfeEnvironment::Production, now) {
            Err(DomainError::Rule { code, message }) => {
                assert_eq!(code, "production_number_missing");
                assert_eq!(message, PRODUCTION_NUMBER_MISSING);
            }
            other => panic!("expected production_number_missing, got {other:?}"),
        }
        assert_eq!(profile.environment(), NfeEnvironment::Homologation);

        let mut incomplete = FiscalProfile::new(Uuid::now_v7(), data()).unwrap();
        assert!(matches!(
            incomplete.set_environment(NfeEnvironment::Production, now),
            Err(DomainError::Rule {
                code: "fiscal_profile_incomplete",
                ..
            })
        ));
    }

    #[test]
    fn refuses_a_registration_that_is_not_numeric() {
        assert!(matches!(
            FiscalProfile::new(
                Uuid::now_v7(),
                ProfileData {
                    state_registration: "ISENTO".to_string(),
                    ..data()
                }
            ),
            Err(DomainError::Invalid {
                field: "state_registration",
                ..
            })
        ));
    }

    #[test]
    fn production_needs_a_certificate_that_has_not_expired() {
        let now = Utc::now();
        let mut profile = FiscalProfile::new(
            Uuid::now_v7(),
            ProfileData {
                next_production_number: Some(1),
                ..data()
            },
        )
        .unwrap();

        assert!(matches!(
            profile.set_environment(NfeEnvironment::Production, now),
            Err(DomainError::Rule {
                code: "fiscal_profile_incomplete",
                ..
            })
        ));
        profile.set_certificate(certificate(now - chrono::TimeDelta::hours(1)));
        assert!(
            profile
                .set_environment(NfeEnvironment::Production, now)
                .is_err()
        );
        profile.set_certificate(certificate(now + chrono::TimeDelta::days(10)));
        profile
            .set_environment(NfeEnvironment::Production, now)
            .unwrap();

        assert_eq!(profile.environment(), NfeEnvironment::Production);
    }

    #[test]
    fn issuing_takes_the_next_number_and_moves_it_forward() {
        let mut profile = FiscalProfile::new(
            Uuid::now_v7(),
            ProfileData {
                next_number: Some(41),
                ..data()
            },
        )
        .unwrap();

        assert_eq!(
            profile.issued_number(NfeEnvironment::Homologation).unwrap(),
            41
        );
        assert_eq!(profile.next_number(), Some(42));
    }

    fn record_with(next_production_number: Option<i64>) -> FiscalProfileRecord {
        FiscalProfileRecord {
            company_id: Uuid::now_v7(),
            data: ProfileData {
                next_production_number,
                ..data()
            },
            environment: NfeEnvironment::Homologation,
            certificate: None,
            updated_at: Utc::now(),
        }
    }

    #[test]
    fn restore_accepts_the_production_counter_between_one_and_the_last_number() {
        for counter in [None, Some(1), Some(MAX_NUMBER), Some(EXHAUSTED)] {
            let restored = FiscalProfile::restore(record_with(counter)).unwrap();
            assert_eq!(restored.next_production_number(), counter);
        }
    }

    #[test]
    fn restore_refuses_a_production_counter_outside_one_to_the_last_number() {
        for counter in [Some(0), Some(-1), Some(EXHAUSTED + 1)] {
            assert!(matches!(
                FiscalProfile::restore(record_with(counter)),
                Err(DomainError::Invalid {
                    field: "next_production_number",
                    ..
                })
            ));
        }
    }

    #[test]
    fn each_environment_takes_its_number_from_its_own_counter() {
        let mut profile = FiscalProfile::new(
            Uuid::now_v7(),
            ProfileData {
                next_number: Some(41),
                next_production_number: Some(1),
                ..data()
            },
        )
        .unwrap();

        assert_eq!(profile.next_number_for(NfeEnvironment::Production), Some(1));
        assert_eq!(
            profile.issued_number(NfeEnvironment::Production).unwrap(),
            1
        );
        assert_eq!(
            profile.issued_number(NfeEnvironment::Production).unwrap(),
            2
        );
        assert_eq!(profile.next_production_number(), Some(3));
        assert_eq!(profile.next_number(), Some(41));
        assert_eq!(
            profile.issued_number(NfeEnvironment::Homologation).unwrap(),
            41
        );
        assert_eq!(
            profile.next_number_for(NfeEnvironment::Homologation),
            Some(42)
        );
        assert_eq!(profile.next_production_number(), Some(3));
    }

    #[test]
    fn the_last_number_999_999_999_is_issued_and_nothing_after_it() {
        let mut profile = FiscalProfile::new(
            Uuid::now_v7(),
            ProfileData {
                next_number: Some(MAX_NUMBER),
                ..data()
            },
        )
        .unwrap();

        assert_eq!(
            profile.issued_number(NfeEnvironment::Homologation).unwrap(),
            999_999_999
        );
        assert_eq!(profile.next_number(), Some(EXHAUSTED));
        match profile.issued_number(NfeEnvironment::Homologation) {
            Err(DomainError::Rule { code, message }) => {
                assert_eq!(code, "series_exhausted");
                assert_eq!(
                    message,
                    "A série chegou ao último número. Mude a série no perfil fiscal."
                );
            }
            other => panic!("expected series_exhausted, got {other:?}"),
        }
        assert_eq!(profile.next_number(), Some(EXHAUSTED));
    }

    #[test]
    fn the_series_and_number_limits_are_inclusive() {
        for (series, next_number) in [
            (Some(0), Some(1)),
            (Some(MAX_STORED_SERIES), Some(EXHAUSTED)),
        ] {
            assert!(
                FiscalProfile::new(
                    Uuid::now_v7(),
                    ProfileData {
                        series,
                        next_number,
                        ..data()
                    }
                )
                .is_ok()
            );
        }
        assert!(matches!(
            FiscalProfile::new(
                Uuid::now_v7(),
                ProfileData {
                    next_number: Some(EXHAUSTED + 1),
                    ..data()
                }
            ),
            Err(DomainError::Invalid {
                field: "next_number",
                ..
            })
        ));
    }

    #[test]
    fn names_on_the_note_are_limited_to_sixty_characters_and_refuse_control_characters() {
        for (legal_name, trade_name, field) in [
            ("A".repeat(61), None, "legal_name"),
            ("Cerealista".to_string(), Some("B".repeat(61)), "trade_name"),
            ("Cerealista\nBoa Safra".to_string(), None, "legal_name"),
        ] {
            match FiscalProfile::new(
                Uuid::now_v7(),
                ProfileData {
                    legal_name,
                    trade_name,
                    ..data()
                },
            ) {
                Err(DomainError::Invalid { field: got, .. }) => assert_eq!(got, field),
                other => panic!("expected invalid {field}, got {other:?}"),
            }
        }
        assert!(
            FiscalProfile::new(
                Uuid::now_v7(),
                ProfileData {
                    legal_name: "A".repeat(60),
                    ..data()
                }
            )
            .is_ok()
        );
    }

    #[test]
    fn a_warning_only_touches_the_certificate_it_belongs_to() {
        let mut profile = FiscalProfile::new(Uuid::now_v7(), data()).unwrap();
        profile.warn_certificate(30);
        assert!(profile.certificate().is_none());

        profile.set_certificate(certificate(Utc::now() + chrono::TimeDelta::days(20)));
        profile.warn_certificate(15);

        assert_eq!(profile.certificate().unwrap().last_warned_days(), Some(15));
    }
}
