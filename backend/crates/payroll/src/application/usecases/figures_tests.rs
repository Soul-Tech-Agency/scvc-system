use chrono::Utc;
use shared_kernel::value_objects::CompanyKind;
use uuid::Uuid;

use crate::application::ports::finance_directory::{FinancePayment, FinanceTitle, PaymentKind};
use crate::application::usecases::charges::{
    ChargeSources, ChargeStatus, GetChargesRequest, GetChargesUseCase,
};
use crate::application::usecases::costs::{
    CostSources, EmployerCostsUseCase, GetEmployerCostsRequest,
};
use crate::application::usecases::fixtures::october::{October, record_request, seed};
use crate::application::usecases::fixtures::{World, folha, forbidden, member};
use crate::application::usecases::guide::record::{RecordGuideRequest, RecordGuideUseCase};
use crate::application::usecases::guide::{LineRequest, TitleRequest};
use crate::application::usecases::net_pay::{NetPayPurpose, NetPayQuery};
use crate::application::usecases::provisions::{
    GetProvisionStatementRequest, ListProvisionsRequest, ProvisionSources, ProvisionsUseCase,
};
use crate::application::usecases::reconciliation::{
    GetReconciliationRequest, ReconciliationUseCase, Source,
};
use crate::application::usecases::run::record::{RecordRunRequest, RecordRunUseCase};
use crate::application::usecases::run::{
    ReportedTotalsInput, RubricLineInput, RunEmployeeInput, SnapshotSources,
};
use crate::enterprise::entities::charge_profile::ChargeProfile;
use crate::enterprise::entities::cost_center::CostCenter;
use crate::enterprise::entities::revenue_code::RevenueCode;
use crate::enterprise::entities::rubric::{Rubric, RubricTerms};
use crate::enterprise::services::provisions::RowKind;
use crate::enterprise::services::reconcile::Action;
use crate::enterprise::value_objects::kinds::{
    AllocationOrigin, GuideComponent, ManagementCategory, RubricNature,
};
use crate::farm_2026_10::{FGTS_TOTAL, REPORTED_NET, TERCEIROS_ESTIMATED};

struct Farm {
    world: World,
    october: October,
    admin: Uuid,
}

fn snapshot_sources(world: &World) -> SnapshotSources {
    SnapshotSources {
        allocations: world.store.clone(),
        cost_centers: world.store.clone(),
    }
}

async fn farm() -> Farm {
    let mut world = World::farm();
    world.store.put_profile(ChargeProfile::seed(
        world.company_id,
        CompanyKind::Farm,
        Utc::now(),
    ));
    let admin = CostCenter::administrative(world.company_id, Utc::now());
    let admin_id = admin.id();
    world.store.put_cost_center(admin);
    let october = seed(&mut world);
    for (index, partner) in october.partners.iter().enumerate() {
        world.directories = world.directories.clone().partner(
            world.company_id,
            *partner,
            &format!("{index}"),
            &format!("Fictício {index}"),
        );
    }
    RecordRunUseCase::new(
        world.store.clone(),
        world.store.clone(),
        world.directories(),
    )
    .with_allocations(snapshot_sources(&world))
    .handle(
        &folha(world.company_id),
        record_request(&october, REPORTED_NET),
    )
    .await
    .unwrap();
    Farm {
        world,
        october,
        admin: admin_id,
    }
}

fn charge_sources(world: &World) -> ChargeSources {
    ChargeSources {
        runs: world.store.clone(),
        rubrics: world.store.clone(),
        profiles: world.store.clone(),
        guides: world.store.clone(),
        codes: world.store.clone(),
        finance: world.directories(),
    }
}

fn october_request() -> GetChargesRequest {
    GetChargesRequest {
        competence: "2026-10-01".parse().unwrap(),
    }
}

async fn link_guide(farm: &mut Farm, kind: &str, total: i64, lines: Vec<(GuideComponent, i64)>) {
    let title_id = Uuid::now_v7();
    farm.world.directories = farm.world.directories.clone().title(
        farm.world.company_id,
        FinanceTitle {
            id: title_id,
            total,
            category_is_payroll: true,
            payee_partner_id: None,
            due_on: "2026-11-20".parse().unwrap(),
            removed: false,
        },
    );
    let mut requests = Vec::new();
    for (component, amount) in lines {
        let code = RevenueCode::new(
            farm.world.company_id,
            &format!(
                "{:04}",
                1000 + requests.len() + farm.world.store.revenue_codes.lock().unwrap().len()
            ),
            "Código fictício",
            component,
            Utc::now(),
        )
        .unwrap();
        requests.push(LineRequest {
            revenue_code_id: code.id(),
            amount,
        });
        farm.world.store.put_revenue_code(code);
    }
    RecordGuideUseCase::new(
        farm.world.store.clone(),
        farm.world.store.clone(),
        farm.world.directories(),
    )
    .handle(
        &folha(farm.world.company_id),
        RecordGuideRequest {
            competence: "2026-10-01".parse().unwrap(),
            guide_kind: kind.to_string(),
            titles: vec![TitleRequest {
                title_id,
                role: "personnel".to_string(),
            }],
            lines: requests,
        },
    )
    .await
    .unwrap();
}

