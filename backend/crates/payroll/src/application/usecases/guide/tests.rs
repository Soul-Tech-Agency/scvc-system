use chrono::Utc;
use shared_kernel::Actor;
use uuid::Uuid;

use super::payables::{ListGuidePayablesRequest, ListGuidePayablesUseCase};
use super::record::{RecordGuideRequest, RecordGuideUseCase};
use super::remove::{RemoveGuideRequest, RemoveGuideUseCase};
use super::update::{UpdateGuideRequest, UpdateGuideUseCase};
use super::{LineRequest, TitleRequest};
use crate::application::ports::finance_directory::{FinancePayment, FinanceTitle, PaymentKind};
use crate::application::usecases::fixtures::{
    World, closed_month, conflict_code, folha, forbidden, member, rule_code,
};
use crate::enterprise::entities::revenue_code::RevenueCode;
use crate::enterprise::value_objects::kinds::GuideComponent;

pub fn title(id: Uuid, total: i64, payroll: bool) -> FinanceTitle {
    FinanceTitle {
        id,
        total,
        category_is_payroll: payroll,
        payee_partner_id: None,
        due_on: "2026-11-20".parse().unwrap(),
        removed: false,
    }
}

struct Setup {
    world: World,
    personnel: Uuid,
    funrural: Uuid,
    wrong: Uuid,
    terceiros: Uuid,
    funrural_code: Uuid,
}

fn setup() -> Setup {
    let mut world = World::farm();
    let (personnel, funrural, wrong) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
    world.directories = world
        .directories
        .clone()
        .title(world.company_id, title(personnel, 40_903, true))
        .title(world.company_id, title(funrural, 50_000, false))
        .title(world.company_id, title(wrong, 10_000, true));
    let terceiros = RevenueCode::new(
        world.company_id,
        "1082",
        "Fictício terceiros",
        GuideComponent::ThirdParties,
        Utc::now(),
    )
    .unwrap();
    let funrural_code = RevenueCode::new(
        world.company_id,
        "2985",
        "Fictício Funrural",
        GuideComponent::FunruralProduction,
        Utc::now(),
    )
    .unwrap();
    let (terceiros_id, funrural_id) = (terceiros.id(), funrural_code.id());
    world.store.put_revenue_code(terceiros);
    world.store.put_revenue_code(funrural_code);
    Setup {
        world,
        personnel,
        funrural,
        wrong,
        terceiros: terceiros_id,
        funrural_code: funrural_id,
    }
}

fn record(setup: &Setup) -> RecordGuideUseCase {
    RecordGuideUseCase::new(setup.world.store.clone(), setup.world.payables())
}

fn darf(setup: &Setup, titles: Vec<(Uuid, &str)>) -> RecordGuideRequest {
    RecordGuideRequest {
        competence: "2026-10-01".parse().unwrap(),
        guide_kind: "dctfweb_darf".to_string(),
        period: None,
        titles: titles
            .into_iter()
            .map(|(title_id, role)| TitleRequest {
                title_id,
                role: role.to_string(),
            })
            .collect(),
        lines: vec![
            LineRequest {
                revenue_code_id: setup.terceiros,
                amount: 40_903,
            },
            LineRequest {
                revenue_code_id: setup.funrural_code,
                amount: 50_000,
            },
        ],
    }
}

#[tokio::test]
async fn a_darf_links_the_personnel_and_the_funrural_payables_by_role() {
    let setup = setup();
    let actor = folha(setup.world.company_id);

    let guide = record(&setup)
        .handle(
            &actor,
            darf(
                &setup,
                vec![
                    (setup.personnel, "personnel"),
                    (setup.funrural, "funrural_production"),
                ],
            ),
        )
        .await
        .unwrap()
        .data;

    assert_eq!(guide.titles().len(), 2);
    assert_eq!(guide.lines().len(), 2);
    assert_eq!(setup.world.store.action_names(), ["payroll.guide.link"]);
    assert_eq!(
        conflict_code(
            record(&setup)
                .handle(&actor, darf(&setup, vec![(setup.personnel, "personnel")]))
                .await
                .map(|response| response.data)
        ),
        "title_linked"
    );
}

