use std::sync::Arc;

use chrono::{Duration, Utc};
use shared_kernel::events::{
    ScaleReviewKind, TicketScaleRemovalToReview, TicketStockRequested, TicketStockReversalRequested,
};
use shared_kernel::value_objects::PartnerType;
use shared_kernel::{DomainError, UseCaseError};
use uuid::Uuid;

use super::apply_stock_result::{ApplyStockResultRequest, ApplyStockResultUseCase, StockResult};
use super::decide_scale_change::{
    DecideScaleChangeRequest, DecideScaleChangeUseCase, ScaleChangeDecision,
};
use super::get::{GetTicketRequest, GetTicketUseCase};
use super::linked_undo::LinkedUndo;
use super::list::{ListTicketsRequest, ListTicketsUseCase};
use super::redo::{RejectScaleRedoRequest, RejectScaleRedoUseCase};
use super::register::{
    ImportedParticipantRequest, RegisterTicketRequest, RegisterTicketResponse,
    RegisterTicketUseCase,
};
use super::resolve_scale_changes::{ResolveScaleChangesRequest, ResolveScaleChangesUseCase};
use super::scale_review_summary::{ScaleReviewSummaryRequest, ScaleReviewSummaryUseCase};
use super::set_scale_removal_reason::{SetScaleRemovalReasonRequest, SetScaleRemovalReasonUseCase};
use super::update::{ParticipantChoice, UpdateTicketRequest, UpdateTicketUseCase};
use super::{LastTried, TicketSources};
use crate::application::ports::fakes::harvest_catalog::FakeHarvestCatalog;
use crate::application::ports::fakes::ticket_link_directory::FakeTicketLinkDirectory;
use crate::application::repositories::traits::scale_repository::ScaleRepository;
use crate::application::usecases::fixtures::{
    World, inbox, integration, member, moment, nota, nothing_linked, owner, suggested_before,
    system, system_caller,
};
use crate::enterprise::entities::participant_alias::ParticipantAlias;
use crate::enterprise::entities::ticket::{Participant, Ticket, TicketLinks};
use crate::enterprise::entities::ticket_change::{CorrectionSource, FieldValue};
use crate::enterprise::value_objects::participant_link::ParticipantLink;
use crate::enterprise::value_objects::residue::{ResidueAnswer, TicketResidue};
use crate::enterprise::value_objects::scale_review::{
    RedoMatch, RedoStatus, ReviewReason, ScaleChangeStatus,
};
use crate::enterprise::value_objects::stock_status::StockStatus;
use crate::enterprise::value_objects::ticket_link::{TicketLink, TicketLinkKind};

struct Bench {
    world: World,
    harvests: Arc<FakeHarvestCatalog>,
    links: Arc<FakeTicketLinkDirectory>,
}

impl Bench {
    fn new() -> Self {
        let bench = Self::switched_off();
        bench
            .world
            .store
            .update_scale(bench.world.scale.id(), |scale| {
                scale.turn_auto_resolve_on_for_test(Utc::now() - Duration::days(400))
            });
        bench
    }

    fn switched_off() -> Self {
        let world = World::new().linked();
        Self {
            harvests: Arc::new(world.harvests()),
            links: Arc::new(FakeTicketLinkDirectory::default()),
            world,
        }
    }

    fn sources(&self) -> TicketSources {
        TicketSources {
            harvests: self.harvests.clone(),
            ..self.world.sources()
        }
    }

    fn key(&self) -> shared_kernel::Actor {
        integration(self.world.company_id, &["ticket:create"])
    }

    async fn send(
        &self,
        request: RegisterTicketRequest,
    ) -> Result<RegisterTicketResponse, UseCaseError> {
        RegisterTicketUseCase::new(self.world.store.clone(), self.sources())
            .handle(&self.key(), request)
            .await
    }

    async fn posted(&self) -> Ticket {
        let ticket = self.world.ticket_in(StockStatus::Requested).await;
        let harvest = self.world.harvest;
        self.world.store.update_ticket(ticket.id(), |ticket| {
            ticket.record_posted_in(Uuid::now_v7(), None, Some(Some(harvest)));
        });
        self.world.store.forget_writes();
        self.stored(&ticket)
    }

    fn stored(&self, ticket: &Ticket) -> Ticket {
        self.world.store.ticket(ticket.id()).unwrap()
    }

    fn version(
        &self,
        event_id: &str,
        change: impl FnOnce(&mut RegisterTicketRequest),
    ) -> RegisterTicketRequest {
        let mut request = self.world.request();
        request.event_id = Some(event_id.to_string());
        change(&mut request);
        request
    }

    fn resolver(&self) -> ResolveScaleChangesUseCase {
        ResolveScaleChangesUseCase::new(
            self.world.store.clone(),
            self.world.store.clone(),
            self.world.aliases(),
            self.links.clone(),
        )
    }

    async fn resolve(&self) -> Vec<Ticket> {
        self.resolver()
            .handle(
                &system_caller(),
                ResolveScaleChangesRequest {
                    last_tried: &LastTried::default(),
                },
            )
            .await
            .unwrap()
            .data
    }

    /// The state a version with the automatic reversal left while the stock answered.
    fn reversing_by_the_system(&self, ticket: &Ticket) {
        self.world.store.update_ticket(ticket.id(), |ticket| {
            ticket.revert_for_scale_change(Utc::now()).unwrap().unwrap();
        });
    }

    async fn answer(&self, ticket: &Ticket, result: StockResult) {
        ApplyStockResultUseCase::new(
            self.world.store.clone(),
            self.world.aliases(),
            self.world.store.clone(),
        )
        .handle(
            &system(ticket.company_id()),
            ApplyStockResultRequest {
                ticket_id: ticket.id(),
                result,
                inbox: inbox("weighing.TicketStockReversed"),
            },
        )
        .await
        .unwrap();
    }

    async fn decide(
        &self,
        actor: &shared_kernel::Actor,
        ticket: &Ticket,
        decision: ScaleChangeDecision,
    ) -> Result<Ticket, UseCaseError> {
        DecideScaleChangeUseCase::new(
            self.world.store.clone(),
            self.sources(),
            LinkedUndo::switched_on(self.links.clone()),
            decision,
        )
        .handle(
            actor,
            DecideScaleChangeRequest {
                id: ticket.id(),
                reason: "Conferido no papel".to_string(),
            },
        )
        .await
        .map(|response| response.data)
    }

    fn actions(&self) -> Vec<String> {
        self.world
            .store
            .actions()
            .into_iter()
            .map(|action| action.action)
            .collect()
    }

    async fn weight_change_held(&self) -> Ticket {
        let ticket = self.posted().await;
        let refused = self
            .send(self.version("e-2", |request| request.gross_weight_kg = 33_100))
            .await;
        assert_eq!(conflict(refused), "ticket_in_stock");
        self.world.store.forget_writes();
        self.stored(&ticket)
    }
}

fn conflict(result: Result<RegisterTicketResponse, UseCaseError>) -> &'static str {
    match result {
        Err(UseCaseError::Conflict { code, .. }) => code,
        Err(other) => panic!("expected a conflict, got {other:?}"),
        Ok(_) => panic!("expected a conflict, got Ok"),
    }
}

fn rule<T>(result: Result<T, UseCaseError>) -> &'static str {
    match result {
        Err(UseCaseError::Domain(DomainError::Rule { code, .. })) => code,
        Err(other) => panic!("expected a rule, got {other:?}"),
        Ok(_) => panic!("expected a rule, got Ok"),
    }
}

#[tokio::test]
async fn a_weight_changed_at_the_scale_on_a_posted_ticket_is_held_as_a_change_and_answers_409() {
    let bench = Bench::new();
    let ticket = bench.weight_change_held().await;

    assert_eq!(ticket.gross_weight_kg(), 33_000);
    assert_eq!(ticket.stock().status(), StockStatus::Posted);
    let change = ticket.pending_scale_change().unwrap();
    assert_eq!(change.status(), ScaleChangeStatus::Open);
    assert_eq!(change.changes().len(), 1);
    assert_eq!(change.changes()[0].field, "gross_weight_kg");
    assert_eq!(change.changes()[0].before, FieldValue::Kilograms(33_000));
    assert_eq!(change.changes()[0].after, FieldValue::Kilograms(33_100));
    assert!(bench.world.store.scale_events().is_empty());
}

#[tokio::test]
async fn the_same_version_sent_again_writes_nothing_and_still_answers_409() {
    let bench = Bench::new();
    let ticket = bench.weight_change_held().await;

    let again = bench
        .send(bench.version("e-2", |request| request.gross_weight_kg = 33_100))
        .await;

    assert_eq!(conflict(again), "ticket_in_stock");
    assert!(bench.actions().is_empty());
    assert_eq!(bench.stored(&ticket).version(), ticket.version());
}

#[tokio::test]
async fn a_newer_version_supersedes_the_change_still_waiting() {
    let bench = Bench::new();
    let ticket = bench.weight_change_held().await;

    let newer = bench
        .send(bench.version("e-3", |request| request.gross_weight_kg = 33_200))
        .await;

    assert_eq!(conflict(newer), "ticket_in_stock");
    let stored = bench.stored(&ticket);
    let statuses: Vec<_> = stored
        .scale_changes()
        .iter()
        .map(|change| change.status())
        .collect();
    assert_eq!(
        statuses,
        [ScaleChangeStatus::Superseded, ScaleChangeStatus::Open]
    );
    assert_eq!(
        stored.pending_scale_change().unwrap().changes()[0].after,
        FieldValue::Kilograms(33_200)
    );
}

#[tokio::test]
async fn a_scale_that_goes_back_on_its_change_withdraws_it_from_the_review() {
    let bench = Bench::new();
    let ticket = bench.weight_change_held().await;

    let back = bench.send(bench.version("e-3", |_| {})).await.unwrap().data;

    assert_eq!(back.gross_weight_kg(), 33_000);
    let stored = bench.stored(&ticket);
    assert!(stored.pending_scale_change().is_none());
    assert_eq!(
        stored.scale_changes()[0].status(),
        ScaleChangeStatus::Superseded
    );
    assert_eq!(bench.actions(), ["weighing.ticket.scale_change_superseded"]);
    assert_eq!(bench.world.store.scale_events()[0].event_id, "e-3");
}

#[tokio::test]
async fn a_scale_that_goes_back_after_the_change_was_accepted_waits_as_a_new_change() {
    let bench = Bench::switched_off();
    let ticket = bench.weight_change_held().await;
    bench.resolve().await;
    let reverting = bench
        .decide(
            &owner(bench.world.company_id),
            &ticket,
            ScaleChangeDecision::Apply,
        )
        .await
        .unwrap();

    let early = bench.send(bench.version("e-3", |_| {})).await;
    assert_eq!(conflict(early), "ticket_in_stock");
    assert!(bench.world.store.scale_events().is_empty());
    bench.answer(&reverting, StockResult::Reversed).await;
    assert_eq!(bench.stored(&ticket).gross_weight_kg(), 33_100);

    let again = bench.send(bench.version("e-3", |_| {})).await;

    assert_eq!(conflict(again), "ticket_in_stock");
    let stored = bench.stored(&ticket);
    assert_eq!(stored.gross_weight_kg(), 33_100);
    assert_eq!(
        stored.pending_scale_change().unwrap().changes()[0].after,
        FieldValue::Kilograms(33_000)
    );
}

#[tokio::test]
async fn a_scale_that_goes_back_on_a_weight_and_a_plate_takes_both_back() {
    let bench = Bench::new();
    let ticket = bench.posted().await;
    let plate = ticket.tractor_plate().cloned();
    let refused = bench
        .send(bench.version("e-2", |request| {
            request.gross_weight_kg = 33_100;
            request.tractor_plate = Some("XYZ9A88".to_string());
        }))
        .await;
    assert_eq!(conflict(refused), "ticket_in_stock");
    let held = bench.stored(&ticket);
    assert_eq!(held.tractor_plate().unwrap().as_str(), "XYZ9A88");

    bench.send(bench.version("e-3", |_| {})).await.unwrap();

    let stored = bench.stored(&ticket);
    assert_eq!(stored.tractor_plate(), plate.as_ref());
    assert_eq!(stored.gross_weight_kg(), 33_000);
    assert!(stored.pending_scale_change().is_none());
    assert_eq!(
        stored.scale_changes()[0].status(),
        ScaleChangeStatus::Superseded
    );
}

