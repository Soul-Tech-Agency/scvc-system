use chrono::{TimeDelta, Utc};
use shared_kernel::events::{
    EventEnvelope, PurchaseRegistered, TicketStockPosted, TicketStockReversalRejected,
    TicketStockReversalRequested, TicketStockReversed,
};
use shared_kernel::value_objects::TicketStockKind;
use shared_kernel::{Actor, Caller, CallerKind};
use uuid::Uuid;

use super::delivered::{World, world};
use super::*;
use crate::application::ports::fakes::ticket_undo_check::FakeTicketUndoCheck;
use crate::application::usecases::fixtures::owner;
use crate::application::usecases::movement::accept_entry_reversal::{
    AcceptEntryReversalRequest, AcceptEntryReversalUseCase, EntryReversalPreview,
    PreviewEntryReversalRequest,
};
use crate::enterprise::value_objects::movement::origin::MovementOrigin;

const SACK: i64 = 60_000;

/// João's ticket of 500 sacas, 450 of them bought.
struct Used {
    world: World,
    ticket_id: Uuid,
    movement_id: Uuid,
}

impl Used {
    async fn new(pool: PgPool) -> Self {
        let world = world(pool).await;
        let entry = world.ticket(TicketStockKind::Entry, 500 * SACK);
        world.deliver(&entry).await;
        let posted = world.published::<TicketStockPosted>().await.remove(0);
        let used = Self {
            world,
            ticket_id: entry.ticket_id,
            movement_id: posted.movement_id,
        };
        used.buy(450).await;
        used
    }

    async fn buy(&self, sacks: i64) {
        self.world
            .deliver(&PurchaseRegistered {
                purchase_id: Uuid::now_v7(),
                company_id: self.world.company_id,
                producer_id: self.world.joao,
                product_id: self.world.soybean.id(),
                harvest_id: None,
                quantity: sacks * SACK,
                occurred_at: Utc::now(),
                fiscal_invoice_id: None,
            })
            .await;
    }

    fn usecase(&self) -> AcceptEntryReversalUseCase {
        let pool = || self.world.pool.clone();
        AcceptEntryReversalUseCase::new(
            Arc::new(PgMovementRepository::new(
                pool(),
                self.world.closed_months.clone(),
            )),
            Arc::new(PgStockBalanceRepository::new(pool())),
            Arc::new(PgProductRepository::new(pool())),
            Arc::new(PgHarvestRepository::new(pool())),
            Arc::new(FakePartnerDirectory::default().with(
                self.world.company_id,
                self.world.joao,
                "João",
            )),
            Arc::new(FakeHarvestClosingDirectory::default()),
            self.world.closed_months.clone(),
            Arc::new(FakeTicketUndoCheck::default()),
        )
    }

    async fn preview(&self, actor: &Actor) -> EntryReversalPreview {
        self.usecase()
            .preview(
                actor,
                PreviewEntryReversalRequest {
                    id: self.movement_id,
                    page: None,
                    per_page: None,
                },
            )
            .await
            .unwrap()
            .data
    }

    async fn accept(&self, actor: &Actor) {
        let preview_token = self.preview(actor).await.preview_token.unwrap();
        self.usecase()
            .handle(
                actor,
                AcceptEntryReversalRequest {
                    id: self.movement_id,
                    preview_token,
                },
            )
            .await
            .unwrap();
    }

    fn asked_by(&self, caller: &Caller) -> EventEnvelope {
        EventEnvelope::new(
            caller,
            &TicketStockReversalRequested {
                residue_movement_id: None,
                ticket_id: self.ticket_id,
                company_id: self.world.company_id,
                movement_id: self.movement_id,
            },
        )
    }

    async fn undo(&self, actor: &Actor) {
        let envelope = self.asked_by(actor.caller());
        self.world.deliver_envelope(&envelope).await;
        self.world.deliver_envelope(&envelope).await;
    }

    async fn sacks(&self, owner_id: Option<Uuid>) -> i64 {
        let (quantity, _) = self.world.balance(&self.world.soybean, owner_id).await;
        quantity / SACK
    }

    async fn joaos(&self) -> i64 {
        self.sacks(Some(self.world.joao)).await
    }

    async fn refusals(&self) -> Vec<String> {
        self.world
            .published::<TicketStockReversalRejected>()
            .await
            .into_iter()
            .map(|event| event.code)
            .collect()
    }
}

#[sqlx::test(migrations = false)]
async fn an_accepted_entry_is_undone_once_below_zero_and_the_purchase_stays(pool: PgPool) {
    let used = Used::new(pool).await;
    let ana = owner(used.world.company_id);
    let preview = used.preview(&ana).await;
    assert_eq!(preview.balance_after, Some(-450 * SACK));
    let uses = preview.uses.unwrap();
    assert_eq!((uses.total, uses.purchased), (1, 450 * SACK));
    assert_eq!(uses.items[0].description, "Compra de Soja, João");

    used.accept(&ana).await;
    assert_eq!(used.joaos().await, 50);
    used.undo(&ana).await;

    assert_eq!(used.joaos().await, -450);
    assert_eq!(used.sacks(None).await, 450);
    assert_eq!(used.refusals().await, Vec::<String>::new());
    assert_eq!(used.world.published::<TicketStockReversed>().await.len(), 1);
    let movements = used.world.movements().await.items;
    assert_eq!(movements.len(), 3);
    let purchase = movements
        .iter()
        .find(|movement| matches!(movement.origin(), MovementOrigin::Purchase(_)))
        .unwrap();
    assert_eq!(purchase.reversed_by_id(), None);
    let actions: Vec<String> = sqlx::query_scalar(
        "SELECT payload->'payload'->>'action' FROM outbox.events
         WHERE payload->'payload'->>'action' IN
           ('inventory.movement.accept_reversal', 'inventory.movement.reverse_ticket_stock')
         ORDER BY created_at, id",
    )
    .fetch_all(&used.world.pool)
    .await
    .unwrap();
    assert_eq!(
        actions,
        [
            "inventory.movement.accept_reversal",
            "inventory.movement.reverse_ticket_stock"
        ]
    );
}

