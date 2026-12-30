use std::collections::HashMap;
use std::sync::Arc;

use chrono::NaiveDate;

use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{check_unique, tax_rule_json, today};
use crate::application::repositories::traits::customer_tax_profile_repository::CustomerTaxProfileRepository;
use crate::application::repositories::traits::tax_rule_repository::TaxRuleRepository;
use crate::enterprise::entities::tax_rule::{TaxRule, TaxRuleData, TaxRuleScope, check_valid_from};
use crate::enterprise::value_objects::cfop::Cfop;
use crate::enterprise::value_objects::destination::Destination;
use crate::enterprise::value_objects::fiscal_operation::FiscalOperation;
use crate::enterprise::value_objects::ncm::Ncm;

pub struct RegisterTaxRuleRequest {
    pub name: String,
    pub operation: String,
    pub profile_id: Uuid,
    pub destination: String,
    pub ncm: Option<String>,
    pub nature: String,
    pub cfop: String,
    pub taxes: serde_json::Value,
    pub additional_info: Option<String>,
    pub valid_from: Option<NaiveDate>,
}

pub struct RegisterTaxRuleResponse {
    pub data: TaxRule,
    pub profile_names: HashMap<Uuid, String>,
}

pub struct RegisterTaxRuleUseCase {
    tax_rule_repository: Arc<dyn TaxRuleRepository>,
    tax_profile_repository: Arc<dyn CustomerTaxProfileRepository>,
}

