use shared_kernel::events::TicketStockRequested;
use shared_kernel::value_objects::PartnerType;
use shared_kernel::{Actor, DetailedStatus, DomainError, PathMessage, UseCaseError};
use uuid::Uuid;

use super::register::{RegisterTicketRequest, RegisterTicketUseCase};
use super::register_manual::{RegisterManualTicketRequest, RegisterManualTicketUseCase};
use super::remove::{RemoveTicketRequest, RemoveTicketUseCase};
use super::repost::{RepostTicketRequest, RepostTicketUseCase};
use super::repost_due::{RepostDueTicketsRequest, RepostDueTicketsUseCase};
use super::repost_surplus::{RepostSurplusTicketsRequest, RepostSurplusTicketsUseCase};
use super::request_stock::{RequestTicketStockRequest, RequestTicketStockUseCase};
use super::revert::{RevertTicketRequest, RevertTicketUseCase};
use super::update::{UpdateTicketRequest, UpdateTicketUseCase};
use crate::application::usecases::fixtures::{
    World, inbox, integration, member, nothing_linked, owner, system, system_caller,
};
use crate::enterprise::entities::ticket::{POSSIBLE_DUPLICATE, Ticket};
use crate::enterprise::value_objects::stock_status::StockStatus;

async fn marked(world: &World) -> Ticket {
    let ticket = world.ticket_in(StockStatus::Rejected).await;
    world.store.update_ticket(ticket.id(), |ticket| {
        ticket.mark_repost_due();
        ticket.mark_for_test();
    });
    world.store.ticket(ticket.id()).unwrap()
}

fn assert_out_of_the_stock(world: &World, id: Uuid) {
    assert_eq!(
        world.store.ticket(id).unwrap().stock().status(),
        StockStatus::Skipped
    );
    assert!(world.store.published::<TicketStockRequested>().is_empty());
}

#[tokio::test]
async fn no_job_posts_a_marked_ticket() {
    let world = World::new().linked();
    let ticket = marked(&world).await;

    RequestTicketStockUseCase::new(world.store.clone(), world.aliases())
        .handle(&system_caller(), RequestTicketStockRequest)
        .await
        .unwrap();
    RepostDueTicketsUseCase::new(world.store.clone(), world.aliases())
        .handle(&system_caller(), RepostDueTicketsRequest)
        .await
        .unwrap();
    RepostSurplusTicketsUseCase::new(world.store.clone(), world.aliases())
        .handle(
            &system(world.company_id),
            RepostSurplusTicketsRequest {
                harvest_id: world.harvest,
                ticket_ids: vec![ticket.id()],
                inbox: inbox("weighing.HarvestSurplusRecorded"),
            },
        )
        .await
        .unwrap();

    assert_out_of_the_stock(&world, ticket.id());
}

#[tokio::test]
async fn a_person_cannot_repost_a_marked_ticket() {
    let world = World::new().linked();
    let ticket = marked(&world).await;

    let refused = RepostTicketUseCase::new(world.store.clone(), world.sources())
        .handle(
            &owner(world.company_id),
            RepostTicketRequest {
                id: ticket.id(),
                harvest_id: None,
                post_anyway: false,
                reason: None,
            },
        )
        .await;

    assert!(matches!(
        refused,
        Err(UseCaseError::Domain(DomainError::Rule {
            code: "ticket_not_repostable",
            ..
        }))
    ));
    assert_out_of_the_stock(&world, ticket.id());
}

#[tokio::test]
async fn a_resend_with_other_weights_changes_a_marked_ticket_but_does_not_post_it() {
    let world = World::new().linked();
    let ticket = marked(&world).await;

    let resent = RegisterTicketUseCase::new(world.store.clone(), world.sources())
        .handle(
            &integration(world.company_id, &["ticket:create"]),
            RegisterTicketRequest {
                gross_weight_kg: 33_100,
                ..world.request()
            },
        )
        .await
        .unwrap()
        .data;

    assert_eq!(resent.id(), ticket.id());
    assert_eq!(resent.gross_weight_kg(), 33_100);
    assert_eq!(resent.covered_difference_grams(), Some(560_000));
    assert_out_of_the_stock(&world, ticket.id());
}

#[tokio::test]
async fn a_correction_changes_a_marked_ticket_but_does_not_post_it() {
    let world = World::new().linked();
    let ticket = marked(&world).await;

    let corrected = UpdateTicketUseCase::new(world.store.clone(), world.sources())
        .handle(
            &owner(world.company_id),
            UpdateTicketRequest {
                tare_weight_kg: Some(14_000),
                ..UpdateTicketRequest::new(ticket.id(), "Tara errada")
            },
        )
        .await
        .unwrap()
        .data;

    assert_eq!(corrected.tare_weight_kg(), 14_000);
    assert_out_of_the_stock(&world, ticket.id());
}

async fn posted_manual_exit(world: &World) -> Ticket {
    let ticket = RegisterManualTicketUseCase::new(world.store.clone(), world.sources())
        .before_the_approval()
        .handle(
            &owner(world.company_id),
            RegisterManualTicketRequest {
                retry: None,
                direction: "outbound".to_string(),
                product_id: world.soybean,
                partners: vec![(PartnerType::Customer, world.joao)],
                own_stock: true,
                gross_weight_kg: 45_000,
                tare_weight_kg: 15_000,
                discounts: Vec::new(),
                first_weighing_at: None,
                second_weighing_at: "2026-10-13T09:20:00-03:00".parse().unwrap(),
                tractor_plate: Some("ABC1D23".to_string()),
                trailer_plates: Vec::new(),
                harvest_id: None,
                reason: Some("paper_ticket".to_string()),
                reason_text: None,
                source_document: None,
                weight_confirmed: false,
            },
        )
        .await
        .unwrap()
        .data;
    world.store.update_ticket(ticket.id(), |ticket| {
        assert!(ticket.record_posted(Uuid::now_v7(), None));
    });
    world.store.forget_writes();
    world.store.ticket(ticket.id()).unwrap()
}