#[tokio::test]
async fn without_guides_the_october_charges_are_estimates_with_terceiros_366_92() {
    let farm = farm().await;

    let charges = GetChargesUseCase::new(charge_sources(&farm.world))
        .handle(
            &member(farm.world.company_id, &["payroll_summary:read"]),
            october_request(),
        )
        .await
        .unwrap();

    assert_eq!(charges.fgts.estimated, FGTS_TOTAL);
    assert_eq!(charges.fgts.status, ChargeStatus::NoGuide);
    assert_eq!(charges.previdenciario.estimated, TERCEIROS_ESTIMATED);
    assert_eq!((charges.employer_inss, charges.rat), (0, 0));
    assert!(charges.fgts_by_employee.is_none());
    assert!(!charges.profile_missing);
}

#[tokio::test]
async fn a_broken_down_darf_of_366_91_is_within_tolerance_and_an_fgts_guide_of_1100_diverges() {
    let mut farm = farm().await;
    link_guide(
        &mut farm,
        "dctfweb_darf",
        36_691 + 125_954,
        vec![
            (GuideComponent::ThirdParties, 36_691),
            (GuideComponent::EmployeeInss, 125_954),
        ],
    )
    .await;
    link_guide(&mut farm, "fgts_digital", 110_000, vec![]).await;

    let charges = GetChargesUseCase::new(charge_sources(&farm.world))
        .handle(&folha(farm.world.company_id), october_request())
        .await
        .unwrap();

    assert_eq!(charges.previdenciario.actual, Some(36_691));
    assert_eq!(charges.previdenciario.status, ChargeStatus::Ok);
    assert_eq!(charges.fgts.actual, Some(110_000));
    assert_eq!(charges.fgts.difference, Some(1_286));
    assert_eq!(charges.fgts.status, ChargeStatus::Divergent);
    assert_eq!(charges.employee_inss.guide, Some(125_954));
    assert_eq!(charges.employee_inss.run, 125_954);
    assert!(!charges.employee_inss.divergent);
    assert_eq!(
        charges
            .fgts_by_employee
            .unwrap()
            .iter()
            .map(|row| row.reported)
            .sum::<i64>(),
        FGTS_TOTAL
    );
    assert!(
        charges
            .guides
            .iter()
            .all(|(_, consistency)| consistency.iter().all(|role| role.consistent))
    );

    let costs = EmployerCostsUseCase::new(CostSources {
        charges: charge_sources(&farm.world),
        allocations: farm.world.store.clone(),
        cost_centers: farm.world.store.clone(),
        employees: farm.world.directories(),
    })
    .employees(
        &folha(farm.world.company_id),
        GetEmployerCostsRequest {
            competence: "2026-10-01".parse().unwrap(),
        },
    )
    .await
    .unwrap();
    assert_eq!(
        costs.employees.iter().map(|row| row.cost.fgts).sum::<i64>(),
        110_000
    );
    assert_eq!(
        costs
            .employees
            .iter()
            .map(|row| row.cost.previdenciario)
            .sum::<i64>(),
        36_691
    );
    assert!(!costs.estimated);
    let total: i64 = costs.employees.iter().map(|row| row.cost.cost).sum();
    assert_eq!(
        costs
            .centers
            .values()
            .map(|center| center.amount)
            .sum::<i64>(),
        total
    );
    assert_eq!(
        costs.centers.keys().copied().collect::<Vec<_>>(),
        [farm.admin]
    );
    assert!(costs.centers[&farm.admin].pending);
}

#[tokio::test]
async fn a_darf_without_breakdown_deducts_the_withholdings_and_is_flagged() {
    let mut farm = farm().await;
    link_guide(&mut farm, "dctfweb_darf", 36_691 + 125_954, vec![]).await;

    let charges = GetChargesUseCase::new(charge_sources(&farm.world))
        .handle(&folha(farm.world.company_id), october_request())
        .await
        .unwrap();

    assert_eq!(charges.previdenciario.actual, Some(36_691));
    assert_eq!(charges.previdenciario.status, ChargeStatus::NoBreakdown);
}

