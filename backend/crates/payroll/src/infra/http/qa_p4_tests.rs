//! QA [Backend] verification of payroll P4 (guides, charges, provisions, allocations, cost).
//! Independent scenarios over the HTTP router, the Pg repositories and the finance fake.

use std::sync::Arc;

use axum::Router;
use axum::http::{Method, StatusCode};
use chrono::{NaiveDate, Utc};
use serde_json::{Value, json};
use shared_kernel::storage::InMemoryFileStorage;
use shared_kernel::value_objects::CompanyKind;
use sqlx::PgPool;
use uuid::Uuid;

use super::qa_http_tests::{
    EM, Env, PR, PS, T0, full, import_october, record_october, reported, req, rubric_id, send, user,
};
use crate::application::ports::fakes::FakeDirectories;
use crate::application::ports::finance_directory::FinanceTitle;
use crate::application::repositories::traits::cost_center_repository::CostCenterRepository;
use crate::application::usecases::charges::ChargeSources;
use crate::application::usecases::costs::{CostSources, EmployerCostsUseCase, FieldAmount};
use crate::enterprise::entities::cost_center::CostCenter;
use crate::enterprise::value_objects::competence::Competence;
use crate::enterprise::value_objects::kinds::CostCenterKind;
use crate::farm_2026_10 as brief;
use crate::infra::database::allocation_repository::PgAllocationRepository;
use crate::infra::database::charge_profile_repository::PgChargeProfileRepository;
use crate::infra::database::cost_center_repository::PgCostCenterRepository;
use crate::infra::database::guide_repository::PgGuideRepository;
use crate::infra::database::revenue_code_repository::PgRevenueCodeRepository;
use crate::infra::database::rubric_repository::PgRubricRepository;
use crate::infra::database::run_repository::PgRunRepository;
use crate::infra::database::testing::{action, migrate};

/// (total, category_is_payroll, belongs_to_company_a)
type TitleSpec = (i64, bool, bool);

pub(super) async fn env_with(pool: PgPool, specs: &[TitleSpec]) -> (Env, Vec<Uuid>) {
    migrate(&pool).await;
    let (a, b) = (Uuid::now_v7(), Uuid::now_v7());
    let mut directories = FakeDirectories::default()
        .company(a, CompanyKind::Farm)
        .company(b, CompanyKind::Farm);
    let mut employees_a = Vec::new();
    for company in [a, b] {
        for employee in brief::employees() {
            let (partner, id) = (Uuid::now_v7(), Uuid::now_v7());
            directories = directories
                .partner(company, partner, &employee.cpf, employee.name)
                .employee(company, id, partner);
            if company == a {
                employees_a.push(id);
            }
        }
    }
    let mut ids = Vec::new();
    for (total, payroll, mine) in specs {
        let id = Uuid::now_v7();
        ids.push(id);
        directories = directories.title(
            if *mine { a } else { b },
            FinanceTitle {
                id,
                total: *total,
                category_is_payroll: *payroll,
                payee_partner_id: None,
                due_on: "2026-11-20".parse().unwrap(),
                removed: false,
            },
        );
    }
    let env = Env {
        pool,
        a,
        b,
        employees_a,
        directories: Arc::new(directories),
        storage: Arc::new(InMemoryFileStorage::default()),
    };
    (env, ids)
}

pub(super) fn data(reply: &super::qa_http_tests::Reply) -> Value {
    reply.json()["data"].clone()
}

pub(super) async fn get_json(
    router: &Router,
    actor: shared_kernel::Actor,
    uri: &str,
) -> super::qa_http_tests::Reply {
    send(router, Some(actor), req(Method::GET, uri, None)).await
}

pub(super) async fn charges(router: &Router, env: &Env) -> Value {
    let reply = get_json(
        router,
        full(env.a),
        "/payroll/charges?competence=2026-10-01",
    )
    .await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.text());
    data(&reply)
}

pub(super) async fn guide(
    router: &Router,
    env: &Env,
    kind: &str,
    titles: &[(Uuid, &str)],
    lines: &[(Uuid, i64)],
) -> super::qa_http_tests::Reply {
    send(
        router,
        Some(full(env.a)),
        req(
            Method::POST,
            "/payroll/guides",
            Some(json!({
                "competence": "2026-10-01", "guide_kind": kind,
                "titles": titles.iter().map(|(id, role)| json!({ "title_id": id, "role": role })).collect::<Vec<_>>(),
                "lines": lines.iter().map(|(id, amount)| json!({ "revenue_code_id": id, "amount": amount })).collect::<Vec<_>>(),
            })),
        ),
    )
    .await
}

pub(super) async fn drop_guide(router: &Router, env: &Env, reply: &super::qa_http_tests::Reply) {
    let id = reply.json()["data"]["id"].as_str().unwrap().to_string();
    let version = reply.json()["data"]["version"].as_i64().unwrap();
    let gone = send(
        router,
        Some(full(env.a)),
        req(
            Method::DELETE,
            &format!("/payroll/guides/{id}?version={version}"),
            None,
        ),
    )
    .await;
    assert!(gone.status.is_success(), "{} {}", gone.status, gone.text());
}

pub(super) async fn revenue_code(router: &Router, env: &Env, code: &str, component: &str) -> Uuid {
    let reply = send(
        router,
        Some(full(env.a)),
        req(
            Method::POST,
            "/payroll/revenue-codes",
            Some(json!({ "code": code, "description": "QA", "component": component })),
        ),
    )
    .await;
    assert_eq!(reply.status, StatusCode::CREATED, "{}", reply.text());
    data(&reply)["id"].as_str().unwrap().parse().unwrap()
}

fn employee_inss_of_run() -> i64 {
    brief::employees()
        .iter()
        .flat_map(|e| e.lines.iter())
        .filter(|l| matches!(l.code, "998" | "812" | "821"))
        .map(|l| l.amount)
        .sum()
}

const ESTIMATED_FGTS: i64 = 121_194;

// ------------------------------------------------------------- charges