#[sqlx::test(migrations = false)]
async fn without_the_acceptance_of_who_asks_the_entry_stays(pool: PgPool) {
    let used = Used::new(pool).await;
    let ana = owner(used.world.company_id);
    let ana_id = ana.caller().user_id().unwrap();

    used.undo(&ana).await;
    used.accept(&ana).await;
    used.undo(&owner(used.world.company_id)).await;
    for automatic in [CallerKind::System, CallerKind::Integration(ana_id)] {
        used.world
            .deliver_envelope(&used.asked_by(&Caller::new(None, automatic)))
            .await;
    }
    let mut late = used.asked_by(ana.caller());
    late.occurred_at = Utc::now() + TimeDelta::minutes(11);
    used.world.deliver_envelope(&late).await;

    assert_eq!(used.refusals().await, ["insufficient_stock"; 5]);
    assert_eq!(used.joaos().await, 50);
    assert_eq!(used.world.movements().await.total, 2);
}

/// `weighing_ticket_revert` run by the assistant asks as the person it works for, who saw the
/// number and accepted it.
#[sqlx::test(migrations = false)]
async fn an_undo_asked_through_the_assistant_uses_only_what_the_same_person_accepted(pool: PgPool) {
    let used = Used::new(pool).await;
    let ana = owner(used.world.company_id);
    let assistant = |actor: &Actor| actor.clone().with_assistant_connection(Uuid::now_v7());
    assert_eq!(used.preview(&assistant(&ana)).await.preview_token, None);
    used.accept(&ana).await;

    used.undo(&assistant(&owner(used.world.company_id))).await;
    assert_eq!(used.refusals().await, ["insufficient_stock"]);
    assert_eq!(used.joaos().await, 50);
    used.undo(&assistant(&ana)).await;

    assert_eq!(used.refusals().await.len(), 1);
    assert_eq!(used.joaos().await, -450);
}

#[sqlx::test(migrations = false)]
async fn a_balance_that_moved_after_the_acceptance_asks_for_another(pool: PgPool) {
    let used = Used::new(pool).await;
    let ana = owner(used.world.company_id);
    used.accept(&ana).await;
    used.buy(10).await;

    used.undo(&ana).await;
    assert_eq!(used.refusals().await, ["insufficient_stock"]);
    assert_eq!(used.joaos().await, 40);

    used.accept(&ana).await;
    used.undo(&ana).await;
    assert_eq!(used.refusals().await.len(), 1);
    assert_eq!(used.joaos().await, -460);
    let rows: i64 = sqlx::query_scalar("SELECT count(*) FROM inventory.entry_reversal_acceptances")
        .fetch_one(&used.world.pool)
        .await
        .unwrap();
    assert_eq!(rows, 1);
}

#[sqlx::test(migrations = false)]
async fn a_month_closed_after_the_acceptance_still_refuses(pool: PgPool) {
    let used = Used::new(pool).await;
    let ana = owner(used.world.company_id);
    used.accept(&ana).await;
    let movements = used.world.movements().await.items;
    let entry = movements
        .iter()
        .find(|movement| movement.id() == used.movement_id)
        .unwrap();
    used.world
        .closed_months
        .close(used.world.company_id, entry.month());

    used.undo(&ana).await;

    assert_eq!(used.refusals().await, ["period_closed"]);
    assert_eq!(used.joaos().await, 50);
}

#[sqlx::test(migrations = false)]
async fn two_people_who_accepted_at_once_undo_it_one_time(pool: PgPool) {
    let used = Used::new(pool).await;
    let [ana, maria] = [owner(used.world.company_id), owner(used.world.company_id)];
    tokio::join!(used.accept(&ana), used.accept(&maria));
    let [first, second] = [&ana, &maria].map(|actor| used.asked_by(actor.caller()));
    let subscriber = used
        .world
        .subscribers
        .iter()
        .find(|subscriber| subscriber.event_type() == first.event_type)
        .unwrap();

    let (one, two) = tokio::join!(subscriber.handle(&first), subscriber.handle(&second));

    assert!(one.is_ok() || two.is_ok());
    for (answer, envelope) in [(one, &first), (two, &second)] {
        if answer.is_err() {
            subscriber.handle(envelope).await.unwrap();
        }
    }
    assert_eq!(used.joaos().await, -450);
    assert_eq!(used.world.movements().await.total, 3);
    let reversed = used.world.published::<TicketStockReversed>().await;
    assert_eq!(reversed.len(), 2);
    assert_eq!(reversed[0].movement_id, reversed[1].movement_id);
}

#[sqlx::test(migrations = false)]
async fn a_purchase_at_the_same_moment_never_leaves_a_balance_nobody_accepted(pool: PgPool) {
    let used = Used::new(pool).await;
    let ana = owner(used.world.company_id);
    used.accept(&ana).await;

    tokio::join!(used.undo(&ana), used.buy(10));

    let undone = used.refusals().await.is_empty();
    assert_eq!(used.joaos().await, if undone { -460 } else { 40 });
}
