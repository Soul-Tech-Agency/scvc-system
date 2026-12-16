use shared_kernel::{Actor, DomainError, UseCaseError};
use uuid::Uuid;

use super::get::{GetManualDiscountKindRequest, GetManualDiscountKindUseCase};
use super::list::{ListManualDiscountKindsRequest, ListManualDiscountKindsUseCase};
use super::register::{RegisterManualDiscountKindRequest, RegisterManualDiscountKindUseCase};
use super::remove::{RemoveManualDiscountKindRequest, RemoveManualDiscountKindUseCase};
use super::test_kind;
use super::update::{UpdateManualDiscountKindRequest, UpdateManualDiscountKindUseCase};
use crate::application::usecases::fixtures::{World, integration, member, owner, system};

const WRITE: &str = "discount_alias:update";
const READS: [&str; 3] = ["manual_ticket:create", "ticket:read", "discount_alias:read"];

#[derive(Clone, Copy, Debug)]
enum Route {
    List,
    Get,
    Register,
    Update,
    Remove,
}

const ROUTES: [Route; 5] = [
    Route::List,
    Route::Get,
    Route::Register,
    Route::Update,
    Route::Remove,
];

async fn call(world: &World, route: Route, actor: &Actor, id: Uuid) -> Result<(), UseCaseError> {
    let store = world.store.clone();
    match route {
        Route::List => ListManualDiscountKindsUseCase::new(store)
            .handle(actor, ListManualDiscountKindsRequest::default())
            .await
            .map(|_| ()),
        Route::Get => GetManualDiscountKindUseCase::new(store)
            .handle(actor, GetManualDiscountKindRequest { id })
            .await
            .map(|_| ()),
        Route::Register => RegisterManualDiscountKindUseCase::new(store)
            .handle(
                actor,
                RegisterManualDiscountKindRequest {
                    name: format!("Tipo {}", Uuid::now_v7()),
                    moisture: false,
                    unit: None,
                },
            )
            .await
            .map(|_| ()),
        Route::Update => UpdateManualDiscountKindUseCase::new(store)
            .handle(
                actor,
                UpdateManualDiscountKindRequest {
                    id,
                    name: Some(format!("Novo {}", Uuid::now_v7())),
                    moisture: None,
                    unit: None,
                },
            )
            .await
            .map(|_| ()),
        Route::Remove => RemoveManualDiscountKindUseCase::new(store)
            .handle(actor, RemoveManualDiscountKindRequest { id })
            .await
            .map(|_| ()),
    }
}

fn writes(route: Route) -> bool {
    matches!(route, Route::Register | Route::Update | Route::Remove)
}

async fn seeded() -> (World, Uuid) {
    let world = World::new();
    let kind = test_kind(&world.store, &owner(world.company_id), "Umidade", true).await;
    (world, kind.id())
}

#[tokio::test]
async fn the_owner_reaches_every_route_without_any_grant() {
    for route in ROUTES {
        let (world, id) = seeded().await;

        let result = call(&world, route, &owner(world.company_id), id).await;

        assert!(result.is_ok(), "{route:?}: {result:?}");
    }
}

#[tokio::test]
async fn a_member_with_exactly_the_write_permission_writes_and_never_reads() {
    for route in ROUTES {
        let (world, id) = seeded().await;
        let actor = member(world.company_id, &[WRITE]);

        let result = call(&world, route, &actor, id).await;

        if writes(route) {
            assert!(result.is_ok(), "{route:?}: {result:?}");
        } else {
            assert!(
                matches!(result, Err(UseCaseError::Forbidden(_))),
                "{route:?}: {result:?}"
            );
        }
    }
}

#[tokio::test]
async fn a_member_with_exactly_one_reading_permission_reads_and_never_writes() {
    for granted in READS {
        for route in ROUTES {
            let (world, id) = seeded().await;
            let actor = member(world.company_id, &[granted]);

            let result = call(&world, route, &actor, id).await;

            if writes(route) {
                assert!(
                    matches!(result, Err(UseCaseError::Forbidden(WRITE))),
                    "{granted} {route:?}: {result:?}"
                );
            } else {
                assert!(result.is_ok(), "{granted} {route:?}: {result:?}");
            }
        }
    }
}

