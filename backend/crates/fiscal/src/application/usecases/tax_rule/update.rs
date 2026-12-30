use std::collections::HashMap;
use std::sync::Arc;

use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{check_unique, profile_names, tax_rule_json, today, version_conflict};
use crate::application::repositories::traits::customer_tax_profile_repository::CustomerTaxProfileRepository;
use crate::application::repositories::traits::tax_rule_repository::{
    TaxRuleRepository, VersionEdit,
};
use crate::enterprise::entities::tax_rule::{TaxRule, TaxRuleScope, VersionData};
use crate::enterprise::value_objects::cfop::Cfop;
use crate::enterprise::value_objects::destination::Destination;
use crate::enterprise::value_objects::fiscal_operation::FiscalOperation;
use crate::enterprise::value_objects::ncm::Ncm;

#[derive(Default)]
pub struct UpdateTaxRuleRequest {
    pub id: Uuid,
    pub name: Option<String>,
    pub operation: Option<String>,
    pub profile_id: Option<Uuid>,
    pub destination: Option<String>,
    pub ncm: Option<Option<String>>,
    pub nature: Option<String>,
    pub cfop: Option<String>,
    pub taxes: Option<serde_json::Value>,
    pub additional_info: Option<Option<String>>,
}

pub struct UpdateTaxRuleResponse {
    pub data: TaxRule,
    pub profile_names: HashMap<Uuid, String>,
}

pub struct UpdateTaxRuleUseCase {
    tax_rule_repository: Arc<dyn TaxRuleRepository>,
    tax_profile_repository: Arc<dyn CustomerTaxProfileRepository>,
}