#[tokio::test]
async fn linking_titles_needs_title_read_so_ids_reveal_nothing() {
    let setup = setup();
    let without = member(
        setup.world.company_id,
        &["payroll:read", "payroll:create", "payroll:update"],
    );

    for title in [setup.personnel, Uuid::now_v7()] {
        assert_eq!(
            forbidden(
                record(&setup)
                    .handle(&without, darf(&setup, vec![(title, "personnel")]))
                    .await
                    .map(|response| response.data)
            ),
            "title:read"
        );
    }
    assert!(setup.world.store.action_names().is_empty());
}

#[tokio::test]
async fn categories_must_match_the_roles_and_titles_must_exist() {
    let setup = setup();
    let actor = folha(setup.world.company_id);

    assert_eq!(
        rule_code(
            record(&setup)
                .handle(&actor, darf(&setup, vec![(setup.funrural, "personnel")]))
                .await
                .map(|r| r.data)
        ),
        "guide_category_not_payroll"
    );
    assert_eq!(
        rule_code(
            record(&setup)
                .handle(
                    &actor,
                    darf(&setup, vec![(setup.wrong, "funrural_production")])
                )
                .await
                .map(|r| r.data)
        ),
        "guide_category_payroll"
    );
    assert!(matches!(
        record(&setup)
            .handle(&actor, darf(&setup, vec![(Uuid::now_v7(), "personnel")]))
            .await,
        Err(shared_kernel::UseCaseError::NotFound("title"))
    ));
    let mut foreign_code = darf(&setup, vec![(setup.personnel, "personnel")]);
    foreign_code.lines[0].revenue_code_id = Uuid::now_v7();
    assert!(matches!(
        record(&setup).handle(&actor, foreign_code).await,
        Err(shared_kernel::UseCaseError::NotFound("revenue_code"))
    ));
    assert_eq!(
        forbidden(
            record(&setup)
                .handle(
                    &member(setup.world.company_id, &["payroll:read"]),
                    darf(&setup, vec![(setup.personnel, "personnel")])
                )
                .await
                .map(|r| r.data)
        ),
        "payroll:create"
    );
}

#[tokio::test]
async fn an_update_bumps_the_version_and_removing_releases_the_titles() {
    let setup = setup();
    let actor = folha(setup.world.company_id);
    let guide = record(&setup)
        .handle(&actor, darf(&setup, vec![(setup.personnel, "personnel")]))
        .await
        .unwrap()
        .data;
    let update = UpdateGuideUseCase::new(setup.world.store.clone(), setup.world.payables());

    let updated = update
        .handle(
            &actor,
            UpdateGuideRequest {
                id: guide.id(),
                version: 1,
                titles: None,
                lines: Some(vec![LineRequest {
                    revenue_code_id: setup.terceiros,
                    amount: 40_904,
                }]),
            },
        )
        .await
        .unwrap()
        .data;
    assert_eq!(updated.version(), 2);
    assert_eq!(updated.lines()[0].amount, 40_904);
    assert_eq!(
        conflict_code(
            update
                .handle(
                    &actor,
                    UpdateGuideRequest {
                        id: guide.id(),
                        version: 1,
                        titles: None,
                        lines: None
                    }
                )
                .await
                .map(|r| r.data)
        ),
        "payroll.guides"
    );

    RemoveGuideUseCase::new(setup.world.store.clone())
        .handle(
            &actor,
            RemoveGuideRequest {
                id: guide.id(),
                version: 2,
            },
        )
        .await
        .unwrap();
    record(&setup)
        .handle(&actor, darf(&setup, vec![(setup.personnel, "personnel")]))
        .await
        .unwrap();
}

/// Bills of October's competência: the tax agency's and the ones the accountant must not see.
struct Bills {
    setup: Setup,
    agency: Uuid,
    without_payee: Uuid,
    person: Uuid,
}

