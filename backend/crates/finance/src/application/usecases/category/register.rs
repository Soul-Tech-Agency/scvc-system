use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};

use super::{NAME_IN_USE, category_json};
use crate::application::repositories::traits::unit_of_work::{Changes, Stored};
use crate::application::usecases::{Repositories, conflict, ensure_categories};
use crate::enterprise::entities::category::Category;
use crate::enterprise::value_objects::category_kind::CategoryKind;

pub struct RegisterCategoryRequest {
    pub name: String,
    pub kind: String,
}

pub struct RegisterCategoryResponse {
    pub data: Category,
}

pub struct RegisterCategoryUseCase {
    repositories: Repositories,
}

impl RegisterCategoryUseCase {
    pub fn new(repositories: Repositories) -> Self {
        Self { repositories }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RegisterCategoryRequest,
    ) -> Result<RegisterCategoryResponse, UseCaseError> {
        actor.require("category:create")?;

        let category = Category::new(
            actor.company_id(),
            &request.name,
            request.kind.parse::<CategoryKind>()?,
        )?;
        ensure_categories(&self.repositories, actor).await?;
        if self
            .repositories
            .categories
            .name_taken(actor.company_id(), category.name(), None)
            .await?
        {
            return Err(conflict("category_name_in_use", NAME_IN_USE));
        }

        let action = ActionPerformed::new(
            actor,
            "finance.category.register",
            "category",
            category.id(),
        )
        .after(category_json(&category))
        .personal_fields(["/name"]);
        let mut changes = Changes::audited(action);
        changes.categories.push(Stored::New(category.clone()));
        self.repositories.unit_of_work.commit(changes).await?;

        Ok(RegisterCategoryResponse { data: category })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::fixtures::{Kit, personal_values};

    fn request(name: &str, kind: &str) -> RegisterCategoryRequest {
        RegisterCategoryRequest {
            name: name.to_string(),
            kind: kind.to_string(),
        }
    }

    #[tokio::test]
    async fn registers_a_category_after_the_defaults() {
        let kit = Kit::new();

        let category = RegisterCategoryUseCase::new(kit.repositories.clone())
            .handle(
                &kit.member(&["category:create"]),
                request("Fretes de insumo", "expense"),
            )
            .await
            .unwrap()
            .data;

        assert_eq!(category.kind(), CategoryKind::Expense);
        assert_eq!(kit.store.state().categories.len(), 13);
        assert_eq!(
            kit.store.action_names(),
            [
                "finance.category.register_defaults",
                "finance.category.register"
            ]
        );
    }

    #[tokio::test]
    async fn rejects_the_name_of_a_default_category() {
        let kit = Kit::new();

        assert!(matches!(
            RegisterCategoryUseCase::new(kit.repositories.clone())
                .handle(&kit.owner(), request("Energia", "expense"))
                .await,
            Err(UseCaseError::Conflict {
                code: "category_name_in_use",
                ..
            })
        ));
    }

    #[tokio::test]
    async fn requires_category_create() {
        let kit = Kit::new();

        assert!(matches!(
            RegisterCategoryUseCase::new(kit.repositories.clone())
                .handle(&kit.member(&["category:read"]), request("X", "income"))
                .await,
            Err(UseCaseError::Forbidden("category:create"))
        ));
    }

    #[tokio::test]
    async fn the_audit_marks_the_typed_name_as_personal_and_not_the_default_names() {
        let kit = Kit::new();

        RegisterCategoryUseCase::new(kit.repositories.clone())
            .handle(&kit.owner(), request("Fretes de insumo", "expense"))
            .await
            .unwrap();

        let actions = kit.store.actions();
        assert!(actions[0].personal_fields.is_empty());
        assert_eq!(actions[1].personal_fields, ["/name"]);
        assert_eq!(personal_values(&actions[1]), ["Fretes de insumo"]);
        assert!(actions.iter().all(|action| action.subject_ids.is_empty()));
    }
}
