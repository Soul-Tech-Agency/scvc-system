use std::sync::Arc;
use std::time::Duration;

use shared_kernel::events::TicketStockRequested;
use shared_kernel::{Caller, DomainError, UseCaseError};
use sqlx::PgPool;
use uuid::Uuid;

use super::do_not_post_tests::{job, posted_manual_exit};
use super::export::export_company;
use super::manual_exits::ManualExit;
use super::manual_exits::fakes::FakeManualExits;
use super::ticket_repository::PgTicketRepository;
use crate::application::repositories::traits::ticket_repository::TicketRepository;
use crate::application::usecases::fixtures::owner;
use crate::application::usecases::ticket::get::{GetTicketRequest, GetTicketUseCase};
use crate::application::usecases::ticket::list::{ListTicketsRequest, ListTicketsUseCase};
use crate::application::usecases::ticket::mark_do_not_post::{
    MarkDoNotPostRequest, MarkDoNotPostUseCase,
};
use crate::application::usecases::ticket::register::RegisterTicketRequest;
use crate::application::usecases::ticket::remove::{RemoveTicketRequest, RemoveTicketUseCase};
use crate::application::usecases::ticket::request_stock::RequestTicketStockRequest;
use crate::application::usecases::ticket::undo_do_not_post::{
    UndoDoNotPostRequest, UndoDoNotPostUseCase,
};
use crate::enterprise::entities::ticket::{POSSIBLE_DUPLICATE, Ticket};
use crate::enterprise::value_objects::do_not_post::CoveringExitKind;
use crate::enterprise::value_objects::stock_status::StockStatus;
use crate::infra::database::testing::{PgWorld, actions, published};

struct Marking {
    pg: PgWorld,
    exits: Arc<FakeManualExits>,
}

impl Marking {
    async fn new(pool: PgPool) -> Self {
        Self {
            pg: PgWorld::new(pool).await,
            exits: Arc::new(FakeManualExits::default()),
        }
    }

    fn tickets(&self) -> Arc<PgTicketRepository> {
        Arc::new(
            PgTicketRepository::new(self.pg.pool.clone()).with_manual_exits(self.exits.clone()),
        )
    }

    /// A manual exit of 30.000 kg, the weight of the tickets.
    fn exit(&self, company_id: Uuid) -> Uuid {
        self.exit_of(company_id, 30_000_000)
    }

    fn exit_of(&self, company_id: Uuid, quantity_grams: i64) -> Uuid {
        let id = Uuid::now_v7();
        self.exits.add(
            company_id,
            ManualExit {
                id,
                product_id: self.pg.world.soybean,
                partner_id: Some(self.pg.world.joao),
                occurred_at: self.pg.request().second_weighing_at,
                quantity_grams,
            },
        );
        id
    }

    async fn import(&self, external_id: &str, scale_code: &str, plate: &str) -> Ticket {
        self.pg
            .import(RegisterTicketRequest {
                external_id: external_id.to_string(),
                scale_code: scale_code.to_string(),
                direction: "outbound".to_string(),
                gross_weight_kg: 45_540,
                tractor_plate: Some(plate.to_string()),
                ..self.pg.request()
            })
            .await
    }

    async fn link(&self) {
        self.pg.link().await;
        sqlx::query(
            "UPDATE weighing.participant_aliases SET partner_id = NULL, own_stock = true
             WHERE scale_id = $1 AND partner_type = 'producer'",
        )
        .bind(self.pg.world.scale.id())
        .execute(&self.pg.pool)
        .await
        .unwrap();
    }

    fn request(&self, ticket: &Ticket, exit: (CoveringExitKind, Uuid)) -> MarkDoNotPostRequest {
        MarkDoNotPostRequest {
            id: ticket.id(),
            exit: Some(exit),
            reason: "=Venda digitada".to_string(),
            confirmed_difference_kg: None,
            moved_from: None,
        }
    }