#[tokio::test]
async fn an_old_weight_sent_with_another_driver_while_reverting_is_not_lost() {
    let bench = Bench::switched_off();
    let ticket = bench.weight_change_held().await;
    bench.resolve().await;
    let reverting = bench
        .decide(
            &owner(bench.world.company_id),
            &ticket,
            ScaleChangeDecision::Apply,
        )
        .await
        .unwrap();
    let back = || {
        bench.version("e-3", |request| {
            request.participants[1].external_id = "8".to_string();
            request.participants[1].name = "Outro Motorista".to_string();
        })
    };

    assert_eq!(conflict(bench.send(back()).await), "ticket_in_stock");
    assert!(bench.world.store.scale_events().is_empty());
    bench.answer(&reverting, StockResult::Reversed).await;
    assert_eq!(conflict(bench.send(back()).await), "ticket_in_stock");

    let stored = bench.stored(&ticket);
    assert_eq!(stored.gross_weight_kg(), 33_100);
    assert_eq!(
        stored.pending_scale_change().unwrap().changes()[0].after,
        FieldValue::Kilograms(33_000)
    );
}

#[tokio::test]
async fn driver_and_plate_are_applied_at_once_and_only_the_weight_waits() {
    let bench = Bench::new();
    let ticket = bench.posted().await;

    let refused = bench
        .send(bench.version("e-2", |request| {
            request.gross_weight_kg = 33_100;
            request.tractor_plate = Some("XYZ9A88".to_string());
            request.participants[1].external_id = "8".to_string();
            request.participants[1].name = "Outro Motorista".to_string();
        }))
        .await;

    assert_eq!(conflict(refused), "ticket_in_stock");
    let stored = bench.stored(&ticket);
    assert_eq!(stored.tractor_plate().unwrap().as_str(), "XYZ9A88");
    assert_eq!(
        stored
            .participant(shared_kernel::value_objects::PartnerType::Driver)
            .unwrap()
            .name(),
        Some("Outro Motorista")
    );
    assert_eq!(stored.gross_weight_kg(), 33_000);
    assert_eq!(stored.stock().status(), StockStatus::Posted);
    let correction = stored.corrections().last().unwrap();
    assert_eq!(correction.source(), CorrectionSource::Scale);
    assert_eq!(
        correction.fields(),
        ["tractor_plate", "participants.driver"]
    );
    let change = stored.pending_scale_change().unwrap();
    assert_eq!(change.changes().len(), 1);
    assert_eq!(change.changes()[0].field, "gross_weight_kg");
}

#[tokio::test]
async fn only_plate_driver_and_carrier_changed_on_a_posted_ticket_enter_without_a_person() {
    let bench = Bench::new();
    bench.posted().await;

    let updated = bench
        .send(bench.version("e-2", |request| {
            request.tractor_plate = Some("XYZ9A88".to_string());
            request.participants[1].external_id = "8".to_string();
            request.participants.push(ImportedParticipantRequest {
                partner_type: "carrier".to_string(),
                external_id: "9".to_string(),
                name: "Transportadora Exemplo".to_string(),
            });
        }))
        .await
        .unwrap()
        .data;

    assert_eq!(updated.stock().status(), StockStatus::Posted);
    assert!(updated.pending_scale_change().is_none());
    assert_eq!(updated.tractor_plate().unwrap().as_str(), "XYZ9A88");
    assert_eq!(
        updated
            .participant(shared_kernel::value_objects::PartnerType::Carrier)
            .unwrap()
            .name(),
        Some("Transportadora Exemplo")
    );
    assert!(
        bench
            .world
            .store
            .published::<TicketStockReversalRequested>()
            .is_empty()
    );
}

#[tokio::test]
async fn filling_an_empty_driver_on_a_posted_ticket_is_a_transport_fill_in_without_the_corrected_mark()
 {
    let bench = Bench::new();
    let mut request = bench.world.request();
    request.participants.truncate(1);
    request.tractor_plate = None;
    let ticket = bench.world.import_request(request).await;
    bench.world.store.update_ticket(ticket.id(), |ticket| {
        ticket.record_posted(Uuid::now_v7(), None);
    });

    let filled = bench.send(bench.version("e-2", |_| {})).await.unwrap().data;

    assert_eq!(filled.stock().status(), StockStatus::Posted);
    assert!(filled.pending_scale_change().is_none());
    let correction = filled.corrections().last().unwrap();
    assert_eq!(correction.source(), CorrectionSource::ScaleTransport);
    assert_eq!(correction.reason(), "Transporte completado pela balança");
    assert!(!filled.is_corrected());
    let changes = correction.changes().unwrap();
    assert!(changes.iter().all(|change| change.before.is_empty()));
}

fn carrier(request: &mut RegisterTicketRequest) {
    request.participants.push(ImportedParticipantRequest {
        partner_type: "carrier".to_string(),
        external_id: "9".to_string(),
        name: "Transportadora Exemplo".to_string(),
    });
}

impl Bench {
    /// Sent before the scale app read the driver and the carrier.
    async fn sent_without_transport(&self) -> Ticket {
        let mut request = self.world.request();
        request.participants.truncate(1);
        self.world.import_request(request).await
    }

    fn alias(&self, partner_type: PartnerType, code: &str, name: &str) -> Uuid {
        let alias = ParticipantAlias::new(
            self.world.company_id,
            self.world.scale.id(),
            partner_type,
            code,
            Some(name),
        )
        .unwrap();
        self.world.store.add_participant_alias(alias.clone());
        alias.id()
    }

    async fn correct(&self, request: UpdateTicketRequest) -> Ticket {
        let id = request.id;
        UpdateTicketUseCase::new(self.world.store.clone(), self.sources())
            .handle(&owner(self.world.company_id), request)
            .await
            .unwrap();
        self.world.store.forget_writes();
        self.world.store.ticket(id).unwrap()
    }

    async fn driver_and_plate_by_hand(&self, ticket: &Ticket, driver: Option<Uuid>) -> Ticket {
        self.correct(UpdateTicketRequest {
            tractor_plate: Some(Some("XYZ9A88".to_string())),
            participants: vec![ParticipantChoice {
                partner_type: PartnerType::Driver,
                alias_id: driver,
            }],
            ..UpdateTicketRequest::new(ticket.id(), "Conferido no papel")
        })
        .await
    }

    fn waiting(&self, ticket: &Ticket) -> Vec<String> {
        self.stored(ticket)
            .pending_scale_change()
            .unwrap()
            .changes()
            .iter()
            .map(|change| change.field.clone())
            .collect()
    }

    /// Weight, plate, date and producer corrected by a person, then taken to `status`.
    async fn corrected_by_hand(&self, status: StockStatus) -> Ticket {
        let ticket = self.sent_without_transport().await;
        self.world.store.update_ticket(ticket.id(), |ticket| {
            ticket.record_rejected("insufficient_stock");
        });
        let producer = self.alias(PartnerType::Producer, "87", "Ana");
        self.correct(UpdateTicketRequest {
            gross_weight_kg: Some(32_500),
            second_weighing_at: Some(moment("2026-10-14T08:00:00-03:00")),
            tractor_plate: Some(Some("XYZ9A88".to_string())),
            participants: vec![ParticipantChoice {
                partner_type: PartnerType::Producer,
                alias_id: Some(producer),
            }],
            ..UpdateTicketRequest::new(ticket.id(), "Conferido no papel")
        })
        .await;
        let links = TicketLinks {
            product_id: Some(self.world.soybean),
            producer: ParticipantLink::Partner(self.world.joao),
            ..TicketLinks::default()
        };
        self.world.store.update_ticket(ticket.id(), |ticket| {
            if status != StockStatus::Rejected {
                ticket.repost(None, &links).unwrap().unwrap();
                ticket.record_posted(Uuid::now_v7(), None);
            }
            if status == StockStatus::Reverted {
                ticket.revert().unwrap();
                ticket.record_reversed();
            }
        });
        let ticket = self.stored(&ticket);
        assert_eq!(ticket.stock().status(), status);
        ticket
    }
}

#[tokio::test]
async fn a_driver_sent_alone_enters_and_what_a_person_corrected_stays() {
    for status in [
        StockStatus::Rejected,
        StockStatus::Posted,
        StockStatus::Reverted,
    ] {
        let bench = Bench::new();
        let corrected = bench.corrected_by_hand(status).await;
        bench.close(october());
        freight(&corrected, &bench);

        let filled = bench.send(bench.version("e-2", |_| {})).await.unwrap().data;

        assert_eq!(
            filled.participant(PartnerType::Driver).unwrap().name(),
            Some("José"),
            "{status:?}"
        );
        assert_eq!(filled.gross_weight_kg(), 32_500, "{status:?}");
        assert_eq!(filled.tractor_plate(), corrected.tractor_plate());
        assert_eq!(filled.second_weighing_at(), corrected.second_weighing_at());
        assert_eq!(
            filled.participant(PartnerType::Producer),
            corrected.participant(PartnerType::Producer)
        );
        assert_eq!(filled.stock(), corrected.stock(), "{status:?}");
        assert!(filled.scale_changes().is_empty(), "{status:?}");
        assert_eq!(filled.corrections().len(), 2);
        let correction = filled.corrections().last().unwrap();
        assert_eq!(correction.source(), CorrectionSource::ScaleTransport);
        assert_eq!(correction.fields(), ["participants.driver"]);
        assert!(bench.world.store.events().is_empty(), "{status:?}");
        assert_eq!(bench.actions(), ["weighing.ticket.update"]);

        let again = bench.send(bench.version("e-3", |_| {})).await.unwrap().data;
        assert_eq!(again, bench.stored(&corrected), "{status:?}");
        assert_eq!(bench.actions().len(), 1, "{status:?}");
    }
}

#[tokio::test]
async fn a_carrier_typed_at_the_scale_after_the_driver_enters_alone_too() {
    let bench = Bench::new();
    bench.corrected_by_hand(StockStatus::Posted).await;
    bench.send(bench.version("e-2", |_| {})).await.unwrap();

    let filled = bench
        .send(bench.version("e-3", carrier))
        .await
        .unwrap()
        .data;

    assert_eq!(
        filled.participant(PartnerType::Carrier).unwrap().name(),
        Some("Transportadora Exemplo")
    );
    assert_eq!(filled.gross_weight_kg(), 32_500);
    assert!(filled.scale_changes().is_empty());
}

#[tokio::test]
async fn a_driver_a_person_chose_stays_and_only_the_empty_carrier_is_filled_in() {
    let bench = Bench::new();
    let ticket = bench.sent_without_transport().await;
    let maria = bench.alias(PartnerType::Driver, "8", "Maria");
    bench
        .correct(UpdateTicketRequest {
            participants: vec![ParticipantChoice {
                partner_type: PartnerType::Driver,
                alias_id: Some(maria),
            }],
            ..UpdateTicketRequest::new(ticket.id(), "Motorista do papel")
        })
        .await;

    let driver_only = bench.send(bench.version("e-2", |_| {})).await.unwrap().data;
    let both = bench
        .send(bench.version("e-3", carrier))
        .await
        .unwrap()
        .data;

    for sent in [&driver_only, &both] {
        assert_eq!(
            sent.participant(PartnerType::Driver).unwrap().alias_id(),
            maria
        );
    }
    assert!(both.participant(PartnerType::Carrier).is_some());
    assert_eq!(
        both.corrections().last().unwrap().fields(),
        ["participants.carrier"]
    );
}

#[tokio::test]
async fn a_driver_that_came_with_a_weight_the_scale_took_back_still_follows_the_scale() {
    let bench = Bench::new();
    let ticket = bench.corrected_by_hand(StockStatus::Posted).await;
    let refused = bench
        .send(bench.version("e-2", |request| request.gross_weight_kg = 33_100))
        .await;
    assert_eq!(conflict(refused), "ticket_in_stock");

    bench
        .send(bench.version("e-3", |request| {
            let driver = request.participants.last_mut().unwrap();
            driver.external_id = "8".to_string();
            driver.name = "Maria".to_string();
        }))
        .await
        .unwrap();

    let stored = bench.stored(&ticket);
    assert_eq!(
        stored.participant(PartnerType::Driver).unwrap().name(),
        Some("Maria")
    );
    assert_eq!(stored.gross_weight_kg(), 32_500);
    assert!(stored.pending_scale_change().is_none());
}

