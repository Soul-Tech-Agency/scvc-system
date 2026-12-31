use chrono::Duration;
use rust_decimal::Decimal;
use shared_kernel::events::TicketStockRequested;
use shared_kernel::value_objects::PartnerType;
use shared_kernel::{Actor, DomainError, UseCaseError};
use uuid::Uuid;

use super::covering_exits::{
    ListCoveringExitsRequest, ListCoveringExitsResponse, ListCoveringExitsUseCase,
};
use super::mark_do_not_post::{MarkDoNotPostRequest, MarkDoNotPostUseCase};
use super::register::RegisterTicketRequest;
use super::undo_do_not_post::{UndoDoNotPostRequest, UndoDoNotPostUseCase};
use crate::application::repositories::traits::ticket_repository::CoveringExit;
use crate::application::usecases::fixtures::{World, integration, member, owner};
use crate::enterprise::entities::ticket::Ticket;
use crate::enterprise::value_objects::do_not_post::CoveringExitKind;
use crate::enterprise::value_objects::participant_link::ParticipantLink;
use crate::enterprise::value_objects::stock_status::StockStatus;

fn own_stock() -> World {
    let world = World::new().linked();
    let producer = world.alias_of(PartnerType::Producer, "15").id();
    world.store.update_participant_alias(producer, |alias| {
        alias.relink(ParticipantLink::OwnStock).unwrap();
    });
    world
}

/// An outbound ticket of 30.000 kg refused by the stock.
async fn refused(world: &World, external_id: &str, scale_code: &str) -> Ticket {
    let ticket = world
        .import_request(RegisterTicketRequest {
            external_id: external_id.to_string(),
            scale_code: scale_code.to_string(),
            direction: "outbound".to_string(),
            gross_weight_kg: 45_540,
            ..world.request()
        })
        .await;
    world.store.update_ticket(ticket.id(), |ticket| {
        assert!(ticket.record_rejected("insufficient_stock"));
    });
    world.store.forget_writes();
    world.store.ticket(ticket.id()).unwrap()
}

fn exit(world: &World, kilograms: i64, days_before: i64) -> Uuid {
    let id = Uuid::now_v7();
    world.store.add_exit(CoveringExit {
        kind: CoveringExitKind::Movement,
        id,
        product_id: world.soybean,
        partner_id: Some(world.joao),
        occurred_at: world.request().second_weighing_at - Duration::days(days_before),
        quantity_grams: kilograms * 1000,
        code: None,
        covers: Vec::new(),
    });
    id
}

fn request(ticket: &Ticket, exit: Uuid) -> MarkDoNotPostRequest {
    MarkDoNotPostRequest {
        id: ticket.id(),
        exit: Some((CoveringExitKind::Movement, exit)),
        reason: "Venda digitada antes".to_string(),
        confirmed_difference_kg: None,
        moved_from: None,
    }
}

async fn mark(
    world: &World,
    actor: &Actor,
    request: MarkDoNotPostRequest,
) -> Result<Ticket, UseCaseError> {
    MarkDoNotPostUseCase::new(world.store.clone(), world.sources())
        .handle(actor, request)
        .await
        .map(|response| response.data)
}

async fn undo(
    world: &World,
    actor: &Actor,
    id: Uuid,
    reason: &str,
) -> Result<Ticket, UseCaseError> {
    UndoDoNotPostUseCase::new(world.store.clone(), world.sources())
        .handle(
            actor,
            UndoDoNotPostRequest {
                id,
                reason: reason.to_string(),
            },
        )
        .await
        .map(|response| response.data)
}

async fn exits(
    world: &World,
    actor: &Actor,
    id: Uuid,
) -> Result<ListCoveringExitsResponse, UseCaseError> {
    ListCoveringExitsUseCase::new(world.store.clone(), world.sources())
        .handle(actor, ListCoveringExitsRequest { id })
        .await
}

fn refusal<T>(result: Result<T, UseCaseError>) -> (&'static str, String) {
    match result {
        Err(UseCaseError::Domain(DomainError::Rule { code, message })) => (code, message),
        Err(UseCaseError::Detailed(refusal)) => (refusal.code, refusal.message),
        Err(other) => panic!("expected a rule, got {other:?}"),
        Ok(_) => panic!("expected a rule, got Ok"),
    }
}

