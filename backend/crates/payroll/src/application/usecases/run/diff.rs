use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::traits::run_repository::RunRepository;
use crate::application::usecases::PAYROLL_READ;
use crate::enterprise::services::run_diff::{EmployeeDiff, diff};

pub struct DiffRunVersionsRequest {
    pub run_id: Uuid,
    pub number: i32,
    pub against: Option<i32>,
}

pub struct DiffRunVersionsResponse {
    pub data: Vec<EmployeeDiff>,
    pub number: i32,
    pub against: i32,
}

pub struct DiffRunVersionsUseCase {
    run_repository: Arc<dyn RunRepository>,
}

impl DiffRunVersionsUseCase {
    pub fn new(run_repository: Arc<dyn RunRepository>) -> Self {
        Self { run_repository }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: DiffRunVersionsRequest,
    ) -> Result<DiffRunVersionsResponse, UseCaseError> {
        actor.require(PAYROLL_READ)?;

        let versions = self
            .run_repository
            .versions(actor.company_id(), request.run_id)
            .await?;
        if versions.is_empty() {
            return Err(UseCaseError::NotFound("payroll_run"));
        }
        let against = request.against.unwrap_or(request.number - 1);
        let find = |number: i32| {
            versions
                .iter()
                .find(|version| version.number() == number)
                .ok_or(UseCaseError::NotFound("payroll_run_version"))
        };
        let after = find(request.number)?;
        let before = find(against)?;
        Ok(DiffRunVersionsResponse {
            data: diff(before, after),
            number: request.number,
            against,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::fixtures::october::{record_request, seed};
    use crate::application::usecases::fixtures::{World, folha};
    use crate::application::usecases::run::ReportedTotalsInput;
    use crate::application::usecases::run::correct::{CorrectRunRequest, CorrectRunUseCase};
    use crate::application::usecases::run::record::RecordRunUseCase;
    use crate::enterprise::services::run_diff::ChangeKind;
    use crate::farm_2026_10::{REPORTED_DEDUCTIONS, REPORTED_EARNINGS, REPORTED_NET};

    #[tokio::test]
    async fn compares_a_correction_with_the_previous_version() {
        let mut world = World::farm();
        let october = seed(&mut world);
        let actor = folha(world.company_id);
        let run_id = RecordRunUseCase::new(
            world.store.clone(),
            world.store.clone(),
            world.directories(),
        )
        .handle(&actor, record_request(&october, REPORTED_NET))
        .await
        .unwrap()
        .data
        .run
        .id();
        let mut employees = october.inputs.clone();
        employees[1].lines[0].amount += 100;
        CorrectRunUseCase::new(
            world.store.clone(),
            world.store.clone(),
            world.directories(),
        )
        .handle(
            &actor,
            CorrectRunRequest {
                run_id,
                base_number: 1,
                reason: "Corrigido".to_string(),
                reported: ReportedTotalsInput {
                    earnings: REPORTED_EARNINGS + 100,
                    deductions: REPORTED_DEDUCTIONS,
                    net: REPORTED_NET + 100,
                },
                employees,
            },
        )
        .await
        .unwrap();
        let usecase = DiffRunVersionsUseCase::new(world.store.clone());

        let response = usecase
            .handle(
                &actor,
                DiffRunVersionsRequest {
                    run_id,
                    number: 2,
                    against: None,
                },
            )
            .await
            .unwrap();

        assert_eq!(response.against, 1);
        let changed: Vec<Uuid> = response
            .data
            .iter()
            .filter(|change| change.change == ChangeKind::Changed)
            .map(|change| change.employee_id)
            .collect();
        assert_eq!(changed, [october.inputs[1].employee_id]);
        assert!(matches!(
            usecase
                .handle(
                    &actor,
                    DiffRunVersionsRequest {
                        run_id,
                        number: 3,
                        against: None
                    }
                )
                .await,
            Err(UseCaseError::NotFound("payroll_run_version"))
        ));
    }
}