#[tokio::test]
async fn a_driver_a_person_took_off_does_not_come_back_with_the_carrier() {
    let bench = Bench::new();
    let ticket = bench.posted().await;
    bench
        .correct(UpdateTicketRequest {
            participants: vec![ParticipantChoice {
                partner_type: PartnerType::Driver,
                alias_id: None,
            }],
            ..UpdateTicketRequest::new(ticket.id(), "Motorista errado")
        })
        .await;

    let filled = bench
        .send(bench.version("e-2", carrier))
        .await
        .unwrap()
        .data;

    assert!(filled.participant(PartnerType::Driver).is_none());
    assert!(filled.participant(PartnerType::Carrier).is_some());
}

#[tokio::test]
async fn a_driver_sent_with_another_weight_enters_at_once_and_the_weight_waits() {
    let bench = Bench::new();
    let corrected = bench.corrected_by_hand(StockStatus::Posted).await;

    let refused = bench
        .send(bench.version("e-2", |request| request.gross_weight_kg = 33_100))
        .await;

    assert_eq!(conflict(refused), "ticket_in_stock");
    let stored = bench.stored(&corrected);
    assert!(stored.participant(PartnerType::Driver).is_some());
    assert_eq!(stored.gross_weight_kg(), 32_500);
    assert_eq!(stored.tractor_plate(), corrected.tractor_plate());
    assert_eq!(bench.waiting(&corrected), ["gross_weight_kg"]);
    assert_eq!(
        stored.pending_scale_change().unwrap().changes()[0].after,
        FieldValue::Kilograms(33_100)
    );
}