#[tokio::test]
async fn a_member_without_any_related_permission_is_refused_everywhere() {
    for route in ROUTES {
        let (world, id) = seeded().await;
        let actor = member(world.company_id, &["ticket:create", "scale:read"]);

        let result = call(&world, route, &actor, id).await;

        assert!(
            matches!(result, Err(UseCaseError::Forbidden(_))),
            "{route:?}: {result:?}"
        );
    }
}

#[tokio::test]
async fn an_integration_key_is_refused_everywhere_even_with_every_permission() {
    let every = [
        WRITE,
        "manual_ticket:create",
        "ticket:read",
        "discount_alias:read",
    ];
    for route in ROUTES {
        let (world, id) = seeded().await;
        let key = integration(world.company_id, &every);

        let result = call(&world, route, &key, id).await;

        assert!(
            matches!(result, Err(UseCaseError::Forbidden("user"))),
            "{route:?}: {result:?}"
        );
        assert_eq!(world.store.discount_aliases().len(), 1);
        assert!(world.store.actions().len() <= 1);
    }
}

#[tokio::test]
async fn the_system_never_reaches_a_route() {
    for route in ROUTES {
        let (world, id) = seeded().await;

        let result = call(&world, route, &system(world.company_id), id).await;

        assert!(
            matches!(result, Err(UseCaseError::Forbidden(_))),
            "{route:?}: {result:?}"
        );
    }
}

#[tokio::test]
async fn a_refused_write_changes_nothing_and_records_nothing() {
    let (world, id) = seeded().await;
    let kinds = world.store.discount_aliases();
    let recorded = world.store.actions().len();
    for actor in [
        member(world.company_id, &READS),
        integration(world.company_id, &[WRITE]),
        system(world.company_id),
    ] {
        for route in [Route::Register, Route::Update, Route::Remove] {
            assert!(call(&world, route, &actor, id).await.is_err());
        }
    }

    assert_eq!(world.store.discount_aliases(), kinds);
    assert_eq!(world.store.actions().len(), recorded);
}

#[tokio::test]
async fn every_route_hides_a_kind_of_another_company() {
    for route in [Route::Get, Route::Update, Route::Remove] {
        let (world, id) = seeded().await;

        let result = call(&world, route, &owner(Uuid::now_v7()), id).await;

        assert!(
            matches!(result, Err(UseCaseError::NotFound("manual_discount_kind"))),
            "{route:?}: {result:?}"
        );
        assert_eq!(world.store.discount_aliases().len(), 1);
    }
}

#[tokio::test]
async fn a_name_without_a_letter_or_a_digit_is_refused_on_register_and_on_rename() {
    let (world, id) = seeded().await;
    let boss = owner(world.company_id);

    for name in ["...", "- - -", "  ///  "] {
        let created = RegisterManualDiscountKindUseCase::new(world.store.clone())
            .handle(
                &boss,
                RegisterManualDiscountKindRequest {
                    name: name.to_string(),
                    moisture: false,
                    unit: None,
                },
            )
            .await;
        let renamed = UpdateManualDiscountKindUseCase::new(world.store.clone())
            .handle(
                &boss,
                UpdateManualDiscountKindRequest {
                    id,
                    name: Some(name.to_string()),
                    moisture: None,
                    unit: None,
                },
            )
            .await;

        for result in [created.map(|_| ()), renamed.map(|_| ())] {
            match result {
                Err(UseCaseError::Domain(DomainError::Invalid { field, message })) => {
                    assert_eq!(field, "name");
                    assert_eq!(message, "Use pelo menos uma letra ou um número.");
                }
                other => panic!("{name:?}: {other:?}"),
            }
        }
    }

    assert_eq!(world.store.discount_aliases().len(), 1);
    assert_eq!(world.store.discount_aliases()[0].name(), Some("Umidade"));
    assert_eq!(world.store.actions().len(), 1);
}

