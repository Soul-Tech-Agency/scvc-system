use chrono::Utc;
use shared_kernel::events::ActionPerformed;
use shared_kernel::value_objects::CompanyKind;
use shared_kernel::{DomainError, UseCaseError};
use uuid::Uuid;

use crate::application::ports::fakes::FakeDirectories;
use crate::application::ports::finance_directory::{FinancePayment, FinanceTitle, PaymentKind};
use crate::application::repositories::traits::allocation_repository::AllocationRepository;
use crate::application::repositories::traits::cost_center_repository::CostCenterRepository;
use crate::application::usecases::charges::{
    ChargeSources, ChargeStatus, GetChargesRequest, GetChargesUseCase,
};
use crate::application::usecases::costs::{
    CostSources, EmployerCostsUseCase, FieldAmount, FieldCost, GetEmployerCostsRequest, SectorCosts,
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
use crate::enterprise::entities::allocation::{Allocation, AllocationSplit, Share};
use crate::enterprise::entities::charge_profile::ChargeProfile;
use crate::enterprise::entities::cost_center::CostCenter;
use crate::enterprise::entities::revenue_code::RevenueCode;
use crate::enterprise::entities::rubric::{Rubric, RubricTerms};
use crate::enterprise::services::provisions::RowKind;
use crate::enterprise::services::reconcile::Action;
use crate::enterprise::value_objects::competence::Competence;
use crate::enterprise::value_objects::kinds::{
    AllocationOrigin, AllocationScope, CostCenterKind, GuideComponent, ManagementCategory,
    RubricNature,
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
    farm_with(false).await
}

/// `hired_twice`: the first two employment records are of the same person.
async fn farm_with(hired_twice: bool) -> Farm {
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
    if hired_twice {
        world.directories = world.directories.clone().employee(
            world.company_id,
            october.inputs[1].employee_id,
            october.partners[0],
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
    RecordGuideUseCase::new(farm.world.store.clone(), farm.world.payables())
        .handle(
            &folha(farm.world.company_id),
            RecordGuideRequest {
                competence: "2026-10-01".parse().unwrap(),
                guide_kind: kind.to_string(),
                period: None,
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
async fn without_guides_the_october_charges_are_estimates_with_terceiros_409_04() {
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
    assert_eq!(charges.social_security.group.estimated, TERCEIROS_ESTIMATED);
    assert_eq!(
        (
            charges.social_security.employer_inss,
            charges.social_security.rat
        ),
        (0, 0)
    );
    assert!(charges.social_security_thirteenth.is_none());
    assert!(charges.fgts_by_employee.is_none());
    let accountant = GetChargesUseCase::new(charge_sources(&farm.world))
        .handle(
            &member(farm.world.company_id, &["payroll_guide:manage"]),
            october_request(),
        )
        .await
        .unwrap();
    assert_eq!(accountant.fgts, charges.fgts);
    assert!(accountant.fgts_by_employee.is_none());
    assert!(!charges.profile_missing);
    assert!(
        charges
            .profile_valid_from
            .is_some_and(|valid_from| valid_from <= "2026-10-01".parse().unwrap())
    );
}

#[tokio::test]
async fn a_broken_down_darf_of_409_03_is_within_tolerance_and_an_fgts_guide_of_1220_diverges() {
    let mut farm = farm().await;
    link_guide(
        &mut farm,
        "dctfweb_darf",
        40_903 + 140_754,
        vec![
            (GuideComponent::ThirdParties, 40_903),
            (GuideComponent::EmployeeInss, 140_754),
        ],
    )
    .await;
    link_guide(&mut farm, "fgts_digital", 122_000, vec![]).await;

    let charges = GetChargesUseCase::new(charge_sources(&farm.world))
        .handle(&folha(farm.world.company_id), october_request())
        .await
        .unwrap();

    assert_eq!(charges.social_security.group.actual, Some(40_903));
    assert_eq!(charges.social_security.group.status, ChargeStatus::Ok);
    assert_eq!(charges.fgts.actual, Some(122_000));
    assert_eq!(charges.fgts.difference, Some(806));
    assert_eq!(charges.fgts.status, ChargeStatus::Divergent);
    assert_eq!(charges.social_security.employee_inss.guide, Some(140_754));
    assert_eq!(charges.social_security.employee_inss.run, 140_754);
    assert!(!charges.social_security.employee_inss.divergent);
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
    assert!(charges.guides.iter().all(|(view, _)| {
        view.titles
            .iter()
            .all(|title| title.due_on == Some("2026-11-20".parse().unwrap()))
    }));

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
        122_000
    );
    assert_eq!(
        costs
            .employees
            .iter()
            .map(|row| row.cost.previdenciario)
            .sum::<i64>(),
        40_903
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
    link_guide(&mut farm, "dctfweb_darf", 40_903 + 140_754, vec![]).await;

    let charges = GetChargesUseCase::new(charge_sources(&farm.world))
        .handle(&folha(farm.world.company_id), october_request())
        .await
        .unwrap();

    assert_eq!(charges.social_security.group.actual, Some(40_903));
    assert_eq!(
        charges.social_security.group.status,
        ChargeStatus::NoBreakdown
    );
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

fn costs_of(farm: &Farm) -> EmployerCostsUseCase {
    EmployerCostsUseCase::new(CostSources {
        charges: charge_sources(&farm.world),
        allocations: farm.world.store.clone(),
        cost_centers: farm.world.store.clone(),
        employees: farm.world.directories(),
    })
}

fn month(year: i32, month: u32) -> Competence {
    Competence::of(year, month).unwrap()
}

fn field_center(farm: &Farm, name: &str, field_id: Uuid) -> CostCenter {
    let center = CostCenter::new(
        farm.world.company_id,
        CostCenterKind::Field,
        name,
        Some(field_id),
        Utc::now(),
    )
    .unwrap();
    farm.world.store.put_cost_center(center.clone());
    center
}

async fn allocated(farm: &Farm, employee: usize, shares: &[(Uuid, i32)]) {
    let actor = folha(farm.world.company_id);
    let allocation = Allocation::new(
        farm.world.company_id,
        farm.october.inputs[employee].employee_id,
        AllocationScope::Month,
        month(2026, 10),
        AllocationOrigin::User,
        AllocationSplit::new(
            shares
                .iter()
                .map(|(cost_center_id, share)| Share {
                    cost_center_id: *cost_center_id,
                    share: *share,
                })
                .collect(),
        )
        .unwrap(),
        Uuid::now_v7(),
        Utc::now(),
    );
    let action = ActionPerformed::new(
        &actor,
        "payroll.allocation.set",
        "allocation",
        allocation.id(),
    );
    AllocationRepository::set(farm.world.store.as_ref(), &[allocation], None, &action)
        .await
        .unwrap();
}

fn figures(costs: &[FieldCost]) -> Vec<(Uuid, String, i64, bool)> {
    costs
        .iter()
        .map(|cost| {
            let (amount, one_person) = match cost.amount {
                FieldAmount::People(amount) => (amount, false),
                FieldAmount::OnePerson(amount) => (amount, true),
            };
            (cost.field_id, cost.month.to_string(), amount, one_person)
        })
        .collect()
}

#[tokio::test]
async fn a_field_has_the_month_s_total_and_says_when_it_is_of_one_person() {
    let farm = farm().await;
    let (north, south) = (Uuid::now_v7(), Uuid::now_v7());
    let north_center = field_center(&farm, "Talhão Norte", north).id();
    let south_center = field_center(&farm, "Talhão Sul", south).id();
    allocated(&farm, 0, &[(north_center, 10_000)]).await;
    allocated(&farm, 1, &[(north_center, 10_000)]).await;
    allocated(&farm, 2, &[(south_center, 5_000), (farm.admin, 5_000)]).await;
    let costs = costs_of(&farm);
    let october = costs
        .month(farm.world.company_id, month(2026, 10))
        .await
        .unwrap();
    let cost_of = |employee: usize| {
        let id = farm.october.inputs[employee].employee_id;
        october
            .employees
            .iter()
            .find(|row| row.cost.employee_id == id)
            .unwrap()
            .cost
            .cost
    };

    let found = costs
        .by_field(farm.world.company_id, month(2026, 9), month(2026, 11))
        .await
        .unwrap();

    let mut expected = vec![
        (
            north,
            "2026-10-01".to_string(),
            cost_of(0) + cost_of(1),
            false,
        ),
        (
            south,
            "2026-10-01".to_string(),
            october.centers[&south_center].amount,
            true,
        ),
    ];
    expected.sort();
    assert_eq!(figures(&found), expected);
    assert_eq!(october.centers[&north_center].people, 2);
    assert_eq!(october.centers[&farm.admin].people, 3);
    assert!(
        costs
            .by_field(Uuid::now_v7(), month(2026, 10), month(2026, 10))
            .await
            .unwrap()
            .is_empty()
    );
    assert!(matches!(
        costs
            .by_field(farm.world.company_id, month(2026, 10), month(2026, 9))
            .await
            .map(|found| found.len()),
        Err(UseCaseError::Domain(DomainError::Invalid {
            field: "to",
            ..
        }))
    ));
    let since = async |from| {
        costs
            .by_field(farm.world.company_id, from, month(2026, 10))
            .await
            .map(|found| found.len())
    };
    assert!(since(month(2024, 11)).await.is_ok());
    assert!(matches!(
        since(month(2024, 10)).await,
        Err(UseCaseError::Domain(DomainError::Invalid {
            field: "to",
            ..
        }))
    ));
}

#[tokio::test]
async fn a_sector_of_one_person_hides_its_cost_from_who_sees_only_the_totals() {
    let farm = farm().await;
    let silo = CostCenter::new(
        farm.world.company_id,
        CostCenterKind::Silo,
        "Silo 3",
        None,
        Utc::now(),
    )
    .unwrap();
    farm.world.store.put_cost_center(silo.clone());
    allocated(&farm, 0, &[(silo.id(), 10_000)]).await;
    let costs = costs_of(&farm);
    let read = async |permission: &'static str, company_id: Uuid| {
        costs
            .by_sector(
                &member(company_id, &[permission]),
                GetEmployerCostsRequest {
                    competence: "2026-10-01".parse().unwrap(),
                },
            )
            .await
    };
    let of = |found: &SectorCosts| {
        found
            .sectors
            .iter()
            .map(|sector| {
                (
                    sector.cost_center.id(),
                    sector.amount,
                    sector.single_person,
                    sector.pending,
                )
            })
            .collect::<Vec<_>>()
    };
    let month = costs
        .month(farm.world.company_id, month(2026, 10))
        .await
        .unwrap();
    let (admin_cost, silo_cost) = (
        month.centers[&farm.admin].amount,
        month.centers[&silo.id()].amount,
    );

    let totals = read("payroll_summary:read", farm.world.company_id)
        .await
        .unwrap();
    let pay = read("payroll:read", farm.world.company_id).await.unwrap();
    let elsewhere = read("payroll:read", Uuid::now_v7()).await.unwrap();

    assert_eq!(
        of(&totals),
        vec![
            (farm.admin, Some(admin_cost), false, true),
            (silo.id(), None, true, false),
        ]
    );
    assert_eq!((totals.total, totals.hidden), (admin_cost, 1));
    assert_eq!(of(&pay)[1], (silo.id(), Some(silo_cost), true, false));
    assert_eq!((pay.total, pay.hidden), (admin_cost + silo_cost, 0));
    assert!(elsewhere.sectors.is_empty());
    assert_eq!(
        forbidden(
            read("employee:read", farm.world.company_id)
                .await
                .map(|found| found.hidden)
        ),
        "payroll_summary:read"
    );
}

#[tokio::test]
async fn a_person_hired_twice_in_the_month_is_one_person() {
    let farm = farm_with(true).await;
    let field = Uuid::now_v7();
    let center = field_center(&farm, "Talhão Norte", field).id();
    allocated(&farm, 0, &[(center, 10_000)]).await;
    allocated(&farm, 1, &[(center, 10_000)]).await;

    let found = costs_of(&farm)
        .by_field(farm.world.company_id, month(2026, 10), month(2026, 10))
        .await
        .unwrap();

    assert_eq!(found.len(), 1);
    assert!(matches!(found[0].amount, FieldAmount::OnePerson(_)));
}

#[tokio::test]
async fn a_field_keeps_its_cost_after_its_center_is_removed_and_registered_again() {
    let farm = farm().await;
    let field = Uuid::now_v7();
    let mut old = field_center(&farm, "Talhão Norte", field);
    allocated(&farm, 0, &[(old.id(), 10_000)]).await;
    old.remove(Utc::now());
    let action = ActionPerformed::new(
        &folha(farm.world.company_id),
        "payroll.cost_center.remove",
        "cost_center",
        old.id(),
    );
    CostCenterRepository::remove(farm.world.store.as_ref(), &old, &action)
        .await
        .unwrap();
    let new = field_center(&farm, "Talhão Norte", field);
    allocated(&farm, 1, &[(new.id(), 10_000)]).await;

    let found = costs_of(&farm)
        .by_field(farm.world.company_id, month(2026, 10), month(2026, 10))
        .await
        .unwrap();

    assert_eq!(found.len(), 1);
    assert_eq!(found[0].field_id, field);
    assert!(matches!(found[0].amount, FieldAmount::People(_)));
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
        employees: farm.world.directories(),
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
    assert_eq!(statement[1].amounts.vacation, 95_000 + 13_382 + 36_127);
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
    assert_eq!(overtime.balance.vacation, (290_000 + 80_832) * 4 / 36 + 1);
    for row in &list {
        let alone = provisions
            .statement(
                &folha(farm.world.company_id),
                GetProvisionStatementRequest {
                    employee_id: row.employee_id,
                    from: "2026-10-01".parse().unwrap(),
                    to: "2026-10-01".parse().unwrap(),
                },
            )
            .await
            .unwrap()
            .data;
        assert_eq!(alone.last().unwrap().balance, row.balance);
    }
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
        .net_pay(
            &folha(farm.world.company_id),
            partner,
            july[0].run_employee_id,
            NetPayPurpose::ThirteenthFirst,
        )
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
    assert_eq!(action(paid).deadline, Some("2026-11-07".parse().unwrap()));
    assert!(rows.iter().all(|row| !row.purged));
    let pay = NetPayQuery::new(farm.world.store.clone(), farm.world.store.clone())
        .net_pay(
            &folha(farm.world.company_id),
            unpaid,
            action(unpaid).run_employee_id,
            NetPayPurpose::Salary,
        )
        .await
        .unwrap();
    assert_eq!(pay.purpose, NetPayPurpose::Salary);
    assert_eq!(pay.amount, action(unpaid).net);
    assert!(
        NetPayQuery::new(farm.world.store.clone(), farm.world.store.clone())
            .net_pay(
                &folha(farm.world.company_id),
                Uuid::now_v7(),
                action(unpaid).run_employee_id,
                NetPayPurpose::Salary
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
                openings: farm.world.store.clone(),
                employees: farm.world.directories(),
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

#[tokio::test]
async fn the_statement_shows_consumption_history_and_always_sums_to_the_balance() {
    use crate::application::usecases::run::correct::{CorrectRunRequest, CorrectRunUseCase};
    use crate::application::usecases::run::reverse::{ReverseRunRequest, ReverseRunUseCase};
    use crate::farm_2026_10::{REPORTED_DEDUCTIONS, REPORTED_EARNINGS};

    let farm = farm().await;
    let actor = folha(farm.world.company_id);
    let employee = farm.october.inputs[3].employee_id;
    let run_id = farm.world.store.runs.lock().unwrap()[0].id();
    let provisions = ProvisionsUseCase::new(ProvisionSources {
        charges: charge_sources(&farm.world),
        openings: farm.world.store.clone(),
        employees: farm.world.directories(),
    });
    let check = || async {
        let rows = provisions
            .statement(
                &actor,
                GetProvisionStatementRequest {
                    employee_id: employee,
                    from: "2026-01-01".parse().unwrap(),
                    to: "2026-10-01".parse().unwrap(),
                },
            )
            .await
            .unwrap()
            .data;
        let balance = provisions
            .list(
                &actor,
                ListProvisionsRequest {
                    competence: "2026-10-01".parse().unwrap(),
                },
            )
            .await
            .unwrap()
            .data
            .into_iter()
            .find(|row| row.employee_id == employee)
            .map(|row| row.balance)
            .unwrap_or_default();
        assert_eq!(
            rows.last().map(|row| row.balance).unwrap_or_default(),
            balance
        );
        for row in &rows {
            let expected = (row.kind != RowKind::Accrual).then_some(run_id);
            assert_eq!(row.source.map(|source| source.run_id), expected);
        }
        rows.iter().map(|row| row.kind).collect::<Vec<_>>()
    };
    let corrected = |base: i32, extra: i64| {
        let mut employees = farm.october.inputs.clone();
        let third = farm
            .october
            .rubrics
            .iter()
            .find(|rubric| rubric.code() == "931")
            .unwrap()
            .id();
        for line in employees[3]
            .lines
            .iter_mut()
            .filter(|line| line.rubric_id == third)
        {
            line.amount += extra;
        }
        CorrectRunRequest {
            run_id,
            base_number: base,
            reason: "Correção fictícia".to_string(),
            reported: ReportedTotalsInput {
                earnings: REPORTED_EARNINGS + extra,
                deductions: REPORTED_DEDUCTIONS,
                net: REPORTED_NET + extra,
            },
            employees,
        }
    };
    let correct = CorrectRunUseCase::new(
        farm.world.store.clone(),
        farm.world.store.clone(),
        farm.world.directories(),
    );

    assert_eq!(check().await, [RowKind::Accrual, RowKind::Consumption]);
    correct.handle(&actor, corrected(1, 1_000)).await.unwrap();
    assert_eq!(
        check().await,
        [
            RowKind::Accrual,
            RowKind::Consumption,
            RowKind::ConsumptionAdjustment
        ]
    );
    ReverseRunUseCase::new(farm.world.store.clone())
        .handle(
            &actor,
            ReverseRunRequest {
                run_id,
                base_number: 2,
                reason: "Estorno fictício".to_string(),
            },
        )
        .await
        .unwrap();
    assert_eq!(
        check().await,
        [
            RowKind::Consumption,
            RowKind::ConsumptionAdjustment,
            RowKind::ConsumptionReversal
        ]
    );
    correct.handle(&actor, corrected(3, 0)).await.unwrap();
    let kinds = check().await;
    assert_eq!(
        kinds,
        [
            RowKind::Accrual,
            RowKind::Consumption,
            RowKind::ConsumptionAdjustment,
            RowKind::ConsumptionReversal,
            RowKind::Consumption
        ]
    );
}

#[tokio::test]
async fn a_monthly_line_with_a_13th_part_has_two_purposes_with_distinct_keys() {
    use crate::application::usecases::run::correct::{CorrectRunRequest, CorrectRunUseCase};
    use crate::enterprise::value_objects::adjustment_key::thirteenth_first_key;

    let farm = farm().await;
    let rubric = thirteenth_rubric(farm.world.company_id);
    farm.world.store.put_rubric(rubric.clone());
    let actor = folha(farm.world.company_id);
    let mut employees = farm.october.inputs.clone();
    employees[4].lines = vec![
        RubricLineInput {
            rubric_id: farm
                .october
                .rubrics
                .iter()
                .find(|r| r.code() == "8781")
                .unwrap()
                .id(),
            reference: None,
            amount: 300_000,
        },
        RubricLineInput {
            rubric_id: rubric.id(),
            reference: None,
            amount: 100_000,
        },
        RubricLineInput {
            rubric_id: farm
                .october
                .rubrics
                .iter()
                .find(|r| r.code() == "998")
                .unwrap()
                .id(),
            reference: None,
            amount: 100_000,
        },
    ];
    let run_id = farm.world.store.runs.lock().unwrap()[0].id();
    let version = CorrectRunUseCase::new(
        farm.world.store.clone(),
        farm.world.store.clone(),
        farm.world.directories(),
    )
    .handle(
        &actor,
        CorrectRunRequest {
            run_id,
            base_number: 1,
            reason: "Com 13º fictício".to_string(),
            reported: ReportedTotalsInput {
                earnings: 0,
                deductions: 0,
                net: 0,
            },
            employees,
        },
    )
    .await
    .unwrap()
    .data
    .version;
    let line = version.employees()[4].id();
    let partner = farm.october.partners[4];
    let reconciliation = ReconciliationUseCase::new(
        farm.world.store.clone(),
        farm.world.store.clone(),
        farm.world.directories(),
        farm.world.directories(),
    );

    let monthly = reconciliation
        .handle(
            &actor,
            GetReconciliationRequest {
                competence: "2026-10-01".parse().unwrap(),
                run_type: None,
            },
        )
        .await
        .unwrap()
        .data;
    let first = reconciliation
        .handle(
            &actor,
            GetReconciliationRequest {
                competence: "2026-11-01".parse().unwrap(),
                run_type: Some("thirteenth_first".to_string()),
            },
        )
        .await
        .unwrap()
        .data;

    let salary = monthly
        .iter()
        .find(|row| row.partner_id == partner)
        .unwrap();
    assert_eq!(salary.net, 200_000);
    assert_eq!(
        (salary.purpose, salary.adjustment_key),
        (NetPayPurpose::Salary, line)
    );
    assert_eq!(first.len(), 1);
    assert_eq!(first[0].net, 100_000);
    assert_eq!(first[0].purpose, NetPayPurpose::ThirteenthFirst);
    assert_eq!(first[0].adjustment_key, thirteenth_first_key(line));
    let query = NetPayQuery::new(farm.world.store.clone(), farm.world.store.clone());
    let salary_pay = query
        .net_pay(
            &folha(farm.world.company_id),
            partner,
            line,
            NetPayPurpose::Salary,
        )
        .await
        .unwrap();
    let thirteenth_pay = query
        .net_pay(
            &folha(farm.world.company_id),
            partner,
            line,
            NetPayPurpose::ThirteenthFirst,
        )
        .await
        .unwrap();
    assert_eq!((salary_pay.amount, salary_pay.origin_id), (200_000, line));
    assert_eq!(
        (thirteenth_pay.amount, thirteenth_pay.origin_id),
        (100_000, thirteenth_first_key(line))
    );
    assert_ne!(salary_pay.origin_id, thirteenth_pay.origin_id);
    let other = version.employees()[0].id();
    assert!(matches!(
        query.net_pay(&folha(farm.world.company_id), farm.october.partners[0], other, NetPayPurpose::ThirteenthFirst).await,
        Err(shared_kernel::UseCaseError::Domain(shared_kernel::DomainError::Invalid { message, .. })) if message == "Esta linha não tem 13º."
    ));
}

#[tokio::test]
async fn net_pay_requires_folha() {
    let farm = farm().await;
    let line = farm.world.store.versions.lock().unwrap()[0].employees()[0].id();

    assert!(matches!(
        NetPayQuery::new(farm.world.store.clone(), farm.world.store.clone())
            .net_pay(
                &member(farm.world.company_id, &["employee_payment:read"]),
                farm.october.partners[0],
                line,
                NetPayPurpose::Salary
            )
            .await,
        Err(shared_kernel::UseCaseError::Forbidden("payroll:read"))
    ));
}

async fn december_guide(farm: &mut Farm, period: &str, total: i64) {
    let title_id = Uuid::now_v7();
    farm.world.directories = farm.world.directories.clone().title(
        farm.world.company_id,
        FinanceTitle {
            id: title_id,
            total,
            category_is_payroll: true,
            payee_partner_id: None,
            due_on: "2026-12-20".parse().unwrap(),
            removed: false,
        },
    );
    RecordGuideUseCase::new(farm.world.store.clone(), farm.world.payables())
        .handle(
            &folha(farm.world.company_id),
            RecordGuideRequest {
                competence: "2026-12-01".parse().unwrap(),
                guide_kind: "dctfweb_darf".to_string(),
                period: Some(period.to_string()),
                titles: vec![TitleRequest {
                    title_id,
                    role: "personnel".to_string(),
                }],
                lines: vec![],
            },
        )
        .await
        .unwrap();
}

#[tokio::test]
async fn december_splits_social_security_and_deducts_withholdings_once_per_group() {
    let mut farm = farm().await;
    let actor = folha(farm.world.company_id);
    let rubric = thirteenth_rubric(farm.world.company_id);
    farm.world.store.put_rubric(rubric.clone());
    let inss = farm
        .october
        .rubrics
        .iter()
        .find(|r| r.code() == "998")
        .unwrap()
        .id();
    let record = RecordRunUseCase::new(
        farm.world.store.clone(),
        farm.world.store.clone(),
        farm.world.directories(),
    );
    record
        .handle(
            &actor,
            RecordRunRequest {
                competence: "2026-12-01".parse().unwrap(),
                ..record_request(&farm.october, REPORTED_NET)
            },
        )
        .await
        .unwrap();
    let mut second = farm.october.inputs[0].clone();
    second.inss_base = 290_000;
    second.fgts_base = 290_000;
    second.lines = vec![
        RubricLineInput {
            rubric_id: rubric.id(),
            reference: None,
            amount: 290_000,
        },
        RubricLineInput {
            rubric_id: inss,
            reference: None,
            amount: 25_000,
        },
    ];
    record
        .handle(
            &actor,
            RecordRunRequest {
                competence: "2026-12-01".parse().unwrap(),
                run_type: "thirteenth_second".to_string(),
                label: None,
                reported: ReportedTotalsInput {
                    earnings: 290_000,
                    deductions: 25_000,
                    net: 265_000,
                },
                employees: vec![second],
            },
        )
        .await
        .unwrap();
    december_guide(&mut farm, "monthly", 100_000).await;
    december_guide(&mut farm, "monthly", 81_657).await;
    december_guide(&mut farm, "thirteenth", 25_000 + 7_830).await;

    let charges = GetChargesUseCase::new(charge_sources(&farm.world))
        .handle(
            &actor,
            GetChargesRequest {
                competence: "2026-12-01".parse().unwrap(),
            },
        )
        .await
        .unwrap();

    assert_eq!(charges.social_security.group.estimated, TERCEIROS_ESTIMATED);
    assert_eq!(
        charges.social_security.group.actual,
        Some(100_000 + 81_657 - 140_754)
    );
    assert_eq!(
        charges.social_security.group.status,
        ChargeStatus::NoBreakdown
    );
    let thirteenth = charges.social_security_thirteenth.unwrap();
    assert_eq!(thirteenth.group.estimated, 7_830);
    assert_eq!(thirteenth.group.actual, Some(7_830));
    assert_eq!(thirteenth.employee_inss.run, 25_000);
    assert_eq!(charges.fgts.estimated, FGTS_TOTAL + 290_000 * 8 / 100);
}

#[tokio::test]
async fn the_provision_list_carries_partner_and_termination_and_a_purged_employee_still_counts() {
    let farm = farm().await;
    let company_id = farm.world.company_id;
    let terminated = farm.october.inputs[0].employee_id;
    let purged = farm.october.inputs[1].employee_id;
    let list = |employees: FakeDirectories| {
        let provisions = ProvisionsUseCase::new(ProvisionSources {
            charges: charge_sources(&farm.world),
            openings: farm.world.store.clone(),
            employees: std::sync::Arc::new(employees),
        });
        async move {
            provisions
                .list(
                    &folha(company_id),
                    ListProvisionsRequest {
                        competence: "2026-10-01".parse().unwrap(),
                    },
                )
                .await
                .unwrap()
                .data
        }
    };
    let before = list(farm.world.directories.clone()).await;
    let mut record = farm
        .world
        .directories
        .employee_of(company_id, terminated)
        .unwrap();
    record.terminated_on = Some("2026-10-20".parse().unwrap());
    let after = list(
        farm.world
            .directories
            .clone()
            .employee_record(company_id, record.clone())
            .without_employee(company_id, purged),
    )
    .await;

    assert_eq!(before.len(), after.len());
    for (old, new) in before.iter().zip(&after) {
        assert_eq!(
            (old.employee_id, old.month, old.balance),
            (new.employee_id, new.month, new.balance)
        );
        if new.employee_id == purged {
            assert_eq!((new.partner_id, new.terminated_on), (None, None));
        } else if new.employee_id == terminated {
            assert_eq!(new.partner_id, Some(record.partner_id));
            assert_eq!(new.terminated_on, record.terminated_on);
        } else {
            assert!(new.partner_id.is_some());
            assert_eq!(new.terminated_on, None);
        }
    }
    assert!(
        before
            .iter()
            .all(|row| row.partner_id.is_some() && row.terminated_on.is_none())
    );
}