type DriverChange = (fn(&mut RegisterTicketRequest), Option<&'static str>);

#[tokio::test]
async fn a_driver_renamed_replaced_or_emptied_at_the_scale_leaves_what_a_person_corrected() {
    let changes: [DriverChange; 3] = [
        (
            |request| request.participants[1].name = "JOSÉ".to_string(),
            Some("JOSÉ"),
        ),
        (
            |request| {
                request.participants[1].external_id = "8".to_string();
                request.participants[1].name = "Maria".to_string();
            },
            Some("Maria"),
        ),
        (|request| request.participants.truncate(1), None),
    ];
    for (change, driver) in changes {
        for status in [StockStatus::Rejected, StockStatus::Posted] {
            let bench = Bench::new();
            let corrected = bench.corrected_by_hand(status).await;
            bench.send(bench.version("e-2", |_| {})).await.unwrap();
            bench.close(october());
            bench.world.store.forget_writes();

            let sent = bench.send(bench.version("e-3", change)).await.unwrap().data;

            assert_eq!(
                sent.participant(PartnerType::Driver)
                    .and_then(Participant::name),
                driver,
                "{status:?}"
            );
            assert_eq!(sent.tractor_plate(), corrected.tractor_plate());
            assert_eq!(sent.gross_weight_kg(), 32_500, "{status:?} {driver:?}");
            assert_eq!(sent.second_weighing_at(), corrected.second_weighing_at());
            assert_eq!(sent.stock(), corrected.stock(), "{status:?}");
            assert!(sent.scale_changes().is_empty(), "{status:?} {driver:?}");
            assert!(bench.world.store.events().is_empty(), "{status:?}");
        }
    }
}

#[tokio::test]
async fn a_weight_sent_with_another_driver_never_takes_the_place_of_the_persons_choice() {
    for took_off in [false, true] {
        let bench = Bench::new();
        let ticket = bench.posted().await;
        let driver = (!took_off).then(|| bench.alias(PartnerType::Driver, "8", "Maria"));
        let corrected = bench.driver_and_plate_by_hand(&ticket, driver).await;
        bench.close(october());

        let refused = bench
            .send(bench.version("e-2", |request| {
                request.gross_weight_kg = 33_100;
                request.participants[1].external_id = "9".to_string();
                request.participants[1].name = "João".to_string();
            }))
            .await;

        assert_eq!(conflict(refused), "ticket_in_stock");
        let held = bench.stored(&ticket);
        assert_eq!(held.participants(), corrected.participants());
        assert_eq!(held.tractor_plate(), corrected.tractor_plate());
        assert_eq!(held.stock(), corrected.stock());
        assert_eq!(bench.waiting(&ticket), ["gross_weight_kg"]);

        bench.resolve().await;
        bench.reopen(october());
        let person = owner(bench.world.company_id);
        let reverting = bench
            .decide(&person, &ticket, ScaleChangeDecision::Apply)
            .await
            .unwrap();
        bench.answer(&reverting, StockResult::Reversed).await;

        let applied = bench.stored(&ticket);
        assert_eq!(applied.gross_weight_kg(), 33_100);
        assert_eq!(applied.participants(), corrected.participants());
        assert_eq!(applied.tractor_plate(), corrected.tractor_plate());
    }
}

#[tokio::test]
async fn a_driver_renamed_at_the_scale_changes_nothing_where_a_person_chose_another() {
    let bench = Bench::new();
    let ticket = bench.posted().await;
    let maria = bench.alias(PartnerType::Driver, "8", "Maria");
    let corrected = bench.driver_and_plate_by_hand(&ticket, Some(maria)).await;
    bench.close(october());
    let renamed = |request: &mut RegisterTicketRequest| {
        request.participants[1].name = "JOSÉ".to_string();
    };

    let sent = bench
        .send(bench.version("e-2", renamed))
        .await
        .unwrap()
        .data;

    assert_eq!(sent.participants(), corrected.participants());
    assert_eq!(sent.tractor_plate(), corrected.tractor_plate());
    assert_eq!(sent.corrections(), corrected.corrections());
    assert!(sent.scale_changes().is_empty());

    let refused = bench
        .send(bench.version("e-3", |request| {
            renamed(request);
            request.gross_weight_kg = 33_100;
        }))
        .await;

    assert_eq!(conflict(refused), "ticket_in_stock");
    assert_eq!(bench.waiting(&ticket), ["gross_weight_kg"]);
    assert_eq!(
        bench.stored(&ticket).tractor_plate(),
        corrected.tractor_plate()
    );
}

#[tokio::test]
async fn a_scale_that_goes_back_with_a_carrier_takes_back_the_plate_it_had_filled_in() {
    let bench = Bench::new();
    let ticket = bench.posted().await;
    let refused = bench
        .send(bench.version("e-2", |request| {
            request.gross_weight_kg = 33_100;
            request.tractor_plate = Some("XYZ9A88".to_string());
        }))
        .await;
    assert_eq!(conflict(refused), "ticket_in_stock");

    bench.send(bench.version("e-3", carrier)).await.unwrap();

    let stored = bench.stored(&ticket);
    assert_eq!(stored.tractor_plate(), ticket.tractor_plate());
    assert!(stored.participant(PartnerType::Carrier).is_some());
    assert!(stored.pending_scale_change().is_none());
}

#[tokio::test]
async fn a_weight_a_person_refused_is_not_shown_again_with_another_date() {
    let bench = Bench::switched_off();
    let ticket = bench.weight_change_held().await;
    bench.resolve().await;
    let person = owner(bench.world.company_id);
    bench
        .decide(&person, &ticket, ScaleChangeDecision::Decline)
        .await
        .unwrap();

    let refused = bench
        .send(bench.version("e-3", |request| {
            request.gross_weight_kg = 33_100;
            request.second_weighing_at = moment("2026-10-13T15:55:00-03:00");
        }))
        .await;

    assert_eq!(conflict(refused), "ticket_in_stock");
    assert_eq!(bench.waiting(&ticket), ["second_weighing_at"]);
}

#[tokio::test]
async fn a_refused_weight_waits_again_after_the_scale_went_back_on_it() {
    let bench = Bench::switched_off();
    let ticket = bench.weight_change_held().await;
    bench.resolve().await;
    let person = owner(bench.world.company_id);
    bench
        .decide(&person, &ticket, ScaleChangeDecision::Decline)
        .await
        .unwrap();
    bench.send(bench.version("e-3", |_| {})).await.unwrap();

    let refused = bench
        .send(bench.version("e-4", |request| request.gross_weight_kg = 33_100))
        .await;

    assert_eq!(conflict(refused), "ticket_in_stock");
    assert_eq!(bench.waiting(&ticket), ["gross_weight_kg"]);
}

#[tokio::test]
async fn the_second_plate_a_person_typed_stays_when_the_scale_repeats_the_first() {
    let bench = Bench::new();
    let ticket = bench.posted().await;
    let typed = |plate: &str| UpdateTicketRequest {
        tractor_plate: Some(Some(plate.to_string())),
        ..UpdateTicketRequest::new(ticket.id(), "Conferido no papel")
    };
    let adopted = |request: &mut RegisterTicketRequest| {
        request.tractor_plate = Some("XYZ9A87".to_string());
    };
    bench.correct(typed("XYZ9A87")).await;
    bench.send(bench.version("e-2", adopted)).await.unwrap();
    let corrected = bench.correct(typed("XYZ9A88")).await;

    let refused = bench
        .send(bench.version("e-3", |request| {
            adopted(request);
            request.gross_weight_kg = 33_100;
        }))
        .await;

    assert_eq!(conflict(refused), "ticket_in_stock");
    assert_eq!(bench.waiting(&ticket), ["gross_weight_kg"]);
    assert_eq!(
        bench.stored(&ticket).tractor_plate(),
        corrected.tractor_plate()
    );
}

#[tokio::test]
async fn a_number_and_a_first_time_a_person_typed_and_replaced_do_not_come_back_from_the_scale() {
    let bench = Bench::new();
    let ticket = bench.world.ticket_in(StockStatus::Rejected).await;
    let [replaced, last] = ["2026-10-13T14:10:00-03:00", "2026-10-13T14:15:00-03:00"].map(moment);
    for (scale_code, at) in [("48214", replaced), ("48215", last)] {
        bench
            .correct(UpdateTicketRequest {
                scale_code: Some(scale_code.to_string()),
                first_weighing_at: Some(at),
                ..UpdateTicketRequest::new(ticket.id(), "Conferido no papel")
            })
            .await;
    }

    bench
        .send(bench.version("e-2", |request| {
            request.scale_code = "48214".to_string();
            request.first_weighing_at = replaced;
            request.tractor_plate = Some("XYZ9A87".to_string());
        }))
        .await
        .unwrap();

    let stored = bench.stored(&ticket);
    assert_eq!(stored.tractor_plate().unwrap().as_str(), "XYZ9A87");
    assert_eq!(stored.scale_code(), "48215");
    assert_eq!(stored.first_weighing_at(), last);
}

#[tokio::test]
async fn a_weight_a_person_typed_and_replaced_waits_when_the_scale_really_changes_to_it() {
    let bench = Bench::new();
    let ticket = bench.world.ticket_in(StockStatus::Rejected).await;
    for typed in [33_100, 33_050] {
        bench
            .correct(UpdateTicketRequest {
                gross_weight_kg: Some(typed),
                ..UpdateTicketRequest::new(ticket.id(), "Conferido no papel")
            })
            .await;
    }

    let refused = bench
        .send(bench.version("e-2", |request| request.gross_weight_kg = 33_100))
        .await;

    assert_eq!(conflict(refused), "ticket_in_stock");
    assert_eq!(bench.waiting(&ticket), ["gross_weight_kg"]);
    assert_eq!(bench.stored(&ticket).gross_weight_kg(), 33_050);
}

#[tokio::test]
async fn a_weight_waiting_over_a_corrected_one_still_waits_when_the_scale_sends_it_again() {
    let bench = Bench::new();
    let ticket = bench.world.ticket_in(StockStatus::Rejected).await;
    bench
        .correct(UpdateTicketRequest {
            gross_weight_kg: Some(32_500),
            ..UpdateTicketRequest::new(ticket.id(), "Conferido no papel")
        })
        .await;
    let agreed = bench.version("e-2", |request| request.gross_weight_kg = 32_500);
    bench.send(agreed).await.unwrap();
    let another_driver = |request: &mut RegisterTicketRequest| {
        request.participants[1].external_id = "8".to_string();
        request.participants[1].name = "Maria".to_string();
    };

    for (event_id, with_carrier) in [("e-3", false), ("e-3", false), ("e-4", true)] {
        let refused = bench
            .send(bench.version(event_id, |request| {
                another_driver(request);
                if with_carrier {
                    carrier(request);
                }
            }))
            .await;

        assert_eq!(conflict(refused), "ticket_in_stock", "{event_id}");
        assert_eq!(bench.waiting(&ticket), ["gross_weight_kg"], "{event_id}");
    }
    let stored = bench.stored(&ticket);
    assert_eq!(stored.gross_weight_kg(), 32_500);
    assert!(stored.participant(PartnerType::Carrier).is_some());
}

#[tokio::test]
async fn weights_that_do_not_hold_with_the_corrected_one_wait_whole() {
    let bench = Bench::new();
    let ticket = bench.world.ticket_in(StockStatus::Rejected).await;
    let corrected = bench
        .correct(UpdateTicketRequest {
            gross_weight_kg: Some(20_000),
            tractor_plate: Some(Some("XYZ9A88".to_string())),
            ..UpdateTicketRequest::new(ticket.id(), "Conferido no papel")
        })
        .await;

    let refused = bench
        .send(bench.version("e-2", |request| request.tare_weight_kg = 21_000))
        .await;

    assert_eq!(conflict(refused), "ticket_in_stock");
    assert_eq!(
        bench.waiting(&ticket),
        ["tare_weight_kg", "gross_weight_kg"]
    );
    assert_eq!(
        bench.stored(&ticket).tractor_plate(),
        corrected.tractor_plate()
    );
}

#[tokio::test]
async fn every_correction_keeps_each_field_before_and_after() {
    let bench = Bench::new();
    let ticket = bench.world.ticket_in(StockStatus::Rejected).await;

    let corrected = bench
        .send(bench.version("e-2", |request| request.tare_weight_kg = 15_100))
        .await
        .unwrap()
        .data;

    assert_eq!(corrected.id(), ticket.id());
    let correction = corrected.corrections().last().unwrap();
    assert_eq!(correction.source(), CorrectionSource::Scale);
    let changes = correction.changes().unwrap();
    assert_eq!(changes[0].field, "tare_weight_kg");
    assert_eq!(changes[0].before, FieldValue::Kilograms(15_000));
    assert_eq!(changes[0].after, FieldValue::Kilograms(15_100));
}

async fn producer_change_held(bench: &Bench) -> Ticket {
    let ticket = bench.posted().await;
    let refused = bench
        .send(bench.version("e-2", |request| {
            request.participants[0].external_id = "16".to_string();
        }))
        .await;
    assert_eq!(conflict(refused), "ticket_in_stock");
    bench.stored(&ticket)
}

fn freight(ticket: &Ticket, bench: &Bench) {
    bench.links.link(
        ticket.company_id(),
        ticket.id(),
        TicketLink {
            kind: TicketLinkKind::Freight,
            reference: None,
            record_id: Some(Uuid::now_v7()),
            detail: None,
            allocated: false,
        },
    );
}

#[tokio::test]
async fn a_producer_change_goes_to_review_at_once_and_has_its_links_read_once() {
    let bench = Bench::new();
    let ticket = producer_change_held(&bench).await;
    let change = ticket.pending_scale_change().unwrap();
    assert_eq!(change.status(), ScaleChangeStatus::InReview);
    assert_eq!(change.reasons(), [ReviewReason::ProducerChange]);
    assert_eq!(change.links_checked_at(), None);
    bench.world.store.forget_writes();

    assert_eq!(bench.resolve().await.len(), 1);
    assert!(bench.resolve().await.is_empty());

    let stored = bench.stored(&ticket);
    let change = stored.pending_scale_change().unwrap();
    assert_eq!(change.status(), ScaleChangeStatus::InReview);
    assert_eq!(change.reasons(), [ReviewReason::ProducerChange]);
    assert!(change.links().is_empty());
    assert!(change.links_checked_at().is_some());
    assert_eq!(
        bench.actions(),
        ["weighing.ticket.scale_change_links_checked"]
    );
    assert!(bench.world.store.events().is_empty());
}

#[tokio::test]
async fn a_change_born_in_review_receives_the_links_of_its_ticket() {
    let bench = Bench::new();
    let ticket = producer_change_held(&bench).await;
    freight(&ticket, &bench);

    bench.resolve().await;

    let stored = bench.stored(&ticket);
    let change = stored.pending_scale_change().unwrap();
    assert_eq!(
        change.reasons(),
        [ReviewReason::ProducerChange, ReviewReason::Linked]
    );
    assert_eq!(change.links().len(), 1);
    assert_eq!(stored.stock().status(), StockStatus::Posted);
}

#[tokio::test]
async fn a_failed_reading_of_the_links_is_never_taken_as_no_links() {
    let bench = Bench::new();
    let ticket = producer_change_held(&bench).await;
    bench.links.fail_for(ticket.id());

    assert!(bench.resolve().await.is_empty());

    let stored = bench.stored(&ticket);
    assert_eq!(
        stored.pending_scale_change().unwrap().links_checked_at(),
        None
    );
}

#[tokio::test]
async fn a_run_goes_on_from_the_last_change_the_run_before_it_tried() {
    let bench = Bench::new();
    let unread = producer_change_held(&bench).await;
    bench.links.fail_for(unread.id());
    let mut request = bench.world.request();
    request.external_id = "9002".to_string();
    let next = bench.world.import_request(request).await;
    bench.world.store.update_ticket(next.id(), |ticket| {
        ticket.record_posted(Uuid::now_v7(), None);
    });
    let refused = bench
        .send(bench.version("e-3", |request| {
            request.external_id = "9002".to_string();
            request.participants[0].external_id = "16".to_string();
        }))
        .await;
    assert_eq!(conflict(refused), "ticket_in_stock");
    let last_tried = LastTried::default();
    let run = async || {
        let mut resolver = bench.resolver();
        resolver.batch = 1;
        resolver.pages_per_run = 1;
        let request = ResolveScaleChangesRequest {
            last_tried: &last_tried,
        };
        let response = resolver.handle(&system_caller(), request).await.unwrap();
        let resolved: Vec<_> = response.data.iter().map(Ticket::id).collect();
        (resolved, last_tried.get())
    };

    let (first, stopped_first) = run().await;
    let (second, stopped_second) = run().await;
    let (third, stopped_third) = run().await;

    assert!(first.is_empty());
    assert_eq!(stopped_first.map(|due| due.key.id), Some(unread.id()));
    assert_eq!(second, [next.id()]);
    assert_eq!(stopped_second.map(|due| due.key.id), Some(next.id()));
    assert!(third.is_empty());
    assert_eq!(stopped_third, None);
}

#[tokio::test]
async fn a_change_to_a_ticket_already_reversed_waits_for_a_person() {
    let bench = Bench::new();
    let ticket = bench.world.ticket_in(StockStatus::Reverted).await;

    let refused = bench
        .send(bench.version("e-2", |request| request.gross_weight_kg = 33_100))
        .await;
    bench.resolve().await;

    assert_eq!(conflict(refused), "ticket_in_stock");
    let stored = bench.stored(&ticket);
    assert_eq!(stored.gross_weight_kg(), 33_000);
    assert_eq!(stored.stock().status(), StockStatus::Reverted);
    assert_eq!(
        stored.pending_scale_change().unwrap().status(),
        ScaleChangeStatus::InReview
    );
}

#[tokio::test]
async fn a_new_change_after_the_system_version_was_kept_waits_for_a_person_too() {
    let bench = Bench::new();
    let ticket = bench.weight_change_held().await;
    bench.resolve().await;
    bench
        .decide(
            &owner(bench.world.company_id),
            &ticket,
            ScaleChangeDecision::Decline,
        )
        .await
        .unwrap();
    bench.world.store.update_ticket(ticket.id(), |ticket| {
        ticket.revert().unwrap();
        ticket.record_reversed();
    });

    let refused = bench
        .send(bench.version("e-3", |request| request.gross_weight_kg = 33_200))
        .await;

    assert_eq!(conflict(refused), "ticket_in_stock");
    let stored = bench.stored(&ticket);
    assert_eq!(stored.gross_weight_kg(), 33_000);
    assert!(stored.pending_scale_change().is_some());
}

#[tokio::test]
async fn a_change_made_after_the_ticket_was_excluded_keeps_waiting() {
    let bench = Bench::new();
    let ticket = bench.world.ticket_in(StockStatus::Reverted).await;
    bench.world.detect_open_removal(ticket.id());
    bench.world.store.update_ticket(ticket.id(), |ticket| {
        ticket
            .resolve_scale_removal(Vec::new(), &[], Utc::now())
            .unwrap();
    });

    for _ in 0..2 {
        let refused = bench
            .send(bench.version("e-2", |request| request.gross_weight_kg = 33_100))
            .await;
        assert_eq!(conflict(refused), "ticket_in_stock");
        assert!(bench.resolve().await.is_empty());
    }

    let stored = bench.stored(&ticket);
    assert_eq!(stored.gross_weight_kg(), 33_000);
    assert_eq!(stored.scale_changes().len(), 1);
    assert_eq!(
        stored.pending_scale_change().unwrap().status(),
        ScaleChangeStatus::Open
    );
}

fn change_notices(bench: &Bench, ticket: &Ticket) -> Vec<TicketScaleRemovalToReview> {
    bench
        .world
        .store
        .published::<TicketScaleRemovalToReview>()
        .into_iter()
        .filter(|notice| notice.ticket_id == ticket.id() && notice.kind == ScaleReviewKind::Change)
        .collect()
}

#[tokio::test]
async fn a_change_in_review_at_detection_tells_the_responsible_once_a_day() {
    let bench = Bench::new();
    let ticket = bench.posted().await;

    bench
        .send(bench.version("e-2", |request| {
            request.participants[0].external_id = "16".to_string();
        }))
        .await
        .ok();
    bench
        .send(bench.version("e-3", |request| {
            request.participants[0].external_id = "17".to_string();
        }))
        .await
        .ok();

    let notices = change_notices(&bench, &ticket);
    assert_eq!(notices.len(), 1);
    assert_eq!(notices[0].scale_code, ticket.scale_code());
    let notified = bench
        .stored(&ticket)
        .scale_changes()
        .iter()
        .filter(|change| change.notified_at().is_some())
        .count();
    assert_eq!(notified, 1);
}

#[tokio::test]
async fn a_change_the_resolver_sends_to_review_tells_the_responsible() {
    let bench = Bench::switched_off();
    let ticket = bench.weight_change_held().await;
    assert!(change_notices(&bench, &ticket).is_empty());

    bench.resolve().await;

    assert_eq!(change_notices(&bench, &ticket).len(), 1);
}

#[tokio::test]
async fn a_change_back_in_review_after_a_refused_reversal_tells_the_responsible() {
    let bench = Bench::new();
    let ticket = bench.weight_change_held().await;
    bench.reversing_by_the_system(&ticket);
    assert!(change_notices(&bench, &ticket).is_empty());

    bench
        .answer(
            &bench.stored(&ticket),
            StockResult::ReversalRejected {
                code: "insufficient_stock".to_string(),
                title_id: None,
            },
        )
        .await;

    assert_eq!(change_notices(&bench, &ticket).len(), 1);
}

#[tokio::test]
async fn a_weight_change_waits_for_a_person_even_with_the_old_setting_on() {
    let bench = Bench::new();
    let ticket = bench.weight_change_held().await;

    assert_eq!(bench.resolve().await.len(), 1);
    assert!(bench.resolve().await.is_empty());

    let stored = bench.stored(&ticket);
    assert_eq!(stored.stock().status(), StockStatus::Posted);
    assert_eq!(stored.gross_weight_kg(), 33_000);
    let change = stored.pending_scale_change().unwrap();
    assert_eq!(change.status(), ScaleChangeStatus::InReview);
    assert_eq!(change.reasons(), [ReviewReason::AutoOff]);
    assert_eq!(bench.actions(), ["weighing.ticket.scale_change_to_review"]);
}

#[tokio::test]
async fn a_change_reversed_when_the_version_changed_ends_in_review_and_only_a_person_applies_it() {
    let bench = Bench::new();
    let ticket = bench.weight_change_held().await;
    bench.reversing_by_the_system(&ticket);

    bench
        .answer(&bench.stored(&ticket), StockResult::Reversed)
        .await;

    let reversed = bench.stored(&ticket);
    assert_eq!(reversed.stock().status(), StockStatus::Reverted);
    assert_eq!(reversed.gross_weight_kg(), 33_000);
    let change = reversed.pending_scale_change().unwrap();
    assert_eq!(change.status(), ScaleChangeStatus::InReview);
    assert_eq!(change.reasons(), [ReviewReason::AutoOff]);
    assert!(change.reversed_at().is_some());
    assert_eq!(change_notices(&bench, &ticket).len(), 1);
    assert!(
        bench
            .world
            .store
            .published::<TicketStockRequested>()
            .is_empty()
    );
    let retried = bench
        .send(bench.version("e-2", |request| request.gross_weight_kg = 33_100))
        .await;
    assert_eq!(conflict(retried), "ticket_in_stock");
    assert_eq!(bench.stored(&ticket).gross_weight_kg(), 33_000);

    let applied = bench
        .decide(
            &owner(bench.world.company_id),
            &ticket,
            ScaleChangeDecision::Apply,
        )
        .await
        .unwrap();

    assert_eq!(applied.gross_weight_kg(), 33_100);
    assert_eq!(applied.stock().status(), StockStatus::Requested);
    assert_eq!(
        applied.corrections().last().unwrap().source(),
        CorrectionSource::Scale
    );
}

#[tokio::test]
async fn a_refused_reversal_sends_the_change_to_review() {
    let bench = Bench::new();
    let ticket = bench.weight_change_held().await;
    bench.reversing_by_the_system(&ticket);

    bench
        .answer(
            &bench.stored(&ticket),
            StockResult::ReversalRejected {
                code: "insufficient_stock".to_string(),
                title_id: None,
            },
        )
        .await;

    let change = bench
        .stored(&ticket)
        .pending_scale_change()
        .cloned()
        .unwrap();
    assert_eq!(change.status(), ScaleChangeStatus::InReview);
    assert_eq!(change.reasons(), [ReviewReason::InsufficientStock]);
}

async fn used_last_24h(bench: &Bench) -> i64 {
    bench
        .world
        .store
        .auto_reversal_volumes(
            bench.world.company_id,
            &[bench.world.scale.id()],
            Utc::now(),
        )
        .await
        .unwrap()
        .remove(&bench.world.scale.id())
        .unwrap()
        .used_last_24h
}

#[tokio::test]
async fn a_person_applying_after_a_refused_automatic_reversal_is_recorded_as_the_scale_and_leaves_the_cap()
 {
    let bench = Bench::new();
    let ticket = bench.weight_change_held().await;
    bench.reversing_by_the_system(&ticket);
    assert_eq!(used_last_24h(&bench).await, 1);
    bench
        .answer(
            &bench.stored(&ticket),
            StockResult::ReversalRejected {
                code: "insufficient_stock".to_string(),
                title_id: None,
            },
        )
        .await;
    assert!(
        !bench
            .stored(&ticket)
            .pending_scale_change()
            .unwrap()
            .automatic()
    );

    let reverting = bench
        .decide(
            &owner(bench.world.company_id),
            &ticket,
            ScaleChangeDecision::Apply,
        )
        .await
        .unwrap();
    bench.answer(&reverting, StockResult::Reversed).await;

    let applied = bench.stored(&ticket);
    assert_eq!(applied.gross_weight_kg(), 33_100);
    assert_eq!(
        applied.corrections().last().unwrap().source(),
        CorrectionSource::Scale
    );
    assert!(!applied.latest_scale_change().unwrap().automatic());
    assert_eq!(used_last_24h(&bench).await, 0);
}

#[tokio::test]
async fn a_change_time_ahead_of_the_clock_is_refused_and_one_before_the_weighing_is_ignored() {
    let bench = Bench::new();
    let ticket = bench.posted().await;
    bench
        .world
        .store
        .update_scale(bench.world.scale.id(), |scale| {
            scale.turn_auto_resolve_on_for_test(Utc::now() - Duration::days(1))
        });

    let ahead = bench
        .send(bench.version("e-2", |request| {
            request.gross_weight_kg = 33_100;
            request.changed_at_scale_at = Some(Utc::now() + Duration::hours(1));
        }))
        .await;
    match ahead {
        Err(UseCaseError::Domain(DomainError::Invalid { field, .. })) => {
            assert_eq!(field, "changed_at_scale_at")
        }
        Err(other) => panic!("expected invalid, got {other:?}"),
        Ok(_) => panic!("expected invalid, got Ok"),
    }
    assert!(bench.stored(&ticket).pending_scale_change().is_none());

    let before_weighing = bench
        .send(bench.version("e-3", |request| {
            request.gross_weight_kg = 33_100;
            request.changed_at_scale_at = Some(moment("2020-01-01T00:00:00Z"));
        }))
        .await;
    assert_eq!(conflict(before_weighing), "ticket_in_stock");
    let change = bench
        .stored(&ticket)
        .pending_scale_change()
        .cloned()
        .unwrap();
    assert_eq!(change.changed_at_scale_at(), None);

    bench.resolve().await;
    assert_eq!(
        bench
            .stored(&ticket)
            .pending_scale_change()
            .unwrap()
            .reasons(),
        [ReviewReason::AutoOff]
    );
}

#[tokio::test]
async fn versions_going_back_and_forth_keep_at_most_five_changes_a_day_and_update_the_waiting_one()
{
    let bench = Bench::switched_off();
    let ticket = bench.posted().await;

    for (index, gross) in [
        33_100, 33_200, 33_100, 33_200, 33_100, 33_200, 33_100, 33_300,
    ]
    .into_iter()
    .enumerate()
    {
        let refused = bench
            .send(bench.version(&format!("e-{index}"), |request| {
                request.gross_weight_kg = gross
            }))
            .await;
        assert_eq!(conflict(refused), "ticket_in_stock");
    }

    let stored = bench.stored(&ticket);
    assert_eq!(stored.scale_changes().len(), 5);
    assert_eq!(
        stored.pending_scale_change().unwrap().changes()[0].after,
        FieldValue::Kilograms(33_300)
    );
}

#[tokio::test]
async fn with_the_switch_off_the_change_goes_to_review() {
    let bench = Bench::switched_off();
    let ticket = bench.weight_change_held().await;

    bench.resolve().await;

    let change = bench
        .stored(&ticket)
        .pending_scale_change()
        .cloned()
        .unwrap();
    assert_eq!(change.status(), ScaleChangeStatus::InReview);
    assert_eq!(change.reasons(), [ReviewReason::AutoOff]);
}

#[tokio::test]
async fn without_the_posted_harvest_the_change_goes_to_review() {
    let bench = Bench::new();
    let ticket = bench.world.ticket_in(StockStatus::Posted).await;
    let refused = bench
        .send(bench.version("e-2", |request| request.gross_weight_kg = 33_100))
        .await;
    assert_eq!(conflict(refused), "ticket_in_stock");

    bench.resolve().await;

    let change = bench
        .stored(&ticket)
        .pending_scale_change()
        .cloned()
        .unwrap();
    assert_eq!(
        change.reasons(),
        [ReviewReason::HarvestUnknown, ReviewReason::AutoOff]
    );
}

#[tokio::test]
async fn a_new_date_in_another_harvest_says_so_in_the_review() {
    let bench = Bench::new();
    bench.harvests.answer_dates_with(Some(Some(Uuid::now_v7())));
    let other = bench.posted().await;
    let refused = bench
        .send(bench.version("e-2", |request| {
            request.second_weighing_at = moment("2026-10-13T15:55:00-03:00")
        }))
        .await;
    assert_eq!(conflict(refused), "ticket_in_stock");
    bench.resolve().await;
    assert_eq!(
        bench
            .stored(&other)
            .pending_scale_change()
            .unwrap()
            .reasons(),
        [ReviewReason::DateOtherHarvest, ReviewReason::AutoOff]
    );

    let bench = Bench::new();
    bench
        .harvests
        .answer_dates_with(Some(Some(bench.world.harvest)));
    let same = bench.posted().await;
    let refused = bench
        .send(bench.version("e-2", |request| {
            request.second_weighing_at = moment("2026-10-13T15:55:00-03:00")
        }))
        .await;
    assert_eq!(conflict(refused), "ticket_in_stock");
    bench.resolve().await;
    assert_eq!(
        bench
            .stored(&same)
            .pending_scale_change()
            .unwrap()
            .reasons(),
        [ReviewReason::AutoOff]
    );
}

#[tokio::test]
async fn a_linked_ticket_keeps_its_change_in_review_with_the_links() {
    let bench = Bench::new();
    let ticket = bench.weight_change_held().await;
    bench.links.link(
        ticket.company_id(),
        ticket.id(),
        TicketLink {
            kind: TicketLinkKind::Freight,
            reference: None,
            record_id: Some(Uuid::now_v7()),
            detail: None,
            allocated: false,
        },
    );

    bench.resolve().await;

    let change = bench
        .stored(&ticket)
        .pending_scale_change()
        .cloned()
        .unwrap();
    assert_eq!(
        change.reasons(),
        [ReviewReason::AutoOff, ReviewReason::Linked]
    );
    assert_eq!(change.links().len(), 1);
    assert_eq!(bench.stored(&ticket).stock().status(), StockStatus::Posted);
}

#[tokio::test]
async fn the_daily_cap_counts_the_automatic_reversals_of_changes() {
    let bench = Bench::new();
    let first = bench.weight_change_held().await;
    bench.reversing_by_the_system(&first);

    let volume = bench
        .world
        .store
        .auto_reversal_volumes(
            bench.world.company_id,
            &[bench.world.scale.id()],
            Utc::now(),
        )
        .await
        .unwrap()
        .remove(&bench.world.scale.id())
        .unwrap();

    assert_eq!(volume.used_last_24h, 1);
    assert!(
        bench
            .stored(&first)
            .pending_scale_change()
            .unwrap()
            .reversal_requested_at()
            .is_some()
    );
}

#[tokio::test]
async fn declining_keeps_the_ticket_and_the_scale_version_then_answers_200() {
    let bench = Bench::switched_off();
    let ticket = bench.weight_change_held().await;
    bench.resolve().await;

    let declined = bench
        .decide(
            &owner(bench.world.company_id),
            &ticket,
            ScaleChangeDecision::Decline,
        )
        .await
        .unwrap();

    assert_eq!(declined.gross_weight_kg(), 33_000);
    assert_eq!(
        declined.latest_scale_change().unwrap().status(),
        ScaleChangeStatus::Declined
    );
    let retried = bench
        .send(bench.version("e-2", |request| request.gross_weight_kg = 33_100))
        .await
        .unwrap()
        .data;
    assert_eq!(retried.gross_weight_kg(), 33_000);
    assert!(retried.pending_scale_change().is_none());
}

#[tokio::test]
async fn applying_on_a_posted_ticket_reverts_it_and_the_answer_applies_and_reposts() {
    let bench = Bench::switched_off();
    let ticket = bench.weight_change_held().await;
    bench.resolve().await;
    let person = owner(bench.world.company_id);

    let reverting = bench
        .decide(&person, &ticket, ScaleChangeDecision::Apply)
        .await
        .unwrap();
    assert_eq!(reverting.stock().status(), StockStatus::ReversalRequested);
    let change = reverting.pending_scale_change().unwrap();
    assert_eq!(change.status(), ScaleChangeStatus::Reverting);
    assert!(!change.automatic());
    assert_eq!(change.resolved_by_user_id(), person.user_id());
    assert_eq!(change.decision_reason(), Some("Conferido no papel"));
    let actions = bench.world.store.actions();
    let requested = actions
        .iter()
        .find(|action| action.action == "weighing.ticket.scale_change_reversal_requested")
        .unwrap();
    assert_eq!(requested.personal_fields, ["/decision_reason"]);

    bench.answer(&reverting, StockResult::Reversed).await;

    let applied = bench.stored(&ticket);
    assert_eq!(
        applied.latest_scale_change().unwrap().decision_reason(),
        Some("Conferido no papel")
    );
    assert_eq!(applied.gross_weight_kg(), 33_100);
    assert_eq!(applied.stock().status(), StockStatus::Requested);
    assert_eq!(
        applied.corrections().last().unwrap().source(),
        CorrectionSource::Scale
    );
}

#[tokio::test]
async fn a_change_on_a_linked_ticket_is_accepted_only_by_who_may_undo_it_and_anyone_keeps_it() {
    for decision in [ScaleChangeDecision::Apply, ScaleChangeDecision::Decline] {
        let bench = Bench::switched_off();
        let ticket = bench.weight_change_held().await;
        bench.resolve().await;
        bench
            .links
            .link(ticket.company_id(), ticket.id(), nota("1234"));
        bench.world.store.forget_writes();
        let held = bench.stored(&ticket);
        let clerk = member(ticket.company_id(), &["ticket:update"]);

        let decided = bench.decide(&clerk, &ticket, decision).await;

        if decision == ScaleChangeDecision::Decline {
            let kept = decided.unwrap();
            assert_eq!(
                kept.latest_scale_change().unwrap().status(),
                ScaleChangeStatus::Declined
            );
            continue;
        }
        assert!(matches!(
            decided,
            Err(UseCaseError::ForbiddenBecause { .. })
        ));
        assert_eq!(bench.stored(&ticket), held);
        assert!(bench.world.store.events().is_empty());
        assert!(bench.actions().is_empty());

        let who_may = member(
            ticket.company_id(),
            &["ticket:update", "linked_ticket:manage"],
        );
        let reverting = bench.decide(&who_may, &ticket, decision).await.unwrap();
        assert_eq!(reverting.stock().status(), StockStatus::ReversalRequested);
        let actions = bench.world.store.actions();
        let undone = actions
            .iter()
            .find(|action| action.action == "weighing.ticket.revert")
            .unwrap();
        assert_eq!(
            undone.after.as_ref().unwrap()["links"],
            serde_json::json!([{ "kind": "nfe", "number": "1234" }])
        );
    }
}

#[tokio::test]
async fn applying_a_change_of_the_scale_on_a_posted_ticket_takes_its_residue_back_too() {
    let bench = Bench::switched_off();
    let ticket = bench.weight_change_held().await;
    bench.resolve().await;
    let residue = TicketResidue::new(Uuid::now_v7(), Uuid::now_v7(), 600_000).unwrap();
    bench.world.store.update_ticket(ticket.id(), |ticket| {
        ticket.record_residue(Some(ResidueAnswer::Recorded(residue)));
    });

    bench
        .decide(
            &owner(bench.world.company_id),
            &ticket,
            ScaleChangeDecision::Apply,
        )
        .await
        .unwrap();

    assert_eq!(
        bench
            .world
            .store
            .published::<TicketStockReversalRequested>()[0]
            .residue_movement_id,
        Some(residue.movement_id())
    );
}

#[tokio::test]
async fn applying_on_a_ticket_out_of_the_stock_applies_at_once_and_reposts() {
    let bench = Bench::switched_off();
    let ticket = bench.weight_change_held().await;
    bench.resolve().await;
    bench.world.store.update_ticket(ticket.id(), |ticket| {
        ticket.revert().unwrap();
        ticket.record_reversed();
    });

    let applied = bench
        .decide(
            &owner(bench.world.company_id),
            &ticket,
            ScaleChangeDecision::Apply,
        )
        .await
        .unwrap();

    assert_eq!(applied.gross_weight_kg(), 33_100);
    assert_eq!(applied.stock().status(), StockStatus::Requested);
    assert_eq!(
        applied.latest_scale_change().unwrap().status(),
        ScaleChangeStatus::Applied
    );
    assert!(
        bench
            .actions()
            .contains(&"weighing.ticket.scale_change_applied".to_string())
    );
}

#[tokio::test]
async fn applying_sends_no_entry_to_the_stock_while_its_note_has_a_purchase_of_supplies() {
    let bench = Bench::switched_off();
    let ticket = bench.weight_change_held().await;
    bench.resolve().await;
    bench.world.store.update_ticket(ticket.id(), |ticket| {
        ticket.revert().unwrap();
        ticket.record_reversed();
    });
    bench.world.store.tie_to_supplies(ticket.id(), "4820");
    bench.world.store.forget_writes();
    let owner = owner(bench.world.company_id);

    let refused = bench
        .decide(&owner, &ticket, ScaleChangeDecision::Apply)
        .await;
    let after = bench.stored(&ticket);
    let written = bench.actions();
    let declined = bench
        .decide(&owner, &ticket, ScaleChangeDecision::Decline)
        .await;

    assert_eq!(rule(refused), "ticket_note_has_purchase");
    assert_eq!(after.gross_weight_kg(), 33_000);
    assert_eq!(after.stock().status(), StockStatus::Reverted);
    assert!(after.pending_scale_change().is_some());
    assert!(written.is_empty());
    assert!(declined.is_ok());
}

#[tokio::test]
async fn deciding_needs_ticket_update_a_user_and_a_change_in_review_of_the_company() {
    let bench = Bench::switched_off();
    let ticket = bench.weight_change_held().await;
    let company = bench.world.company_id;

    assert_eq!(
        rule(
            bench
                .decide(&owner(company), &ticket, ScaleChangeDecision::Decline)
                .await
        ),
        "scale_change_not_in_review"
    );
    bench.resolve().await;
    assert!(matches!(
        bench
            .decide(
                &member(company, &["ticket:read"]),
                &ticket,
                ScaleChangeDecision::Apply
            )
            .await,
        Err(UseCaseError::Forbidden(_))
    ));
    assert!(matches!(
        bench
            .decide(
                &integration(company, &["ticket:update"]),
                &ticket,
                ScaleChangeDecision::Apply
            )
            .await,
        Err(UseCaseError::Forbidden(_))
    ));
    assert!(matches!(
        bench
            .decide(&owner(Uuid::now_v7()), &ticket, ScaleChangeDecision::Apply)
            .await,
        Err(UseCaseError::NotFound(_))
    ));
    assert!(
        bench
            .decide(
                &member(company, &["ticket:update"]),
                &ticket,
                ScaleChangeDecision::Decline
            )
            .await
            .is_ok()
    );
}

#[tokio::test]
async fn a_decision_without_a_reason_is_refused_and_changes_nothing() {
    let bench = Bench::switched_off();
    let ticket = bench.weight_change_held().await;
    bench.resolve().await;
    bench.world.store.forget_writes();

    for decision in [ScaleChangeDecision::Apply, ScaleChangeDecision::Decline] {
        let refused = DecideScaleChangeUseCase::new(
            bench.world.store.clone(),
            bench.sources(),
            nothing_linked(),
            decision,
        )
        .handle(
            &owner(bench.world.company_id),
            DecideScaleChangeRequest {
                id: ticket.id(),
                reason: "  ".to_string(),
            },
        )
        .await;
        assert!(matches!(
            refused,
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "reason",
                ..
            }))
        ));
    }

    assert!(bench.actions().is_empty());
    let stored = bench.stored(&ticket);
    let change = stored.pending_scale_change().unwrap();
    assert_eq!(change.status(), ScaleChangeStatus::InReview);
    assert_eq!(change.decision_reason(), None);
}

