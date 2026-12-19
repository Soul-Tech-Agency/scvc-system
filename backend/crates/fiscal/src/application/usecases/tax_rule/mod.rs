pub mod get;
pub mod list;
pub mod register;
pub mod remove;
pub mod update;
pub mod versions;

use std::collections::HashMap;

use chrono::{NaiveDate, Utc};
use serde_json::{Value, json};
use shared_kernel::{RepositoryError, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::traits::customer_tax_profile_repository::CustomerTaxProfileRepository;
use crate::application::repositories::traits::tax_rule_repository::TaxRuleRepository;
use crate::application::repositories::traits::tax_rule_repository::{
    LAST_VERSION_CONFLICT, RULE_GONE, VERSION_DATE_CONFLICT, VERSION_GONE, VERSION_IN_USE_CONFLICT,
};
use crate::application::usecases::{conflict, rule, unique};
use crate::enterprise::entities::certificate::brasilia_date;
use crate::enterprise::entities::tax_rule::{
    LAST_VERSION, TaxRule, TaxRuleVersion, VERSION_IN_USE,
};

const NAME_IN_USE: &str = "Já existe uma regra fiscal com este nome nesta companhia.";
const VERSION_DATE_IN_USE: &str = "Esta regra já tem uma vigência com esta data.";
const SCOPE_IN_USE: &str =
    "Já existe uma regra fiscal para esta operação, perfil, destino e NCM. Altere a que existe.";

fn tax_rule_json(rule: &TaxRule) -> Value {
    json!({
        "id": rule.id(),
        "company_id": rule.company_id(),
        "name": rule.name(),
        "operation": rule.scope().operation.as_str(),
        "profile_id": rule.scope().profile_id,
        "destination": rule.scope().destination.as_str(),
        "ncm": rule.scope().ncm.as_ref().map(|ncm| ncm.as_str()),
        "version": rule.version().map(version_json),
        "created_at": rule.created_at(),
        "deleted_at": rule.deleted_at(),
    })
}

fn version_json(version: &TaxRuleVersion) -> Value {
    json!({
        "id": version.id(),
        "rule_id": version.rule_id(),
        "valid_from": version.valid_from(),
        "nature": version.nature(),
        "cfop": version.cfop().as_str(),
        "taxes": version.taxes(),
        "additional_info": version.additional_info(),
        "created_at": version.created_at(),
        "deleted_at": version.deleted_at(),
    })
}

pub fn today() -> NaiveDate {
    brasilia_date(Utc::now())
}

pub fn version_conflict(error: RepositoryError) -> UseCaseError {
    match error {
        RepositoryError::Conflict(name) if name == VERSION_IN_USE_CONFLICT => {
            conflict("tax_rule_version_in_use", VERSION_IN_USE)
        }
        RepositoryError::Conflict(name) if name == LAST_VERSION_CONFLICT => {
            rule("tax_rule_last_version", LAST_VERSION)
        }
        RepositoryError::Conflict(name) if name == VERSION_DATE_CONFLICT => {
            conflict("tax_rule_version_date_in_use", VERSION_DATE_IN_USE)
        }
        RepositoryError::Conflict(name) if name == RULE_GONE => UseCaseError::NotFound("tax_rule"),
        RepositoryError::Conflict(name) if name == VERSION_GONE => {
            UseCaseError::NotFound("tax_rule_version")
        }
        other => other.into(),
    }
}

async fn check_unique(
    repository: &dyn TaxRuleRepository,
    rule: &TaxRule,
    except: Option<Uuid>,
) -> Result<(), UseCaseError> {
    if repository
        .name_taken(rule.company_id(), rule.name(), except)
        .await?
    {
        return Err(conflict("tax_rule_name_in_use", NAME_IN_USE));
    }
    if repository
        .scope_taken(rule.company_id(), rule.scope(), except)
        .await?
    {
        return Err(conflict("tax_rule_scope_in_use", SCOPE_IN_USE));
    }
    Ok(())
}

pub async fn profile_names(
    profiles: &dyn CustomerTaxProfileRepository,
    company_id: Uuid,
    ids: Vec<Uuid>,
) -> Result<HashMap<Uuid, String>, UseCaseError> {
    let ids = unique(ids);
    if ids.is_empty() {
        return Ok(HashMap::new());
    }
    Ok(profiles
        .find_many(company_id, &ids)
        .await?
        .into_iter()
        .map(|profile| (profile.id(), profile.name().to_string()))
        .collect())
}