    async fn mark(&self, request: MarkDoNotPostRequest) -> Result<Ticket, UseCaseError> {
        MarkDoNotPostUseCase::new(self.tickets(), self.pg.sources())
            .handle(&owner(self.pg.company_id()), request)
            .await
            .map(|response| response.data)
    }

    async fn undo(&self, id: Uuid) -> Ticket {
        UndoDoNotPostUseCase::new(self.tickets(), self.pg.sources())
            .handle(
                &owner(self.pg.company_id()),
                UndoDoNotPostRequest {
                    id,
                    reason: "Era outra carga".to_string(),
                },
            )
            .await
            .unwrap()
            .data
    }

    async fn assert_no_mark_left(&self, id: Uuid) {
        let columns: i32 = sqlx::query_scalar(
            "SELECT num_nonnulls(not_posted_at, not_posted_by_user_id, not_posted_reason,
                                 covered_by, covered_by_id, covered_quantity_grams)
             FROM weighing.ticket_stock WHERE ticket_id = $1",
        )
        .bind(id)
        .fetch_one(&self.pg.pool)
        .await
        .unwrap();
        assert_eq!(columns, 0);
    }
}

fn movement(id: Uuid) -> (CoveringExitKind, Uuid) {
    (CoveringExitKind::Movement, id)
}

fn code(result: Result<Ticket, UseCaseError>) -> &'static str {
    match result {
        Err(UseCaseError::Domain(DomainError::Rule { code, .. })) => code,
        Err(other) => panic!("expected a rule, got {other:?}"),
        Ok(_) => panic!("expected a rule, got Ok"),
    }
}

/// `FakeManualExits::hold` refuses a transaction that isn't READ COMMITTED or
/// that already holds another lock.
#[sqlx::test(migrations = false)]
async fn a_mark_locks_the_exit_first_and_undoing_it_clears_every_column(pool: PgPool) {
    let marking = Marking::new(pool.clone()).await;
    let ticket = marking.import("9001", "1234", "ABC1D23").await;
    marking.link().await;
    let exit = marking.exit(marking.pg.company_id());

    marking
        .mark(marking.request(&ticket, movement(exit)))
        .await
        .unwrap();

    let stored = marking.pg.stored(ticket.id()).await;
    let mark = stored.stock().mark().unwrap();
    assert_eq!((mark.covered_by, mark.covered_by_id), movement(exit));
    assert_eq!(mark.covered_quantity_grams, Some(30_000_000));
    assert_eq!(stored.covered_difference_grams(), Some(0));
    assert_eq!(actions(&pool, "weighing.ticket.do_not_post").await.len(), 1);
    assert!(published::<TicketStockRequested>(&pool).await.is_empty());

    let undone = marking.undo(ticket.id()).await;

    assert_eq!(undone.stock().status(), StockStatus::Requested);
    marking.assert_no_mark_left(ticket.id()).await;
    assert_eq!(published::<TicketStockRequested>(&pool).await.len(), 1);
}

#[sqlx::test(migrations = false)]
async fn two_tickets_marked_at_once_never_both_take_the_last_of_an_exit(pool: PgPool) {
    let marking = Marking::new(pool).await;
    let first = marking.import("9001", "1234", "ABC1D23").await;
    let second = marking.import("9002", "1235", "XYZ9K88").await;
    marking.link().await;
    let exit = marking.exit(marking.pg.company_id());

    let (one, other) = tokio::join!(
        marking.mark(marking.request(&first, movement(exit))),
        marking.mark(marking.request(&second, movement(exit)))
    );

    let (saved, refused): (Vec<_>, Vec<_>) = [one, other].into_iter().partition(Result::is_ok);
    assert_eq!(saved.len(), 1);
    for result in refused {
        assert_eq!(code(result), "covering_exit_used");
    }
}

