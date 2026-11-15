pub mod list;
pub mod register;
pub mod set_active;
pub mod update;

use serde_json::{Value, json};
use shared_kernel::DomainError;

use crate::enterprise::entities::rubric::{Rubric, RubricTerms};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RubricTermsInput {
    pub description: String,
    pub nature: String,
    pub in_inss_base: bool,
    pub in_fgts_base: bool,
    pub in_irrf_base: bool,
    pub management_category: String,
    pub in_provision_average: Option<bool>,
}

impl RubricTermsInput {
    pub fn parse(&self) -> Result<RubricTerms, DomainError> {
        Ok(RubricTerms {
            description: self.description.clone(),
            nature: self.nature.parse()?,
            in_inss_base: self.in_inss_base,
            in_fgts_base: self.in_fgts_base,
            in_irrf_base: self.in_irrf_base,
            category: self.management_category.parse()?,
            in_provision_average: self.in_provision_average,
        })
    }

    #[cfg(test)]
    pub fn overtime() -> Self {
        Self {
            description: "Horas extras 100%".to_string(),
            nature: "earning".to_string(),
            in_inss_base: true,
            in_fgts_base: true,
            in_irrf_base: true,
            management_category: "overtime".to_string(),
            in_provision_average: None,
        }
    }
}

pub fn rubric_json(rubric: &Rubric) -> Value {
    json!({
        "id": rubric.id(),
        "code": rubric.code(),
        "description": rubric.description(),
        "nature": rubric.nature().as_str(),
        "in_inss_base": rubric.in_inss_base(),
        "in_fgts_base": rubric.in_fgts_base(),
        "in_irrf_base": rubric.in_irrf_base(),
        "management_category": rubric.category().as_str(),
        "in_provision_average": rubric.in_provision_average(),
        "active": rubric.active(),
    })
}