#[tokio::test]
async fn only_a_person_with_the_permission_in_the_company_lists_marks_and_undoes() {
    let world = own_stock();
    let ticket = refused(&world, "9001", "1234").await;
    let exit = exit(&world, 30_000, 0);
    let company_id = world.company_id;
    let reader = member(company_id, &["ticket:read"]);
    let key = integration(company_id, &["ticket:read", "ticket:update"]);
    let stranger = owner(Uuid::now_v7());

    for actor in [&reader, &key] {
        assert!(matches!(
            exits(&world, actor, ticket.id()).await,
            Err(UseCaseError::Forbidden(_))
        ));
        assert!(matches!(
            mark(&world, actor, request(&ticket, exit)).await,
            Err(UseCaseError::Forbidden(_))
        ));
        assert!(matches!(
            undo(&world, actor, ticket.id(), "Era outra carga").await,
            Err(UseCaseError::Forbidden(_))
        ));
    }
    assert!(matches!(
        exits(&world, &stranger, ticket.id()).await,
        Err(UseCaseError::NotFound("ticket"))
    ));
    assert!(matches!(
        mark(&world, &stranger, request(&ticket, exit)).await,
        Err(UseCaseError::NotFound("ticket"))
    ));
    assert!(matches!(
        undo(&world, &stranger, ticket.id(), "Era outra carga").await,
        Err(UseCaseError::NotFound("ticket"))
    ));
    assert!(world.store.actions().is_empty());

    let person = member(company_id, &["ticket:update"]);
    assert!(matches!(
        exits(&world, &person, ticket.id()).await,
        Err(UseCaseError::Forbidden("ticket:read"))
    ));
    let marked = mark(&world, &person, request(&ticket, exit)).await.unwrap();
    assert_eq!(marked.stock().status(), StockStatus::Skipped);
    assert_eq!(
        marked.stock().mark().map(|mark| mark.user_id),
        person.user_id()
    );
    assert!(world.store.events().is_empty());
}

#[tokio::test]
async fn the_mark_and_its_undoing_are_audited_with_the_reasons_as_personal_fields() {
    let world = own_stock();
    let ticket = refused(&world, "9001", "1234").await;
    let exit = exit(&world, 29_500, 0);
    let actor = owner(world.company_id);

    mark(
        &world,
        &actor,
        MarkDoNotPostRequest {
            confirmed_difference_kg: Some(Decimal::new(500, 0)),
            ..request(&ticket, exit)
        },
    )
    .await
    .unwrap();
    let undone = undo(&world, &actor, ticket.id(), "Era outra carga")
        .await
        .unwrap();

    assert_eq!(undone.stock().status(), StockStatus::Requested);
    assert_eq!(world.store.published::<TicketStockRequested>().len(), 1);
    let actions = world.store.actions();
    let names: Vec<_> = actions
        .iter()
        .map(|action| action.action.as_str())
        .collect();
    assert_eq!(
        names,
        [
            "weighing.ticket.do_not_post",
            "weighing.ticket.do_not_post_undone"
        ]
    );
    let after = actions[0].after.as_ref().unwrap();
    assert_eq!(after["do_not_post"]["covered_by_id"], exit.to_string());
    assert_eq!(after["do_not_post"]["reason"], "Venda digitada antes");
    assert_eq!(after["do_not_post"]["difference_kg"], "500");
    assert_eq!(after["exit_quantity_kg"], "29500");
    assert_eq!(actions[0].personal_fields, ["/do_not_post/reason"]);
    let after = actions[1].after.as_ref().unwrap();
    assert!(after["do_not_post"].is_null());
    assert_eq!(after["undo_reason"], "Era outra carga");
    assert_eq!(
        actions[1].personal_fields,
        ["/do_not_post/reason", "/undo_reason"]
    );
}

#[tokio::test]
async fn an_exit_must_be_chosen_and_the_message_says_when_there_is_none() {
    let world = own_stock();
    let ticket = refused(&world, "9001", "1234").await;
    let actor = owner(world.company_id);
    let without = || MarkDoNotPostRequest {
        exit: None,
        ..request(&ticket, Uuid::nil())
    };

    let (code, message) = refusal(mark(&world, &actor, without()).await);
    assert_eq!(code, "covering_exit_required");
    assert_eq!(
        message,
        "Não há saída lançada à mão para esta carga. Lance o ticket no estoque."
    );
    exit(&world, 30_000, 0);
    let (code, message) = refusal(mark(&world, &actor, without()).await);
    assert_eq!(code, "covering_exit_required");
    assert_eq!(message, "Escolha a saída já lançada desta carga.");
    let unknown = refusal(mark(&world, &actor, request(&ticket, Uuid::now_v7())).await);
    assert_eq!(unknown.0, "covering_exit_required");
    assert!(world.store.actions().is_empty());
}