#[sqlx::test(migrations = false)]
async fn a_manual_ticket_reverted_meanwhile_covers_nothing(pool: PgPool) {
    let marking = Marking::new(pool.clone()).await;
    let ticket = marking.import("9001", "1234", "ABC1D23").await;
    marking.link().await;
    let manual = posted_manual_exit(&marking.pg).await;
    let choice = (CoveringExitKind::ManualTicket, manual.id());
    let mut reverting = pool.begin().await.unwrap();
    sqlx::query("UPDATE weighing.tickets SET version = version + 1 WHERE id = $1")
        .bind(manual.id())
        .execute(&mut *reverting)
        .await
        .unwrap();
    sqlx::query(
        "UPDATE weighing.ticket_stock SET stock_status = 'reversal_requested'
         WHERE ticket_id = $1",
    )
    .bind(manual.id())
    .execute(&mut *reverting)
    .await
    .unwrap();

    let mut mark = Box::pin(marking.mark(marking.request(&ticket, choice)));
    let waits = tokio::time::timeout(Duration::from_millis(500), &mut mark).await;
    assert!(waits.is_err(), "the mark waits for the manual ticket's row");
    reverting.commit().await.unwrap();

    assert_eq!(code(mark.await), "covering_exit_required");
    assert!(!marking.pg.stored(ticket.id()).await.stock().do_not_post());
}

#[sqlx::test(migrations = false)]
async fn a_posted_manual_ticket_is_offered_and_covers_a_ticket(pool: PgPool) {
    let marking = Marking::new(pool).await;
    let ticket = marking.import("9001", "1234", "ABC1D23").await;
    marking.link().await;
    let manual = posted_manual_exit(&marking.pg).await;
    let near = ticket.second_weighing_at();

    let found = marking
        .tickets()
        .covering_exits(marking.pg.company_id(), marking.pg.world.soybean, near)
        .await
        .unwrap();
    let elsewhere = marking
        .tickets()
        .covering_exits(Uuid::now_v7(), marking.pg.world.soybean, near)
        .await
        .unwrap();
    marking
        .mark(marking.request(&ticket, (CoveringExitKind::ManualTicket, manual.id())))
        .await
        .unwrap();
    let covered = marking
        .tickets()
        .covering_exits(marking.pg.company_id(), marking.pg.world.soybean, near)
        .await
        .unwrap();

    assert_eq!(found.exits.len(), 1);
    assert!(!found.has_more);
    assert_eq!(found.exits[0].id, manual.id());
    assert_eq!(found.exits[0].code.as_deref(), Some("M-1"));
    assert_eq!(found.exits[0].partner_id, Some(marking.pg.world.joao));
    assert_eq!(found.exits[0].free_grams(None), 30_000_000);
    assert!(elsewhere.exits.is_empty());
    assert_eq!(covered.exits[0].free_grams(None), 0);
    assert_eq!(covered.exits[0].covers[0].ticket_id, ticket.id());
    assert_eq!(covered.exits[0].covers[0].load_key, ticket.load_key());
}

#[sqlx::test(migrations = false)]
async fn an_exit_of_another_company_covers_nothing(pool: PgPool) {
    let marking = Marking::new(pool).await;
    let ticket = marking.import("9001", "1234", "ABC1D23").await;
    marking.link().await;
    let exit = marking.exit(Uuid::now_v7());

    let result = marking.mark(marking.request(&ticket, movement(exit))).await;

    assert_eq!(code(result), "covering_exit_required");
}