impl UpdateTaxRuleUseCase {
    pub fn new(
        tax_rule_repository: Arc<dyn TaxRuleRepository>,
        tax_profile_repository: Arc<dyn CustomerTaxProfileRepository>,
    ) -> Self {
        Self {
            tax_rule_repository,
            tax_profile_repository,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: UpdateTaxRuleRequest,
    ) -> Result<UpdateTaxRuleResponse, UseCaseError> {
        actor.require("tax_rule:update")?;

        let mut rule = self
            .tax_rule_repository
            .find_by_id(actor.company_id(), request.id, today())
            .await?
            .ok_or(UseCaseError::NotFound("tax_rule"))?;
        let before = tax_rule_json(&rule);
        let current = rule.scope().clone();
        let scope = TaxRuleScope {
            operation: request
                .operation
                .map(|value| value.parse::<FiscalOperation>())
                .transpose()?
                .unwrap_or(current.operation),
            profile_id: request.profile_id.unwrap_or(current.profile_id),
            destination: request
                .destination
                .map(|value| value.parse::<Destination>())
                .transpose()?
                .unwrap_or(current.destination),
            ncm: match request.ncm {
                Some(ncm) => ncm.as_deref().map(Ncm::new).transpose()?,
                None => current.ncm,
            },
        };
        let name = request.name.unwrap_or_else(|| rule.name().to_string());
        rule.rename(&name, scope)?;
        let read_version = rule.version().cloned();
        let changes_content = request.nature.is_some()
            || request.cfop.is_some()
            || request.taxes.is_some()
            || request.additional_info.is_some();
        if changes_content {
            let version = rule
                .version_mut()
                .ok_or(UseCaseError::NotFound("tax_rule_version"))?;
            let current = version.data();
            version.change(VersionData {
                valid_from: current.valid_from,
                nature: request.nature.unwrap_or(current.nature),
                cfop: request
                    .cfop
                    .map(|value| Cfop::new(&value))
                    .transpose()?
                    .unwrap_or(current.cfop),
                taxes: request.taxes.unwrap_or(current.taxes),
                additional_info: request.additional_info.unwrap_or(current.additional_info),
            })?;
        }
        let names = profile_names(
            self.tax_profile_repository.as_ref(),
            actor.company_id(),
            vec![rule.scope().profile_id],
        )
        .await?;

        let after = tax_rule_json(&rule);
        if before == after {
            return Ok(UpdateTaxRuleResponse {
                data: rule,
                profile_names: names,
            });
        }
        if after["profile_id"] != before["profile_id"] {
            self.tax_profile_repository
                .find_by_id(actor.company_id(), rule.scope().profile_id)
                .await?
                .ok_or(UseCaseError::NotFound("tax_profile"))?;
        }
        check_unique(self.tax_rule_repository.as_ref(), &rule, Some(rule.id())).await?;

        let action = ActionPerformed::new(actor, "fiscal.tax_rule.update", "tax_rule", rule.id())
            .before(before.clone())
            .after(after.clone());
        let changed_version = match (read_version.as_ref(), rule.version()) {
            (Some(before), Some(after)) if after != before => Some(VersionEdit { before, after }),
            _ => None,
        };
        self.tax_rule_repository
            .save(&rule, changed_version, &action)
            .await
            .map_err(version_conflict)?;

        Ok(UpdateTaxRuleResponse {
            data: rule,
            profile_names: names,
        })
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::application::repositories::fakes::customer_tax_profile_repository::FakeCustomerTaxProfileRepository;
    use crate::application::repositories::fakes::tax_rule_repository::FakeTaxRuleRepository;
    use crate::application::usecases::fixtures::{member, tax_profile, tax_rule, taxes};

    fn actor(company_id: Uuid) -> Actor {
        member(company_id, &["tax_rule:update"])
    }

    fn revised() -> serde_json::Value {
        let mut taxes = taxes();
        taxes["icms"] = json!({ "cst": "40", "origin": "0" });
        taxes
    }

    #[tokio::test]
    async fn changes_the_codes_and_taxes_keeping_the_id() {
        let company_id = Uuid::now_v7();
        let profile = tax_profile(company_id, "Produtor");
        let rule = tax_rule(company_id, profile.id(), Destination::InState, None, "5101");
        let repository = Arc::new(FakeTaxRuleRepository::with(vec![rule.clone()]));
        let usecase = UpdateTaxRuleUseCase::new(
            repository.clone(),
            Arc::new(FakeCustomerTaxProfileRepository::with(vec![profile])),
        );

        let updated = usecase
            .handle(
                &actor(company_id),
                UpdateTaxRuleRequest {
                    id: rule.id(),
                    cfop: Some("5102".to_string()),
                    taxes: Some(revised()),
                    additional_info: Some(None),
                    ..UpdateTaxRuleRequest::default()
                },
            )
            .await
            .unwrap()
            .data;

        assert_eq!(updated.id(), rule.id());
        assert_eq!(updated.version().unwrap().cfop().as_str(), "5102");
        assert_eq!(updated.version().unwrap().additional_info(), None);
        let action = &repository.actions()[0];
        assert_eq!(action.before.as_ref().unwrap()["version"]["cfop"], "5101");
        assert_eq!(
            action.after.as_ref().unwrap()["version"]["taxes"],
            revised()
        );
        assert_eq!(
            repository.stored_versions(rule.id())[0].cfop().as_str(),
            "5102"
        );
    }

    #[tokio::test]
    async fn the_content_of_a_version_used_by_a_note_is_not_changed_but_the_name_is() {
        let company_id = Uuid::now_v7();
        let profile = tax_profile(company_id, "Produtor");
        let rule = tax_rule(company_id, profile.id(), Destination::InState, None, "5101");
        let repository = Arc::new(FakeTaxRuleRepository::with(vec![rule.clone()]));
        repository.use_version(rule.version().unwrap().id());
        let usecase = UpdateTaxRuleUseCase::new(
            repository.clone(),
            Arc::new(FakeCustomerTaxProfileRepository::with(vec![profile])),
        );

        let refused = usecase
            .handle(
                &actor(company_id),
                UpdateTaxRuleRequest {
                    id: rule.id(),
                    cfop: Some("5102".to_string()),
                    ..UpdateTaxRuleRequest::default()
                },
            )
            .await;
        let renamed = usecase
            .handle(
                &actor(company_id),
                UpdateTaxRuleRequest {
                    id: rule.id(),
                    name: Some("Venda ao produtor".to_string()),
                    ..UpdateTaxRuleRequest::default()
                },
            )
            .await
            .unwrap()
            .data;

        assert!(matches!(
            refused,
            Err(UseCaseError::Conflict {
                code: "tax_rule_version_in_use",
                ..
            })
        ));
        assert_eq!(renamed.name(), "Venda ao produtor");
        assert_eq!(
            repository.stored_versions(rule.id())[0].cfop().as_str(),
            "5101"
        );
    }

    #[tokio::test]
    async fn moving_onto_the_scope_of_another_rule_is_a_conflict() {
        let company_id = Uuid::now_v7();
        let profile = tax_profile(company_id, "Produtor");
        let general = tax_rule(company_id, profile.id(), Destination::InState, None, "5101");
        let corn = tax_rule(
            company_id,
            profile.id(),
            Destination::InState,
            Some("10059010"),
            "5102",
        );
        let usecase = UpdateTaxRuleUseCase::new(
            Arc::new(FakeTaxRuleRepository::with(vec![general, corn.clone()])),
            Arc::new(FakeCustomerTaxProfileRepository::with(vec![profile])),
        );

        assert!(matches!(
            usecase
                .handle(
                    &actor(company_id),
                    UpdateTaxRuleRequest {
                        id: corn.id(),
                        ncm: Some(None),
                        ..UpdateTaxRuleRequest::default()
                    },
                )
                .await,
            Err(UseCaseError::Conflict {
                code: "tax_rule_scope_in_use",
                ..
            })
        ));
    }

    #[tokio::test]
    async fn nothing_changed_writes_nothing_and_a_removed_profile_is_not_found() {
        let company_id = Uuid::now_v7();
        let profile = tax_profile(company_id, "Produtor");
        let rule = tax_rule(company_id, profile.id(), Destination::InState, None, "5101");
        let repository = Arc::new(FakeTaxRuleRepository::with(vec![rule.clone()]));
        let usecase = UpdateTaxRuleUseCase::new(
            repository.clone(),
            Arc::new(FakeCustomerTaxProfileRepository::with(vec![profile])),
        );

        usecase
            .handle(
                &actor(company_id),
                UpdateTaxRuleRequest {
                    id: rule.id(),
                    cfop: Some("5101".to_string()),
                    ..UpdateTaxRuleRequest::default()
                },
            )
            .await
            .unwrap();
        assert!(repository.actions().is_empty());
        assert!(matches!(
            usecase
                .handle(
                    &actor(company_id),
                    UpdateTaxRuleRequest {
                        id: rule.id(),
                        profile_id: Some(Uuid::now_v7()),
                        ..UpdateTaxRuleRequest::default()
                    },
                )
                .await,
            Err(UseCaseError::NotFound("tax_profile"))
        ));
        assert!(matches!(
            usecase
                .handle(
                    &member(company_id, &["tax_rule:read"]),
                    UpdateTaxRuleRequest {
                        id: rule.id(),
                        ..UpdateTaxRuleRequest::default()
                    },
                )
                .await,
            Err(UseCaseError::Forbidden("tax_rule:update"))
        ));
    }
}
