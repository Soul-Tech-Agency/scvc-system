use std::sync::Arc;

use chrono::Utc;
use uuid::Uuid;

use super::record::{RecordGuideRequest, RecordGuideUseCase};
use super::remove::{RemoveGuideRequest, RemoveGuideUseCase};
use super::update::{UpdateGuideRequest, UpdateGuideUseCase};
use super::{LineRequest, TitleRequest};
use crate::application::ports::fakes::FakeDirectories;
use crate::application::ports::finance_directory::FinanceTitle;
use crate::application::usecases::fixtures::{
    World, conflict_code, folha, forbidden, member, rule_code,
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
        .title(world.company_id, title(personnel, 36_691, true))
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
    let directories: Arc<FakeDirectories> = setup.world.directories();
    RecordGuideUseCase::new(
        setup.world.store.clone(),
        setup.world.store.clone(),
        directories,
    )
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
                amount: 36_691,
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
    let update = UpdateGuideUseCase::new(
        setup.world.store.clone(),
        setup.world.store.clone(),
        setup.world.directories(),
    );

    let updated = update
        .handle(
            &actor,
            UpdateGuideRequest {
                id: guide.id(),
                version: 1,
                titles: None,
                lines: Some(vec![LineRequest {
                    revenue_code_id: setup.terceiros,
                    amount: 36_692,
                }]),
            },
        )
        .await
        .unwrap()
        .data;
    assert_eq!(updated.version(), 2);
    assert_eq!(updated.lines()[0].amount, 36_692);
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