#[sqlx::test(migrations = false)]
async fn qa_p4_a_guide_with_another_value_diverges_and_the_tolerance_is_exactly_one_real(
    pool: PgPool,
) {
    let cases: [(i64, &str); 7] = [
        (ESTIMATED_FGTS, "ok"),
        (ESTIMATED_FGTS + 100, "ok"),
        (ESTIMATED_FGTS - 100, "ok"),
        (ESTIMATED_FGTS + 101, "divergent"),
        (ESTIMATED_FGTS - 101, "divergent"),
        (122_000, "divergent"),
        (ESTIMATED_FGTS + 1, "ok"),
    ];
    let specs: Vec<TitleSpec> = cases
        .iter()
        .map(|(total, _)| (*total, true, true))
        .collect();
    let (env, ids) = env_with(pool, &specs).await;
    let router = env.router_at(T0);
    record_october(&env, &router, env.a).await;

    // Before any guide: the estimate stands, nothing to compare.
    let before = charges(&router, &env).await;
    assert_eq!(before["fgts"]["estimated"], ESTIMATED_FGTS);
    assert_eq!(before["fgts"]["status"], "no_guide");
    assert_eq!(before["fgts"]["cost_basis"], "estimate");
    assert_eq!(before["fgts"]["actual"], Value::Null);

    for ((total, expected), title) in cases.iter().zip(&ids) {
        let reply = guide(&router, &env, "fgts_digital", &[(*title, "personnel")], &[]).await;
        assert_eq!(reply.status, StatusCode::CREATED, "{}", reply.text());
        let now = charges(&router, &env).await;
        assert_eq!(now["fgts"]["actual"], *total, "actual is the guide value");
        assert_eq!(now["fgts"]["estimated"], ESTIMATED_FGTS);
        assert_eq!(
            now["fgts"]["difference"].as_i64().unwrap().abs(),
            (total - ESTIMATED_FGTS).abs()
        );
        assert_eq!(
            now["fgts"]["status"],
            *expected,
            "guide {total}: difference {}",
            total - ESTIMATED_FGTS
        );
        assert_eq!(now["fgts"]["cost_basis"], "guide");
        drop_guide(&router, &env, &reply).await;
    }
    // Releasing the guide returns to the estimate.
    let after = charges(&router, &env).await;
    assert_eq!(after["fgts"]["status"], "no_guide");
    assert_eq!(after["fgts"]["cost_basis"], "estimate");
}

#[sqlx::test(migrations = false)]
async fn qa_p4_october_fixture_charges_and_the_darf_breakdown(pool: PgPool) {
    let inss = employee_inss_of_run();
    let (env, ids) = env_with(
        pool,
        &[
            (40_903 + inss, true, true),
            (40_903 + inss, true, true),
            (111_111, true, true),
        ],
    )
    .await;
    let router = env.router_at(T0);
    record_october(&env, &router, env.a).await;

    let c = charges(&router, &env).await;
    assert_eq!(c["profile_missing"], false);
    assert_eq!(
        (
            c["social_security"]["employer_inss"].as_i64(),
            c["social_security"]["rat"].as_i64()
        ),
        (Some(0), Some(0)),
        "farm: employer INSS and RAT are 0,00"
    );
    assert_eq!(
        c["social_security"]["third_parties"], 40_904,
        "2,7% of 15.149,70 = 409,04"
    );
    assert_eq!(c["social_security"]["estimated"], 40_904);
    assert_eq!(c["fgts"]["estimated"], 121_194);
    assert_eq!(
        c["social_security"]["employee_inss"]["run"], inss,
        "withheld employee INSS comes from the run's lines"
    );
    assert_eq!(c["social_security"]["irrf"]["run"], 0);

    // fgts_by_employee: the five reported amounts, only for payroll:read.
    let mut reported_fgts: Vec<i64> = c["fgts_by_employee"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["reported"].as_i64().unwrap())
        .collect();
    reported_fgts.sort();
    let mut expected = brief::FGTS_PER_EMPLOYEE.to_vec();
    expected.sort();
    assert_eq!(reported_fgts, expected);
    for e in c["fgts_by_employee"].as_array().unwrap() {
        assert_eq!(
            e["reported"], e["estimated"],
            "truncation per employee reproduces the accountant"
        );
    }
    let summary = get_json(
        &router,
        user(env.a, &[PS]),
        "/payroll/charges?competence=2026-10-01",
    )
    .await;
    assert_eq!(summary.status, StatusCode::OK);
    assert_eq!(
        data(&summary)["fgts_by_employee"],
        Value::Null,
        "aggregates only without payroll:read"
    );
    assert_eq!(
        get_json(
            &router,
            user(env.a, &[EM]),
            "/payroll/charges?competence=2026-10-01"
        )
        .await
        .status,
        StatusCode::FORBIDDEN
    );

    // Broken-down DARF: terceiros 409,03 against 409,04 estimated is within R$ 1,00.
    let code = revenue_code(&router, &env, "1082", "third_parties").await;
    let inss_code = revenue_code(&router, &env, "1099", "employee_inss").await;
    let darf = guide(
        &router,
        &env,
        "dctfweb_darf",
        &[(ids[0], "personnel")],
        &[(code, 40_903), (inss_code, inss)],
    )
    .await;
    assert_eq!(darf.status, StatusCode::CREATED, "{}", darf.text());
    let c = charges(&router, &env).await;
    assert_eq!(c["social_security"]["actual"], 40_903);
    assert_eq!(c["social_security"]["status"], "ok");
    assert_eq!(c["social_security"]["cost_basis"], "guide");
    assert_eq!(c["social_security"]["employee_inss"]["guide"], inss);
    assert_eq!(c["social_security"]["employee_inss"]["divergent"], false);
    let consistency = c["guides"][0]["consistency"].as_array().unwrap();
    assert!(
        consistency.iter().all(|r| r["consistent"] == true),
        "{consistency:?}"
    );
    drop_guide(&router, &env, &darf).await;

    // The same DARF without a breakdown nets the withholdings out of the personnel total.
    let bare = guide(&router, &env, "dctfweb_darf", &[(ids[1], "personnel")], &[]).await;
    assert_eq!(bare.status, StatusCode::CREATED, "{}", bare.text());
    let c = charges(&router, &env).await;
    assert_eq!(
        c["social_security"]["actual"], 40_903,
        "title - employee INSS - IRRF"
    );
    assert_eq!(c["social_security"]["status"], "no_breakdown");
    assert_eq!(c["guides"][0]["no_breakdown"], true);
    drop_guide(&router, &env, &bare).await;

    // A breakdown that is off by more than R$ 1,00 diverges, and an inconsistent guide says so.
    let off = guide(
        &router,
        &env,
        "dctfweb_darf",
        &[(ids[2], "personnel")],
        &[(code, 40_904 + 101)],
    )
    .await;
    assert_eq!(off.status, StatusCode::CREATED, "{}", off.text());
    let c = charges(&router, &env).await;
    assert_eq!(c["social_security"]["status"], "divergent");
    assert!(
        c["guides"][0]["consistency"]
            .as_array()
            .unwrap()
            .iter()
            .any(|r| r["consistent"] == false)
    );
}