#[tokio::test]
async fn the_cost_center_view_hides_employees_without_folha() {
    let farm = farm().await;
    let costs = EmployerCostsUseCase::new(CostSources {
        charges: charge_sources(&farm.world),
        allocations: farm.world.store.clone(),
        cost_centers: farm.world.store.clone(),
        employees: farm.world.directories(),
    });

    let summary = costs
        .cost_centers(
            &member(farm.world.company_id, &["payroll_summary:read"]),
            GetEmployerCostsRequest {
                competence: "2026-10-01".parse().unwrap(),
            },
        )
        .await
        .unwrap();

    assert!(summary.employees.is_empty());
    assert_eq!(summary.centers.len(), 1);
    assert!(summary.estimated);
    assert_eq!(
        forbidden(
            costs
                .employees(
                    &member(farm.world.company_id, &["payroll_summary:read"]),
                    GetEmployerCostsRequest {
                        competence: "2026-10-01".parse().unwrap()
                    }
                )
                .await
                .map(|costs| costs.employees.len())
        ),
        "payroll:read"
    );
}

#[tokio::test]
async fn recording_a_past_run_snapshots_each_employee_s_allocation_once() {
    let farm = farm().await;

    let allocations = farm.world.store.allocations.lock().unwrap().clone();

    assert_eq!(allocations.len(), 5);
    assert!(
        allocations
            .iter()
            .all(|allocation| allocation.origin() == AllocationOrigin::Fallback)
    );
    assert!(
        allocations
            .iter()
            .all(|allocation| allocation.split().shares()[0].cost_center_id == farm.admin)
    );
}

#[tokio::test]
async fn october_vacation_consumes_the_provision_and_the_balance_goes_negative() {
    let farm = farm().await;
    let provisions = ProvisionsUseCase::new(ProvisionSources {
        charges: charge_sources(&farm.world),
        openings: farm.world.store.clone(),
    });
    let on_vacation = farm.october.inputs[3].employee_id;

    let statement = provisions
        .statement(
            &folha(farm.world.company_id),
            GetProvisionStatementRequest {
                employee_id: on_vacation,
                from: "2026-10-01".parse().unwrap(),
                to: "2026-10-01".parse().unwrap(),
            },
        )
        .await
        .unwrap()
        .data;

    assert_eq!(statement.len(), 2);
    assert_eq!(statement[0].kind, RowKind::Accrual);
    assert_eq!(statement[0].amounts.vacation, 21_111);
    assert_eq!(statement[1].kind, RowKind::Consumption);
    assert_eq!(statement[1].amounts.vacation, 95_000 + 1_382 + 32_127);
    assert!(statement[1].balance.vacation < 0);
    let list = provisions
        .list(
            &folha(farm.world.company_id),
            ListProvisionsRequest {
                competence: "2026-10-01".parse().unwrap(),
            },
        )
        .await
        .unwrap()
        .data;
    assert_eq!(list.len(), 5);
    let overtime = list
        .iter()
        .find(|row| row.employee_id == farm.october.inputs[0].employee_id)
        .unwrap();
    assert_eq!(overtime.balance.vacation, (290_000 + 60_837) * 4 / 36 + 1);
}

fn thirteenth_rubric(company_id: Uuid) -> Rubric {
    Rubric::new(
        company_id,
        "9001",
        RubricTerms {
            description: "Adiantamento 13º (fictício)".to_string(),
            nature: RubricNature::Earning,
            in_inss_base: true,
            in_fgts_base: true,
            in_irrf_base: true,
            category: ManagementCategory::Thirteenth,
            in_provision_average: None,
        },
        Utc::now(),
    )
    .unwrap()
}

#[tokio::test]
async fn a_13th_first_installment_paid_with_vacation_is_reconciled_and_launched_by_net_pay() {
    let farm = farm().await;
    let rubric = thirteenth_rubric(farm.world.company_id);
    farm.world.store.put_rubric(rubric.clone());
    let employee = &farm.october.inputs[3];
    let partner = farm.october.partners[3];
    RecordRunUseCase::new(
        farm.world.store.clone(),
        farm.world.store.clone(),
        farm.world.directories(),
    )
    .handle(
        &folha(farm.world.company_id),
        RecordRunRequest {
            competence: "2026-07-01".parse().unwrap(),
            run_type: "vacation".to_string(),
            label: Some("Férias fictícias".to_string()),
            reported: ReportedTotalsInput {
                earnings: 125_000,
                deductions: 0,
                net: 125_000,
            },
            employees: vec![RunEmployeeInput {
                lines: vec![RubricLineInput {
                    rubric_id: rubric.id(),
                    reference: None,
                    amount: 125_000,
                }],
                ..employee.clone()
            }],
        },
    )
    .await
    .unwrap();
    let reconciliation = ReconciliationUseCase::new(
        farm.world.store.clone(),
        farm.world.store.clone(),
        farm.world.directories(),
        farm.world.directories(),
    );

    let november = reconciliation
        .handle(
            &folha(farm.world.company_id),
            GetReconciliationRequest {
                competence: "2026-11-01".parse().unwrap(),
                run_type: Some("thirteenth_first".to_string()),
            },
        )
        .await
        .unwrap()
        .data;
    let july = reconciliation
        .handle(
            &folha(farm.world.company_id),
            GetReconciliationRequest {
                competence: "2026-07-01".parse().unwrap(),
                run_type: Some("vacation".to_string()),
            },
        )
        .await
        .unwrap()
        .data;

    assert_eq!(november.len(), 1);
    assert_eq!(november[0].net, 125_000);
    assert_eq!(november[0].origins[0].source, Source::PaidWithVacation);
    assert_eq!(november[0].decision.action, Action::Launch);
    assert_eq!(november[0].deadline, Some("2026-11-30".parse().unwrap()));
    assert_eq!(july.len(), 1);
    assert_eq!(july[0].run_employee_id, november[0].run_employee_id);

    let pay = NetPayQuery::new(farm.world.store.clone(), farm.world.store.clone())
        .net_pay(farm.world.company_id, partner, july[0].run_employee_id)
        .await
        .unwrap();
    assert_eq!(pay.purpose, NetPayPurpose::ThirteenthFirst);
    assert_eq!(pay.amount, 125_000);
    assert_eq!(pay.reference_month, "2026-07-01".parse().unwrap());
    assert_eq!(pay.default_due_on, None);
    assert!(pay.current);
}

