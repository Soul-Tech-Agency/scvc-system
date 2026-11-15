use std::sync::Arc;

use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError, now};

use super::{RubricTermsInput, rubric_json};
use crate::application::repositories::traits::rubric_repository::RubricRepository;
use crate::application::usecases::{PAYROLL_CREATE, conflict, map_conflict, require_write};
use crate::enterprise::entities::rubric::Rubric;

pub struct RegisterRubricRequest {
    pub code: String,
    pub terms: RubricTermsInput,
}

pub struct RegisterRubricResponse {
    pub data: Rubric,
}

pub struct RegisterRubricUseCase {
    rubric_repository: Arc<dyn RubricRepository>,
}

impl RegisterRubricUseCase {
    pub fn new(rubric_repository: Arc<dyn RubricRepository>) -> Self {
        Self { rubric_repository }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RegisterRubricRequest,
    ) -> Result<RegisterRubricResponse, UseCaseError> {
        require_write(actor, PAYROLL_CREATE)?;

        let rubric = Rubric::new(
            actor.company_id(),
            &request.code,
            request.terms.parse()?,
            now(),
        )?;
        let action = ActionPerformed::new(actor, "payroll.rubric.create", "rubric", rubric.id())
            .after(rubric_json(&rubric));
        self.rubric_repository
            .register(&rubric, &action)
            .await
            .map_err(|error| {
                map_conflict(error, "rubrics_code_key", || {
                    conflict(
                        "rubric_code_exists",
                        &format!("Já existe uma rubrica com o código {}.", rubric.code()),
                    )
                })
            })?;
        Ok(RegisterRubricResponse { data: rubric })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::fixtures::{World, conflict_code, folha};

    #[tokio::test]
    async fn registers_a_rubric_and_refuses_a_repeated_code() {
        let world = World::farm();
        let usecase = RegisterRubricUseCase::new(world.store.clone());
        let request = || RegisterRubricRequest {
            code: "151".to_string(),
            terms: RubricTermsInput::overtime(),
        };

        let response = usecase
            .handle(&folha(world.company_id), request())
            .await
            .unwrap();

        assert!(response.data.in_provision_average());
        assert_eq!(world.store.action_names(), ["payroll.rubric.create"]);
        assert_eq!(
            conflict_code(
                usecase
                    .handle(&folha(world.company_id), request())
                    .await
                    .map(|response| response.data)
            ),
            "rubric_code_exists"
        );
    }
}
