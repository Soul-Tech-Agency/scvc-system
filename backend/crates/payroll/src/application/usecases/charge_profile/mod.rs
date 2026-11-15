pub mod confirm;
pub mod create;
pub mod list;
pub mod supersede;

use serde_json::{Value, json};
use shared_kernel::DomainError;

use crate::enterprise::entities::charge_profile::{ChargeProfile, ChargeRates, ThirdPartyRate};
use crate::enterprise::value_objects::rate::{FapFactor, Rate};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChargeRatesInput {
    pub employer_type: String,
    pub tax_regime: String,
    pub fpas: String,
    pub employer_inss_rate: i32,
    pub rat_rate: i32,
    pub fap_factor: i32,
    pub fgts_rate: i32,
    pub fgts_rounding: String,
    pub inss_substitution: Option<String>,
    pub third_parties: Vec<(String, i32)>,
    pub notes: Option<String>,
}

impl ChargeRatesInput {
    pub fn parse(&self) -> Result<ChargeRates, DomainError> {
        let mut third_parties = Vec::with_capacity(self.third_parties.len());
        for (entity, rate) in &self.third_parties {
            third_parties.push(ThirdPartyRate {
                entity: entity.parse()?,
                rate: Rate::new("third_parties", *rate)?,
            });
        }
        Ok(ChargeRates {
            employer_type: self.employer_type.parse()?,
            tax_regime: self.tax_regime.parse()?,
            fpas: self.fpas.trim().to_string(),
            employer_inss_rate: Rate::new("employer_inss_rate", self.employer_inss_rate)?,
            rat_rate: Rate::new("rat_rate", self.rat_rate)?,
            fap_factor: FapFactor::new(self.fap_factor)?,
            fgts_rate: Rate::new("fgts_rate", self.fgts_rate)?,
            fgts_rounding: self.fgts_rounding.parse()?,
            inss_substitution: self
                .inss_substitution
                .as_deref()
                .map(str::parse)
                .transpose()?,
            third_parties,
            notes: self.notes.clone(),
        })
    }

    #[cfg(test)]
    pub fn farm() -> Self {
        Self {
            employer_type: "rural_individual".to_string(),
            tax_regime: "rural_individual".to_string(),
            fpas: "604".to_string(),
            employer_inss_rate: 0,
            rat_rate: 0,
            fap_factor: 10_000,
            fgts_rate: 800,
            fgts_rounding: "truncate".to_string(),
            inss_substitution: Some("funrural".to_string()),
            third_parties: vec![
                ("salario_educacao".to_string(), 250),
                ("incra".to_string(), 20),
            ],
            notes: None,
        }
    }
}

pub fn profile_json(profile: &ChargeProfile) -> Value {
    let rates = profile.rates();
    json!({
        "id": profile.id(),
        "valid_from": profile.valid_from().first_day(),
        "employer_type": rates.employer_type.as_str(),
        "tax_regime": rates.tax_regime.as_str(),
        "fpas": rates.fpas,
        "employer_inss_rate": rates.employer_inss_rate.value(),
        "rat_rate": rates.rat_rate.value(),
        "fap_factor": rates.fap_factor.value(),
        "fgts_rate": rates.fgts_rate.value(),
        "fgts_rounding": rates.fgts_rounding.as_str(),
        "inss_substitution": rates.inss_substitution.map(|value| value.as_str()),
        "third_parties": rates
            .third_parties
            .iter()
            .map(|third| json!({ "entity": third.entity.as_str(), "rate": third.rate.value() }))
            .collect::<Vec<_>>(),
        "notes": rates.notes,
        "pending_confirmation": profile.pending_confirmation(),
        "superseded": profile.superseded().is_some(),
    })
}

pub const PERSONAL_FIELDS: [&str; 1] = ["/notes"];