#[tokio::test]
async fn a_plate_changed_after_the_system_version_was_kept_does_not_reopen_the_review() {
    let bench = Bench::switched_off();
    let ticket = bench.weight_change_held().await;
    bench.resolve().await;
    bench
        .decide(
            &owner(bench.world.company_id),
            &ticket,
            ScaleChangeDecision::Decline,
        )
        .await
        .unwrap();

    let resent = bench
        .send(bench.version("e-3", |request| {
            request.gross_weight_kg = 33_100;
            request.tractor_plate = Some("XYZ9A88".to_string());
        }))
        .await
        .unwrap()
        .data;

    assert_eq!(resent.tractor_plate().unwrap().as_str(), "XYZ9A88");
    assert_eq!(resent.gross_weight_kg(), 33_000);
    assert!(resent.pending_scale_change().is_none());
    assert_eq!(resent.scale_changes().len(), 1);

    let other_weight = bench
        .send(bench.version("e-4", |request| request.gross_weight_kg = 33_200))
        .await;
    assert_eq!(conflict(other_weight), "ticket_in_stock");
    assert!(bench.stored(&ticket).pending_scale_change().is_some());
}

#[tokio::test]
async fn a_change_held_out_of_the_stock_does_not_ask_to_undo_a_posting() {
    let bench = Bench::switched_off();
    let ticket = bench.posted().await;
    bench.world.store.update_ticket(ticket.id(), |ticket| {
        ticket.revert().unwrap();
        ticket.record_reversed();
    });

    for _ in 0..2 {
        match bench
            .send(bench.version("e-2", |request| request.gross_weight_kg = 33_100))
            .await
        {
            Err(UseCaseError::Conflict { code, message }) => {
                assert_eq!(code, "ticket_in_stock");
                assert_eq!(
                    message,
                    "A alteração feita na balança espera a decisão de uma pessoa em Balança: para revisar."
                );
            }
            _ => panic!("expected ticket_in_stock"),
        }
    }
}

