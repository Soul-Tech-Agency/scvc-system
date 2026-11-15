use std::sync::Arc;

use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, RepositoryError, UseCaseError};
use uuid::Uuid;

use super::{RubricTermsInput, rubric_json};
use crate::application::repositories::traits::rubric_repository::RubricRepository;
use crate::application::usecases::{PAYROLL_UPDATE, require_write};
use crate::enterprise::entities::rubric::Rubric;

pub struct UpdateRubricRequest {
    pub id: Uuid,
    pub version: i64,
    pub terms: RubricTermsInput,
}

pub struct UpdateRubricResponse {
    pub data: Rubric,
}

pub struct UpdateRubricUseCase {
    rubric_repository: Arc<dyn RubricRepository>,
}

impl UpdateRubricUseCase {
    pub fn new(rubric_repository: Arc<dyn RubricRepository>) -> Self {
        Self { rubric_repository }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: UpdateRubricRequest,
    ) -> Result<UpdateRubricResponse, UseCaseError> {
        require_write(actor, PAYROLL_UPDATE)?;

        let mut rubric = self
            .rubric_repository
            .find(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("rubric"))?;
        if rubric.version() != request.version {
            return Err(RepositoryError::Conflict("payroll.rubrics".to_string()).into());
        }
        let before = rubric_json(&rubric);
        rubric.change(request.terms.parse()?)?;

        let action = ActionPerformed::new(actor, "payroll.rubric.update", "rubric", rubric.id())
            .before(before)
            .after(rubric_json(&rubric));
        self.rubric_repository.save(&rubric, &action).await?;
        rubric.mark_saved();
        Ok(UpdateRubricResponse { data: rubric })
    }
}

#[cfg(test)]
mod tests {
    use chrono::Utc;

    use super::*;
    use crate::application::usecases::fixtures::{World, conflict_code, folha};
    use crate::enterprise::entities::rubric::farm_october_2026;

    #[tokio::test]
    async fn the_audit_keeps_the_category_and_provision_flag_before_and_after() {
        let world = World::farm();
        let gratificacao = farm_october_2026(world.company_id, Utc::now())
            .into_iter()
            .find(|rubric| rubric.code() == "512")
            .unwrap();
        world.store.put_rubric(gratificacao.clone());
        let usecase = UpdateRubricUseCase::new(world.store.clone());
        let terms = RubricTermsInput {
            description: "Gratificação de função".to_string(),
            nature: "earning".to_string(),
            in_inss_base: true,
            in_fgts_base: true,
            in_irrf_base: true,
            management_category: "other".to_string(),
            in_provision_average: Some(false),
        };

        let response = usecase
            .handle(
                &folha(world.company_id),
                UpdateRubricRequest {
                    id: gratificacao.id(),
                    version: 1,
                    terms: terms.clone(),
                },
            )
            .await
            .unwrap();

        assert_eq!(response.data.version(), 2);
        let action = &world.store.actions()[0];
        assert_eq!(
            action.before.as_ref().unwrap()["management_category"],
            "bonus"
        );
        assert_eq!(
            action.before.as_ref().unwrap()["in_provision_average"],
            true
        );
        assert_eq!(
            action.after.as_ref().unwrap()["management_category"],
            "other"
        );
        assert_eq!(
            action.after.as_ref().unwrap()["in_provision_average"],
            false
        );
        assert_eq!(
            conflict_code(
                usecase
                    .handle(
                        &folha(world.company_id),
                        UpdateRubricRequest {
                            id: gratificacao.id(),
                            version: 1,
                            terms,
                        },
                    )
                    .await
                    .map(|response| response.data)
            ),
            "payroll.rubrics"
        );
    }
}