fn bills() -> Bills {
    let mut setup = setup();
    let company_id = setup.world.company_id;
    let (agency, person, driver, hired) = (
        Uuid::now_v7(),
        Uuid::now_v7(),
        Uuid::now_v7(),
        Uuid::now_v7(),
    );
    let bill = |payee: Uuid, due_on: &str| FinanceTitle {
        payee_partner_id: Some(payee),
        due_on: due_on.parse().unwrap(),
        ..title(Uuid::now_v7(), 40_903, true)
    };
    let (agency_bill, person_bill) = (bill(agency, "2026-11-20"), bill(person, "2026-11-21"));
    let ids = (agency_bill.id, person_bill.id);
    let mut directories = setup
        .world
        .directories
        .clone()
        .partner(company_id, agency, "11444777000161", "Receita Fictícia")
        .partner(company_id, person, "39053344705", "Pessoa Fictícia")
        .partner(company_id, driver, "11222333000181", "Prestador Fictício")
        .partner(company_id, hired, "11222333000262", "PJ Fictício")
        .employee(company_id, Uuid::now_v7(), hired)
        .payment(
            company_id,
            FinancePayment {
                id: Uuid::now_v7(),
                partner_id: driver,
                kind: PaymentKind::Salary,
                reference_month: "2026-10-01".parse().unwrap(),
                amount: 300_000,
                paid: 0,
                due_on: "2026-11-06".parse().unwrap(),
                canceled: false,
                adjustment_of: None,
            },
        );
    for unseen in [
        bill(driver, "2026-11-06"),
        bill(hired, "2026-11-06"),
        bill(agency, "2026-09-30"),
        bill(agency, "2027-02-02"),
    ] {
        directories = directories.title(company_id, unseen);
    }
    setup.world.directories = directories
        .title(company_id, agency_bill)
        .title(company_id, person_bill);
    Bills {
        without_payee: setup.personnel,
        agency: ids.0,
        person: ids.1,
        setup,
    }
}

async fn offered(bills: &Bills, actor: &Actor) -> Vec<Uuid> {
    ListGuidePayablesUseCase::new(bills.setup.world.payables())
        .handle(
            actor,
            ListGuidePayablesRequest {
                competence: "2026-10-01".parse().unwrap(),
            },
        )
        .await
        .unwrap()
        .data
        .into_iter()
        .map(|payable| payable.id)
        .collect()
}

/// FOL F13: the accountant sees only what a guide can be.
#[tokio::test]
async fn the_accountant_is_offered_only_the_bills_of_a_payee_with_a_cnpj() {
    let bills = bills();
    let company_id = bills.setup.world.company_id;

    let accountant = offered(&bills, &member(company_id, &["payroll_guide:manage"])).await;
    let with_the_titles = offered(
        &bills,
        &member(company_id, &["payroll_guide:manage", "title:read"]),
    )
    .await;
    let mut reader = offered(&bills, &folha(company_id)).await;

    assert_eq!(accountant, [bills.agency]);
    assert_eq!(with_the_titles, [bills.agency], "a CPF needs payroll:read");
    reader.retain(|id| *id != bills.setup.wrong);
    assert_eq!(reader.len(), 3);
    for id in [bills.agency, bills.person, bills.without_payee] {
        assert!(reader.contains(&id));
    }
}

#[tokio::test]
async fn the_bills_need_the_guide_permission_or_the_payroll_with_the_titles() {
    let bills = bills();
    let list = |granted: &'static [&'static str]| {
        let usecase = ListGuidePayablesUseCase::new(bills.setup.world.payables());
        let actor = member(bills.setup.world.company_id, granted);
        async move {
            usecase
                .handle(
                    &actor,
                    ListGuidePayablesRequest {
                        competence: "2026-10-01".parse().unwrap(),
                    },
                )
                .await
                .map(|response| response.data)
        }
    };

    assert_eq!(forbidden(list(&["title:read"]).await), "payroll:read");
    assert_eq!(forbidden(list(&["payroll:read"]).await), "title:read");
}

