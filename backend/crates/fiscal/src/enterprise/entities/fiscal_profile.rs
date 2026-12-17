use chrono::{DateTime, Utc};
use shared_kernel::DomainError;
use shared_kernel::value_objects::Address;
use uuid::Uuid;

use crate::enterprise::entities::certificate::Certificate;
use crate::enterprise::value_objects::nfe_environment::NfeEnvironment;
use crate::enterprise::value_objects::state_registration::StateRegistration;
use crate::enterprise::value_objects::tax_regime::TaxRegime;
use crate::enterprise::value_objects::text::{LEGAL_NAME, TRADE_NAME};

pub const MAX_SERIES: i32 = 999;
pub const MAX_NUMBER: i64 = 999_999_999;

pub const INCOMPLETE: &str =
    "Para emitir notas, complete o perfil fiscal e envie um certificado digital válido.";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProfileData {
    pub legal_name: String,
    pub trade_name: Option<String>,
    pub state_registration: String,
    pub tax_regime: TaxRegime,
    pub address: Address,
    pub series: i32,
    pub next_number: i64,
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
    series: i32,
    next_number: i64,
    next_production_number: i64,
    certificate: Option<Certificate>,
    updated_at: DateTime<Utc>,
}

pub struct FiscalProfileRecord {
    pub company_id: Uuid,
    pub data: ProfileData,
    pub environment: NfeEnvironment,
    pub next_production_number: i64,
    pub certificate: Option<Certificate>,
    pub updated_at: DateTime<Utc>,
}

pub fn incomplete() -> DomainError {
    DomainError::Rule {
        code: "fiscal_profile_incomplete",
        message: INCOMPLETE.to_string(),
    }
}

fn check(data: ProfileData) -> Result<ProfileData, DomainError> {
    let legal_name = LEGAL_NAME.required(&data.legal_name)?;
    let trade_name = TRADE_NAME.optional(data.trade_name.as_deref())?;
    let state_registration = StateRegistration::numeric(&data.state_registration)?;
    if !(1..=MAX_SERIES).contains(&data.series) {
        return Err(DomainError::Invalid {
            field: "series",
            message: "Informe a série, um número inteiro de 1 a 999.".to_string(),
        });
    }
    if !(1..=MAX_NUMBER).contains(&data.next_number) {
        return Err(DomainError::Invalid {
            field: "next_number",
            message: "Informe o próximo número, um número inteiro de 1 a 999999999.".to_string(),
        });
    }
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
            next_production_number: 1,
            certificate: None,
            updated_at: shared_kernel::now(),
        })
    }

    pub fn restore(record: FiscalProfileRecord) -> Result<Self, DomainError> {
        let data = check(record.data)?;
        if !(1..=MAX_NUMBER).contains(&record.next_production_number) {
            return Err(DomainError::Invalid {
                field: "next_production_number",
                message:
                    "O próximo número de produção deve ser um número inteiro de 1 a 999999999."
                        .to_string(),
            });
        }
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
            next_production_number: record.next_production_number,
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

    pub fn series(&self) -> i32 {
        self.series
    }

    pub fn next_number(&self) -> i64 {
        self.next_number
    }

    pub fn next_production_number(&self) -> i64 {
        self.next_production_number
    }

    pub fn next_number_for(&self, environment: NfeEnvironment) -> i64 {
        match environment {
            NfeEnvironment::Homologation => self.next_number,
            NfeEnvironment::Production => self.next_production_number,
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
        }
        self.environment = environment;
        self.updated_at = Utc::now();
        Ok(())
    }

    pub fn issued_number(&mut self, environment: NfeEnvironment) -> Result<i64, DomainError> {
        let counter = match environment {
            NfeEnvironment::Homologation => &mut self.next_number,
            NfeEnvironment::Production => &mut self.next_production_number,
        };
        let number = *counter;
        if number >= MAX_NUMBER {
            return Err(DomainError::Rule {
                code: "series_exhausted",
                message: "A série chegou ao último número. Mude a série no perfil fiscal."
                    .to_string(),
            });
        }
        *counter = number + 1;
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
            series: 1,
            next_number: 1,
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
    fn refuses_a_series_or_a_number_out_of_the_nfe_range() {
        for (series, next_number, field) in
            [(0, 1, "series"), (1000, 1, "series"), (1, 0, "next_number")]
        {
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
        let mut profile = FiscalProfile::new(Uuid::now_v7(), data()).unwrap();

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
                next_number: 41,
                ..data()
            },
        )
        .unwrap();

        assert_eq!(
            profile.issued_number(NfeEnvironment::Homologation).unwrap(),
            41
        );
        assert_eq!(profile.next_number(), 42);
    }

    fn record_with(next_production_number: i64) -> FiscalProfileRecord {
        FiscalProfileRecord {
            company_id: Uuid::now_v7(),
            data: data(),
            environment: NfeEnvironment::Homologation,
            next_production_number,
            certificate: None,
            updated_at: Utc::now(),
        }
    }

    #[test]
    fn restore_accepts_the_production_counter_between_one_and_the_last_number() {
        for counter in [1, MAX_NUMBER] {
            let restored = FiscalProfile::restore(record_with(counter)).unwrap();
            assert_eq!(restored.next_production_number(), counter);
        }
    }

    #[test]
    fn restore_refuses_a_production_counter_outside_one_to_the_last_number() {
        for counter in [0, -1, MAX_NUMBER + 1] {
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
                next_number: 41,
                ..data()
            },
        )
        .unwrap();

        assert_eq!(profile.next_number_for(NfeEnvironment::Production), 1);
        assert_eq!(
            profile.issued_number(NfeEnvironment::Production).unwrap(),
            1
        );
        assert_eq!(
            profile.issued_number(NfeEnvironment::Production).unwrap(),
            2
        );
        assert_eq!(profile.next_production_number(), 3);
        assert_eq!(profile.next_number(), 41);
        assert_eq!(
            profile.issued_number(NfeEnvironment::Homologation).unwrap(),
            41
        );
        assert_eq!(profile.next_number_for(NfeEnvironment::Homologation), 42);
        assert_eq!(profile.next_production_number(), 3);
    }

    #[test]
    fn the_last_number_of_the_series_is_not_issued_and_the_counter_stays() {
        let mut profile = FiscalProfile::new(
            Uuid::now_v7(),
            ProfileData {
                next_number: MAX_NUMBER - 1,
                ..data()
            },
        )
        .unwrap();

        assert_eq!(
            profile.issued_number(NfeEnvironment::Homologation).unwrap(),
            MAX_NUMBER - 1
        );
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
        assert_eq!(profile.next_number(), MAX_NUMBER);
    }

    #[test]
    fn the_series_and_number_limits_are_inclusive() {
        for (series, next_number) in [(1, 1), (MAX_SERIES, MAX_NUMBER)] {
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
                    next_number: MAX_NUMBER + 1,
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
