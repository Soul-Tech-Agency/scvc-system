use std::collections::HashMap;
use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{profile_names, today};
use crate::application::repositories::traits::customer_tax_profile_repository::CustomerTaxProfileRepository;
use crate::application::repositories::traits::tax_rule_repository::TaxRuleRepository;
use crate::enterprise::entities::tax_rule::TaxRule;

pub struct GetTaxRuleRequest {
    pub id: Uuid,
}

pub struct GetTaxRuleResponse {
    pub data: TaxRule,
    pub profile_names: HashMap<Uuid, String>,
}

pub struct GetTaxRuleUseCase {
    tax_rule_repository: Arc<dyn TaxRuleRepository>,
    tax_profile_repository: Arc<dyn CustomerTaxProfileRepository>,
}

impl GetTaxRuleUseCase {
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
        request: GetTaxRuleRequest,
    ) -> Result<GetTaxRuleResponse, UseCaseError> {
        actor.require("tax_rule:read")?;

        let rule = self
            .tax_rule_repository
            .find_by_id(actor.company_id(), request.id, today())
            .await?
            .ok_or(UseCaseError::NotFound("tax_rule"))?;
        let profile_names = profile_names(
            self.tax_profile_repository.as_ref(),
            actor.company_id(),
            vec![rule.scope().profile_id],
        )
        .await?;

        Ok(GetTaxRuleResponse {
            data: rule,
            profile_names,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::repositories::fakes::customer_tax_profile_repository::FakeCustomerTaxProfileRepository;
    use crate::application::repositories::fakes::tax_rule_repository::FakeTaxRuleRepository;
    use crate::application::usecases::fixtures::{member, tax_profile, tax_rule};
    use crate::enterprise::value_objects::destination::Destination;

    #[tokio::test]
    async fn gives_the_rule_with_its_profiles_name_and_hides_removed_ones() {
        let company_id = Uuid::now_v7();
        let profile = tax_profile(company_id, "Cooperativa");
        let rule = tax_rule(company_id, profile.id(), Destination::InState, None, "5101");
        let mut removed = tax_rule(
            company_id,
            profile.id(),
            Destination::OutOfState,
            None,
            "6101",
        );
        removed.remove();
        let usecase = GetTaxRuleUseCase::new(
            Arc::new(FakeTaxRuleRepository::with(vec![
                rule.clone(),
                removed.clone(),
            ])),
            Arc::new(FakeCustomerTaxProfileRepository::with(vec![
                profile.clone(),
            ])),
        );
        let actor = member(company_id, &["tax_rule:read"]);

        let response = usecase
            .handle(&actor, GetTaxRuleRequest { id: rule.id() })
            .await
            .unwrap();

        assert_eq!(response.data, rule);
        assert_eq!(response.profile_names[&profile.id()], "Cooperativa");
        assert!(matches!(
            usecase
                .handle(&actor, GetTaxRuleRequest { id: removed.id() })
                .await,
            Err(UseCaseError::NotFound("tax_rule"))
        ));
        assert!(matches!(
            usecase
                .handle(
                    &member(Uuid::now_v7(), &["tax_rule:read"]),
                    GetTaxRuleRequest { id: rule.id() }
                )
                .await,
            Err(UseCaseError::NotFound("tax_rule"))
        ));
        assert!(matches!(
            usecase
                .handle(
                    &member(company_id, &["tax_profile:read"]),
                    GetTaxRuleRequest { id: rule.id() }
                )
                .await,
            Err(UseCaseError::Forbidden("tax_rule:read"))
        ));
    }
}
