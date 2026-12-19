use std::sync::Arc;

use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{tax_rule_json, today, version_conflict};
use crate::application::repositories::traits::tax_rule_repository::TaxRuleRepository;
use crate::enterprise::entities::tax_rule::TaxRule;

pub struct RemoveTaxRuleRequest {
    pub id: Uuid,
}

pub struct RemoveTaxRuleResponse {
    pub data: TaxRule,
}

pub struct RemoveTaxRuleUseCase {
    tax_rule_repository: Arc<dyn TaxRuleRepository>,
}

impl RemoveTaxRuleUseCase {
    pub fn new(tax_rule_repository: Arc<dyn TaxRuleRepository>) -> Self {
        Self {
            tax_rule_repository,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RemoveTaxRuleRequest,
    ) -> Result<RemoveTaxRuleResponse, UseCaseError> {
        actor.require("tax_rule:delete")?;

        let mut rule = self
            .tax_rule_repository
            .find_by_id(actor.company_id(), request.id, today())
            .await?
            .ok_or(UseCaseError::NotFound("tax_rule"))?;
        let before = tax_rule_json(&rule);
        rule.remove();

        let action = ActionPerformed::new(actor, "fiscal.tax_rule.remove", "tax_rule", rule.id())
            .before(before)
            .after(tax_rule_json(&rule));
        self.tax_rule_repository
            .save(&rule, None, &action)
            .await
            .map_err(version_conflict)?;

        Ok(RemoveTaxRuleResponse { data: rule })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::repositories::fakes::tax_rule_repository::FakeTaxRuleRepository;
    use crate::application::usecases::fixtures::{member, tax_rule};
    use crate::enterprise::value_objects::destination::Destination;

    #[tokio::test]
    async fn removes_the_rule_so_its_scope_is_free_again() {
        let company_id = Uuid::now_v7();
        let rule = tax_rule(
            company_id,
            Uuid::now_v7(),
            Destination::InState,
            None,
            "5101",
        );
        let repository = Arc::new(FakeTaxRuleRepository::with(vec![rule.clone()]));

        let removed = RemoveTaxRuleUseCase::new(repository.clone())
            .handle(
                &member(company_id, &["tax_rule:delete"]),
                RemoveTaxRuleRequest { id: rule.id() },
            )
            .await
            .unwrap()
            .data;

        assert!(removed.is_removed());
        assert!(repository.stored(rule.id()).unwrap().is_removed());
        assert_eq!(repository.actions()[0].action, "fiscal.tax_rule.remove");
    }

    #[tokio::test]
    async fn requires_tax_rule_delete_and_the_same_company() {
        let company_id = Uuid::now_v7();
        let rule = tax_rule(
            company_id,
            Uuid::now_v7(),
            Destination::InState,
            None,
            "5101",
        );
        let usecase =
            RemoveTaxRuleUseCase::new(Arc::new(FakeTaxRuleRepository::with(vec![rule.clone()])));

        assert!(matches!(
            usecase
                .handle(
                    &member(company_id, &["tax_rule:update"]),
                    RemoveTaxRuleRequest { id: rule.id() }
                )
                .await,
            Err(UseCaseError::Forbidden("tax_rule:delete"))
        ));
        assert!(matches!(
            usecase
                .handle(
                    &member(Uuid::now_v7(), &["tax_rule:delete"]),
                    RemoveTaxRuleRequest { id: rule.id() }
                )
                .await,
            Err(UseCaseError::NotFound("tax_rule"))
        ));
    }
}