#[tokio::test]
async fn renaming_to_a_taken_name_answers_the_decided_conflict_text() {
    let (world, _) = seeded().await;
    let boss = owner(world.company_id);
    let other = test_kind(&world.store, &boss, "Impureza", false).await;

    let conflict = UpdateManualDiscountKindUseCase::new(world.store.clone())
        .handle(
            &boss,
            UpdateManualDiscountKindRequest {
                id: other.id(),
                name: Some("UMIDADE".to_string()),
                moisture: None,
                unit: None,
            },
        )
        .await;

    match conflict {
        Err(UseCaseError::Conflict { code, message, .. }) => {
            assert_eq!(code, "manual_discount_kind_name_in_use");
            assert_eq!(message, "Já existe um tipo de desconto com este nome.");
        }
        other => panic!("{:?}", other.err()),
    }
}

#[tokio::test]
async fn a_kind_may_take_its_own_name_with_other_capitals_and_accents() {
    let world = World::new();
    let boss = owner(world.company_id);
    let kind = test_kind(&world.store, &boss, "Umidade", true).await;

    let renamed = UpdateManualDiscountKindUseCase::new(world.store.clone())
        .handle(
            &boss,
            UpdateManualDiscountKindRequest {
                id: kind.id(),
                name: Some("UMIDADE Ã".to_string()),
                moisture: None,
                unit: None,
            },
        )
        .await
        .unwrap();

    assert_eq!(renamed.data.kind.name(), Some("UMIDADE Ã"));
    assert_eq!(world.store.discount_aliases()[0].name(), Some("UMIDADE Ã"));
}

#[tokio::test]
async fn a_second_removal_of_the_same_kind_is_not_found_and_records_once() {
    let (world, id) = seeded().await;
    let boss = owner(world.company_id);
    let remove = RemoveManualDiscountKindUseCase::new(world.store.clone());

    assert!(
        remove
            .handle(&boss, RemoveManualDiscountKindRequest { id })
            .await
            .is_ok()
    );
    let again = remove
        .handle(&boss, RemoveManualDiscountKindRequest { id })
        .await;

    assert!(matches!(
        again,
        Err(UseCaseError::NotFound("manual_discount_kind"))
    ));
    assert_eq!(world.store.actions().len(), 2);
}

#[tokio::test]
async fn the_list_refuses_pages_out_of_bounds_and_cuts_by_the_page() {
    let world = World::new();
    let boss = owner(world.company_id);
    for name in ["Ardidos", "Brotados", "Chochos"] {
        test_kind(&world.store, &boss, name, false).await;
    }
    let usecase = ListManualDiscountKindsUseCase::new(world.store.clone());
    let list = |page: Option<u32>, per_page: Option<u32>| {
        usecase.handle(
            &boss,
            ListManualDiscountKindsRequest {
                page,
                per_page,
                ..ListManualDiscountKindsRequest::default()
            },
        )
    };

    for (page, per_page, field) in [
        (Some(0), None, "page"),
        (None, Some(0), "per_page"),
        (None, Some(101), "per_page"),
    ] {
        match list(page, per_page).await {
            Err(UseCaseError::Domain(DomainError::Invalid { field: found, .. })) => {
                assert_eq!(found, field)
            }
            other => panic!("{field}: {:?}", other.err()),
        }
    }
    let widest = list(None, Some(100)).await.unwrap();
    let second = list(Some(2), Some(2)).await.unwrap();
    let beyond = list(Some(3), Some(2)).await.unwrap();

    assert_eq!(widest.data.len(), 3);
    assert_eq!(second.data.len(), 1);
    assert_eq!(second.data[0].kind.name(), Some("Chochos"));
    assert_eq!(second.meta.total, 3);
    assert!(beyond.data.is_empty());
}

#[tokio::test]
async fn a_search_that_matches_nothing_answers_an_empty_page() {
    let (world, _) = seeded().await;

    let found = ListManualDiscountKindsUseCase::new(world.store.clone())
        .handle(
            &owner(world.company_id),
            ListManualDiscountKindsRequest {
                search: Some("zzz".to_string()),
                ..ListManualDiscountKindsRequest::default()
            },
        )
        .await
        .unwrap();

    assert!(found.data.is_empty());
    assert_eq!(found.meta.total, 0);
}