#[tokio::test]
async fn the_monthly_reconciliation_compares_the_net_with_the_salary_payable() {
    let mut farm = farm().await;
    let paid = farm.october.partners[0];
    let unpaid = farm.october.partners[1];
    for (partner, amount, settled) in [(paid, 400_000, 400_000), (unpaid, 250_000, 0)] {
        farm.world.directories = farm.world.directories.clone().payment(
            farm.world.company_id,
            FinancePayment {
                id: Uuid::now_v7(),
                partner_id: partner,
                kind: PaymentKind::Salary,
                reference_month: "2026-10-01".parse().unwrap(),
                amount,
                paid: settled,
                due_on: "2026-11-06".parse().unwrap(),
                canceled: false,
                adjustment_of: None,
            },
        );
    }

    let rows = ReconciliationUseCase::new(
        farm.world.store.clone(),
        farm.world.store.clone(),
        farm.world.directories(),
        farm.world.directories(),
    )
    .handle(
        &folha(farm.world.company_id),
        GetReconciliationRequest {
            competence: "2026-10-01".parse().unwrap(),
            run_type: None,
        },
    )
    .await
    .unwrap()
    .data;

    assert_eq!(rows.len(), 5);
    let action = |partner: Uuid| rows.iter().find(|row| row.partner_id == partner).unwrap();
    assert_eq!(action(paid).decision.reason, Some("paid_above_net"));
    assert_eq!(action(unpaid).decision.action, Action::Replace);
    assert_eq!(
        action(farm.october.partners[2]).decision.action,
        Action::Launch
    );
    assert_eq!(action(paid).deadline, Some("2026-11-06".parse().unwrap()));
    assert!(rows.iter().all(|row| !row.purged));
    let pay = NetPayQuery::new(farm.world.store.clone(), farm.world.store.clone())
        .net_pay(
            farm.world.company_id,
            unpaid,
            action(unpaid).run_employee_id,
        )
        .await
        .unwrap();
    assert_eq!(pay.purpose, NetPayPurpose::Salary);
    assert_eq!(pay.amount, action(unpaid).net);
    assert!(
        NetPayQuery::new(farm.world.store.clone(), farm.world.store.clone())
            .net_pay(
                farm.world.company_id,
                Uuid::now_v7(),
                action(unpaid).run_employee_id
            )
            .await
            .is_err()
    );
}

#[tokio::test]
async fn a_member_without_folha_reads_no_reconciliation_or_provisions() {
    let farm = farm().await;
    let summary = member(farm.world.company_id, &["payroll_summary:read"]);

    assert_eq!(
        forbidden(
            ReconciliationUseCase::new(
                farm.world.store.clone(),
                farm.world.store.clone(),
                farm.world.directories(),
                farm.world.directories()
            )
            .handle(
                &summary,
                GetReconciliationRequest {
                    competence: "2026-10-01".parse().unwrap(),
                    run_type: None
                }
            )
            .await
            .map(|response| response.data.len())
        ),
        "payroll:read"
    );
    assert_eq!(
        forbidden(
            ProvisionsUseCase::new(ProvisionSources {
                charges: charge_sources(&farm.world),
                openings: farm.world.store.clone()
            })
            .list(
                &summary,
                ListProvisionsRequest {
                    competence: "2026-10-01".parse().unwrap()
                }
            )
            .await
            .map(|response| response.data.len())
        ),
        "payroll:read"
    );
}
