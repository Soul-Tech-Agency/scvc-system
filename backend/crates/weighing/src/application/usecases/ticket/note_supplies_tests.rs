use shared_kernel::value_objects::PartnerType;
use shared_kernel::{DomainError, UseCaseError};

use super::decide_manual::{
    APPROVE_MANUAL_PERMISSION, DecideManualTicketRequest, DecideManualTicketResponse,
    DecideManualTicketUseCase, ManualTicketDecision,
};
use super::register_manual::{RegisterManualTicketRequest, RegisterManualTicketUseCase};
use super::repost::{RepostTicketRequest, RepostTicketUseCase};
use super::update::{UpdateTicketRequest, UpdateTicketUseCase};
use crate::application::usecases::fixtures::{World, integration, member, owner};
use crate::enterprise::entities::ticket::{NOTE_HAS_PURCHASE, Ticket};
use crate::enterprise::value_objects::stock_status::StockStatus;

const NOTE: &str = "4820";
/// With and without `invoice:read`, and how the refusal begins.
const READERS: [(&[&str], &str); 2] = [
    (
        &["invoice:read"],
        "A nota 4820, ligada a este ticket, já tem",
    ),
    (&[], "Uma nota ligada a este ticket já tem"),
];

fn assert_refused<T>(result: Result<T, UseCaseError>, beginning: &str) {
    match result {
        Err(UseCaseError::Domain(DomainError::Rule { code, message })) => {
            assert_eq!(code, NOTE_HAS_PURCHASE);
            assert!(message.starts_with(beginning), "{message}");
            assert!(message.contains("“Desligar do ticket”"), "{message}");
        }
        Err(other) => panic!("expected {NOTE_HAS_PURCHASE}, got {other:?}"),
        Ok(_) => panic!("expected {NOTE_HAS_PURCHASE}, got Ok"),
    }
}

fn assert_untouched(world: &World, before: &Ticket) {
    let stored = world.store.ticket(before.id()).unwrap();
    assert_eq!(stored.version(), before.version());
    assert_eq!(stored.stock(), before.stock());
    assert!(world.store.events().is_empty());
    assert!(world.store.actions().is_empty());
}

#[tokio::test]
async fn a_person_or_a_key_reposts_no_entry_of_a_note_with_a_purchase_until_it_is_untied() {
    for status in [StockStatus::Reverted, StockStatus::Rejected] {
        let world = World::new().linked();
        let ticket = world.ticket_in(status).await;
        world.store.tie_to_supplies(ticket.id(), NOTE);
        let usecase = RepostTicketUseCase::new(world.store.clone(), world.sources());
        let request = || RepostTicketRequest {
            id: ticket.id(),
            harvest_id: None,
            post_anyway: false,
            reason: None,
        };

        for (reads, beginning) in READERS {
            let granted = [&["ticket:update"][..], reads].concat();
            for actor in [
                member(world.company_id, &granted),
                integration(world.company_id, &granted),
            ] {
                assert_refused(usecase.handle(&actor, request()).await, beginning);
                assert_untouched(&world, &ticket);
            }
        }
        world.store.untie(ticket.id());
        let sent = usecase
            .handle(&owner(world.company_id), request())
            .await
            .unwrap();

        assert_eq!(sent.data.stock().status(), StockStatus::Requested);
    }
}

#[tokio::test]
async fn a_correction_that_sends_the_entry_to_the_stock_is_refused_and_the_others_are_saved() {
    let world = World::new().linked();
    let mut request = world.request();
    request.product = None;
    let ticket = world.import_request(request).await;
    assert_eq!(ticket.stock().status(), StockStatus::Skipped);
    world.store.tie_to_supplies(ticket.id(), NOTE);
    world.store.forget_writes();
    let usecase = UpdateTicketUseCase::new(world.store.clone(), world.sources());

    for (reads, beginning) in READERS {
        let refused = usecase
            .handle(
                &member(world.company_id, &[&["ticket:update"][..], reads].concat()),
                UpdateTicketRequest {
                    product: Some(Some(world.product_alias_of("3").id())),
                    ..UpdateTicketRequest::new(ticket.id(), "Faltou o produto")
                },
            )
            .await;

        assert_refused(refused, beginning);
        assert_untouched(&world, &ticket);
    }
    let saved = usecase
        .handle(
            &member(world.company_id, &["ticket:update"]),
            UpdateTicketRequest {
                scale_code: Some("48999".to_string()),
                ..UpdateTicketRequest::new(ticket.id(), "Número errado")
            },
        )
        .await
        .unwrap();

    assert_eq!(saved.data.scale_code(), "48999");
    assert_eq!(saved.data.stock().status(), StockStatus::Skipped);
}

async fn decide(
    world: &World,
    ticket: &Ticket,
    reads: &[&str],
    decision: ManualTicketDecision,
) -> Result<DecideManualTicketResponse, UseCaseError> {
    let granted = [&[APPROVE_MANUAL_PERMISSION, "ticket:read"][..], reads].concat();
    DecideManualTicketUseCase::new(world.store.clone(), world.sources())
        .handle(
            &member(world.company_id, &granted),
            DecideManualTicketRequest {
                id: ticket.id(),
                version: ticket.version(),
                decision,
            },
        )
        .await
}

#[tokio::test]
async fn nobody_approves_a_manual_entry_of_a_note_with_a_purchase_but_it_can_be_refused() {
    let world = World::new();
    let id = RegisterManualTicketUseCase::new(world.store.clone(), world.sources())
        .handle(
            &owner(world.company_id),
            RegisterManualTicketRequest {
                retry: None,
                direction: "inbound".to_string(),
                product_id: world.soybean,
                partners: vec![(PartnerType::Producer, world.magno)],
                own_stock: false,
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
        .data
        .id();
    let ticket = world.store.ticket(id).unwrap();
    assert!(ticket.waits_for_approval());
    world.store.tie_to_supplies(id, NOTE);
    world.store.forget_writes();

    for (reads, beginning) in READERS {
        let refused = decide(&world, &ticket, reads, ManualTicketDecision::Approve).await;

        assert_refused(refused, beginning);
        assert_untouched(&world, &ticket);
    }
    let reason = "Já está na compra".to_string();
    let decided = decide(
        &world,
        &ticket,
        &[],
        ManualTicketDecision::Refuse { reason },
    )
    .await;

    assert!(decided.unwrap().data.is_refused_in_approval());
}
