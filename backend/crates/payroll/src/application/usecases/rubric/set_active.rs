use std::sync::Arc;

use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, RepositoryError, UseCaseError};
use uuid::Uuid;

use super::rubric_json;
use crate::application::repositories::traits::rubric_repository::RubricRepository;
use crate::application::usecases::{PAYROLL_UPDATE, require_write};
use crate::enterprise::entities::rubric::Rubric;

pub struct SetRubricActiveRequest {
    pub id: Uuid,
    pub version: i64,
    pub active: bool,
}

pub struct SetRubricActiveResponse {
    pub data: Rubric,
}

pub struct SetRubricActiveUseCase {
    rubric_repository: Arc<dyn RubricRepository>,
}

impl SetRubricActiveUseCase {
    pub fn new(rubric_repository: Arc<dyn RubricRepository>) -> Self {
        Self { rubric_repository }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: SetRubricActiveRequest,
    ) -> Result<SetRubricActiveResponse, UseCaseError> {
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
        rubric.set_active(request.active)?;

        let name = if request.active {
            "payroll.rubric.reactivate"
        } else {
            "payroll.rubric.deactivate"
        };
        let action = ActionPerformed::new(actor, name, "rubric", rubric.id())
            .before(before)
            .after(rubric_json(&rubric));
        self.rubric_repository.save(&rubric, &action).await?;
        rubric.mark_saved();
        Ok(SetRubricActiveResponse { data: rubric })
    }
}

#[cfg(test)]
mod tests {
    use chrono::Utc;

    use super::*;
    use crate::application::usecases::fixtures::{World, folha, rule_code};
    use crate::enterprise::entities::rubric::farm_october_2026;

    #[tokio::test]
    async fn deactivates_and_reactivates_a_rubric() {
        let world = World::farm();
        let rubric = farm_october_2026(world.company_id, Utc::now()).remove(0);
        world.store.put_rubric(rubric.clone());
        let usecase = SetRubricActiveUseCase::new(world.store.clone());

        let off = usecase
            .handle(
                &folha(world.company_id),
                SetRubricActiveRequest {
                    id: rubric.id(),
                    version: 1,
                    active: false,
                },
            )
            .await
            .unwrap();
        assert!(!off.data.active());
        assert_eq!(
            rule_code(
                usecase
                    .handle(
                        &folha(world.company_id),
                        SetRubricActiveRequest {
                            id: rubric.id(),
                            version: 2,
                            active: false,
                        },
                    )
                    .await
                    .map(|response| response.data)
            ),
            "rubric_inactive"
        );
        let on = usecase
            .handle(
                &folha(world.company_id),
                SetRubricActiveRequest {
                    id: rubric.id(),
                    version: 2,
                    active: true,
                },
            )
            .await
            .unwrap();
        assert!(on.data.active());
        assert_eq!(
            world.store.action_names(),
            ["payroll.rubric.deactivate", "payroll.rubric.reactivate"]
        );
    }
}
