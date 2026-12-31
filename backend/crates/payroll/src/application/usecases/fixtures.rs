use std::sync::Arc;

use shared_kernel::value_objects::CompanyKind;
use shared_kernel::{Actor, DomainError, RepositoryError, UseCaseError};
use uuid::Uuid;

use crate::application::ports::fakes::FakeDirectories;
use crate::application::repositories::fakes::store::FakeStore;
use crate::application::usecases::guide::payables::GuidePayables;

pub fn owner(company_id: Uuid) -> Actor {
    Actor::user(
        Some(Uuid::now_v7()),
        Uuid::now_v7(),
        company_id,
        true,
        std::collections::BTreeSet::new(),
    )
}

pub fn member(company_id: Uuid, granted: &[&str]) -> Actor {
    Actor::user(
        Some(Uuid::now_v7()),
        Uuid::now_v7(),
        company_id,
        false,
        granted.iter().map(|value| value.to_string()).collect(),
    )
}

pub fn folha(company_id: Uuid) -> Actor {
    member(
        company_id,
        &[
            "payroll:read",
            "payroll:create",
            "payroll:update",
            "title:read",
        ],
    )
}

pub fn minimal_pdf() -> Vec<u8> {
    b"%PDF-1.4\n1 0 obj << >> endobj\ntrailer << >>\n%%EOF\n".to_vec()
}

pub fn system(company_id: Uuid) -> Actor {
    Actor::system(Some(Uuid::now_v7()), company_id)
}

pub struct World {
    pub company_id: Uuid,
    pub store: Arc<FakeStore>,
    pub directories: FakeDirectories,
}

impl World {
    pub fn farm() -> Self {
        let company_id = Uuid::now_v7();
        Self {
            company_id,
            store: FakeStore::new(),
            directories: FakeDirectories::default().company(company_id, CompanyKind::Farm),
        }
    }

    pub fn directories(&self) -> Arc<FakeDirectories> {
        Arc::new(self.directories.clone())
    }

    pub fn payables(&self) -> GuidePayables {
        GuidePayables {
            guides: self.store.clone(),
            finance: self.directories(),
            employees: self.directories(),
            partners: self.directories(),
        }
    }
}

/// Drops the request while it waits, as a client that goes away, and lets its cleanup run.
pub async fn interrupted(request: impl Future) {
    let wait = std::time::Duration::from_millis(50);
    assert!(tokio::time::timeout(wait, request).await.is_err());
    tokio::time::sleep(wait).await;
}

pub fn forbidden(result: Result<impl std::fmt::Debug, UseCaseError>) -> &'static str {
    match result {
        Err(UseCaseError::Forbidden(permission)) => permission,
        other => panic!("expected forbidden, got {other:?}"),
    }
}

pub fn conflict_code(result: Result<impl std::fmt::Debug, UseCaseError>) -> String {
    match result {
        Err(UseCaseError::Conflict { code, .. }) => code.to_string(),
        Err(UseCaseError::Repository(RepositoryError::Conflict(constraint))) => constraint,
        other => panic!("expected a conflict, got {other:?}"),
    }
}

pub fn closed_month(result: Result<impl std::fmt::Debug, UseCaseError>) -> String {
    match result {
        Err(UseCaseError::PeriodClosed { month, message, .. }) => {
            assert_eq!(
                message,
                format!(
                    "O mês {} está fechado no financeiro. Para fazer esta alteração, o dono precisa reabrir o mês.",
                    month.format("%m/%Y")
                )
            );
            month.to_string()
        }
        other => panic!("expected a closed month, got {other:?}"),
    }
}

pub fn invalid_field(result: Result<impl std::fmt::Debug, UseCaseError>) -> &'static str {
    match result {
        Err(UseCaseError::Domain(DomainError::Invalid { field, .. })) => field,
        other => panic!("expected invalid, got {other:?}"),
    }
}

pub fn rule_code(result: Result<impl std::fmt::Debug, UseCaseError>) -> &'static str {
    match result {
        Err(UseCaseError::Domain(DomainError::Rule { code, .. })) => code,
        other => panic!("expected a rule, got {other:?}"),
    }
}

pub mod october {
    use chrono::Utc;
    use uuid::Uuid;

    use super::{World, folha};
    use crate::application::usecases::run::record::{RecordRunRequest, RecordRunUseCase};
    use crate::application::usecases::run::{
        ReportedTotalsInput, RubricLineInput, RunEmployeeInput,
    };
    use crate::enterprise::entities::rubric::{Rubric, farm_october_2026};
    use crate::farm_2026_10::{REPORTED_DEDUCTIONS, REPORTED_EARNINGS, REPORTED_NET, employees};

    pub struct October {
        pub rubrics: Vec<Rubric>,
        pub inputs: Vec<RunEmployeeInput>,
        pub partners: Vec<Uuid>,
    }

    pub fn inputs_with(rubrics: &[Rubric]) -> (Vec<RunEmployeeInput>, Vec<Uuid>) {
        let mut partners = Vec::new();
        let inputs = employees()
            .into_iter()
            .map(|employee| {
                partners.push(Uuid::now_v7());
                RunEmployeeInput {
                    employee_id: Uuid::now_v7(),
                    job_title: Some(employee.job_title.to_string()),
                    base_salary: employee.base_salary,
                    monthly_hours: employee.monthly_hours,
                    inss_base: employee.inss_base,
                    fgts_base: employee.fgts_base,
                    fgts_amount: employee.fgts_amount,
                    irrf_base: employee.irrf_base,
                    lines: employee
                        .lines
                        .iter()
                        .map(|line| RubricLineInput {
                            rubric_id: rubrics
                                .iter()
                                .find(|rubric| rubric.code() == line.code)
                                .map(Rubric::id)
                                .unwrap(),
                            reference: line.reference,
                            amount: line.amount,
                        })
                        .collect(),
                }
            })
            .collect();
        (inputs, partners)
    }

    pub fn seed(world: &mut World) -> October {
        let rubrics = farm_october_2026(world.company_id, Utc::now());
        for rubric in &rubrics {
            world.store.put_rubric(rubric.clone());
        }
        let (inputs, partners) = inputs_with(&rubrics);
        for (input, partner) in inputs.iter().zip(&partners) {
            world.directories =
                world
                    .directories
                    .clone()
                    .employee(world.company_id, input.employee_id, *partner);
        }
        October {
            rubrics,
            inputs,
            partners,
        }
    }

    pub async fn october_run(world: &mut World) -> Uuid {
        let october = seed(world);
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
        .unwrap()
        .data
        .run
        .id()
    }

    pub fn record_request(october: &October, net: i64) -> RecordRunRequest {
        RecordRunRequest {
            competence: "2026-10-01".parse().unwrap(),
            run_type: "monthly".to_string(),
            label: None,
            reported: ReportedTotalsInput {
                earnings: REPORTED_EARNINGS,
                deductions: REPORTED_DEDUCTIONS,
                net,
            },
            employees: october.inputs.clone(),
        }
    }
}