#[tokio::test]
async fn a_change_of_a_ticket_reverted_by_a_person_goes_to_review_instead_of_being_imported() {
    let bench = Bench::switched_off();
    let ticket = bench.weight_change_held().await;
    bench.world.store.update_ticket(ticket.id(), |ticket| {
        ticket.revert().unwrap();
        ticket.record_reversed();
    });

    let retried = bench
        .send(bench.version("e-2", |request| request.gross_weight_kg = 33_100))
        .await;
    bench.resolve().await;

    assert_eq!(conflict(retried), "ticket_in_stock");
    let stored = bench.stored(&ticket);
    assert_eq!(stored.gross_weight_kg(), 33_000);
    assert_eq!(
        stored.pending_scale_change().unwrap().status(),
        ScaleChangeStatus::InReview
    );
}

#[tokio::test]
async fn a_ticket_excluded_at_the_scale_supersedes_its_change() {
    let bench = Bench::new();
    let ticket = bench.weight_change_held().await;
    bench.world.store.update_ticket(ticket.id(), |ticket| {
        ticket.revert().unwrap();
        ticket.record_reversed();
    });
    bench.world.detect_open_removal(ticket.id());
    bench.world.store.update_ticket(ticket.id(), |ticket| {
        ticket
            .resolve_scale_removal(Vec::new(), &[], Utc::now())
            .unwrap();
    });

    bench.resolve().await;

    let stored = bench.stored(&ticket);
    assert!(stored.pending_scale_change().is_none());
    assert_eq!(
        stored.scale_changes()[0].status(),
        ScaleChangeStatus::Superseded
    );
}

#[tokio::test]
async fn the_summary_counts_the_changes_in_review() {
    let bench = Bench::switched_off();
    bench.weight_change_held().await;
    bench.resolve().await;

    let summary = ScaleReviewSummaryUseCase::new(bench.world.store.clone(), bench.sources())
        .handle(&owner(bench.world.company_id), ScaleReviewSummaryRequest)
        .await
        .unwrap()
        .data;

    assert_eq!(summary.changes, 1);
}

struct Redo {
    bench: Bench,
    old: Ticket,
}

impl Redo {
    async fn new(redo: impl FnOnce(&mut RegisterTicketRequest)) -> Self {
        let bench = Bench::new();
        let old = bench.world.ticket_in(StockStatus::Reverted).await;
        bench.world.detect_removal(old.id());
        let mut request = bench.world.request();
        request.external_id = "9002".to_string();
        redo(&mut request);
        bench.world.import_request(request).await;
        bench.world.store.forget_writes();
        Self { bench, old }
    }

    async fn suggested_before(&self) -> Uuid {
        let new_id = self.new_ticket().id();
        suggested_before(self.bench.world.store.as_ref(), &self.old, new_id).await
    }

    fn new_ticket(&self) -> Ticket {
        self.bench
            .world
            .store
            .tickets()
            .into_iter()
            .find(|ticket| ticket.external_id() == "9002")
            .unwrap()
    }

