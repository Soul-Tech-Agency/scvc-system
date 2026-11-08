use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{NAME_IN_USE, category_json};
use crate::application::repositories::traits::unit_of_work::{Changes, Stored};
use crate::application::usecases::{Repositories, conflict};
use crate::enterprise::entities::category::Category;

pub struct UpdateCategoryRequest {
    pub id: Uuid,
    pub name: Option<String>,
    pub is_payroll: Option<bool>,
}

pub struct UpdateCategoryResponse {
    pub data: Category,
}

pub struct UpdateCategoryUseCase {
    repositories: Repositories,
}

impl UpdateCategoryUseCase {
    pub fn new(repositories: Repositories) -> Self {
        Self { repositories }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: UpdateCategoryRequest,
    ) -> Result<UpdateCategoryResponse, UseCaseError> {
        actor.require("category:update")?;

        let stored = self
            .repositories
            .categories
            .find(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("category"))?;
        let mut category = stored.clone();
        if let Some(name) = &request.name {
            category.rename(name)?;
        }
        if let Some(is_payroll) = request.is_payroll {
            if is_payroll != stored.is_payroll() {
                actor.require_owner()?;
            }
            category.mark_payroll(is_payroll)?;
        }
        if category == stored {
            return Ok(UpdateCategoryResponse { data: stored });
        }
        if self
            .repositories
            .categories
            .name_taken(actor.company_id(), category.name(), Some(category.id()))
            .await?
        {
            return Err(conflict("category_name_in_use", NAME_IN_USE));
        }

        let action =
            ActionPerformed::new(actor, "finance.category.update", "category", category.id())
                .before(category_json(&stored))
                .after(category_json(&category))
                .personal_fields(["/name"]);
        let mut changes = Changes::audited(action);
        changes.categories.push(Stored::Changed(category.clone()));
        self.repositories.unit_of_work.commit(changes).await?;

        Ok(UpdateCategoryResponse { data: category })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::fixtures::{Kit, assert_typed_text_is_personal};

    #[tokio::test]
    async fn renames_even_a_system_category() {
        let kit = Kit::new();
        let freight = kit.category("Frete");

        let renamed = UpdateCategoryUseCase::new(kit.repositories.clone())
            .handle(
                &kit.member(&["category:update"]),
                UpdateCategoryRequest {
                    id: freight.id(),
                    name: Some("Fretes".to_string()),
                    is_payroll: None,
                },
            )
            .await
            .unwrap()
            .data;

        assert_eq!(renamed.name(), "Fretes");
        assert!(renamed.system_key().is_some());
    }

    #[tokio::test]
    async fn rejects_a_name_in_use() {
        let kit = Kit::new();
        let energy = kit.expense();

        assert!(matches!(
            UpdateCategoryUseCase::new(kit.repositories.clone())
                .handle(
                    &kit.owner(),
                    UpdateCategoryRequest {
                        id: energy.id(),
                        name: Some("Impostos".to_string()),
                        is_payroll: None,
                    }
                )
                .await,
            Err(UseCaseError::Conflict {
                code: "category_name_in_use",
                ..
            })
        ));
    }

    #[tokio::test]
    async fn requires_category_update() {
        let kit = Kit::new();

        assert!(matches!(
            UpdateCategoryUseCase::new(kit.repositories.clone())
                .handle(
                    &kit.member(&["category:read"]),
                    UpdateCategoryRequest {
                        id: Uuid::now_v7(),
                        name: None,
                        is_payroll: None,
                    }
                )
                .await,
            Err(UseCaseError::Forbidden("category:update"))
        ));
    }

    #[tokio::test]
    async fn the_audit_marks_the_name_before_and_after() {
        let kit = Kit::new();
        let energy = kit.expense();

        UpdateCategoryUseCase::new(kit.repositories.clone())
            .handle(
                &kit.owner(),
                UpdateCategoryRequest {
                    id: energy.id(),
                    name: Some("Eletricidade".to_string()),
                    is_payroll: None,
                },
            )
            .await
            .unwrap();

        let action = &kit.store.actions()[0];
        assert_typed_text_is_personal(action, &["Energia", "Eletricidade"]);
        assert!(action.subject_ids.is_empty());
    }
}
