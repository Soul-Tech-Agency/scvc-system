use std::sync::Arc;

use chrono::Utc;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};

use crate::application::repositories::CategoryRepository;
use crate::application::usecases::{accepted, ensure_categories, snapshot};
use crate::enterprise::entities::Category;
use crate::enterprise::value_objects::CategoryKind;

pub(crate) struct RegisterCategoryRequest {
    pub(crate) name: String,
    pub(crate) kind: String,
}

pub(crate) struct RegisterCategoryResponse {
    pub(crate) data: Category,
}

pub(crate) struct RegisterCategoryUseCase {
    category_repository: Arc<dyn CategoryRepository>,
}

impl RegisterCategoryUseCase {
    pub(crate) fn new(category_repository: Arc<dyn CategoryRepository>) -> Self {
        Self {
            category_repository,
        }
    }

    pub(crate) async fn handle(
        &self,
        actor: &Actor,
        request: RegisterCategoryRequest,
    ) -> Result<RegisterCategoryResponse, UseCaseError> {
        actor.require("category:create")?;

        let category = Category::new(
            actor.company_id(),
            &request.name,
            CategoryKind::parse(&request.kind)?,
            None,
            Utc::now(),
        )?;
        ensure_categories(self.category_repository.as_ref(), actor.company_id()).await?;
        let action = ActionPerformed::new(
            actor,
            "finance.category.register",
            "category",
            category.id(),
        )
        .after(snapshot::category(&category));
        accepted(
            self.category_repository
                .register(&category, &action)
                .await?,
        )?;

        Ok(RegisterCategoryResponse { data: category })
    }
}

#[cfg(test)]
mod tests {
    use uuid::Uuid;

    use super::*;
    use crate::application::repositories::fakes::FakeFinance;
    use crate::application::usecases::support::{invalid_field, owner, rule_code};

    #[tokio::test]
    async fn registers_after_the_defaults_and_refuses_their_names() {
        let fake = FakeFinance::new();
        let company_id = Uuid::now_v7();
        let usecase = RegisterCategoryUseCase::new(fake.clone());

        let created = usecase
            .handle(
                &owner(company_id),
                RegisterCategoryRequest {
                    name: "Seguros".into(),
                    kind: "expense".into(),
                },
            )
            .await;
        let taken = usecase
            .handle(
                &owner(company_id),
                RegisterCategoryRequest {
                    name: "Frete".into(),
                    kind: "expense".into(),
                },
            )
            .await;
        let kind = usecase
            .handle(
                &owner(company_id),
                RegisterCategoryRequest {
                    name: "X".into(),
                    kind: "gift".into(),
                },
            )
            .await;

        assert!(created.is_ok());
        assert_eq!(fake.state().categories.len(), 12);
        assert_eq!(rule_code(&taken), Some("name_in_use"));
        assert_eq!(invalid_field(&kind), Some("kind"));
    }
}