#[tokio::test]
async fn different_weights_need_the_confirmation() {
    let world = own_stock();
    let ticket = refused(&world, "9001", "1234").await;
    let actor = owner(world.company_id);
    let lighter = exit(&world, 29_500, 0);
    let heavier = exit(&world, 31_000, 0);

    let (code, more) = refusal(mark(&world, &actor, request(&ticket, lighter)).await);
    assert_eq!(code, "covering_exit_difference");
    assert_eq!(
        more,
        "O ticket tem 500,00 kg a mais que a saída digitada. O estoque fica com o que foi digitado."
    );
    let (_, less) = refusal(mark(&world, &actor, request(&ticket, heavier)).await);
    assert_eq!(
        less,
        "O ticket tem 1.000,00 kg a menos que a saída digitada. O estoque fica com o que foi digitado."
    );

    let marked = mark(
        &world,
        &actor,
        MarkDoNotPostRequest {
            confirmed_difference_kg: Some(Decimal::new(500, 0)),
            ..request(&ticket, lighter)
        },
    )
    .await
    .unwrap();
    assert_eq!(marked.covered_difference_grams(), Some(500_000));
}

#[tokio::test]
async fn one_exit_covers_tickets_until_nothing_is_left() {
    let world = own_stock();
    let actor = owner(world.company_id);
    let exit = exit(&world, 60_000, 0);
    let first = refused(&world, "9001", "1234").await;
    let second = refused(&world, "9002", "1235").await;
    let third = refused(&world, "9003", "1236").await;

    mark(
        &world,
        &actor,
        MarkDoNotPostRequest {
            confirmed_difference_kg: Some(Decimal::new(-30_000, 0)),
            ..request(&first, exit)
        },
    )
    .await
    .unwrap();
    let listed = exits(&world, &actor, second.id()).await.unwrap();
    assert_eq!(listed.data[0].free_grams, 30_000_000);
    assert_eq!(listed.data[0].exit.covers[0].scale_code, "1234");
    assert_eq!(listed.partners[&world.joao], "João da Silva");
    mark(&world, &actor, request(&second, exit)).await.unwrap();

    let (code, message) = refusal(mark(&world, &actor, request(&third, exit)).await);
    assert_eq!(code, "covering_exit_used");
    assert_eq!(
        message,
        "Esta saída já cobre outros tickets e não tem mais quantidade. Escolha outra saída."
    );
    assert!(
        exits(&world, &actor, third.id())
            .await
            .unwrap()
            .data
            .is_empty()
    );
}

#[tokio::test]
async fn the_reason_is_required_to_mark_and_to_undo() {
    let world = own_stock();
    let ticket = refused(&world, "9001", "1234").await;
    let exit = exit(&world, 30_000, 0);
    let actor = owner(world.company_id);
    let invalid = |result: Result<Ticket, UseCaseError>| {
        matches!(
            result,
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "reason",
                ..
            }))
        )
    };
    let too_long = "a".repeat(10_001);

    for reason in ["", " ab ", too_long.as_str()] {
        let request = MarkDoNotPostRequest {
            reason: reason.to_string(),
            ..request(&ticket, exit)
        };
        assert!(invalid(mark(&world, &actor, request).await));
    }
    mark(&world, &actor, request(&ticket, exit)).await.unwrap();
    assert!(invalid(undo(&world, &actor, ticket.id(), "").await));
}

