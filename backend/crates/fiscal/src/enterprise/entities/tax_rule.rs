use chrono::{DateTime, Utc};
use shared_kernel::DomainError;
use uuid::Uuid;

use crate::enterprise::value_objects::cfop::Cfop;
use crate::enterprise::value_objects::destination::Destination;
use crate::enterprise::value_objects::fiscal_operation::FiscalOperation;
use crate::enterprise::value_objects::ncm::Ncm;
use crate::enterprise::value_objects::text::{ADDITIONAL_INFO, NAME, NATURE};

const MAX_TAXES_BYTES: usize = 16 * 1024;

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct TaxRuleScope {
    pub operation: FiscalOperation,
    pub profile_id: Uuid,
    pub destination: Destination,
    pub ncm: Option<Ncm>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TaxRuleData {
    pub name: String,
    pub scope: TaxRuleScope,
    pub nature: String,
    pub cfop: Cfop,
    pub taxes: serde_json::Value,
    pub additional_info: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TaxRule {
    id: Uuid,
    company_id: Uuid,
    name: String,
    scope: TaxRuleScope,
    nature: String,
    cfop: Cfop,
    taxes: serde_json::Value,
    additional_info: Option<String>,
    created_at: DateTime<Utc>,
    deleted_at: Option<DateTime<Utc>>,
}

pub struct TaxRuleRecord {
    pub id: Uuid,
    pub company_id: Uuid,
    pub data: TaxRuleData,
    pub created_at: DateTime<Utc>,
    pub deleted_at: Option<DateTime<Utc>>,
}

fn check(data: TaxRuleData) -> Result<TaxRuleData, DomainError> {
    let name = NAME.required(&data.name)?;
    let nature = NATURE.required(&data.nature)?;
    let additional_info = ADDITIONAL_INFO.optional(data.additional_info.as_deref())?;
    if !data.taxes.is_object() || data.taxes.to_string().len() > MAX_TAXES_BYTES {
        return Err(DomainError::Invalid {
            field: "taxes",
            message: "Informe os impostos da regra como um objeto JSON de até 16 KB.".to_string(),
        });
    }
    Ok(TaxRuleData {
        name,
        nature,
        additional_info,
        ..data
    })
}

pub fn missing_rule(
    operation: FiscalOperation,
    profile_name: &str,
    destination: Destination,
) -> DomainError {
    DomainError::Rule {
        code: "tax_rule_missing",
        message: format!(
            "Não há regra fiscal para {} a {} {}. Cadastre-a com o seu contador.",
            operation.label(),
            profile_name,
            destination.label()
        ),
    }
}

impl TaxRule {
    pub fn new(company_id: Uuid, data: TaxRuleData) -> Result<Self, DomainError> {
        let data = check(data)?;
        Ok(Self {
            id: Uuid::now_v7(),
            company_id,
            name: data.name,
            scope: data.scope,
            nature: data.nature,
            cfop: data.cfop,
            taxes: data.taxes,
            additional_info: data.additional_info,
            created_at: Utc::now(),
            deleted_at: None,
        })
    }

    pub fn restore(record: TaxRuleRecord) -> Result<Self, DomainError> {
        let data = check(record.data)?;
        Ok(Self {
            id: record.id,
            company_id: record.company_id,
            name: data.name,
            scope: data.scope,
            nature: data.nature,
            cfop: data.cfop,
            taxes: data.taxes,
            additional_info: data.additional_info,
            created_at: record.created_at,
            deleted_at: record.deleted_at,
        })
    }

    pub fn choose<'a>(rules: &'a [TaxRule], ncm: &Ncm) -> Option<&'a TaxRule> {
        let usable = || rules.iter().filter(|rule| !rule.is_removed());
        usable()
            .find(|rule| rule.scope.ncm.as_ref() == Some(ncm))
            .or_else(|| usable().find(|rule| rule.scope.ncm.is_none()))
    }

    pub fn id(&self) -> Uuid {
        self.id
    }

    pub fn company_id(&self) -> Uuid {
        self.company_id
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn scope(&self) -> &TaxRuleScope {
        &self.scope
    }

    pub fn nature(&self) -> &str {
        &self.nature
    }

    pub fn cfop(&self) -> &Cfop {
        &self.cfop
    }

    pub fn taxes(&self) -> &serde_json::Value {
        &self.taxes
    }

    pub fn additional_info(&self) -> Option<&str> {
        self.additional_info.as_deref()
    }

    pub fn created_at(&self) -> DateTime<Utc> {
        self.created_at
    }

    pub fn deleted_at(&self) -> Option<DateTime<Utc>> {
        self.deleted_at
    }

    pub fn is_removed(&self) -> bool {
        self.deleted_at.is_some()
    }

    pub fn data(&self) -> TaxRuleData {
        TaxRuleData {
            name: self.name.clone(),
            scope: self.scope.clone(),
            nature: self.nature.clone(),
            cfop: self.cfop.clone(),
            taxes: self.taxes.clone(),
            additional_info: self.additional_info.clone(),
        }
    }

    pub fn change(&mut self, data: TaxRuleData) -> Result<(), DomainError> {
        let data = check(data)?;
        self.name = data.name;
        self.scope = data.scope;
        self.nature = data.nature;
        self.cfop = data.cfop;
        self.taxes = data.taxes;
        self.additional_info = data.additional_info;
        Ok(())
    }

    pub fn remove(&mut self) {
        if self.deleted_at.is_none() {
            self.deleted_at = Some(Utc::now());
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn data(profile_id: Uuid, ncm: Option<&str>, cfop: &str) -> TaxRuleData {
        TaxRuleData {
            name: format!("Venda {cfop} {ncm:?}"),
            scope: TaxRuleScope {
                operation: FiscalOperation::Sale,
                profile_id,
                destination: Destination::InState,
                ncm: ncm.map(|ncm| Ncm::new(ncm).unwrap()),
            },
            nature: "Venda de produção".to_string(),
            cfop: Cfop::new(cfop).unwrap(),
            taxes: json!({}),
            additional_info: None,
        }
    }

    fn rule(profile_id: Uuid, ncm: Option<&str>, cfop: &str) -> TaxRule {
        TaxRule::new(Uuid::now_v7(), data(profile_id, ncm, cfop)).unwrap()
    }

    #[test]
    fn the_rule_with_the_products_ncm_wins_over_the_one_for_every_product() {
        let profile_id = Uuid::now_v7();
        let rules = [
            rule(profile_id, None, "5101"),
            rule(profile_id, Some("10059010"), "5102"),
        ];

        let chosen = TaxRule::choose(&rules, &Ncm::new("10059010").unwrap()).unwrap();

        assert_eq!(chosen.cfop().as_str(), "5102");
    }

    #[test]
    fn without_one_for_the_ncm_the_rule_for_every_product_is_used() {
        let profile_id = Uuid::now_v7();
        let rules = [
            rule(profile_id, Some("12019000"), "5102"),
            rule(profile_id, None, "5101"),
        ];

        let chosen = TaxRule::choose(&rules, &Ncm::new("10059010").unwrap()).unwrap();

        assert_eq!(chosen.cfop().as_str(), "5101");
    }

    #[test]
    fn with_neither_nothing_is_chosen_and_removed_rules_never_are() {
        let profile_id = Uuid::now_v7();
        let mut removed = rule(profile_id, None, "5101");
        removed.remove();

        assert!(TaxRule::choose(&[removed], &Ncm::new("10059010").unwrap()).is_none());
        assert!(TaxRule::choose(&[], &Ncm::new("10059010").unwrap()).is_none());
    }

    #[test]
    fn the_missing_rule_message_names_the_operation_the_profile_and_the_destination() {
        match missing_rule(
            FiscalOperation::Sale,
            "Produtor rural",
            Destination::InState,
        ) {
            DomainError::Rule { code, message } => {
                assert_eq!(code, "tax_rule_missing");
                assert_eq!(
                    message,
                    "Não há regra fiscal para venda a Produtor rural dentro do estado. Cadastre-a com o seu contador."
                );
            }
            other => panic!("expected a rule, got {other:?}"),
        }
    }

    #[test]
    fn the_taxes_are_kept_as_given_but_must_be_an_object() {
        let profile_id = Uuid::now_v7();
        let kept = TaxRule::new(
            Uuid::now_v7(),
            TaxRuleData {
                taxes: json!({ "any": ["shape", 1] }),
                ..data(profile_id, None, "5101")
            },
        )
        .unwrap();

        assert_eq!(kept.taxes(), &json!({ "any": ["shape", 1] }));
        assert!(matches!(
            TaxRule::new(
                Uuid::now_v7(),
                TaxRuleData {
                    taxes: json!([1, 2]),
                    ..data(profile_id, None, "5101")
                }
            ),
            Err(DomainError::Invalid { field: "taxes", .. })
        ));
    }

    #[test]
    fn the_nature_is_limited_to_the_sixty_characters_of_the_nfe() {
        let profile_id = Uuid::now_v7();

        assert!(matches!(
            TaxRule::new(
                Uuid::now_v7(),
                TaxRuleData {
                    nature: "a".repeat(61),
                    ..data(profile_id, None, "5101")
                }
            ),
            Err(DomainError::Invalid {
                field: "nature",
                ..
            })
        ));
    }
}