#[tokio::test]
async fn the_accountant_records_edits_and_removes_a_guide_alone() {
    let bills = bills();
    let setup = &bills.setup;
    let accountant = member(setup.world.company_id, &["payroll_guide:manage"]);

    let guide = record(setup)
        .handle(&accountant, darf(setup, vec![(bills.agency, "personnel")]))
        .await
        .unwrap()
        .data;
    assert!(
        offered(&bills, &accountant).await.is_empty(),
        "a linked bill leaves the list"
    );
    let updated = UpdateGuideUseCase::new(setup.world.store.clone(), setup.world.payables())
        .handle(
            &accountant,
            UpdateGuideRequest {
                id: guide.id(),
                version: 1,
                titles: Some(vec![TitleRequest {
                    title_id: bills.agency,
                    role: "personnel".to_string(),
                }]),
                lines: Some(vec![LineRequest {
                    revenue_code_id: setup.terceiros,
                    amount: 40_904,
                }]),
            },
        )
        .await
        .unwrap()
        .data;
    RemoveGuideUseCase::new(setup.world.store.clone())
        .handle(
            &accountant,
            RemoveGuideRequest {
                id: guide.id(),
                version: updated.version(),
            },
        )
        .await
        .unwrap();

    let actions = setup.world.store.actions();
    assert_eq!(actions.len(), 3);
    for action in actions {
        assert_eq!(action.read_permission.as_deref(), Some("payroll:read"));
        assert_eq!(action.personal_fields, ["/lines"]);
    }
}

#[tokio::test]
async fn a_bill_the_accountant_is_not_offered_answers_as_a_missing_one() {
    let bills = bills();
    let granted: [&[&str]; 2] = [
        &["payroll_guide:manage"],
        &["payroll_guide:manage", "title:read"],
    ];

    for permissions in granted {
        let accountant = member(bills.setup.world.company_id, permissions);
        for title in [bills.person, bills.without_payee, Uuid::now_v7()] {
            assert!(matches!(
                record(&bills.setup)
                    .handle(&accountant, darf(&bills.setup, vec![(title, "personnel")]))
                    .await,
                Err(shared_kernel::UseCaseError::NotFound("title"))
            ));
        }
    }
    assert!(bills.setup.world.store.action_names().is_empty());
}

#[tokio::test]
async fn a_guide_of_a_closed_month_is_not_recorded_changed_or_removed_until_it_reopens() {
    let setup = setup();
    let company_id = setup.world.company_id;
    let actor = folha(company_id);
    let store = &setup.world.store;
    let month = "2026-10-01".parse().unwrap();
    let link = || darf(&setup, vec![(setup.personnel, "personnel")]);
    let update = |id| UpdateGuideRequest {
        id,
        version: 1,
        titles: None,
        lines: None,
    };
    let remove = |id| RemoveGuideRequest { id, version: 1 };
    let updates = UpdateGuideUseCase::new(store.clone(), setup.world.payables());
    let removals = RemoveGuideUseCase::new(store.clone());

    store.closed_months.close(company_id, month);
    let recorded = record(&setup).handle(&actor, link()).await;
    assert_eq!(
        closed_month(recorded.map(|response| response.data)),
        "2026-10-01"
    );
    assert!(store.guides.lock().unwrap().is_empty());

    store.closed_months.reopen(company_id, month);
    let id = record(&setup)
        .handle(&actor, link())
        .await
        .unwrap()
        .data
        .id();
    store.closed_months.close(company_id, month);
    let updated = updates.handle(&actor, update(id)).await;
    assert_eq!(
        closed_month(updated.map(|response| response.data)),
        "2026-10-01"
    );
    let removed = removals.handle(&actor, remove(id)).await;
    assert_eq!(closed_month(removed.map(|_| ())), "2026-10-01");
    assert_eq!(store.action_names(), ["payroll.guide.link"]);

    store.closed_months.reopen(company_id, month);
    removals.handle(&actor, remove(id)).await.unwrap();
}