impl RegisterTaxRuleUseCase {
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
        request: RegisterTaxRuleRequest,
    ) -> Result<RegisterTaxRuleResponse, UseCaseError> {
        actor.require("tax_rule:create")?;
        let valid_from = check_valid_from(request.valid_from, today())?;
        let rule = TaxRule::starting(
            actor.company_id(),
            TaxRuleData {
                name: request.name,
                scope: TaxRuleScope {
                    operation: request.operation.parse::<FiscalOperation>()?,
                    profile_id: request.profile_id,
                    destination: request.destination.parse::<Destination>()?,
                    ncm: request.ncm.as_deref().map(Ncm::new).transpose()?,
                },
                nature: request.nature,
                cfop: Cfop::new(&request.cfop)?,
                taxes: request.taxes,
                additional_info: request.additional_info,
            },
            valid_from,
        )?;
        let profile = self
            .tax_profile_repository
            .find_by_id(actor.company_id(), request.profile_id)
            .await?
            .ok_or(UseCaseError::NotFound("tax_profile"))?;
        check_unique(self.tax_rule_repository.as_ref(), &rule, None).await?;

        let action = ActionPerformed::new(actor, "fiscal.tax_rule.register", "tax_rule", rule.id())
            .after(tax_rule_json(&rule));
        self.tax_rule_repository.register(&rule, &action).await?;

        Ok(RegisterTaxRuleResponse {
            data: rule,
            profile_names: HashMap::from([(profile.id(), profile.name().to_string())]),
        })
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;
    use shared_kernel::DomainError;

    use super::*;
    use crate::application::repositories::fakes::customer_tax_profile_repository::FakeCustomerTaxProfileRepository;
    use crate::application::repositories::fakes::tax_rule_repository::FakeTaxRuleRepository;
    use crate::application::usecases::fixtures::{member, tax_profile, tax_rule, taxes};
    use crate::enterprise::entities::customer_tax_profile::CustomerTaxProfile;

    fn request(profile_id: Uuid, ncm: Option<&str>, name: &str) -> RegisterTaxRuleRequest {
        RegisterTaxRuleRequest {
            name: name.to_string(),
            operation: "sale".to_string(),
            profile_id,
            destination: "in_state".to_string(),
            ncm: ncm.map(str::to_string),
            nature: "Venda de produção do estabelecimento".to_string(),
            cfop: "5101".to_string(),
            taxes: taxes(),
            additional_info: None,
            valid_from: None,
        }
    }

    fn setup(
        company_id: Uuid,
        rules: Vec<TaxRule>,
    ) -> (
        CustomerTaxProfile,
        Arc<FakeTaxRuleRepository>,
        RegisterTaxRuleUseCase,
    ) {
        let profile = tax_profile(company_id, "Cooperativa");
        let repository = Arc::new(FakeTaxRuleRepository::with(rules));
        let usecase = RegisterTaxRuleUseCase::new(
            repository.clone(),
            Arc::new(FakeCustomerTaxProfileRepository::with(vec![
                profile.clone(),
            ])),
        );
        (profile, repository, usecase)
    }

    fn actor(company_id: Uuid) -> Actor {
        member(company_id, &["tax_rule:create"])
    }

    #[tokio::test]
    async fn registers_a_rule_for_a_scope_with_the_accountants_data_as_given() {
        let company_id = Uuid::now_v7();
        let (profile, repository, usecase) = setup(company_id, vec![]);

        let response = usecase
            .handle(
                &actor(company_id),
                request(profile.id(), None, "Venda a cooperativa"),
            )
            .await
            .unwrap();

        assert_eq!(response.data.version().unwrap().cfop().as_str(), "5101");
        assert_eq!(response.data.version().unwrap().taxes(), &taxes());
        assert_eq!(response.profile_names[&profile.id()], "Cooperativa");
        assert_eq!(repository.actions()[0].action, "fiscal.tax_rule.register");
    }

    #[tokio::test]
    async fn a_second_rule_for_the_same_scope_is_a_conflict() {
        let company_id = Uuid::now_v7();
        let (profile, _, _) = setup(company_id, vec![]);
        let existing = tax_rule(company_id, profile.id(), Destination::InState, None, "5101");
        let repository = Arc::new(FakeTaxRuleRepository::with(vec![existing]));
        let usecase = RegisterTaxRuleUseCase::new(
            repository,
            Arc::new(FakeCustomerTaxProfileRepository::with(vec![
                profile.clone(),
            ])),
        );

        assert!(matches!(
            usecase
                .handle(
                    &actor(company_id),
                    request(profile.id(), None, "Outro nome")
                )
                .await,
            Err(UseCaseError::Conflict {
                code: "tax_rule_scope_in_use",
                ..
            })
        ));
        assert!(
            usecase
                .handle(
                    &actor(company_id),
                    request(profile.id(), Some("10059010"), "Venda de milho")
                )
                .await
                .is_ok()
        );
    }

    #[tokio::test]
    async fn refuses_a_name_in_use_and_a_profile_of_another_company() {
        let company_id = Uuid::now_v7();
        let (profile, _, usecase) = setup(company_id, vec![]);
        usecase
            .handle(&actor(company_id), request(profile.id(), None, "Venda"))
            .await
            .unwrap();

        assert!(matches!(
            usecase
                .handle(
                    &actor(company_id),
                    request(profile.id(), Some("10059010"), "Venda")
                )
                .await,
            Err(UseCaseError::Conflict {
                code: "tax_rule_name_in_use",
                ..
            })
        ));
        assert!(matches!(
            usecase
                .handle(&actor(Uuid::now_v7()), request(profile.id(), None, "Venda"))
                .await,
            Err(UseCaseError::NotFound("tax_profile"))
        ));
    }

    #[tokio::test]
    async fn refuses_invalid_codes_and_a_member_without_create() {
        let company_id = Uuid::now_v7();
        let (profile, _, usecase) = setup(company_id, vec![]);

        for (request, field) in [
            (
                RegisterTaxRuleRequest {
                    cfop: "51".to_string(),
                    ..request(profile.id(), None, "A")
                },
                "cfop",
            ),
            (request(profile.id(), Some("1005"), "B"), "ncm"),
            (
                RegisterTaxRuleRequest {
                    destination: "dentro".to_string(),
                    ..request(profile.id(), None, "C")
                },
                "destination",
            ),
            (
                RegisterTaxRuleRequest {
                    taxes: json!({ "icms": { "cst": "60", "origin": "0" } }),
                    ..request(profile.id(), None, "F")
                },
                "taxes.icms.cst",
            ),
            (
                RegisterTaxRuleRequest {
                    operation: "purchase".to_string(),
                    ..request(profile.id(), None, "D")
                },
                "operation",
            ),
        ] {
            match usecase.handle(&actor(company_id), request).await {
                Err(UseCaseError::Domain(DomainError::Invalid { field: got, .. })) => {
                    assert_eq!(got, field)
                }
                other => panic!("expected invalid {field}, got {:?}", other.err()),
            }
        }
        assert!(matches!(
            usecase
                .handle(
                    &member(company_id, &["tax_rule:read"]),
                    request(profile.id(), None, "E")
                )
                .await,
            Err(UseCaseError::Forbidden("tax_rule:create"))
        ));
    }
}