#[sqlx::test(migrations = false)]
async fn qa_p4_guide_validation_and_company_isolation(pool: PgPool) {
    let (env, ids) = env_with(
        pool,
        &[
            (50_000, true, true),
            (60_000, false, true),
            (70_000, true, false),
            (80_000, true, true),
        ],
    )
    .await;
    let (payroll, expense, foreign, second) = (ids[0], ids[1], ids[2], ids[3]);
    let router = env.router_at(T0);
    record_october(&env, &router, env.a).await;
    let code = revenue_code(&router, &env, "1082", "third_parties").await;

    let wrong_category = guide(
        &router,
        &env,
        "fgts_digital",
        &[(expense, "personnel")],
        &[],
    )
    .await;
    assert_eq!(wrong_category.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(
        wrong_category.json()["error"]["code"],
        "guide_category_not_payroll"
    );
    let payroll_as_tax = guide(
        &router,
        &env,
        "dctfweb_darf",
        &[(payroll, "other_tax")],
        &[],
    )
    .await;
    assert_eq!(payroll_as_tax.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(
        payroll_as_tax.json()["error"]["code"],
        "guide_category_payroll"
    );
    assert_eq!(
        guide(
            &router,
            &env,
            "fgts_digital",
            &[(foreign, "personnel")],
            &[]
        )
        .await
        .status,
        StatusCode::NOT_FOUND,
        "another company's payable"
    );
    assert_eq!(
        guide(
            &router,
            &env,
            "fgts_digital",
            &[(Uuid::now_v7(), "personnel")],
            &[]
        )
        .await
        .status,
        StatusCode::NOT_FOUND
    );
    // Lines: zero or negative amounts, a code twice, another company's code.
    for lines in [
        vec![(code, 0)],
        vec![(code, -5)],
        vec![(code, 10), (code, 20)],
        vec![(Uuid::now_v7(), 10)],
    ] {
        let reply = guide(
            &router,
            &env,
            "dctfweb_darf",
            &[(payroll, "personnel")],
            &lines,
        )
        .await;
        assert!(
            reply.status.is_client_error(),
            "{lines:?}: {} {}",
            reply.status,
            reply.text()
        );
    }

    let ok = guide(
        &router,
        &env,
        "fgts_digital",
        &[(payroll, "personnel")],
        &[],
    )
    .await;
    assert_eq!(ok.status, StatusCode::CREATED, "{}", ok.text());
    let again = guide(
        &router,
        &env,
        "fgts_digital",
        &[(payroll, "personnel")],
        &[],
    )
    .await;
    assert_eq!(again.status, StatusCode::CONFLICT);
    assert_eq!(again.json()["error"]["code"], "title_linked");
    // Optimistic version on update, history kept.
    let id = data(&ok)["id"].as_str().unwrap().to_string();
    let stale = send(
        &router,
        Some(full(env.a)),
        req(
            Method::PATCH,
            &format!("/payroll/guides/{id}"),
            Some(json!({ "version": 99, "titles": [] })),
        ),
    )
    .await;
    assert_eq!(stale.status, StatusCode::CONFLICT, "{}", stale.text());
    let moved = send(
        &router,
        Some(full(env.a)),
        req(
            Method::PATCH,
            &format!("/payroll/guides/{id}"),
            Some(json!({ "version": 1, "titles": [{ "title_id": second, "role": "personnel" }] })),
        ),
    )
    .await;
    assert_eq!(moved.status, StatusCode::OK, "{}", moved.text());
    assert_eq!(data(&moved)["version"], 2);
    // The released title can be linked again by a new guide.
    let relinked = guide(
        &router,
        &env,
        "fgts_digital",
        &[(payroll, "personnel")],
        &[],
    )
    .await;
    assert_eq!(relinked.status, StatusCode::CREATED, "{}", relinked.text());
    // Another company cannot read, change or remove A's guide.
    let other = send(
        &router,
        Some(full(env.b)),
        req(
            Method::PATCH,
            &format!("/payroll/guides/{id}"),
            Some(json!({ "version": 2, "titles": [] })),
        ),
    )
    .await;
    assert_eq!(other.status, StatusCode::NOT_FOUND);
    let other = send(
        &router,
        Some(full(env.b)),
        req(
            Method::DELETE,
            &format!("/payroll/guides/{id}?version=2"),
            None,
        ),
    )
    .await;
    assert_eq!(other.status, StatusCode::NOT_FOUND);
    // Duplicate revenue code and format.
    let dup = send(
        &router,
        Some(full(env.a)),
        req(
            Method::POST,
            "/payroll/revenue-codes",
            Some(json!({ "code": "1082", "description": "x", "component": "third_parties" })),
        ),
    )
    .await;
    assert_eq!(dup.status, StatusCode::CONFLICT);
    assert_eq!(dup.json()["error"]["code"], "revenue_code_exists");
    for bad in ["108", "10820", "ABCD", "1082-1"] {
        let reply = send(
            &router,
            Some(full(env.a)),
            req(
                Method::POST,
                "/payroll/revenue-codes",
                Some(json!({ "code": bad, "description": "x", "component": "fgts" })),
            ),
        )
        .await;
        assert_eq!(reply.status, StatusCode::UNPROCESSABLE_ENTITY, "{bad}");
    }
    let ok_code = send(
        &router,
        Some(full(env.a)),
        req(
            Method::POST,
            "/payroll/revenue-codes",
            Some(json!({ "code": "1082-01", "description": "x", "component": "fgts" })),
        ),
    )
    .await;
    assert_eq!(ok_code.status, StatusCode::CREATED);
}

// ------------------------------------------------------------ employer cost

fn cost_use_case(env: &Env) -> EmployerCostsUseCase {
    let pool = env.pool.clone();
    EmployerCostsUseCase::new(CostSources {
        charges: ChargeSources {
            runs: Arc::new(PgRunRepository::with_open_months(pool.clone())),
            rubrics: Arc::new(PgRubricRepository::new(pool.clone())),
            profiles: Arc::new(PgChargeProfileRepository::new(pool.clone())),
            guides: Arc::new(PgGuideRepository::with_open_months(pool.clone())),
            codes: Arc::new(PgRevenueCodeRepository::new(pool.clone())),
            finance: env.directories.clone(),
        },
        allocations: Arc::new(PgAllocationRepository::with_open_months(pool.clone())),
        cost_centers: Arc::new(PgCostCenterRepository::new(pool)),
        employees: env.directories.clone(),
    })
}

#[sqlx::test(migrations = false)]
async fn qa_p4_employer_cost_uses_the_guide_and_excludes_employee_withholdings(pool: PgPool) {
    let (env, ids) = env_with(pool, &[(122_000, true, true)]).await;
    let router = env.router_at(T0);
    record_october(&env, &router, env.a).await;
    let usecase = cost_use_case(&env);
    let october = Competence::of(2026, 10).unwrap();

    let estimated = usecase.month(env.a, october).await.unwrap();
    assert!(estimated.estimated, "no guide: figures are estimates");
    let sum = |month: &crate::application::usecases::costs::MonthCosts,
               f: fn(&crate::enterprise::services::cost::EmployeeCost) -> i64|
     -> i64 { month.employees.iter().map(|row| f(&row.cost)).sum() };
    // Employee INSS (998/812/821) and IRRF are withheld from pay: never part of the employer cost.
    assert_eq!(
        sum(&estimated, |c| c.earnings),
        brief::REPORTED_EARNINGS,
        "proventos only: 15.149,70"
    );
    assert_ne!(
        sum(&estimated, |c| c.earnings),
        brief::REPORTED_NET,
        "not the net"
    );
    // ADR 0017 Erratum 1, E1-1: cost_i = (earnings - consumed) + round_half_up(charges_i x remainder / earnings)
    // + provisions, with charges_i = prorated FGTS + prorated previdenciario.
    let e1_1 = |c: &crate::enterprise::services::cost::EmployeeCost| -> i64 {
        let remainder = i128::from(c.earnings - c.consumed);
        let charges = i128::from(c.fgts + c.previdenciario);
        let earnings = i128::from(c.earnings);
        let term = if earnings == 0 {
            0
        } else {
            (charges * remainder * 2 + earnings) / (2 * earnings)
        };
        (remainder + term + i128::from(c.provisions)) as i64
    };
    let mut consumed_rows = 0;
    for row in &estimated.employees {
        let c = row.cost;
        assert_eq!(
            c.cost,
            e1_1(&c),
            "E1-1 formula for employee {}",
            c.employee_id
        );
        assert_eq!(
            c.charges_on_remainder,
            c.cost - (c.earnings - c.consumed) - c.provisions
        );
        assert!(
            c.cost >= c.earnings - c.consumed,
            "withholdings never reduce the employer cost"
        );
        if c.consumed > 0 {
            consumed_rows += 1;
            assert!(
                c.charges_on_remainder < c.fgts + c.previdenciario,
                "charges on the consumed part are already in the provision"
            );
        } else {
            assert_eq!(c.charges_on_remainder, c.fgts + c.previdenciario);
        }
    }
    assert!(
        consumed_rows >= 1,
        "the fixture has an employee paid vacation out of the provision"
    );
    assert_eq!(sum(&estimated, |c| c.fgts), ESTIMATED_FGTS);
    assert_eq!(sum(&estimated, |c| c.previdenciario), 40_904);
    let total_estimated = sum(&estimated, |c| c.cost);
    let centers_estimated: i64 = estimated.centers.values().map(|c| c.amount).sum();
    assert_eq!(
        centers_estimated, total_estimated,
        "every cent is allocated to a cost center"
    );

    // Link the FGTS guide of 1.220,00: the cost reports switch to the guide value.
    let linked = guide(&router, &env, "fgts_digital", &[(ids[0], "personnel")], &[]).await;
    assert_eq!(linked.status, StatusCode::CREATED);
    let with_guide = usecase.month(env.a, october).await.unwrap();
    assert_eq!(
        sum(&with_guide, |c| c.fgts),
        122_000,
        "FGTS charged at the guide value"
    );
    assert_eq!(
        sum(&with_guide, |c| c.previdenciario),
        40_904,
        "no DARF linked: estimate"
    );
    assert!(
        with_guide.estimated,
        "still an estimate while the DARF is missing"
    );
    let total_guide = sum(&with_guide, |c| c.cost);
    // E1-1 with the guide: each row follows the formula with the guide-prorated charges, so the cost
    // moves by the guide difference minus the charges on the consumed share.
    for row in &with_guide.employees {
        assert_eq!(
            row.cost.cost,
            e1_1(&row.cost),
            "E1-1 formula with the guide"
        );
    }
    let moved = total_guide - total_estimated;
    let expected_move: i64 = with_guide
        .employees
        .iter()
        .map(|r| r.cost.charges_on_remainder)
        .sum::<i64>()
        - estimated
            .employees
            .iter()
            .map(|r| r.cost.charges_on_remainder)
            .sum::<i64>();
    assert_eq!(
        moved, expected_move,
        "only the charges term changes when the guide is linked"
    );
    assert!(
        moved > 0 && moved < 122_000 - ESTIMATED_FGTS,
        "cost moved by {moved}, less than the guide difference"
    );
    let centers_guide: i64 = with_guide.centers.values().map(|c| c.amount).sum();
    assert_eq!(centers_guide, total_guide);
    // Without the guide again the estimate returns.
    drop_guide(&router, &env, &linked).await;
    let back = usecase.month(env.a, october).await.unwrap();
    assert_eq!(sum(&back, |c| c.cost), total_estimated);

    // The snapshot allocated Oct to Administrativo as pending; the cost-center view hides employees
    // without payroll:read and refuses without any payroll permission.
    assert!(estimated.employees.iter().all(|row| row.pending));
    let req_month = crate::application::usecases::costs::GetEmployerCostsRequest {
        competence: "2026-10-01".parse().unwrap(),
    };
    let summary = usecase
        .cost_centers(
            &user(env.a, &[PS]),
            crate::application::usecases::costs::GetEmployerCostsRequest {
                competence: req_month.competence,
            },
        )
        .await
        .unwrap();
    assert!(summary.employees.is_empty());
    assert!(!summary.centers.is_empty());
    assert!(
        usecase
            .employees(&user(env.a, &[PS]), req_month)
            .await
            .is_err(),
        "per-employee cost needs payroll:read"
    );
}

#[sqlx::test(migrations = false)]
async fn qa_p4_the_cost_by_sector_hides_one_person_s_and_names_nobody(pool: PgPool) {
    let (env, _) = env_with(pool, &[]).await;
    let router = env.router_at(T0);
    record_october(&env, &router, env.a).await;
    let silo = center(&router, &env, "Silo 3").await;
    let split = put_split(
        &router,
        &env,
        env.employees_a[0],
        "month",
        "2026-10-01",
        &[(silo, 10_000)],
    )
    .await;
    assert!(split.status.is_success(), "{}", split.text());
    let path = "/payroll/reports/cost-centers?competence=2026-10-01";
    let row = |body: &Value| {
        body["data"]
            .as_array()
            .unwrap()
            .iter()
            .find(|row| row["cost_center_id"] == json!(silo))
            .cloned()
            .unwrap()
    };

    let pay = get_json(&router, full(env.a), path).await;
    let totals = get_json(&router, user(env.a, &["payroll_summary:read"]), path).await;
    let refused = get_json(&router, user(env.a, &["employee:read"]), path).await;
    let malformed = get_json(
        &router,
        full(env.a),
        "/payroll/reports/cost-centers?competence=2026-10-02",
    )
    .await;

    assert_eq!(pay.status, StatusCode::OK, "{}", pay.text());
    let (pay, totals) = (pay.json(), totals.json());
    assert!(row(&pay)["amount"].as_i64().unwrap() > 0);
    assert_eq!(row(&totals)["amount"], Value::Null);
    assert_eq!(row(&totals)["single_person"], true);
    assert_eq!(totals["meta"]["hidden"], 1);
    assert!(totals["meta"]["total"].as_i64() < pay["meta"]["total"].as_i64());
    assert!(!totals.to_string().contains(&env.employees_a[0].to_string()));
    assert_eq!(refused.status, StatusCode::FORBIDDEN);
    assert_eq!(malformed.status, StatusCode::UNPROCESSABLE_ENTITY);
}

#[sqlx::test(migrations = false)]
async fn qa_p4_field_costs_are_the_company_s_and_outlive_a_removed_center(pool: PgPool) {
    let (env, _) = env_with(pool, &[]).await;
    let router = env.router_at(T0);
    record_october(&env, &router, env.a).await;
    let field = Uuid::now_v7();
    let mut center = CostCenter::new(
        env.a,
        CostCenterKind::Field,
        "Talhão Norte",
        Some(field),
        Utc::now(),
    )
    .unwrap();
    let centers = PgCostCenterRepository::new(env.pool.clone());
    centers
        .register(&center, &action(center.id()))
        .await
        .unwrap();
    let split = put_split(
        &router,
        &env,
        env.employees_a[0],
        "month",
        "2026-10-01",
        &[(center.id(), 10_000)],
    )
    .await;
    assert!(split.status.is_success(), "{}", split.text());
    let expected = cost_use_case(&env)
        .month(env.a, Competence::of(2026, 10).unwrap())
        .await
        .unwrap()
        .employees
        .iter()
        .find(|row| row.cost.employee_id == env.employees_a[0])
        .unwrap()
        .cost
        .cost;
    let read = async |company_id| {
        crate::find_field_costs(
            &env.pool,
            env.directories.clone(),
            env.directories.clone(),
            company_id,
            "2026-09-01".parse().unwrap(),
            "2026-11-01".parse().unwrap(),
        )
        .await
        .unwrap()
        .iter()
        .map(|cost| {
            let (amount, one_person) = match cost.amount {
                FieldAmount::People(amount) => (amount, false),
                FieldAmount::OnePerson(amount) => (amount, true),
            };
            (cost.field_id, cost.month.to_string(), amount, one_person)
        })
        .collect::<Vec<_>>()
    };
    let october = vec![(field, "2026-10-01".to_string(), expected, true)];

    assert_eq!(read(env.a).await, october);
    assert!(read(env.b).await.is_empty());

    center.remove(Utc::now());
    centers.remove(&center, &action(center.id())).await.unwrap();
    assert_eq!(read(env.a).await, october);
}

// -------------------------------------------------------------- provisions

async fn put_run(
    router: &Router,
    env: &Env,
    competence: &str,
    run_type: &str,
    label: Option<&str>,
    lines: &[(Uuid, i64)],
) -> super::qa_http_tests::Reply {
    let earnings: i64 = lines.iter().map(|(_, a)| a).sum();
    send(
        router,
        Some(full(env.a)),
        req(
            Method::POST,
            "/payroll/runs",
            Some(json!({
                "competence": competence, "run_type": run_type, "label": label,
                "reported": { "earnings": earnings, "deductions": 0, "net": earnings },
                "employees": [{
                    "employee_id": env.employees_a[0], "job_title": "Tratorista", "base_salary": 150_000,
                    "monthly_hours": 22_000, "inss_base": earnings, "fgts_base": earnings,
                    "fgts_amount": earnings * 8 / 100, "irrf_base": earnings,
                    "lines": lines.iter().map(|(r, a)| json!({ "rubric_id": r, "reference": null, "amount": a })).collect::<Vec<_>>()
                }]
            })),
        ),
    )
    .await
}

async fn balance(router: &Router, env: &Env, month: &str) -> Value {
    let reply = get_json(
        router,
        full(env.a),
        &format!("/payroll/provisions?competence={month}"),
    )
    .await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.text());
    let rows = data(&reply);
    rows.as_array()
        .unwrap()
        .iter()
        .find(|r| r["employee_id"] == env.employees_a[0].to_string().as_str())
        .cloned()
        .unwrap_or(Value::Null)
}

#[sqlx::test(migrations = false)]
async fn qa_p4_vacation_pay_consumes_the_vacation_provision_and_the_13th_paid_with_it_the_13th(
    pool: PgPool,
) {
    let (env, _) = env_with(pool, &[]).await;
    let router = env.router_at(T0);
    let salary = rubric_id(&router, env.a, "8781").await.0;
    let vacation = rubric_id(&router, env.a, "8783").await.0;
    let third = rubric_id(&router, env.a, "931").await.0;
    let register = send(&router, Some(full(env.a)), req(Method::POST, "/payroll/rubrics", Some(json!({
        "code": "T13", "description": "13o salario", "nature": "earning", "in_inss_base": true, "in_fgts_base": true,
        "in_irrf_base": true, "management_category": "thirteenth", "in_provision_average": false })))).await;
    assert_eq!(register.status, StatusCode::CREATED, "{}", register.text());
    let thirteenth: Uuid = data(&register)["id"].as_str().unwrap().parse().unwrap();

    // Four monthly runs: base 1.500,00 and no variable pay accrue 1.500 x 4/36 and 1.500 / 12 a month.
    for month in ["2026-07-01", "2026-08-01", "2026-09-01", "2026-10-01"] {
        let reply = put_run(&router, &env, month, "monthly", None, &[(salary, 150_000)]).await;
        assert_eq!(
            reply.status,
            StatusCode::CREATED,
            "{month}: {}",
            reply.text()
        );
    }
    let before = balance(&router, &env, "2026-10-01").await;
    assert_eq!(
        before["balance"]["vacation"],
        4 * 16_667,
        "1.500,00 x 4/36 = 166,67 a month"
    );
    assert_eq!(
        before["balance"]["thirteenth"],
        4 * 12_500,
        "1.500,00 / 12 = 125,00 a month"
    );
    assert_eq!(before["month"]["vacation"], 16_667);
    let vac_charges_before = before["balance"]["vacation_charges"].as_i64().unwrap();
    assert!(
        vac_charges_before > 0,
        "10,7% charges accrue with the provision"
    );

    // October vacation run: vacation 200,00 + 1/3 50,00 consume the vacation provision;
    // a 13th first installment of 300,00 paid with it consumes the 13th provision; salary consumes nothing.
    let paid = put_run(
        &router,
        &env,
        "2026-10-01",
        "vacation",
        Some("Ferias QA"),
        &[
            (vacation, 20_000),
            (third, 5_000),
            (thirteenth, 30_000),
            (salary, 7_777),
        ],
    )
    .await;
    assert_eq!(paid.status, StatusCode::CREATED, "{}", paid.text());
    let after = balance(&router, &env, "2026-10-01").await;
    assert_eq!(
        after["balance"]["vacation"],
        4 * 16_667 - 25_000,
        "vacation + 1/3 consumed"
    );
    assert_eq!(
        after["balance"]["thirteenth"],
        4 * 12_500 - 30_000,
        "13th paid with the vacation consumed"
    );
    assert_eq!(
        after["month"]["vacation"],
        16_667 - 25_000,
        "month movement = accrual - consumption"
    );
    assert_eq!(after["month"]["thirteenth"], 12_500 - 30_000);
    assert!(
        after["balance"]["vacation_charges"].as_i64().unwrap() < vac_charges_before,
        "charges are consumed with it"
    );
    // Earlier months are untouched.
    let september = balance(&router, &env, "2026-09-01").await;
    assert_eq!(september["balance"]["vacation"], 3 * 16_667);

    // The statement shows the consumption with the running balance.
    let statement = get_json(
        &router,
        full(env.a),
        &format!(
            "/payroll/provisions/{}?from=2026-07-01&to=2026-10-01",
            env.employees_a[0]
        ),
    )
    .await;
    assert_eq!(statement.status, StatusCode::OK, "{}", statement.text());
    let rows = data(&statement);
    assert!(
        rows.as_array().unwrap().len() >= 5,
        "four accruals and the consumption: {rows}"
    );

    // A balance may go negative ("pago alem do provisionado").
    let big = put_run(
        &router,
        &env,
        "2026-10-01",
        "vacation",
        Some("Ferias QA 2"),
        &[(vacation, 100_000)],
    )
    .await;
    assert_eq!(big.status, StatusCode::CREATED);
    let negative = balance(&router, &env, "2026-10-01").await;
    assert_eq!(negative["balance"]["vacation"], 4 * 16_667 - 125_000);
    assert!(negative["balance"]["vacation"].as_i64().unwrap() < 0);

    // Reversing the vacation runs gives the provision back (consumption derives from current versions).
    for label in ["Ferias QA", "Ferias QA 2"] {
        let run: Uuid =
            sqlx::query_scalar("SELECT id FROM payroll.runs WHERE company_id = $1 AND label = $2")
                .bind(env.a)
                .bind(label)
                .fetch_one(&env.pool)
                .await
                .unwrap();
        let reversed = send(
            &router,
            Some(full(env.a)),
            req(
                Method::POST,
                &format!("/payroll/runs/{run}/reverse"),
                Some(json!({ "base_number": 1, "reason": "lancada errada" })),
            ),
        )
        .await;
        assert_eq!(reversed.status, StatusCode::CREATED, "{}", reversed.text());
    }
    let restored = balance(&router, &env, "2026-10-01").await;
    assert_eq!(restored["balance"]["vacation"], 4 * 16_667);
    assert_eq!(restored["balance"]["thirteenth"], 4 * 12_500);

    // Permissions: aggregates permission is not enough for individual provisions.
    assert_eq!(
        get_json(
            &router,
            user(env.a, &[PS]),
            "/payroll/provisions?competence=2026-10-01"
        )
        .await
        .status,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        get_json(
            &router,
            user(env.a, &[PR]),
            "/payroll/provisions?competence=2026-10-01"
        )
        .await
        .status,
        StatusCode::OK
    );
}

#[sqlx::test(migrations = false)]
async fn qa_p4_the_13th_first_installment_run_consumes_the_13th_provision(pool: PgPool) {
    let (env, _) = env_with(pool, &[]).await;
    let router = env.router_at("2026-12-05T12:00:00Z");
    let salary = rubric_id(&router, env.a, "8781").await.0;
    let register = send(&router, Some(full(env.a)), req(Method::POST, "/payroll/rubrics", Some(json!({
        "code": "T13", "description": "13o", "nature": "earning", "in_inss_base": true, "in_fgts_base": true,
        "in_irrf_base": true, "management_category": "thirteenth", "in_provision_average": false })))).await;
    let thirteenth: Uuid = data(&register)["id"].as_str().unwrap().parse().unwrap();
    for month in ["2026-09-01", "2026-10-01", "2026-11-01"] {
        assert_eq!(
            put_run(&router, &env, month, "monthly", None, &[(salary, 150_000)])
                .await
                .status,
            StatusCode::CREATED
        );
    }
    let first = put_run(
        &router,
        &env,
        "2026-11-01",
        "thirteenth_first",
        None,
        &[(thirteenth, 75_000)],
    )
    .await;
    assert_eq!(first.status, StatusCode::CREATED, "{}", first.text());
    let b = balance(&router, &env, "2026-11-01").await;
    assert_eq!(
        b["balance"]["thirteenth"],
        3 * 12_500 - 75_000,
        "any run type consumes the 13th"
    );
    assert_eq!(
        b["balance"]["vacation"],
        3 * 16_667,
        "and leaves the vacation provision alone"
    );
}

// -------------------------------------------------------------- allocations

pub(super) async fn center(router: &Router, env: &Env, name: &str) -> Uuid {
    let reply = send(
        router,
        Some(full(env.a)),
        req(
            Method::POST,
            "/payroll/cost-centers",
            Some(json!({ "kind": "silo", "name": name })),
        ),
    )
    .await;
    assert_eq!(reply.status, StatusCode::CREATED, "{}", reply.text());
    data(&reply)["id"].as_str().unwrap().parse().unwrap()
}

pub(super) async fn administrative(router: &Router, env: &Env) -> Uuid {
    let list = data(&get_json(router, full(env.a), "/payroll/cost-centers").await);
    list.as_array()
        .unwrap()
        .iter()
        .find(|c| c["system"] == true)
        .unwrap()["id"]
        .as_str()
        .unwrap()
        .parse()
        .unwrap()
}

pub(super) async fn put_split(
    router: &Router,
    env: &Env,
    employee: Uuid,
    scope: &str,
    from: &str,
    lines: &[(Uuid, i32)],
) -> super::qa_http_tests::Reply {
    send(router, Some(full(env.a)), req(Method::PUT, &format!("/payroll/allocations/{employee}"),
        Some(json!({ "scope": scope, "valid_from": from,
            "lines": lines.iter().map(|(c, s)| json!({ "cost_center_id": c, "share": s })).collect::<Vec<_>>() })))).await
}

pub(super) async fn row_of(router: &Router, env: &Env, month: &str, employee: Uuid) -> Value {
    let reply = get_json(
        router,
        full(env.a),
        &format!("/payroll/allocations?competence={month}"),
    )
    .await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.text());
    data(&reply)
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["employee_id"] == employee.to_string().as_str())
        .cloned()
        .unwrap_or(Value::Null)
}