#[sqlx::test(migrations = false)]
async fn a_moved_exit_leaves_no_mark_and_the_ticket_back_at_the_scale_waits(pool: PgPool) {
    let marking = Marking::new(pool.clone()).await;
    let deleted = marking.import("9001", "1234", "ABC1D23").await;
    marking.link().await;
    let exit = marking.exit(marking.pg.company_id());
    marking
        .mark(marking.request(&deleted, movement(exit)))
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO weighing.ticket_scale_removals
           (id, ticket_id, status, detected_at, reason, reason_set_at, reason_set_by_user_id,
            outcome, created_at)
         VALUES ($1, $2, 'in_review', now(), 'wrong_weight_redone', now(), $3, 'pending', now())",
    )
    .bind(Uuid::now_v7())
    .bind(deleted.id())
    .bind(Uuid::now_v7())
    .execute(&pool)
    .await
    .unwrap();
    let again = marking.import("9002", "1240", "ABC1D23").await;
    assert_eq!(again.stock().rejection(), Some(POSSIBLE_DUPLICATE));

    marking
        .mark(MarkDoNotPostRequest {
            moved_from: Some(deleted.id()),
            ..marking.request(&again, movement(exit))
        })
        .await
        .unwrap();

    assert!(marking.pg.stored(again.id()).await.stock().do_not_post());
    marking.assert_no_mark_left(deleted.id()).await;
    assert_eq!(
        actions(&pool, "weighing.ticket.do_not_post_moved")
            .await
            .len(),
        1
    );

    sqlx::query(
        "UPDATE weighing.ticket_scale_removals
         SET status = 'returned', outcome = 'returned', returned_at = now()
         WHERE ticket_id = $1",
    )
    .bind(deleted.id())
    .execute(&pool)
    .await
    .unwrap();
    job(&marking.pg)
        .handle(&Caller::system(None), RequestTicketStockRequest)
        .await
        .unwrap();

    let back = marking.pg.stored(deleted.id()).await;
    assert_eq!(back.stock().rejection(), Some(POSSIBLE_DUPLICATE));
    let named = marking
        .tickets()
        .possible_duplicates(marking.pg.company_id(), &[deleted.id()])
        .await
        .unwrap();
    assert_eq!(named[0].other_code, "1240");
    assert!(published::<TicketStockRequested>(&pool).await.is_empty());
}

#[sqlx::test(migrations = false)]
async fn removing_a_marked_ticket_ends_the_mark_and_frees_the_exit(pool: PgPool) {
    let marking = Marking::new(pool).await;
    let first = marking.import("9001", "1234", "ABC1D23").await;
    let second = marking.import("9002", "1235", "XYZ9K88").await;
    marking.link().await;
    let exit = marking.exit(marking.pg.company_id());
    marking
        .mark(marking.request(&first, movement(exit)))
        .await
        .unwrap();

    RemoveTicketUseCase::new(marking.tickets(), marking.pg.sources())
        .handle(
            &owner(marking.pg.company_id()),
            RemoveTicketRequest {
                id: first.id(),
                reason: "Ticket duplicado".to_string(),
            },
        )
        .await
        .unwrap();

    marking.assert_no_mark_left(first.id()).await;
    marking
        .mark(marking.request(&second, movement(exit)))
        .await
        .unwrap();
}

#[sqlx::test(migrations = false)]
async fn the_marked_tickets_are_filtered_and_exported_with_their_mark(pool: PgPool) {
    let marking = Marking::new(pool.clone()).await;
    let marked = marking.import("9001", "1234", "ABC1D23").await;
    let other = marking.import("9002", "1235", "XYZ9K88").await;
    marking.link().await;
    let exit = marking.exit(marking.pg.company_id());
    marking
        .mark(marking.request(&marked, movement(exit)))
        .await
        .unwrap();
    let list = |do_not_post| {
        let usecase = ListTicketsUseCase::new(marking.tickets(), marking.pg.sources());
        let actor = owner(marking.pg.company_id());
        async move {
            let request = ListTicketsRequest {
                do_not_post: Some(do_not_post),
                ..Default::default()
            };
            let response = usecase.handle(&actor, request).await.unwrap();
            assert_eq!(response.meta.total, 1);
            response.data[0].id()
        }
    };

    assert_eq!(list(true).await, marked.id());
    assert_eq!(list(false).await, other.id());

    let files = export_company(&pool, marking.pg.company_id())
        .await
        .unwrap();
    let file = files
        .iter()
        .find(|file| file.path() == "balanca/tickets.csv")
        .unwrap();
    let text = String::from_utf8(file.bytes().to_vec()).unwrap();
    let line = text
        .lines()
        .find(|line| line.contains(&marked.id().to_string()))
        .unwrap();
    assert!(
        line.contains(&format!("Venda digitada;Saída digitada;{exit};")),
        "{line}"
    );
    assert!(!line.contains(";=Venda"), "{line}");
}