#[tokio::test]
async fn a_ticket_in_the_stock_or_already_marked_is_refused() {
    let world = own_stock();
    let ticket = refused(&world, "9001", "1234").await;
    let exit = exit(&world, 60_000, 0);
    let actor = owner(world.company_id);
    let not_marked = refusal(undo(&world, &actor, ticket.id(), "Era outra carga").await);
    assert_eq!(not_marked.0, "ticket_not_marked");
    let confirmed = || MarkDoNotPostRequest {
        confirmed_difference_kg: Some(Decimal::new(-30_000, 0)),
        ..request(&ticket, exit)
    };
    mark(&world, &actor, confirmed()).await.unwrap();

    let again = refusal(mark(&world, &actor, confirmed()).await);
    assert_eq!(again.0, "ticket_not_markable");

    let sent = undo(&world, &actor, ticket.id(), "Era outra carga")
        .await
        .unwrap();
    assert_eq!(sent.stock().status(), StockStatus::Requested);
    let listed = exits(&world, &actor, ticket.id()).await.unwrap();
    assert_eq!(listed.data[0].exit.id, exit);
    let (code, message) = refusal(mark(&world, &actor, confirmed()).await);
    assert_eq!(code, "ticket_in_stock");
    assert_eq!(
        message,
        "Desfaça o lançamento do ticket no estoque antes de marcar «Não lançar»."
    );
}

#[tokio::test]
async fn the_exit_moves_only_from_a_ticket_of_the_load_deleted_at_the_scale() {
    let world = own_stock();
    let actor = owner(world.company_id);
    let covering = exit(&world, 30_000, 5);
    exit(&world, 40_000, 0);
    let deleted = refused(&world, "9001", "1234").await;
    mark(&world, &actor, request(&deleted, covering))
        .await
        .unwrap();
    let again = refused(&world, "9002", "1240").await;
    let moving = || MarkDoNotPostRequest {
        moved_from: Some(deleted.id()),
        ..request(&again, covering)
    };

    let (code, message) = refusal(mark(&world, &actor, moving()).await);
    assert_eq!(code, "exit_not_movable");
    assert_eq!(
        message,
        "O ticket 1234 ainda existe na balança e fica com a saída dele. Escolha outra saída ou lance este ticket."
    );
    assert_eq!(
        exits(&world, &actor, again.id()).await.unwrap().data.len(),
        1
    );

    world.detect_removal(deleted.id());
    let listed = exits(&world, &actor, again.id()).await.unwrap().data;
    assert_eq!(listed.len(), 2);
    assert_eq!(listed[0].exit.id, covering);
    assert_eq!(listed[0].moved_from, Some(deleted.id()));
    assert_eq!(listed[0].free_grams, 30_000_000);
    let without = refusal(mark(&world, &actor, request(&again, covering)).await);
    assert_eq!(without.0, "covering_exit_used");

    let marked = mark(&world, &actor, moving()).await.unwrap();

    assert_eq!(
        marked.stock().mark().map(|mark| mark.covered_by_id),
        Some(covering)
    );
    let freed = world.store.ticket(deleted.id()).unwrap();
    assert_eq!(freed.stock().mark(), None);
    assert_eq!(freed.stock().status(), StockStatus::AwaitingLinks);
    let actions = world.store.actions();
    assert_eq!(actions.len(), 2);
    assert_eq!(actions[0].entity_id, marked.id());
    assert_eq!(actions[1].entity_id, freed.id());
    assert_eq!(actions[1].action, "weighing.ticket.do_not_post_moved");
    for action in &actions {
        assert_eq!(
            action.after.as_ref().unwrap()["note"],
            "A saída passou para o ticket 1240"
        );
    }
}

#[tokio::test]
async fn undoing_the_mark_of_a_ticket_deleted_at_the_scale_posts_nothing() {
    let world = own_stock();
    let ticket = refused(&world, "9001", "1234").await;
    let exit = exit(&world, 30_000, 0);
    let actor = owner(world.company_id);
    mark(&world, &actor, request(&ticket, exit)).await.unwrap();
    world.detect_removal(ticket.id());

    let undone = undo(&world, &actor, ticket.id(), "Era outra carga")
        .await
        .unwrap();

    assert_eq!(undone.stock().mark(), None);
    assert_eq!(undone.stock().status(), StockStatus::AwaitingLinks);
    assert!(world.store.published::<TicketStockRequested>().is_empty());
}

#[tokio::test]
async fn a_mark_without_an_exit_says_when_every_exit_is_used() {
    let world = own_stock();
    let first = refused(&world, "9001", "1234").await;
    let second = refused(&world, "9002", "1235").await;
    let actor = owner(world.company_id);
    let exit = exit(&world, 30_000, 0);
    mark(&world, &actor, request(&first, exit)).await.unwrap();

    let (code, message) = refusal(
        mark(
            &world,
            &actor,
            MarkDoNotPostRequest {
                exit: None,
                ..request(&second, exit)
            },
        )
        .await,
    );

    assert_eq!(code, "covering_exit_required");
    assert_eq!(
        message,
        "As saídas lançadas à mão mais próximas desta carga já cobrem outros tickets e não têm mais quantidade."
    );
}