fn assert_covers<T>(result: Result<T, UseCaseError>, ticket_id: Uuid) {
    let Err(UseCaseError::Detailed(refusal)) = result else {
        panic!("the exit covers a ticket and must be refused");
    };
    assert_eq!(refusal.status, DetailedStatus::UnprocessableEntity);
    assert_eq!(refusal.code, "exit_covers_ticket");
    assert_eq!(
        refusal.message,
        "Esta saída cobre o ticket 1234. Desfaça o «Não lançar» do ticket antes."
    );
    assert_eq!(
        refusal.details,
        [
            PathMessage::new("ticket_id", ticket_id.to_string()),
            PathMessage::new("scale_code", "1234"),
        ]
    );
}

#[tokio::test]
async fn a_manual_ticket_that_covers_another_is_not_reverted_corrected_or_removed() {
    let world = World::new().linked();
    let exit = posted_manual_exit(&world).await;
    let covered = Uuid::now_v7();
    world.store.cover_ticket_with(exit.id(), covered, "1234");
    let actor = owner(world.company_id);

    assert_covers(
        RevertTicketUseCase::new(world.store.clone(), world.sources(), nothing_linked())
            .handle(
                &actor,
                RevertTicketRequest {
                    id: exit.id(),
                    reason: "Peso errado".to_string(),
                },
            )
            .await,
        covered,
    );
    assert_covers(
        UpdateTicketUseCase::new(world.store.clone(), world.sources())
            .handle(
                &actor,
                UpdateTicketRequest {
                    tractor_plate: Some(Some("XYZ9A99".to_string())),
                    ..UpdateTicketRequest::new(exit.id(), "Placa errada")
                },
            )
            .await,
        covered,
    );
    assert_covers(
        RemoveTicketUseCase::new(world.store.clone(), world.sources())
            .handle(
                &actor,
                RemoveTicketRequest {
                    id: exit.id(),
                    reason: "Ticket duplicado".to_string(),
                },
            )
            .await,
        covered,
    );

    assert_eq!(world.store.ticket(exit.id()).unwrap(), exit);
    assert!(world.store.actions().is_empty());
    assert!(world.store.events().is_empty());
}

#[tokio::test]
async fn a_manual_ticket_that_covers_none_is_reverted_as_before() {
    let world = World::new().linked();
    let exit = posted_manual_exit(&world).await;

    let reverted = RevertTicketUseCase::new(world.store.clone(), world.sources(), nothing_linked())
        .handle(
            &owner(world.company_id),
            RevertTicketRequest {
                id: exit.id(),
                reason: "Peso errado".to_string(),
            },
        )
        .await
        .unwrap()
        .data;

    assert_eq!(reverted.stock().status(), StockStatus::ReversalRequested);
}

async fn waiting_beside_a_marked_ticket(world: &World) -> Ticket {
    marked(world).await;
    let ticket = world
        .import_request(RegisterTicketRequest {
            external_id: "9002".to_string(),
            scale_code: "1240".to_string(),
            ..world.request()
        })
        .await;
    world.store.update_ticket(ticket.id(), |ticket| {
        assert!(ticket.record_rejected(POSSIBLE_DUPLICATE));
    });
    world.store.forget_writes();
    world.store.ticket(ticket.id()).unwrap()
}

async fn post_anyway(world: &World, actor: &Actor, id: Uuid) -> Result<Ticket, UseCaseError> {
    RepostTicketUseCase::new(world.store.clone(), world.sources())
        .handle(
            actor,
            RepostTicketRequest {
                id,
                harvest_id: None,
                post_anyway: true,
                reason: None,
            },
        )
        .await
        .map(|response| response.data)
}

#[tokio::test]
async fn only_a_person_with_the_permission_posts_a_possible_duplicate_anyway() {
    let world = World::new().linked();
    let ticket = waiting_beside_a_marked_ticket(&world).await;
    let company_id = world.company_id;

    let key = post_anyway(
        &world,
        &integration(company_id, &["ticket:update"]),
        ticket.id(),
    )
    .await;
    let reader = post_anyway(&world, &member(company_id, &["ticket:read"]), ticket.id()).await;
    let elsewhere = post_anyway(&world, &owner(Uuid::now_v7()), ticket.id()).await;
    assert!(matches!(key, Err(UseCaseError::Forbidden(_))));
    assert!(matches!(reader, Err(UseCaseError::Forbidden(_))));
    assert!(matches!(elsewhere, Err(UseCaseError::NotFound("ticket"))));
    assert!(world.store.published::<TicketStockRequested>().is_empty());

    let posted = post_anyway(&world, &member(company_id, &["ticket:update"]), ticket.id())
        .await
        .unwrap();
    assert_eq!(posted.stock().status(), StockStatus::Requested);
    assert_eq!(
        posted.stock().posted_anyway_for(),
        ticket.load_key().as_deref()
    );
}

#[tokio::test]
async fn the_assistant_of_a_person_with_the_permission_posts_a_possible_duplicate_anyway() {
    let world = World::new().linked();
    let ticket = waiting_beside_a_marked_ticket(&world).await;
    let connection = Uuid::now_v7();
    let actor = member(world.company_id, &["ticket:update"]).with_assistant_connection(connection);

    let posted = post_anyway(&world, &actor, ticket.id()).await.unwrap();

    assert_eq!(posted.stock().status(), StockStatus::Requested);
    assert_eq!(
        world.store.actions()[0].assistant_connection_id,
        Some(connection)
    );
}
