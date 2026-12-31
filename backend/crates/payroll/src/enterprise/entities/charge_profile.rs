use chrono::{DateTime, NaiveDate, Utc};
use shared_kernel::DomainError;
use shared_kernel::value_objects::CompanyKind;
use uuid::Uuid;

use crate::enterprise::value_objects::competence::Competence;
use crate::enterprise::value_objects::kinds::{
    EmployerType, FgtsRounding, InssSubstitution, TaxRegime, ThirdPartyEntity,
};
use crate::enterprise::value_objects::rate::{FapFactor, Rate};

pub const SEED_VALID_FROM: (i32, u32) = (2026, 1);
const MAX_NOTES: usize = 10_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ThirdPartyRate {
    pub entity: ThirdPartyEntity,
    pub rate: Rate,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChargeRates {
    pub employer_type: EmployerType,
    pub tax_regime: TaxRegime,
    pub fpas: String,
    pub employer_inss_rate: Rate,
    pub rat_rate: Rate,
    pub fap_factor: FapFactor,
    pub fgts_rate: Rate,
    pub fgts_rounding: FgtsRounding,
    pub inss_substitution: Option<InssSubstitution>,
    pub third_parties: Vec<ThirdPartyRate>,
    pub notes: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Stamp {
    pub at: DateTime<Utc>,
    pub by: Uuid,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChargeProfile {
    id: Uuid,
    company_id: Uuid,
    valid_from: Competence,
    rates: ChargeRates,
    confirmed: Option<Stamp>,
    created_by: Uuid,
    created_at: DateTime<Utc>,
    superseded: Option<Stamp>,
}

fn rate(field: &'static str, value: i32) -> Rate {
    Rate::new(field, value).unwrap_or_else(|_| unreachable!("seed rate {field}"))
}

fn third(entity: ThirdPartyEntity, value: i32) -> ThirdPartyRate {
    ThirdPartyRate {
        entity,
        rate: rate("rate", value),
    }
}

impl ChargeRates {
    pub fn farm_default() -> Self {
        Self {
            employer_type: EmployerType::RuralIndividual,
            tax_regime: TaxRegime::RuralIndividual,
            fpas: "604".to_string(),
            employer_inss_rate: rate("employer_inss_rate", 0),
            rat_rate: rate("rat_rate", 0),
            fap_factor: FapFactor::new(10_000).unwrap_or_else(|_| unreachable!("seed fap")),
            fgts_rate: rate("fgts_rate", 800),
            fgts_rounding: FgtsRounding::Truncate,
            inss_substitution: Some(InssSubstitution::Funrural),
            third_parties: vec![
                third(ThirdPartyEntity::SalarioEducacao, 250),
                third(ThirdPartyEntity::Incra, 20),
            ],
            notes: None,
        }
    }

    pub fn grain_merchant_default() -> Self {
        Self {
            employer_type: EmployerType::Company,
            tax_regime: TaxRegime::LucroReal,
            fpas: "515".to_string(),
            employer_inss_rate: rate("employer_inss_rate", 2000),
            rat_rate: rate("rat_rate", 0),
            fap_factor: FapFactor::new(10_000).unwrap_or_else(|_| unreachable!("seed fap")),
            fgts_rate: rate("fgts_rate", 800),
            fgts_rounding: FgtsRounding::Truncate,
            inss_substitution: None,
            third_parties: vec![
                third(ThirdPartyEntity::SalarioEducacao, 250),
                third(ThirdPartyEntity::Incra, 20),
                third(ThirdPartyEntity::Senac, 100),
                third(ThirdPartyEntity::Sesc, 150),
                third(ThirdPartyEntity::Sebrae, 60),
            ],
            notes: None,
        }
    }

    pub fn default_for(kind: CompanyKind) -> Self {
        match kind {
            CompanyKind::Farm => Self::farm_default(),
            CompanyKind::GrainMerchant => Self::grain_merchant_default(),
        }
    }

    pub fn third_parties_total(&self) -> i32 {
        self.third_parties
            .iter()
            .map(|third| third.rate.value())
            .sum()
    }

    fn validated(mut self) -> Result<Self, DomainError> {
        if self.fpas.len() != 3 || !self.fpas.chars().all(|digit| digit.is_ascii_digit()) {
            return Err(invalid("fpas", "O FPAS tem 3 dígitos."));
        }
        if self.inss_substitution.is_some()
            && (self.employer_inss_rate.value() != 0 || self.rat_rate.value() != 0)
        {
            return Err(invalid(
                "inss_substitution",
                "Com a contribuição sobre a receita (Funrural), o INSS patronal e o RAT da folha são 0%.",
            ));
        }
        let mut entities: Vec<ThirdPartyEntity> = self
            .third_parties
            .iter()
            .map(|third| third.entity)
            .collect();
        entities.sort();
        entities.dedup();
        if entities.len() != self.third_parties.len() {
            return Err(invalid(
                "third_parties",
                "Cada entidade de terceiros aparece uma vez.",
            ));
        }
        if self.third_parties_total() > 10_000 {
            return Err(invalid("third_parties", "Os terceiros somam mais de 100%."));
        }
        self.third_parties.sort_by_key(|third| third.entity);
        self.notes = match self.notes.as_deref().map(str::trim) {
            None | Some("") => None,
            Some(notes) if notes.chars().count() > MAX_NOTES => {
                return Err(invalid(
                    "notes",
                    "As observações têm até 10.000 caracteres.",
                ));
            }
            Some(notes) => Some(notes.to_string()),
        };
        Ok(self)
    }
}

fn invalid(field: &'static str, message: &str) -> DomainError {
    DomainError::Invalid {
        field,
        message: message.to_string(),
    }
}

fn rule(code: &'static str, message: &str) -> DomainError {
    DomainError::Rule {
        code,
        message: message.to_string(),
    }
}

impl ChargeProfile {
    pub fn new(
        company_id: Uuid,
        valid_from: Competence,
        rates: ChargeRates,
        created_by: Uuid,
        now: DateTime<Utc>,
    ) -> Result<Self, DomainError> {
        Ok(Self {
            id: Uuid::now_v7(),
            company_id,
            valid_from,
            rates: rates.validated()?,
            confirmed: None,
            created_by,
            created_at: now,
            superseded: None,
        })
    }

    pub fn seed(company_id: Uuid, kind: CompanyKind, now: DateTime<Utc>) -> Self {
        let (year, month) = SEED_VALID_FROM;
        let valid_from =
            Competence::of(year, month).unwrap_or_else(|_| unreachable!("seed competence"));
        Self {
            id: Uuid::now_v7(),
            company_id,
            valid_from,
            rates: ChargeRates::default_for(kind),
            confirmed: None,
            created_by: Uuid::nil(),
            created_at: now,
            superseded: None,
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn restore(
        id: Uuid,
        company_id: Uuid,
        valid_from: Competence,
        rates: ChargeRates,
        confirmed: Option<Stamp>,
        created_by: Uuid,
        created_at: DateTime<Utc>,
        superseded: Option<Stamp>,
    ) -> Self {
        Self {
            id,
            company_id,
            valid_from,
            rates,
            confirmed,
            created_by,
            created_at,
            superseded,
        }
    }

    pub fn id(&self) -> Uuid {
        self.id
    }

    pub fn company_id(&self) -> Uuid {
        self.company_id
    }

    pub fn valid_from(&self) -> Competence {
        self.valid_from
    }

    pub fn rates(&self) -> &ChargeRates {
        &self.rates
    }

    pub fn confirmed(&self) -> Option<Stamp> {
        self.confirmed
    }

    pub fn pending_confirmation(&self) -> bool {
        self.confirmed.is_none()
    }

    pub fn created_by(&self) -> Uuid {
        self.created_by
    }

    pub fn created_at(&self) -> DateTime<Utc> {
        self.created_at
    }

    pub fn superseded(&self) -> Option<Stamp> {
        self.superseded
    }

    pub fn is_live(&self) -> bool {
        self.superseded.is_none()
    }

    pub fn rat_adjusted_ten_thousandths(&self) -> i64 {
        i64::from(self.rates.rat_rate.value()) * i64::from(self.rates.fap_factor.value()) / 10_000
    }

    pub fn confirm(&mut self, by: Uuid, at: DateTime<Utc>) -> Result<(), DomainError> {
        self.check_editable()?;
        self.confirmed = Some(Stamp { at, by });
        Ok(())
    }

    pub fn supersede(
        &mut self,
        rates: ChargeRates,
        by: Uuid,
        at: DateTime<Utc>,
    ) -> Result<ChargeProfile, DomainError> {
        self.check_editable()?;
        let replacement = ChargeProfile::new(self.company_id, self.valid_from, rates, by, at)?;
        self.superseded = Some(Stamp {
            at,
            by: replacement.id,
        });
        Ok(replacement)
    }

    fn check_editable(&self) -> Result<(), DomainError> {
        if self.superseded.is_some() {
            return Err(rule(
                "profile_superseded",
                "Esta versão do perfil já foi substituída.",
            ));
        }
        if self.confirmed.is_some() {
            return Err(rule(
                "profile_confirmed",
                "Esta vigência já foi confirmada com o contador. Para mudar, crie uma nova vigência.",
            ));
        }
        Ok(())
    }
}

pub fn in_effect(profiles: &[ChargeProfile], competence: Competence) -> Option<&ChargeProfile> {
    profiles
        .iter()
        .filter(|profile| profile.is_live() && profile.valid_from <= competence)
        .max_by_key(|profile| profile.valid_from)
}

pub fn valid_to(profiles: &[ChargeProfile], profile: &ChargeProfile) -> Option<NaiveDate> {
    profiles
        .iter()
        .filter(|other| other.is_live() && other.valid_from > profile.valid_from)
        .map(|other| other.valid_from)
        .min()
        .and_then(|next| next.previous_day())
}

pub fn latest_live(profiles: &[ChargeProfile]) -> Option<&ChargeProfile> {
    profiles
        .iter()
        .filter(|profile| profile.is_live())
        .max_by_key(|profile| profile.valid_from)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn month(year: i32, month: u32) -> Competence {
        Competence::of(year, month).unwrap()
    }

    fn profile(valid_from: Competence, rates: ChargeRates) -> ChargeProfile {
        ChargeProfile::new(Uuid::nil(), valid_from, rates, Uuid::now_v7(), Utc::now()).unwrap()
    }

    #[test]
    fn the_farm_seed_pays_only_terceiros_and_fgts_on_payroll() {
        let farm = ChargeProfile::seed(Uuid::nil(), CompanyKind::Farm, Utc::now());

        assert_eq!(farm.valid_from(), month(2026, 1));
        assert!(farm.pending_confirmation());
        assert_eq!(farm.created_by(), Uuid::nil());
        assert_eq!(farm.rates().fpas, "604");
        assert_eq!(farm.rates().employer_inss_rate.value(), 0);
        assert_eq!(farm.rates().rat_rate.value(), 0);
        assert_eq!(farm.rates().third_parties_total(), 270);
        assert_eq!(farm.rates().fgts_rate.value(), 800);
        assert_eq!(farm.rates().fgts_rounding, FgtsRounding::Truncate);
        assert_eq!(
            farm.rates().inss_substitution,
            Some(InssSubstitution::Funrural)
        );
        assert!(farm.rates().clone().validated().is_ok());
    }

    #[test]
    fn the_grain_merchant_seed_pays_inss_rat_terceiros_and_fgts() {
        let merchant = ChargeProfile::seed(Uuid::nil(), CompanyKind::GrainMerchant, Utc::now());

        assert_eq!(merchant.rates().tax_regime, TaxRegime::LucroReal);
        assert_eq!(merchant.rates().fpas, "515");
        assert_eq!(merchant.rates().employer_inss_rate.value(), 2000);
        assert_eq!(merchant.rates().third_parties_total(), 580);
        assert_eq!(merchant.rates().inss_substitution, None);
        assert!(merchant.rates().clone().validated().is_ok());
    }

    #[test]
    fn the_funrural_substitution_requires_zero_inss_and_rat() {
        let mut rates = ChargeRates::farm_default();
        rates.rat_rate = Rate::new("rat_rate", 100).unwrap();

        assert!(matches!(
            ChargeProfile::new(Uuid::nil(), month(2026, 1), rates, Uuid::nil(), Utc::now()),
            Err(DomainError::Invalid {
                field: "inss_substitution",
                ..
            })
        ));
    }

    #[test]
    fn refuses_a_bad_fpas_and_a_repeated_entity() {
        let mut rates = ChargeRates::farm_default();
        rates.fpas = "60A".to_string();
        assert!(
            ChargeProfile::new(Uuid::nil(), month(2026, 1), rates, Uuid::nil(), Utc::now())
                .is_err()
        );

        let mut rates = ChargeRates::farm_default();
        rates.third_parties.push(third(ThirdPartyEntity::Incra, 10));
        assert!(matches!(
            ChargeProfile::new(Uuid::nil(), month(2026, 1), rates, Uuid::nil(), Utc::now()),
            Err(DomainError::Invalid {
                field: "third_parties",
                ..
            })
        ));
    }

    #[test]
    fn the_profile_in_effect_is_the_latest_live_version_started_by_then() {
        let january = profile(month(2026, 1), ChargeRates::farm_default());
        let mut raised = ChargeRates::farm_default();
        raised.third_parties = vec![third(ThirdPartyEntity::SalarioEducacao, 300)];
        let november = profile(month(2026, 11), raised);
        let profiles = vec![january.clone(), november.clone()];

        assert_eq!(in_effect(&profiles, month(2025, 12)), None);
        assert_eq!(in_effect(&profiles, month(2026, 10)), Some(&january));
        assert_eq!(in_effect(&profiles, month(2026, 11)), Some(&november));
        assert_eq!(in_effect(&profiles, month(2027, 3)), Some(&november));
        assert_eq!(
            valid_to(&profiles, &january),
            Some("2026-10-31".parse().unwrap())
        );
        assert_eq!(valid_to(&profiles, &november), None);
        assert_eq!(latest_live(&profiles), Some(&november));
    }

    #[test]
    fn a_superseded_version_keeps_its_history_but_is_never_in_effect() {
        let mut october = profile(month(2026, 10), ChargeRates::farm_default());
        let mut corrected = ChargeRates::farm_default();
        corrected.fgts_rounding = FgtsRounding::HalfUp;
        let by = Uuid::now_v7();

        let replacement = october.supersede(corrected, by, Utc::now()).unwrap();

        assert_eq!(replacement.valid_from(), october.valid_from());
        assert_eq!(october.superseded().unwrap().by, replacement.id());
        let profiles = vec![october.clone(), replacement.clone()];
        assert_eq!(in_effect(&profiles, month(2026, 10)), Some(&replacement));
        assert!(matches!(
            october.supersede(ChargeRates::farm_default(), by, Utc::now()),
            Err(DomainError::Rule {
                code: "profile_superseded",
                ..
            })
        ));
    }

    #[test]
    fn a_confirmed_version_can_no_longer_be_edited() {
        let mut october = profile(month(2026, 10), ChargeRates::farm_default());
        let by = Uuid::now_v7();

        october.confirm(by, Utc::now()).unwrap();

        assert!(!october.pending_confirmation());
        assert_eq!(october.confirmed().unwrap().by, by);
        assert!(matches!(
            october.supersede(ChargeRates::farm_default(), by, Utc::now()),
            Err(DomainError::Rule {
                code: "profile_confirmed",
                ..
            })
        ));
        assert!(october.confirm(by, Utc::now()).is_err());
    }

    #[test]
    fn rat_times_fap_is_in_ten_thousandths() {
        let mut rates = ChargeRates::grain_merchant_default();
        rates.rat_rate = Rate::new("rat_rate", 300).unwrap();
        rates.fap_factor = FapFactor::new(5_000).unwrap();

        assert_eq!(
            profile(month(2026, 1), rates).rat_adjusted_ten_thousandths(),
            150
        );
    }

    #[test]
    fn notes_are_trimmed_and_bounded() {
        let mut rates = ChargeRates::farm_default();
        rates.notes = Some("  confirmar com contador ".to_string());
        let created = profile(month(2026, 1), rates);
        assert_eq!(
            created.rates().notes.as_deref(),
            Some("confirmar com contador")
        );

        let mut rates = ChargeRates::farm_default();
        rates.notes = Some("x".repeat(10_001));
        assert!(
            ChargeProfile::new(Uuid::nil(), month(2026, 1), rates, Uuid::nil(), Utc::now())
                .is_err()
        );
    }
}