#[tokio::test]
async fn weights_the_scale_sent_again_need_the_new_difference() {
    let world = own_stock();
    let ticket = refused(&world, "9001", "1234").await;
    let actor = owner(world.company_id);
    let exit = exit(&world, 29_500, 0);
    let seeing = |kilograms: i64| MarkDoNotPostRequest {
        confirmed_difference_kg: Some(Decimal::new(kilograms, 0)),
        ..request(&ticket, exit)
    };

    let resent = world
        .import_request(RegisterTicketRequest {
            direction: "outbound".to_string(),
            scale_code: "1234".to_string(),
            gross_weight_kg: 45_640,
            ..world.request()
        })
        .await;
    world.store.forget_writes();
    let (code, message) = refusal(mark(&world, &actor, seeing(500)).await);

    assert_eq!(resent.id(), ticket.id());
    assert_eq!(resent.final_weight_grams(), 30_100_000);
    assert_eq!(code, "covering_exit_difference");
    assert_eq!(
        message,
        "O ticket tem 600,00 kg a mais que a saída digitada. O estoque fica com o que foi digitado."
    );
    assert!(world.store.actions().is_empty());
    let marked = mark(&world, &actor, seeing(600)).await.unwrap();
    assert_eq!(marked.covered_difference_grams(), Some(600_000));
}

#[tokio::test]
async fn an_exit_partly_taken_meanwhile_needs_the_new_difference() {
    let world = own_stock();
    let first = refused(&world, "9001", "1234").await;
    let second = refused(&world, "9002", "1235").await;
    let third = refused(&world, "9003", "1236").await;
    let actor = owner(world.company_id);
    let exit = exit(&world, 90_000, 0);
    let seeing = |ticket: &Ticket, kilograms: i64| MarkDoNotPostRequest {
        confirmed_difference_kg: Some(Decimal::new(kilograms, 0)),
        ..request(ticket, exit)
    };

    mark(&world, &actor, seeing(&first, -60_000)).await.unwrap();
    let (code, message) = refusal(mark(&world, &actor, seeing(&second, -60_000)).await);
    assert_eq!(code, "covering_exit_difference");
    assert_eq!(
        message,
        "O ticket tem 30.000,00 kg a menos que a saída digitada. O estoque fica com o que foi digitado."
    );
    mark(&world, &actor, seeing(&second, -30_000))
        .await
        .unwrap();
    let (code, message) = refusal(mark(&world, &actor, seeing(&third, -30_000)).await);
    assert_eq!(code, "covering_exit_difference");
    assert_eq!(
        message,
        "O ticket e a saída digitada têm agora o mesmo peso. Confira e marque de novo."
    );
    assert_eq!(world.store.actions().len(), 2);
    mark(&world, &actor, request(&third, exit)).await.unwrap();
}

#[tokio::test]
async fn a_fraction_of_a_kilogram_is_confirmed_exactly_as_it_was_shown() {
    let world = own_stock();
    let ticket = refused(&world, "9001", "1234").await;
    let actor = owner(world.company_id);
    let id = Uuid::now_v7();
    world.store.add_exit(CoveringExit {
        kind: CoveringExitKind::Movement,
        id,
        product_id: world.soybean,
        partner_id: Some(world.joao),
        occurred_at: world.request().second_weighing_at,
        quantity_grams: 29_999_500,
        code: None,
        covers: Vec::new(),
    });
    let seeing = |difference: Decimal| MarkDoNotPostRequest {
        confirmed_difference_kg: Some(difference),
        ..request(&ticket, id)
    };

    let result = mark(&world, &actor, seeing(Decimal::ONE)).await;

    let Err(UseCaseError::Detailed(refusal)) = result else {
        panic!("expected the difference, got {result:?}");
    };
    assert_eq!(refusal.details[0].path, "confirmed_difference_kg");
    assert_eq!(refusal.details[0].message, "0.5");
    let marked = mark(&world, &actor, seeing(Decimal::new(50, 2)))
        .await
        .unwrap();
    assert_eq!(marked.covered_difference_grams(), Some(500));
}