#[sqlx::test(migrations = false)]
async fn the_list_and_the_ticket_show_the_exit_and_what_it_has_left_now(pool: PgPool) {
    let marking = Marking::new(pool).await;
    let first = marking.import("9001", "1234", "ABC1D23").await;
    let second = marking.import("9002", "1235", "XYZ9K88").await;
    marking.link().await;
    let exit = marking.exit_of(marking.pg.company_id(), 60_000_000);
    marking
        .mark(MarkDoNotPostRequest {
            confirmed_difference_kg: Some(rust_decimal::Decimal::new(-30_000, 0)),
            ..marking.request(&first, movement(exit))
        })
        .await
        .unwrap();
    let actor = owner(marking.pg.company_id());
    let get = || async {
        GetTicketUseCase::new(marking.tickets(), marking.pg.sources())
            .handle(&actor, GetTicketRequest { id: first.id() })
            .await
            .unwrap()
            .labels
    };

    let labels = get().await;
    let shown = labels.exit(exit).unwrap();
    assert_eq!(shown.quantity_grams, 60_000_000);
    assert_eq!(shown.free_grams(None), 30_000_000);
    assert_eq!(
        labels.partner_name(marking.pg.world.joao),
        Some("João da Silva")
    );

    marking
        .mark(marking.request(&second, movement(exit)))
        .await
        .unwrap();
    assert_eq!(get().await.exit(exit).unwrap().free_grams(None), 0);
    let listed = ListTicketsUseCase::new(marking.tickets(), marking.pg.sources())
        .handle(&actor, ListTicketsRequest::default())
        .await
        .unwrap();
    assert_eq!(listed.labels.exit(exit).unwrap().covers.len(), 2);
}

#[sqlx::test(migrations = false)]
async fn only_the_fifty_nearest_exits_are_read_and_the_answer_says_there_are_more(pool: PgPool) {
    let marking = Marking::new(pool).await;
    let near = marking.pg.request().second_weighing_at;
    let nearest = || async {
        marking
            .tickets()
            .covering_exits(marking.pg.company_id(), marking.pg.world.soybean, near)
            .await
            .unwrap()
    };
    for _ in 0..50 {
        marking.exit(marking.pg.company_id());
    }
    let all = nearest().await;
    assert_eq!((all.exits.len(), all.has_more), (50, false));

    marking.exit(marking.pg.company_id());

    let some = nearest().await;
    assert_eq!((some.exits.len(), some.has_more), (50, true));
}

#[sqlx::test(migrations = false)]
async fn a_mark_without_an_exit_says_when_the_nearest_ones_are_all_used(pool: PgPool) {
    let marking = Marking::new(pool).await;
    let ticket = marking.import("9001", "1234", "ABC1D23").await;
    marking.link().await;
    for _ in 0..51 {
        marking.exit_of(marking.pg.company_id(), 0);
    }

    let refused = marking
        .mark(MarkDoNotPostRequest {
            exit: None,
            ..marking.request(&ticket, movement(Uuid::nil()))
        })
        .await;

    let Err(UseCaseError::Domain(DomainError::Rule { code, message })) = refused else {
        panic!("a mark needs an exit");
    };
    assert_eq!(code, "covering_exit_required");
    assert_eq!(
        message,
        "As saídas lançadas à mão mais próximas desta carga já cobrem outros tickets e não têm mais quantidade."
    );
}
