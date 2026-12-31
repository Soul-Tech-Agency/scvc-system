use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{category_json, hides_payroll};
use crate::application::repositories::traits::unit_of_work::{Changes, Stored};
use crate::application::usecases::{Repositories, rule};
use crate::enterprise::entities::category::Category;

pub struct RemoveCategoryRequest {
    pub id: Uuid,
}

pub struct RemoveCategoryResponse {
    pub data: Category,
}

pub struct RemoveCategoryUseCase {
    repositories: Repositories,
}

impl RemoveCategoryUseCase {
    pub fn new(repositories: Repositories) -> Self {
        Self { repositories }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RemoveCategoryRequest,
    ) -> Result<RemoveCategoryResponse, UseCaseError> {
        actor.require("category:delete")?;

        let stored = self
            .repositories
            .categories
            .find(actor.company_id(), request.id)
            .await?
            .filter(|category| !category.is_payroll() || !hides_payroll(actor))
            .ok_or(UseCaseError::NotFound("category"))?;
        let mut category = stored.clone();
        category.remove()?;
        if self
            .repositories
            .categories
            .in_use(actor.company_id(), category.id())
            .await?
        {
            return Err(rule(
                "category_in_use",
                "A categoria está em uso em contas ou lançamentos e não pode ser removida.",
            ));
        }

        let action =
            ActionPerformed::new(actor, "finance.category.remove", "category", category.id())
                .before(category_json(&stored))
                .after(category_json(&category))
                .personal_fields(["/name"]);
        let mut changes = Changes::audited(action);
        changes.categories.push(Stored::Changed(category.clone()));
        self.repositories.unit_of_work.commit(changes).await?;

        Ok(RemoveCategoryResponse { data: category })
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::DomainError;

    use super::*;
    use crate::application::usecases::fixtures::{Kit, assert_typed_text_is_personal};
    use crate::enterprise::value_objects::cash_direction::CashDirection;

    #[tokio::test]
    async fn removes_a_category_nobody_uses() {
        let kit = Kit::new();
        let energy = kit.expense();

        let removed = RemoveCategoryUseCase::new(kit.repositories.clone())
            .handle(
                &kit.member(&["category:delete"]),
                RemoveCategoryRequest { id: energy.id() },
            )
            .await
            .unwrap()
            .data;

        assert!(removed.is_removed());
    }

    #[tokio::test]
    async fn keeps_a_system_category_and_one_in_use() {
        let kit = Kit::new();
        let freight = kit.category("Frete");
        let account = kit.account("Caixa", 0);
        kit.manual_transaction(&account, CashDirection::Out, 100, "2026-03-10");
        let usecase = RemoveCategoryUseCase::new(kit.repositories.clone());

        assert!(matches!(
            usecase
                .handle(&kit.owner(), RemoveCategoryRequest { id: freight.id() })
                .await,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "system_category",
                ..
            }))
        ));
        assert!(matches!(
            usecase
                .handle(
                    &kit.owner(),
                    RemoveCategoryRequest {
                        id: kit.expense().id()
                    }
                )
                .await,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "category_in_use",
                ..
            }))
        ));
    }

    #[tokio::test]
    async fn requires_category_delete() {
        let kit = Kit::new();

        assert!(matches!(
            RemoveCategoryUseCase::new(kit.repositories.clone())
                .handle(
                    &kit.member(&["category:update"]),
                    RemoveCategoryRequest { id: Uuid::now_v7() }
                )
                .await,
            Err(UseCaseError::Forbidden("category:delete"))
        ));
    }

    #[tokio::test]
    async fn the_audit_marks_the_name_before_and_after() {
        let kit = Kit::new();
        let energy = kit.expense();

        RemoveCategoryUseCase::new(kit.repositories.clone())
            .handle(&kit.owner(), RemoveCategoryRequest { id: energy.id() })
            .await
            .unwrap();

        let action = &kit.store.actions()[0];
        assert!(action.before.is_some() && action.after.is_some());
        assert_typed_text_is_personal(action, &["Energia"]);
        assert!(action.subject_ids.is_empty());
    }
}