pub(super) fn shares(row: &Value) -> Vec<(String, i64)> {
    let mut out: Vec<(String, i64)> = row["lines"]
        .as_array()
        .unwrap()
        .iter()
        .map(|l| {
            (
                l["cost_center_id"].as_str().unwrap().to_string(),
                l["share"].as_i64().unwrap(),
            )
        })
        .collect();
    out.sort();
    out
}

#[sqlx::test(migrations = false)]
async fn qa_p4_allocation_sums_to_one_hundred_percent_and_the_precedence_holds(pool: PgPool) {
    let (env, _) = env_with(pool, &[]).await;
    let router = env.router_at(T0);
    record_october(&env, &router, env.a).await; // seeds defaults and writes the October snapshot
    let (silo_a, silo_b) = (
        center(&router, &env, "Silo A").await,
        center(&router, &env, "Silo B").await,
    );
    let admin = administrative(&router, &env).await;
    let (e0, e1, e2) = (env.employees_a[0], env.employees_a[1], env.employees_a[2]);

    // Sum must be exactly 100,00%.
    for (lines, why) in [
        (vec![(silo_a, 5_000), (silo_b, 4_999)], "99,99%"),
        (vec![(silo_a, 5_000), (silo_b, 5_001)], "100,01%"),
        (vec![], "no lines"),
        (vec![(silo_a, 6_000)], "60%"),
    ] {
        let reply = put_split(&router, &env, e0, "default", "2026-11-01", &lines).await;
        assert_eq!(
            reply.status,
            StatusCode::UNPROCESSABLE_ENTITY,
            "{why}: {}",
            reply.text()
        );
    }
    for (lines, why) in [
        (vec![(silo_a, 0), (silo_b, 10_000)], "a zero share"),
        (vec![(silo_a, -1), (silo_b, 10_001)], "negative share"),
        (vec![(silo_a, 5_000), (silo_a, 5_000)], "same centre twice"),
    ] {
        let reply = put_split(&router, &env, e0, "default", "2026-11-01", &lines).await;
        assert!(
            reply.status.is_client_error(),
            "{why}: {} {}",
            reply.status,
            reply.text()
        );
    }
    assert!(
        !put_split(
            &router,
            &env,
            e0,
            "default",
            "2026-11-01",
            &[(silo_a, 10_000), (Uuid::now_v7(), 0)]
        )
        .await
        .status
        .is_success()
    );
    assert_eq!(
        put_split(
            &router,
            &env,
            e0,
            "default",
            "2026-11-01",
            &[(Uuid::now_v7(), 10_000)]
        )
        .await
        .status,
        StatusCode::NOT_FOUND,
        "unknown cost centre"
    );
    assert_eq!(
        put_split(
            &router,
            &env,
            Uuid::now_v7(),
            "default",
            "2026-11-01",
            &[(silo_a, 10_000)]
        )
        .await
        .status,
        StatusCode::NOT_FOUND,
        "unknown employee"
    );
    assert_eq!(
        put_split(
            &router,
            &env,
            e0,
            "bogus",
            "2026-11-01",
            &[(silo_a, 10_000)]
        )
        .await
        .status,
        StatusCode::UNPROCESSABLE_ENTITY
    );

    // Nothing set yet: a future month falls to Administrativo, marked pending.
    let dec = row_of(&router, &env, "2026-12-01", e0).await;
    assert_eq!(dec["pending"], true);
    assert_eq!(shares(&dec), vec![(admin.to_string(), 10_000)]);

    // Default 60/40 from November: applies to Nov, Dec and later months.
    let created = put_split(
        &router,
        &env,
        e0,
        "default",
        "2026-11-01",
        &[(silo_a, 6_000), (silo_b, 4_000)],
    )
    .await;
    assert_eq!(created.status, StatusCode::CREATED, "{}", created.text());
    for month in ["2026-11-01", "2026-12-01", "2027-03-01"] {
        let row = row_of(&router, &env, month, e0).await;
        assert_eq!(
            (row["source"].as_str(), row["pending"].as_bool()),
            (Some("default"), Some(false)),
            "{month}"
        );
        let mut expected = vec![(silo_a.to_string(), 6_000), (silo_b.to_string(), 4_000)];
        expected.sort();
        assert_eq!(shares(&row), expected, "{month}");
    }
    // A month override beats the default, only in its month.
    let month = put_split(
        &router,
        &env,
        e0,
        "month",
        "2026-12-01",
        &[(silo_b, 10_000)],
    )
    .await;
    assert_eq!(month.status, StatusCode::CREATED, "{}", month.text());
    let dec = row_of(&router, &env, "2026-12-01", e0).await;
    assert_eq!(dec["source"], "month");
    assert_eq!(shares(&dec), vec![(silo_b.to_string(), 10_000)]);
    assert_eq!(
        row_of(&router, &env, "2026-11-01", e0).await["source"],
        "default"
    );
    assert_eq!(
        row_of(&router, &env, "2027-01-01", e0).await["source"],
        "default"
    );
    // Clearing the month returns to the default.
    let cleared = send(
        &router,
        Some(full(env.a)),
        req(
            Method::DELETE,
            &format!("/payroll/allocations/{e0}/months/2026-12-01"),
            None,
        ),
    )
    .await;
    assert!(cleared.status.is_success(), "{}", cleared.text());
    assert_eq!(
        row_of(&router, &env, "2026-12-01", e0).await["source"],
        "default"
    );
    // A newer default supersedes the older one from its month on; earlier months keep the older.
    let newer = put_split(
        &router,
        &env,
        e0,
        "default",
        "2027-02-01",
        &[(silo_a, 10_000)],
    )
    .await;
    assert_eq!(newer.status, StatusCode::CREATED, "{}", newer.text());
    assert_eq!(
        shares(&row_of(&router, &env, "2027-01-01", e0).await).len(),
        2
    );
    assert_eq!(
        shares(&row_of(&router, &env, "2027-02-01", e0).await),
        vec![(silo_a.to_string(), 10_000)]
    );

    // A default cannot start in a past month (a past month takes a month override).
    let past_default = put_split(
        &router,
        &env,
        e1,
        "default",
        "2026-09-01",
        &[(silo_a, 10_000)],
    )
    .await;
    assert_eq!(
        past_default.status,
        StatusCode::UNPROCESSABLE_ENTITY,
        "{}",
        past_default.text()
    );
    let past_month = put_split(
        &router,
        &env,
        e1,
        "month",
        "2026-09-01",
        &[(silo_a, 10_000)],
    )
    .await;
    assert_eq!(
        past_month.status,
        StatusCode::CREATED,
        "{}",
        past_month.text()
    );

    // Bulk sets the same split on many employees atomically; one bad id rejects all.
    let bulk = |ids: Vec<Uuid>| {
        req(
            Method::POST,
            "/payroll/allocations/bulk",
            Some(json!({
        "employee_ids": ids, "scope": "default", "valid_from": "2026-11-01",
            "lines": [{ "cost_center_id": silo_a, "share": 2_500 }, { "cost_center_id": silo_b, "share": 7_500 }] })),
        )
    };
    let reply = send(
        &router,
        Some(full(env.a)),
        bulk(vec![e1, e2, Uuid::now_v7()]),
    )
    .await;
    assert_eq!(reply.status, StatusCode::NOT_FOUND, "{}", reply.text());
    assert_eq!(
        row_of(&router, &env, "2026-11-01", e2).await["pending"],
        true,
        "all or nothing"
    );
    let reply = send(&router, Some(full(env.a)), bulk(vec![e1, e2])).await;
    assert_eq!(reply.status, StatusCode::CREATED, "{}", reply.text());
    for e in [e1, e2] {
        assert_eq!(
            row_of(&router, &env, "2026-11-01", e).await["source"],
            "default"
        );
    }

    // The October snapshot written when the run was recorded: one fallback month row per employee,
    // pending, and never rewritten by a later correction.
    let snapshot: i64 = sqlx::query_scalar("SELECT count(*) FROM payroll.allocations WHERE company_id = $1 AND scope = 'month' AND valid_from = '2026-10-01' AND origin <> 'user'")
        .bind(env.a).fetch_one(&env.pool).await.unwrap();
    assert_eq!(snapshot, 5);
    let pending = get_json(
        &router,
        full(env.a),
        "/payroll/allocations?competence=2026-10-01&pending=true",
    )
    .await;
    assert_eq!(data(&pending).as_array().unwrap().len(), 5);
    // An explicit month override on a snapshotted month confirms it (not pending anymore).
    let confirmed = put_split(
        &router,
        &env,
        e2,
        "month",
        "2026-10-01",
        &[(silo_a, 5_000), (silo_b, 5_000)],
    )
    .await;
    assert_eq!(
        confirmed.status,
        StatusCode::CREATED,
        "{}",
        confirmed.text()
    );
    assert_eq!(
        row_of(&router, &env, "2026-10-01", e2).await["pending"],
        false
    );
    let pending = get_json(
        &router,
        full(env.a),
        "/payroll/allocations?competence=2026-10-01&pending=true",
    )
    .await;
    assert_eq!(data(&pending).as_array().unwrap().len(), 4);
    // A change made over a division seen earlier is refused, whatever the scope of either.
    let seen = row_of(&router, &env, "2026-10-01", e2).await["allocation_id"].clone();
    let over = |expected: Value, share: i32| {
        req(
            Method::PUT,
            &format!("/payroll/allocations/{e2}"),
            Some(
                json!({ "scope": "month", "valid_from": "2026-10-01", "expected_allocation_id": expected,
                "lines": [{ "cost_center_id": silo_a, "share": share }, { "cost_center_id": silo_b, "share": 10_000 - share }] }),
            ),
        )
    };
    let saved = send(&router, Some(full(env.a)), over(seen.clone(), 5_000)).await;
    assert_eq!(saved.status, StatusCode::CREATED, "{}", saved.text());
    for stale in [seen, Value::Null] {
        let reply = send(&router, Some(full(env.a)), over(stale, 2_000)).await;
        assert_eq!(reply.status, StatusCode::CONFLICT, "{}", reply.text());
        assert!(reply.text().contains("allocation_changed"));
    }
    // The database holds exactly one live row per employee, scope and month.
    let dup: i64 = sqlx::query_scalar("SELECT count(*) FROM (SELECT 1 FROM payroll.allocations WHERE company_id = $1 AND superseded_at IS NULL GROUP BY employee_id, scope, valid_from HAVING count(*) > 1) d")
        .bind(env.a).fetch_one(&env.pool).await.unwrap();
    assert_eq!(dup, 0);
    // Every live allocation sums to 100,00%.
    let bad: i64 = sqlx::query_scalar("SELECT count(*) FROM payroll.allocations a WHERE a.company_id = $1 AND a.superseded_at IS NULL AND (SELECT coalesce(sum(share), 0) FROM payroll.allocation_shares s WHERE s.allocation_id = a.id) <> 10000")
        .bind(env.a).fetch_one(&env.pool).await.unwrap();
    assert_eq!(bad, 0);

    // Company isolation and permissions.
    assert!(
        put_split(
            &router,
            &env,
            e0,
            "default",
            "2026-11-01",
            &[(silo_a, 10_000)]
        )
        .await
        .status
        .is_success()
    );
    let other = send(&router, Some(full(env.b)), req(Method::PUT, &format!("/payroll/allocations/{e0}"),
        Some(json!({ "scope": "default", "valid_from": "2026-11-01", "lines": [{ "cost_center_id": silo_a, "share": 10_000 }] })))).await;
    assert_eq!(
        other.status,
        StatusCode::NOT_FOUND,
        "B cannot allocate A's employee to A's centre"
    );
    assert_eq!(
        get_json(
            &router,
            user(env.a, &[PS]),
            "/payroll/allocations?competence=2026-10-01"
        )
        .await
        .status,
        StatusCode::FORBIDDEN
    );
    let _ = (
        import_october,
        reported,
        rubric_id,
        Utc::now(),
        NaiveDate::MIN,
        PR,
    );
}

pub(super) async fn guide_at(
    router: &Router,
    env: &Env,
    competence: &str,
    kind: &str,
    period: Option<&str>,
    titles: &[(Uuid, &str)],
    lines: &[(Uuid, i64)],
) -> super::qa_http_tests::Reply {
    send(
        router,
        Some(full(env.a)),
        req(
            Method::POST,
            "/payroll/guides",
            Some(json!({
                "competence": competence, "guide_kind": kind, "period": period,
                "titles": titles.iter().map(|(id, role)| json!({ "title_id": id, "role": role })).collect::<Vec<_>>(),
                "lines": lines.iter().map(|(id, amount)| json!({ "revenue_code_id": id, "amount": amount })).collect::<Vec<_>>(),
            })),
        ),
    )
    .await
}