    async fn set_reason(
        &self,
        actor: &shared_kernel::Actor,
        reason: &str,
        redo_ticket_id: Option<Uuid>,
    ) -> Result<Ticket, UseCaseError> {
        SetScaleRemovalReasonUseCase::new(self.bench.world.store.clone(), self.bench.sources())
            .handle(
                actor,
                SetScaleRemovalReasonRequest {
                    id: self.old.id(),
                    reason: Some(reason.to_string()),
                    note: None,
                    redo_ticket_id,
                },
            )
            .await
            .map(|response| response.data)
    }
}

#[tokio::test]
async fn a_pair_suggested_before_is_confirmed_by_the_person_who_gives_the_reason() {
    let redo = Redo::new(|_| {}).await;
    let person = owner(redo.bench.world.company_id);
    let pair = redo.suggested_before().await;

    redo.set_reason(&person, "wrong_weight_redone", Some(redo.new_ticket().id()))
        .await
        .unwrap();

    let pairs = redo.bench.world.store.redos();
    assert_eq!(pairs.len(), 1);
    assert_eq!(pairs[0].id(), pair);
    assert_eq!(pairs[0].status(), RedoStatus::Confirmed);
    assert_eq!(pairs[0].resolved_by_user_id(), person.user_id());
}

#[tokio::test]
async fn a_person_pairs_by_hand_with_wrong_weight_redone_and_undoes_it() {
    let redo = Redo::new(|request| request.scale_code = "48299".to_string()).await;
    let person = owner(redo.bench.world.company_id);
    let new_id = redo.new_ticket().id();

    assert_eq!(
        match redo.set_reason(&person, "duplicate", Some(new_id)).await {
            Err(UseCaseError::Domain(DomainError::Invalid { field, .. })) => field,
            other => panic!("expected invalid, got {other:?}"),
        },
        "redo_ticket_id"
    );
    redo.set_reason(&person, "wrong_weight_redone", Some(new_id))
        .await
        .unwrap();

    let pairs = redo.bench.world.store.redos();
    assert_eq!(pairs.len(), 1);
    assert_eq!(pairs[0].matched_on(), [RedoMatch::Manual]);
    assert_eq!(pairs[0].resolved_by_user_id(), person.user_id());

    let old = RejectScaleRedoUseCase::new(redo.bench.world.store.clone(), redo.bench.sources())
        .handle(&person, RejectScaleRedoRequest { id: pairs[0].id() })
        .await
        .unwrap()
        .data;
    assert_eq!(old.id(), redo.old.id());
    assert_eq!(
        redo.bench.world.store.redos()[0].status(),
        RedoStatus::Rejected
    );
    assert_eq!(
        rule(
            RejectScaleRedoUseCase::new(redo.bench.world.store.clone(), redo.bench.sources())
                .handle(&person, RejectScaleRedoRequest { id: pairs[0].id() })
                .await
        ),
        "scale_redo_not_open"
    );
}

#[tokio::test]
async fn the_new_ticket_of_a_pair_may_not_be_deleted_at_the_scale_nor_paired_twice() {
    let redo = Redo::new(|request| request.scale_code = "48299".to_string()).await;
    let person = owner(redo.bench.world.company_id);
    let new_id = redo.new_ticket().id();

    assert_eq!(
        rule(
            redo.set_reason(&person, "wrong_weight_redone", Some(redo.old.id()))
                .await
        ),
        "scale_redo_ticket_excluded"
    );
    redo.set_reason(&person, "wrong_weight_redone", Some(new_id))
        .await
        .unwrap();

    let mut request = redo.bench.world.request();
    request.external_id = "9003".to_string();
    request.scale_code = "48300".to_string();
    let another = redo.bench.world.import_request(request).await;
    redo.bench.world.detect_removal(another.id());
    let result =
        SetScaleRemovalReasonUseCase::new(redo.bench.world.store.clone(), redo.bench.sources())
            .handle(
                &person,
                SetScaleRemovalReasonRequest {
                    id: another.id(),
                    reason: Some("wrong_weight_redone".to_string()),
                    note: None,
                    redo_ticket_id: Some(new_id),
                },
            )
            .await;
    assert!(matches!(
        result,
        Err(UseCaseError::Conflict {
            code: "scale_redo_in_use",
            ..
        })
    ));
}

#[tokio::test]
async fn a_newer_version_supersedes_a_change_already_in_review() {
    let bench = Bench::new();
    let ticket = bench.posted().await;
    let producer = |bench: &Bench, event_id: &str, code: &str| {
        let code = code.to_string();
        bench.version(event_id, move |request| {
            request.participants[0].external_id = code
        })
    };
    assert_eq!(
        conflict(bench.send(producer(&bench, "e-2", "16")).await),
        "ticket_in_stock"
    );

    let newer = bench.send(producer(&bench, "e-3", "17")).await;

    assert_eq!(conflict(newer), "ticket_in_stock");
    let stored = bench.stored(&ticket);
    let statuses: Vec<_> = stored
        .scale_changes()
        .iter()
        .map(|change| change.status())
        .collect();
    assert_eq!(
        statuses,
        [ScaleChangeStatus::Superseded, ScaleChangeStatus::InReview]
    );
    assert_eq!(
        stored.pending_scale_change().unwrap().reasons(),
        [ReviewReason::ProducerChange]
    );
}

#[tokio::test]
async fn a_newer_version_while_reverting_applies_its_other_fields_and_waits() {
    let bench = Bench::new();
    let ticket = bench.weight_change_held().await;
    bench.reversing_by_the_system(&ticket);
    assert_eq!(
        bench
            .stored(&ticket)
            .pending_scale_change()
            .unwrap()
            .status(),
        ScaleChangeStatus::Reverting
    );

    let newer = bench
        .send(bench.version("e-3", |request| {
            request.gross_weight_kg = 33_200;
            request.tractor_plate = Some("XYZ9A88".to_string());
        }))
        .await;

    assert_eq!(conflict(newer), "ticket_in_stock");
    let stored = bench.stored(&ticket);
    assert_eq!(stored.tractor_plate().unwrap().as_str(), "XYZ9A88");
    assert_eq!(stored.scale_changes().len(), 1);
    let change = stored.pending_scale_change().unwrap();
    assert_eq!(change.status(), ScaleChangeStatus::Reverting);
    assert_eq!(change.changes()[0].after, FieldValue::Kilograms(33_100));
    assert_eq!(stored.gross_weight_kg(), 33_000);
}

#[tokio::test]
async fn a_change_waits_while_its_stock_is_in_flight() {
    let bench = Bench::new();
    let ticket = bench.weight_change_held().await;
    bench.world.store.update_ticket(ticket.id(), |ticket| {
        ticket.revert().unwrap();
    });

    assert!(bench.resolve().await.is_empty());

    let stored = bench.stored(&ticket);
    assert_eq!(
        stored.pending_scale_change().unwrap().status(),
        ScaleChangeStatus::Open
    );
    assert!(bench.actions().is_empty());
}

#[tokio::test]
async fn a_change_waits_while_a_deletion_holds_the_ticket() {
    for open in [true, false] {
        let bench = Bench::new();
        let ticket = bench.weight_change_held().await;
        if open {
            bench.world.detect_open_removal(ticket.id());
        } else {
            bench.world.detect_removal(ticket.id());
        }

        assert!(bench.resolve().await.is_empty(), "open: {open}");

        let stored = bench.stored(&ticket);
        assert_eq!(
            stored.pending_scale_change().unwrap().status(),
            ScaleChangeStatus::Open,
            "open: {open}"
        );
        assert_eq!(stored.stock().status(), StockStatus::Posted, "open: {open}");
    }
}

#[tokio::test]
async fn a_change_is_resolved_when_the_deletion_was_kept_in_the_system() {
    let bench = Bench::new();
    let ticket = bench.weight_change_held().await;
    bench.world.detect_removal(ticket.id());
    bench.world.store.update_ticket(ticket.id(), |ticket| {
        ticket
            .set_scale_removal_reason(
                crate::enterprise::value_objects::deletion_reason::DeletionReason::chosen(
                    "test", None,
                )
                .unwrap(),
                Uuid::now_v7(),
                Utc::now(),
            )
            .unwrap();
        ticket
            .keep_scale_removal(Uuid::now_v7(), Utc::now())
            .unwrap();
    });
    assert!(!bench.stored(&ticket).held_by_scale_removal());

    bench.resolve().await;

    assert_eq!(
        bench
            .stored(&ticket)
            .pending_scale_change()
            .unwrap()
            .status(),
        ScaleChangeStatus::InReview
    );
}

#[tokio::test]
async fn transport_fields_only_update_the_ticket_even_with_everything_linked() {
    let bench = Bench::new();
    let ticket = bench.posted().await;
    for kind in [
        TicketLinkKind::Freight,
        TicketLinkKind::Nfe,
        TicketLinkKind::ServiceContract,
    ] {
        bench.links.link(
            ticket.company_id(),
            ticket.id(),
            TicketLink {
                kind,
                reference: None,
                record_id: Some(Uuid::now_v7()),
                detail: None,
                allocated: false,
            },
        );
    }

    let updated = bench
        .send(bench.version("e-2", |request| {
            request.tractor_plate = Some("XYZ9A88".to_string());
            request.trailer_plates = vec!["QWE1R23".to_string()];
            request.participants[1].external_id = "8".to_string();
            request.participants[1].name = "Outro Motorista".to_string();
        }))
        .await
        .unwrap()
        .data;

    assert_eq!(updated.stock().status(), StockStatus::Posted);
    assert!(updated.pending_scale_change().is_none());
    assert!(updated.scale_changes().is_empty());
    assert_eq!(updated.corrections().len(), ticket.corrections().len() + 1);
    assert!(bench.resolve().await.is_empty());
    assert_eq!(bench.stored(&ticket).stock().status(), StockStatus::Posted);
    assert!(bench.world.store.events().is_empty());
    assert_eq!(bench.actions().len(), 1);
    let correction = updated.corrections().last().unwrap();
    assert_eq!(correction.source(), CorrectionSource::Scale);
    assert!(updated.is_corrected());
}

#[tokio::test]
async fn a_discount_measured_value_with_the_same_kilograms_is_applied_at_once() {
    let bench = Bench::new();
    let ticket = bench.posted().await;

    let updated = bench
        .send(bench.version("e-2", |request| {
            request.discounts[0].measured_value =
                Some(crate::application::usecases::fixtures::decimal("16.500"));
            request.discounts[0].discount_percentage =
                Some(crate::application::usecases::fixtures::decimal("2"));
        }))
        .await
        .unwrap()
        .data;

    assert!(updated.pending_scale_change().is_none());
    assert_eq!(updated.stock().status(), StockStatus::Posted);
    assert_eq!(updated.corrections().len(), ticket.corrections().len() + 1);
    assert_eq!(
        updated.corrections().last().unwrap().source(),
        CorrectionSource::Scale
    );
}

#[tokio::test]
async fn a_discount_with_other_kilograms_waits_for_the_resolver() {
    let bench = Bench::new();
    let ticket = bench.posted().await;

    let refused = bench
        .send(bench.version("e-2", |request| {
            request.discounts[0].weight_kg = crate::application::usecases::fixtures::decimal("500");
        }))
        .await;

    assert_eq!(conflict(refused), "ticket_in_stock");
    let change = bench
        .stored(&ticket)
        .pending_scale_change()
        .cloned()
        .unwrap();
    assert_eq!(change.status(), ScaleChangeStatus::Open);
    assert_eq!(change.changes()[0].field, "discounts");
}

#[tokio::test]
async fn rejecting_a_pair_needs_ticket_update_a_user_and_the_same_company() {
    let redo = Redo::new(|_| {}).await;
    let pair = redo.suggested_before().await;
    let company = redo.bench.world.company_id;
    let reject = |actor: shared_kernel::Actor| {
        let redo = &redo;
        async move {
            RejectScaleRedoUseCase::new(redo.bench.world.store.clone(), redo.bench.sources())
                .handle(&actor, RejectScaleRedoRequest { id: pair })
                .await
        }
    };

    assert!(matches!(
        reject(member(company, &["ticket:read"])).await,
        Err(UseCaseError::Forbidden(_))
    ));
    assert!(matches!(
        reject(integration(company, &["ticket:update"])).await,
        Err(UseCaseError::Forbidden(_))
    ));
    assert!(matches!(
        reject(owner(Uuid::now_v7())).await,
        Err(UseCaseError::NotFound(_))
    ));
    assert_eq!(
        redo.bench.world.store.redos()[0].status(),
        RedoStatus::Suggested
    );
    assert!(reject(member(company, &["ticket:update"])).await.is_ok());
}

