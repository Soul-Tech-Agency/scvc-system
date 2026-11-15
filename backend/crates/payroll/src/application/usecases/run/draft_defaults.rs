use std::sync::Arc;

use chrono::NaiveDate;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use crate::application::ports::employee_directory::EmployeeDirectory;
use crate::application::repositories::traits::run_repository::RunRepository;
use crate::application::usecases::{PAYROLL_CREATE, require_write};
use crate::enterprise::value_objects::competence::Competence;
use crate::enterprise::value_objects::kinds::RunType;

pub struct GetDraftDefaultsRequest {
    pub competence: NaiveDate,
    pub run_type: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DraftEmployee {
    pub employee_id: Uuid,
    pub partner_id: Uuid,
    pub job_title: String,
    pub base_salary: Option<i64>,
    pub monthly_hours: Option<i32>,
}

pub struct GetDraftDefaultsResponse {
    pub data: Vec<DraftEmployee>,
}

pub struct GetDraftDefaultsUseCase {
    run_repository: Arc<dyn RunRepository>,
    employee_directory: Arc<dyn EmployeeDirectory>,
}

impl GetDraftDefaultsUseCase {
    pub fn new(
        run_repository: Arc<dyn RunRepository>,
        employee_directory: Arc<dyn EmployeeDirectory>,
    ) -> Self {
        Self {
            run_repository,
            employee_directory,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: GetDraftDefaultsRequest,
    ) -> Result<GetDraftDefaultsResponse, UseCaseError> {
        require_write(actor, PAYROLL_CREATE)?;

        let competence = Competence::new("competence", request.competence)?;
        let _run_type: RunType = request.run_type.parse()?;
        let first = competence.first_day();
        let last = competence.last_day().unwrap_or(first);
        let employees: Vec<_> = self
            .employee_directory
            .all(actor.company_id())
            .await?
            .into_iter()
            .filter(|employee| employee.registered && employee.active_on(first, last))
            .collect();
        let ids: Vec<Uuid> = employees.iter().map(|employee| employee.id).collect();
        let last_lines = self
            .run_repository
            .last_monthly_lines(actor.company_id(), &ids)
            .await?;
        let data = employees
            .into_iter()
            .map(|employee| {
                let line = last_lines.get(&employee.id);
                DraftEmployee {
                    employee_id: employee.id,
                    partner_id: employee.partner_id,
                    job_title: line
                        .map(|line| line.job_title.clone())
                        .unwrap_or(employee.job_title),
                    base_salary: line.map(|line| line.base_salary),
                    monthly_hours: line.map(|line| line.monthly_hours),
                }
            })
            .collect();
        Ok(GetDraftDefaultsResponse { data })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::fixtures::october::{record_request, seed};
    use crate::application::usecases::fixtures::{World, folha, forbidden, member};
    use crate::application::usecases::run::record::RecordRunUseCase;
    use crate::farm_2026_10::REPORTED_NET;

    #[tokio::test]
    async fn prefills_active_employees_with_their_last_monthly_line() {
        let mut world = World::farm();
        let october = seed(&mut world);
        RecordRunUseCase::new(
            world.store.clone(),
            world.store.clone(),
            world.directories(),
        )
        .handle(
            &folha(world.company_id),
            record_request(&october, REPORTED_NET),
        )
        .await
        .unwrap();
        let newcomer = Uuid::now_v7();
        world.directories =
            world
                .directories
                .clone()
                .employee(world.company_id, newcomer, Uuid::now_v7());
        let usecase = GetDraftDefaultsUseCase::new(world.store.clone(), world.directories());

        let response = usecase
            .handle(
                &folha(world.company_id),
                GetDraftDefaultsRequest {
                    competence: "2026-11-01".parse().unwrap(),
                    run_type: "monthly".to_string(),
                },
            )
            .await
            .unwrap();

        assert_eq!(response.data.len(), 6);
        let first = response
            .data
            .iter()
            .find(|employee| employee.employee_id == october.inputs[0].employee_id)
            .unwrap();
        assert_eq!(first.job_title, "Operador de máquinas");
        assert_eq!(first.base_salary, Some(290_000));
        assert_eq!(first.monthly_hours, Some(22_000));
        let new = response
            .data
            .iter()
            .find(|employee| employee.employee_id == newcomer)
            .unwrap();
        assert_eq!(
            (new.base_salary, new.job_title.as_str()),
            (None, "Tratorista")
        );
        assert_eq!(
            forbidden(
                usecase
                    .handle(
                        &member(world.company_id, &["payroll:read"]),
                        GetDraftDefaultsRequest {
                            competence: "2026-11-01".parse().unwrap(),
                            run_type: "monthly".to_string(),
                        },
                    )
                    .await
                    .map(|response| response.data)
            ),
            "payroll:create"
        );
    }
}