#[tokio::test]
async fn pairing_by_hand_with_a_ticket_of_another_company_or_scale_is_not_found() {
    let redo = Redo::new(|request| request.scale_code = "48299".to_string()).await;
    let person = owner(redo.bench.world.company_id);

    let result = redo
        .set_reason(&person, "wrong_weight_redone", Some(Uuid::now_v7()))
        .await;

    assert!(matches!(result, Err(UseCaseError::NotFound(_))));
    assert!(redo.bench.world.store.redos().is_empty());
}

#[tokio::test]
async fn the_redo_of_a_ticket_paired_by_hand_to_another_is_rejected_when_the_choice_changes() {
    let redo = Redo::new(|request| request.scale_code = "48299".to_string()).await;
    let person = owner(redo.bench.world.company_id);
    let first = redo.new_ticket().id();
    redo.set_reason(&person, "wrong_weight_redone", Some(first))
        .await
        .unwrap();
    let mut request = redo.bench.world.request();
    request.external_id = "9003".to_string();
    request.scale_code = "48300".to_string();
    let second = redo.bench.world.import_request(request).await;

    redo.set_reason(&person, "wrong_weight_redone", Some(second.id()))
        .await
        .unwrap();

    let statuses: Vec<_> = redo
        .bench
        .world
        .store
        .redos()
        .iter()
        .map(|pair| (pair.new_ticket_id(), pair.status()))
        .collect();
    assert!(statuses.contains(&(first, RedoStatus::Rejected)));
    assert!(statuses.contains(&(second.id(), RedoStatus::Confirmed)));
}

#[tokio::test]
async fn a_deletion_detected_while_the_change_reverts_supersedes_it_when_the_stock_answers() {
    let bench = Bench::new();
    let ticket = bench.weight_change_held().await;
    bench.reversing_by_the_system(&ticket);
    let reverting = bench.stored(&ticket);
    assert_eq!(
        reverting.pending_scale_change().unwrap().status(),
        ScaleChangeStatus::Reverting
    );
    bench.world.detect_open_removal(ticket.id());

    bench.answer(&reverting, StockResult::Reversed).await;

    let stored = bench.stored(&ticket);
    assert_eq!(stored.gross_weight_kg(), 33_000);
    assert_eq!(stored.stock().status(), StockStatus::Reverted);
    assert!(stored.pending_scale_change().is_none());
    assert_eq!(
        stored.scale_changes()[0].status(),
        ScaleChangeStatus::Superseded
    );
    assert!(
        bench
            .world
            .store
            .published::<TicketStockRequested>()
            .is_empty()
    );
}

#[tokio::test]
async fn every_correction_written_from_a_change_names_its_episode() {
    let bench = Bench::switched_off();
    let ticket = bench.weight_change_held().await;
    bench.resolve().await;
    let reverting = bench
        .decide(
            &owner(bench.world.company_id),
            &ticket,
            ScaleChangeDecision::Apply,
        )
        .await
        .unwrap();
    bench.answer(&reverting, StockResult::Reversed).await;
    let applied = bench.stored(&ticket);
    assert_eq!(
        applied.corrections().last().unwrap().scale_change_id(),
        Some(applied.latest_scale_change().unwrap().id())
    );

    let plain = Bench::new();
    let ticket = plain.world.ticket_in(StockStatus::Rejected).await;
    let corrected = plain
        .send(plain.version("e-2", |request| request.tare_weight_kg = 15_100))
        .await
        .unwrap()
        .data;
    assert_eq!(corrected.id(), ticket.id());
    assert_eq!(
        corrected.corrections().last().unwrap().scale_change_id(),
        None
    );
}

#[tokio::test]
async fn the_list_carries_the_open_pairs_of_its_page_and_get_keeps_the_rejected_ones() {
    let redo = Redo::new(|_| {}).await;
    let pair = redo.suggested_before().await;
    let new = redo.new_ticket();
    let person = owner(redo.bench.world.company_id);

    let listed = ListTicketsUseCase::new(redo.bench.world.store.clone(), redo.bench.sources())
        .handle(&person, ListTicketsRequest::default())
        .await
        .unwrap();
    let of = |id: Uuid| {
        listed
            .redos
            .iter()
            .filter(|view| view.ticket_id == id)
            .collect::<Vec<_>>()
    };
    assert_eq!(of(redo.old.id()).len(), 1);
    assert_eq!(of(new.id()).len(), 1);
    let removal = redo.bench.stored(&redo.old);
    let removal = removal.latest_scale_removal().unwrap();
    assert_eq!(
        of(new.id())[0].other_removed_at,
        Some(
            removal
                .removed_at_scale_at()
                .unwrap_or(removal.detected_at())
        )
    );
    assert_eq!(of(redo.old.id())[0].other_removed_at, None);

    RejectScaleRedoUseCase::new(redo.bench.world.store.clone(), redo.bench.sources())
        .handle(&person, RejectScaleRedoRequest { id: pair })
        .await
        .unwrap();

    let listed = ListTicketsUseCase::new(redo.bench.world.store.clone(), redo.bench.sources())
        .handle(&person, ListTicketsRequest::default())
        .await
        .unwrap();
    assert!(listed.redos.is_empty());
    let got = GetTicketUseCase::new(redo.bench.world.store.clone(), redo.bench.sources())
        .handle(&person, GetTicketRequest { id: new.id() })
        .await
        .unwrap();
    assert_eq!(got.redos.len(), 1);
    assert_eq!(got.redos[0].redo.status(), RedoStatus::Rejected);
    assert_eq!(got.redos[0].redo.resolved_by_user_id(), person.user_id());
}

fn october() -> chrono::NaiveDate {
    "2026-10-01".parse().unwrap()
}

impl Bench {
    fn close(&self, month: chrono::NaiveDate) {
        self.world.closed_months.close(self.world.company_id, month);
    }

    fn reopen(&self, month: chrono::NaiveDate) {
        self.world
            .closed_months
            .reopen(self.world.company_id, month);
    }

    async fn corrected_in_a_closed_month(&self) -> Ticket {
        let ticket = self.weight_change_held().await;
        self.close(october());
        self.resolve().await;
        self.stored(&ticket)
    }

    fn assert_nothing_undone(&self, ticket: &Ticket) {
        let stored = self.stored(ticket);
        assert_eq!(stored.stock().status(), StockStatus::Posted);
        assert_eq!(stored.gross_weight_kg(), ticket.gross_weight_kg());
        assert!(self.reversals().is_empty());
    }

    fn reversals(&self) -> Vec<TicketStockReversalRequested> {
        self.world.store.published()
    }
}

#[tokio::test]
async fn a_correction_in_a_closed_month_waits_for_a_person() {
    for bench in [Bench::new(), Bench::switched_off()] {
        let ticket = bench.corrected_in_a_closed_month().await;

        bench.assert_nothing_undone(&ticket);
        let change = ticket.pending_scale_change().unwrap();
        assert_eq!(change.status(), ScaleChangeStatus::InReview);
        assert_eq!(
            change.reasons(),
            [ReviewReason::AutoOff, ReviewReason::MonthClosed]
        );
        assert_eq!(change_notices(&bench, &ticket).len(), 1);

        bench.reopen(october());
        assert!(bench.resolve().await.is_empty());
        bench.assert_nothing_undone(&ticket);
    }
}

#[tokio::test]
async fn another_companys_closed_month_is_no_reason_for_a_correction() {
    let bench = Bench::new();
    bench.world.closed_months.close(Uuid::now_v7(), october());
    let ticket = bench.weight_change_held().await;

    bench.resolve().await;

    let stored = bench.stored(&ticket);
    let change = stored.pending_scale_change().unwrap();
    assert_eq!(change.reasons(), [ReviewReason::AutoOff]);
}

#[tokio::test]
async fn a_newer_correction_takes_the_place_of_the_one_waiting_for_the_month() {
    let bench = Bench::new();
    let ticket = bench.corrected_in_a_closed_month().await;

    let again = bench
        .send(bench.version("e-3", |request| request.gross_weight_kg = 33_200))
        .await;
    assert_eq!(conflict(again), "ticket_in_stock");
    bench.resolve().await;

    bench.assert_nothing_undone(&ticket);
    let stored = bench.stored(&ticket);
    let waiting: Vec<_> = stored
        .scale_changes()
        .iter()
        .filter(|change| !change.is_resolved())
        .collect();
    assert_eq!(waiting.len(), 1);
    assert_eq!(
        waiting[0].reasons(),
        [ReviewReason::AutoOff, ReviewReason::MonthClosed]
    );
    assert_eq!(waiting[0].changes()[0].after, FieldValue::Kilograms(33_200));
    assert_eq!(change_notices(&bench, &ticket).len(), 1);
}

#[tokio::test]
async fn a_person_applies_the_correction_only_after_the_month_is_reopened() {
    let bench = Bench::new();
    let ticket = bench.corrected_in_a_closed_month().await;
    let person = owner(bench.world.company_id);

    let refused = bench
        .decide(&person, &ticket, ScaleChangeDecision::Apply)
        .await;
    assert!(matches!(
        refused,
        Err(UseCaseError::PeriodClosed { month, .. }) if month == october()
    ));
    bench.assert_nothing_undone(&ticket);
    assert_eq!(bench.stored(&ticket).version(), ticket.version());

    bench.reopen(october());
    let reverting = bench
        .decide(&person, &ticket, ScaleChangeDecision::Apply)
        .await
        .unwrap();
    assert_eq!(bench.reversals().len(), 1);
    bench.answer(&reverting, StockResult::Reversed).await;

    let applied = bench.stored(&ticket);
    assert_ne!(applied.gross_weight_kg(), ticket.gross_weight_kg());
    assert_eq!(applied.stock().status(), StockStatus::Requested);
}

#[tokio::test]
async fn the_system_version_can_be_kept_while_the_month_is_closed() {
    let bench = Bench::new();
    let ticket = bench.corrected_in_a_closed_month().await;

    bench
        .decide(
            &owner(bench.world.company_id),
            &ticket,
            ScaleChangeDecision::Decline,
        )
        .await
        .unwrap();

    bench.assert_nothing_undone(&ticket);
    assert!(bench.stored(&ticket).pending_scale_change().is_none());
}

#[tokio::test]
async fn a_correction_that_moves_the_ticket_to_a_closed_month_waits_too() {
    let bench = Bench::new();
    let ticket = bench.posted().await;
    bench.close("2026-09-01".parse().unwrap());
    let moved = bench
        .send(bench.version("e-2", |request| {
            request.first_weighing_at = moment("2026-09-30T20:00:00-03:00");
            request.second_weighing_at = moment("2026-09-30T23:30:00-03:00");
        }))
        .await;
    assert_eq!(conflict(moved), "ticket_in_stock");

    bench.resolve().await;

    bench.assert_nothing_undone(&ticket);
    let stored = bench.stored(&ticket);
    let reasons = stored.pending_scale_change().unwrap().reasons().to_vec();
    assert!(reasons.contains(&ReviewReason::MonthClosed));
}

#[tokio::test]
async fn the_links_are_shown_beside_the_closed_month() {
    let bench = Bench::new();
    let ticket = bench.weight_change_held().await;
    bench.links.link(
        ticket.company_id(),
        ticket.id(),
        TicketLink {
            kind: TicketLinkKind::Freight,
            reference: None,
            record_id: Some(Uuid::now_v7()),
            detail: None,
            allocated: false,
        },
    );
    bench.close(october());

    bench.resolve().await;

    bench.assert_nothing_undone(&ticket);
    let stored = bench.stored(&ticket);
    let change = stored.pending_scale_change().unwrap();
    assert_eq!(
        change.reasons(),
        [
            ReviewReason::AutoOff,
            ReviewReason::MonthClosed,
            ReviewReason::Linked
        ]
    );
    assert_eq!(change.links().len(), 1);
}
