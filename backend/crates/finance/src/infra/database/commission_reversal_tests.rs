use std::sync::Arc;

use shared_kernel::PageRequest;
use shared_kernel::events::ActionPerformed;
use sqlx::{AssertSqlSafe, PgPool};
use uuid::Uuid;

use super::company_data_repository::PgCompanyDataRepository;
use super::export::export_company;
use super::queries::partner_open_items;
use super::repositories as pg_repositories;
use super::testing::{migrate, reapply_after, revert_after};
use crate::application::repositories::traits::commission_repository::{
    BrokerDebitFilter, CommissionFilter, CommissionPage,
};
use crate::application::repositories::traits::unit_of_work::{Changes, Stored};
use crate::application::usecases::Repositories;
use crate::application::usecases::broker_load_back_tests::{DAYS, Scene};
use crate::application::usecases::commission::views;
use crate::application::usecases::company::purge::{
    PurgeCompanyFinanceRequest, PurgeCompanyFinanceUseCase,
};
use crate::application::usecases::fixtures::{Kit, date, inbox, moment, sacks};
use crate::application::usecases::forget_encontro_reasons::ForgetEncontroReasonsUseCase;
use crate::application::usecases::settlement::register::{
    RegisterSettlementRequest, RegisterSettlementUseCase,
};
use crate::enterprise::value_objects::broker_debit::BrokerDebitStatus;
use crate::enterprise::value_objects::calendar::today;
use crate::enterprise::value_objects::commission_origin::CommissionOrigin;
use crate::enterprise::value_objects::commission_rate::CommissionRate;
use crate::enterprise::value_objects::commission_status::CommissionStatus;
use crate::enterprise::value_objects::contract_kind::ContractKind;
use crate::enterprise::value_objects::period::DatePeriod;
use crate::enterprise::value_objects::pricing::Pricing;
use crate::enterprise::value_objects::reversal_reason::ReversalReason;
use crate::enterprise::value_objects::title_origin::TitleOrigin;

const BEFORE: &str = "20270108140100";
const BEFORE_KEY_DROP: &str = "20270109120100";
const BEFORE_INACTIVE_INDEX: &str = "20270109130100";
const INACTIVE_INDEX: &str = "20270110110000";
const KEY_DROP_UP: &str =
    include_str!("../../../migrations/20270110120000_drop_commissions_origin_key.up.sql");
const KEY_DROP_DOWN: &str =
    include_str!("../../../migrations/20270110120000_drop_commissions_origin_key.down.sql");
const BEFORE_DEBIT_EVENTS: &str = "20270310100000";
const DEBIT_EVENTS_DOWN: &str =
    include_str!("../../../migrations/20270311100000_create_broker_debit_events.down.sql");
const UP: &str = include_str!("../../../migrations/20270109120000_add_commission_reversals.up.sql");
const DOWN: &str =
    include_str!("../../../migrations/20270109120000_add_commission_reversals.down.sql");

pub(super) async fn run(pool: &PgPool, sql: String) -> Result<(), String> {
    sqlx::raw_sql(AssertSqlSafe(sql))
        .execute(pool)
        .await
        .map(|_| ())
        .map_err(|error| error.to_string())
}

pub(super) async fn refused(pool: &PgPool, sql: String, with: &str) {
    let error = run(pool, sql.clone()).await.unwrap_err();
    assert!(error.contains(with), "{sql}: {error}");
}

/// One brokerage with an earned commission of 5,000 cents, as SQL.
struct Broker {
    company: Uuid,
    broker: Uuid,
    brokerage: Uuid,
    commission: Uuid,
    sale: Uuid,
}

impl Broker {
    async fn new(pool: &PgPool, company: Uuid) -> Self {
        let broker = Self {
            company,
            broker: Uuid::now_v7(),
            brokerage: Uuid::now_v7(),
            commission: Uuid::now_v7(),
            sale: Uuid::now_v7(),
        };
        let contract = Uuid::now_v7();
        run(
            pool,
            format!(
                "INSERT INTO finance.contracts
                   (id, company_id, kind, partner_id, product_id, harvest_id, quantity, pricing,
                    price_per_sack, payment_modality, delivery_from, delivery_until, created_at)
                 VALUES ('{contract}', '{company}', 'sale', gen_random_uuid(), gen_random_uuid(),
                         gen_random_uuid(), 60000000, 'fixed', 11000, 'on_delivery', '2026-01-01',
                         '2026-06-30', now());
                 INSERT INTO finance.brokerages
                   (id, company_id, contract_id, broker_id, rate_kind, rate_value, created_at)
                 VALUES ('{}', '{company}', '{contract}', '{}', 'per_sack', 10, now());",
                broker.brokerage, broker.broker
            ),
        )
        .await
        .unwrap();
        run(pool, broker.earn(broker.commission)).await.unwrap();
        broker
    }

    fn earn(&self, id: Uuid) -> String {
        format!(
            "INSERT INTO finance.commissions
               (id, company_id, brokerage_id, origin, origin_id, earned_on, rate_kind, rate_value,
                value, status, created_at)
             VALUES ('{id}', '{}', '{}', 'sale', '{}', '2026-03-11', 'per_sack', 10, 5000,
                     'earned', now());",
            self.company, self.brokerage, self.sale
        )
    }

    fn reversal(&self, id: Uuid, company: Uuid) -> String {
        format!(
            "INSERT INTO finance.commission_reversals
               (id, company_id, commission_id, amount, reason_code, reason, reversed_on, created_at)
             VALUES ('{id}', '{company}', '{}', 5000, 'ticket_reversed', 'Ticket estornado',
                     '2026-04-02', now());",
            self.commission
        )
    }

    fn mark(&self) -> String {
        format!(
            "UPDATE finance.commissions SET status = 'reversed' WHERE id = '{}';",
            self.commission
        )
    }

    fn proposal(&self, id: Uuid, reversal: Uuid, broker: Uuid) -> String {
        format!(
            "INSERT INTO finance.broker_debit_proposals
               (id, company_id, broker_id, brokerage_id, commission_id, commission_reversal_id,
                amount, created_at)
             VALUES ('{id}', '{}', '{broker}', '{}', '{}', '{reversal}', 3000, now());",
            self.company, self.brokerage, self.commission
        )
    }

    fn debit(&self, proposal: Uuid) -> String {
        let (category, title) = (Uuid::now_v7(), Uuid::now_v7());
        format!(
            "INSERT INTO finance.categories (id, company_id, name, kind, created_at)
             VALUES ('{category}', '{0}', 'Categoria Exemplo', 'income', now());
             INSERT INTO finance.titles
               (id, company_id, kind, partner_id, description, category_id, origin, origin_id,
                created_at)
             VALUES ('{title}', '{0}', 'receivable', '{1}', 'Débito do corretor', '{category}',
                     'broker_debit', '{proposal}', now());
             INSERT INTO finance.installments
               (title_id, company_id, number, due_on, amount, settled)
             VALUES ('{title}', '{0}', 1, '2026-05-10', 3000, 0);",
            self.company, self.broker
        )
    }

    fn reversal_that_found(&self, id: Uuid, had_payment: bool) -> String {
        self.reversal(id, self.company)
            .replace("created_at)", "created_at, had_payment)")
            .replace("now());", &format!("now(), {had_payment});"))
    }

    /// What became of the debit; `change` is its kind, cause, amount, title, reason and author.
    fn event(&self, proposal: Uuid, seq: i16, change: &str) -> String {
        format!(
            "INSERT INTO finance.broker_debit_events
               (id, company_id, proposal_id, seq, kind, cause, amount, title_id, reason, created_by,
                created_at)
             VALUES (gen_random_uuid(), '{}', '{proposal}', {seq}, {change}, now());",
            self.company
        )
    }

    /// The reversal, its proposal and the receivable, in the one transaction of a simple query.
    async fn reverse(&self, pool: &PgPool) -> (Uuid, Uuid) {
        let (reversal, proposal) = (Uuid::now_v7(), Uuid::now_v7());
        let sql = [
            self.reversal(reversal, self.company),
            self.mark(),
            self.proposal(proposal, reversal, self.broker),
            self.debit(proposal),
        ]
        .concat();
        run(pool, sql).await.unwrap();
        (reversal, proposal)
    }
}

async fn list(
    repositories: &Repositories,
    company_id: Uuid,
    status: Option<CommissionStatus>,
) -> CommissionPage {
    let filter = CommissionFilter {
        status,
        ..CommissionFilter::default()
    };
    repositories
        .commissions
        .list(company_id, &filter, &PageRequest::new(None, None).unwrap())
        .await
        .unwrap()
}

pub(super) async fn rows(pool: &PgPool, table: &str) -> Vec<String> {
    sqlx::query_scalar(AssertSqlSafe(format!(
        "SELECT jsonb_strip_nulls(to_jsonb(t))::text FROM finance.{table} t ORDER BY 1"
    )))
    .fetch_all(pool)
    .await
    .unwrap()
}

async fn checks(pool: &PgPool) -> Vec<(String, String, bool)> {
    sqlx::query_as(
        "SELECT conname::text, pg_get_constraintdef(oid), convalidated FROM pg_constraint
         WHERE conname IN ('titles_origin_check', 'commissions_status_check') ORDER BY conname",
    )
    .fetch_all(pool)
    .await
    .unwrap()
}

#[sqlx::test(migrations = false)]
async fn up_down_up_keeps_every_commission_and_its_checks(pool: PgPool) {
    migrate(&pool).await;
    Broker::new(&pool, Uuid::now_v7()).await;
    let stored = rows(&pool, "commissions").await;
    let after = checks(&pool).await;
    assert_eq!(after.len(), 2);
    assert!(after.iter().all(|(_, _, validated)| *validated));

    revert_after(&pool, BEFORE).await;

    let before = checks(&pool).await;
    assert!(!before[0].1.contains("'reversed'"), "{before:?}");
    assert!(!before[1].1.contains("broker_debit"), "{before:?}");
    assert_eq!(rows(&pool, "commissions").await, stored);

    reapply_after(&pool, BEFORE).await;

    assert_eq!(checks(&pool).await, after);
    assert_eq!(rows(&pool, "commissions").await, stored);
}

async fn origin_keys(pool: &PgPool) -> Vec<String> {
    sqlx::query_scalar(
        "SELECT indexname::text FROM pg_indexes
         WHERE schemaname = 'finance' AND tablename = 'commissions'
           AND indexname LIKE 'commissions_origin%' ORDER BY 1",
    )
    .fetch_all(pool)
    .await
    .unwrap()
}

#[sqlx::test(migrations = false)]
async fn only_the_key_of_the_active_commissions_stays_and_the_down_brings_the_old_one_back(
    pool: PgPool,
) {
    migrate(&pool).await;
    Broker::new(&pool, Uuid::now_v7()).await;
    let stored = rows(&pool, "commissions").await;
    assert_eq!(origin_keys(&pool).await, ["commissions_origin_active_key"]);

    revert_after(&pool, BEFORE_KEY_DROP).await;

    assert_eq!(
        origin_keys(&pool).await,
        ["commissions_origin_active_key", "commissions_origin_key"]
    );
    assert_eq!(rows(&pool, "commissions").await, stored);

    reapply_after(&pool, BEFORE_KEY_DROP).await;

    assert_eq!(origin_keys(&pool).await, ["commissions_origin_active_key"]);
    assert_eq!(rows(&pool, "commissions").await, stored);
}

async fn inactive_index(pool: &PgPool) -> Option<String> {
    sqlx::query_scalar(
        "SELECT indexdef FROM pg_indexes
         WHERE schemaname = 'finance' AND indexname = 'commissions_inactive_origin_idx'",
    )
    .fetch_optional(pool)
    .await
    .unwrap()
}

#[sqlx::test(migrations = false)]
async fn the_inactive_commissions_index_goes_down_and_up_and_the_key_is_not_dropped_without_it(
    pool: PgPool,
) {
    migrate(&pool).await;
    Broker::new(&pool, Uuid::now_v7()).await;
    let stored = rows(&pool, "commissions").await;
    let created = inactive_index(&pool).await;
    assert!(
        created
            .as_ref()
            .is_some_and(|index| index.contains("(origin, origin_id)")),
        "{created:?}"
    );

    revert_after(&pool, BEFORE_INACTIVE_INDEX).await;
    assert_eq!(inactive_index(&pool).await, None);
    reapply_after(&pool, BEFORE_INACTIVE_INDEX).await;
    assert_eq!(inactive_index(&pool).await, created);
    assert_eq!(rows(&pool, "commissions").await, stored);

    revert_after(&pool, INACTIVE_INDEX).await;
    run(
        &pool,
        "DROP INDEX finance.commissions_inactive_origin_idx".to_string(),
    )
    .await
    .unwrap();

    refused(
        &pool,
        KEY_DROP_UP.to_string(),
        "commissions_inactive_origin_idx is missing",
    )
    .await;

    assert_eq!(
        origin_keys(&pool).await,
        ["commissions_origin_active_key", "commissions_origin_key"]
    );
}

#[sqlx::test(migrations = false)]
async fn a_delivery_earns_again_after_a_reversal_and_only_once_and_then_the_down_refuses(
    pool: PgPool,
) {
    migrate(&pool).await;
    let broker = Broker::new(&pool, Uuid::now_v7()).await;
    let twice = broker.earn(Uuid::now_v7());
    refused(&pool, twice, "commissions_origin_active_key").await;
    broker.reverse(&pool).await;

    run(&pool, broker.earn(Uuid::now_v7())).await.unwrap();

    let thrice = broker.earn(Uuid::now_v7());
    refused(&pool, thrice, "commissions_origin_active_key").await;
    refused(
        &pool,
        KEY_DROP_DOWN.to_string(),
        "more than one commission not canceled",
    )
    .await;
}

#[sqlx::test(migrations = false)]
async fn the_up_refuses_a_status_check_it_does_not_know_and_changes_nothing(pool: PgPool) {
    migrate(&pool).await;
    revert_after(&pool, BEFORE).await;
    run(
        &pool,
        "ALTER TABLE finance.commissions DROP CONSTRAINT commissions_status_check;
         ALTER TABLE finance.commissions ADD CONSTRAINT commissions_status_check
           CHECK (status IN ('earned', 'gift'));"
            .to_string(),
    )
    .await
    .unwrap();
    let before = checks(&pool).await;

    refused(&pool, UP.to_string(), "is not in a known shape").await;

    assert_eq!(checks(&pool).await, before);
}

#[sqlx::test(migrations = false)]
async fn the_down_refuses_while_a_reversal_exists(pool: PgPool) {
    migrate(&pool).await;
    Broker::new(&pool, Uuid::now_v7())
        .await
        .reverse(&pool)
        .await;

    refused(&pool, DOWN.to_string(), "does not go back").await;

    assert_eq!(rows(&pool, "commission_reversals").await.len(), 1);
}

#[sqlx::test(migrations = false)]
async fn the_reads_know_a_reversed_commission_and_a_broker_debit(pool: PgPool) {
    migrate(&pool).await;
    let kit = Kit::new();
    let repositories = pg_repositories(&pool);
    let broker = Broker::new(&pool, kit.company_id).await;
    assert_eq!(
        list(&repositories, kit.company_id, None)
            .await
            .totals
            .earned,
        5_000
    );

    let (_, proposal) = broker.reverse(&pool).await;

    let reversed = list(
        &repositories,
        kit.company_id,
        Some(CommissionStatus::Reversed),
    )
    .await;
    assert_eq!(reversed.items.len(), 1);
    assert_eq!(reversed.items[0].status(), CommissionStatus::Reversed);
    assert_eq!(reversed.items[0].value(), Some(5_000));
    assert_eq!(reversed.items[0].counted(), 0);
    assert_eq!(
        list(&repositories, kit.company_id, None)
            .await
            .totals
            .earned,
        0
    );
    let of_delivery = repositories
        .commissions
        .of_deliveries(kit.company_id, &[CommissionOrigin::Sale(broker.sale)])
        .await
        .unwrap();
    assert_eq!(of_delivery.len(), 1);
    assert_eq!(of_delivery[0].id(), broker.commission);

    let origin = TitleOrigin::BrokerDebit(proposal);
    let titles = repositories
        .titles
        .by_origins(kit.company_id, &[origin])
        .await
        .unwrap();
    assert_eq!(titles.len(), 1);
    assert_eq!(titles[0].origin(), origin);
    assert_eq!(titles[0].open_amount(), 3_000);
}

#[sqlx::test(migrations = false)]
async fn a_load_was_last_undone_with_its_debit_or_with_the_reversal_that_proposed_none(
    pool: PgPool,
) {
    migrate(&pool).await;
    let repositories = pg_repositories(&pool);
    let broker = Broker::new(&pool, Uuid::now_v7()).await;
    Broker::new(&pool, broker.company)
        .await
        .reverse(&pool)
        .await;
    let last = async |company_id| {
        repositories
            .commissions
            .last_undone_at(company_id, broker.brokerage)
            .await
            .unwrap()
    };
    assert_eq!(last(broker.company).await, None);
    let (reversed, proposed) = ("2026-04-02T12:00:00Z", "2026-04-02T11:00:00Z");
    let at = |sql: String, when: &str| sql.replace("now()", &format!("'{when}'"));
    let reversal = Uuid::now_v7();

    let sql = [
        at(broker.reversal(reversal, broker.company), reversed),
        broker.mark(),
    ]
    .concat();
    run(&pool, sql).await.unwrap();
    assert_eq!(last(broker.company).await, Some(moment(reversed)));

    let proposal = broker.proposal(Uuid::now_v7(), reversal, broker.broker);
    run(&pool, at(proposal, proposed)).await.unwrap();
    assert_eq!(last(broker.company).await, Some(moment(proposed)));
    assert_eq!(last(Uuid::now_v7()).await, None);

    let paid = "2026-04-04T12:00:00Z";
    for (undone, had_payment, expected) in [
        ("2026-04-03T12:00:00Z", false, proposed),
        (paid, true, paid),
    ] {
        let next = Broker {
            commission: Uuid::now_v7(),
            sale: Uuid::now_v7(),
            ..broker
        };
        let sql = [
            next.earn(next.commission),
            at(
                next.reversal_that_found(Uuid::now_v7(), had_payment),
                undone,
            ),
            next.mark(),
        ]
        .concat();
        run(&pool, sql).await.unwrap();
        assert_eq!(last(broker.company).await, Some(moment(expected)));
    }
}

const LOWERED: &str = "'reduced', 'payment_undone', 2000, NULL, NULL, NULL";
const DECLINED: &str = "'declined', NULL, 2000, NULL, 'Acertado por fora', gen_random_uuid()";

#[sqlx::test(migrations = false)]
async fn each_change_of_a_debit_says_only_what_it_means_and_stays_in_its_company(pool: PgPool) {
    migrate(&pool).await;
    let broker = Broker::new(&pool, Uuid::now_v7()).await;
    let another = Broker::new(&pool, Uuid::now_v7()).await;
    let (_, proposal) = broker.reverse(&pool).await;
    let (_, foreign) = another.reverse(&pool).await;
    let confirmed = |proposal: Uuid| {
        format!(
            "'confirmed', NULL, 2000, (SELECT id FROM finance.titles WHERE origin_id = '{proposal}'),
             NULL, gen_random_uuid()"
        )
    };
    let own = confirmed(proposal);
    let kept = [
        LOWERED,
        DECLINED,
        own.as_str(),
        "'to_check', 'payment_undone', 2000, NULL, NULL, NULL",
        "'to_check', 'load_back', 0, NULL, NULL, NULL",
        "'canceled', 'load_back', 0, NULL, NULL, NULL",
        "'checked', NULL, 0, NULL, NULL, gen_random_uuid()",
        "'reopened', NULL, 2000, NULL, repeat('x', 10000), gen_random_uuid()",
    ];
    for (seq, change) in (1..).zip(kept) {
        run(&pool, broker.event(proposal, seq, change))
            .await
            .unwrap();
    }

    for change in [
        "'canceled', 'payment_undone', 1, NULL, NULL, NULL",
        "'reduced', 'payment_undone', 0, NULL, NULL, NULL",
        "'reduced', NULL, 2000, NULL, NULL, gen_random_uuid()",
        "'confirmed', NULL, 2000, NULL, NULL, gen_random_uuid()",
        "'declined', NULL, 2000, NULL, NULL, gen_random_uuid()",
        "'declined', NULL, 2000, NULL, 'Acertado por fora', NULL",
        "'to_check', 'payment_undone', 2000, NULL, 'Acertado por fora', NULL",
        "'checked', 'payment_undone', 0, NULL, NULL, NULL",
        "'reopened', NULL, 0, NULL, NULL, gen_random_uuid()",
    ] {
        let event = broker.event(proposal, 9, change);
        refused(&pool, event, "broker_debit_events_shape_check").await;
    }
    let endless = "'checked', NULL, 0, NULL, repeat('x', 10001), gen_random_uuid()";
    let endless = broker.event(proposal, 9, endless);
    refused(&pool, endless, "broker_debit_events_reason_check").await;
    let twice = broker.event(proposal, 5, LOWERED);
    refused(&pool, twice, "broker_debit_events_seq_key").await;
    let of_another = another.event(proposal, 9, LOWERED);
    refused(&pool, of_another, "broker_debit_events_proposal_fkey").await;
    let with_its_bill = broker.event(proposal, 9, &confirmed(foreign));
    refused(&pool, with_its_bill, "broker_debit_events_title_fkey").await;
}

#[sqlx::test(migrations = false)]
async fn a_debit_is_read_as_its_last_change_left_it_and_only_in_its_company(pool: PgPool) {
    migrate(&pool).await;
    let broker = Broker::new(&pool, Uuid::now_v7()).await;
    let (_, proposal) = broker.reverse(&pool).await;
    let commissions = pg_repositories(&pool).commissions;
    let read = async || {
        let debits = commissions
            .broker_debits(broker.company, broker.brokerage)
            .await
            .unwrap();
        assert_eq!(debits.len(), 1);
        assert_eq!(debits[0].proposal_id, proposal);
        assert_eq!(debits[0].commission_id, broker.commission);
        let debit = &debits[0];
        (debit.seq, debit.amount, debit.declined, debit.to_check)
    };
    assert_eq!(read().await, (0, 3_000, false, false));

    for (change, expected) in [
        (LOWERED, (1, 2_000, false, false)),
        (DECLINED, (2, 2_000, true, false)),
        (
            "'to_check', 'load_back', 500, NULL, NULL, NULL",
            (3, 500, true, true),
        ),
        (
            "'reopened', NULL, 500, NULL, NULL, gen_random_uuid()",
            (4, 500, false, false),
        ),
    ] {
        run(&pool, broker.event(proposal, expected.0, change))
            .await
            .unwrap();
        assert_eq!(read().await, expected);
    }

    let another = Uuid::now_v7();
    let foreign = commissions.broker_debits(another, broker.brokerage).await;
    assert!(foreign.unwrap().is_empty());
    for (company, expected) in [(broker.company, Some(broker.brokerage)), (another, None)] {
        let found = commissions.brokerage_of_debit(company, proposal).await;
        assert_eq!(found.unwrap(), expected);
    }
}

#[sqlx::test(migrations = false)]
async fn a_debit_is_listed_with_its_load_and_found_by_its_last_answer(pool: PgPool) {
    migrate(&pool).await;
    let rate = CommissionRate::PerSack(10);
    let scene = Scene::new(
        Some(pg_repositories(&pool)),
        ContractKind::Sale,
        rate,
        10_000,
    )
    .await;
    scene.undo(scene.loads[0]).await;
    let (proposal, company): (Uuid, Uuid) =
        sqlx::query_as("SELECT id, company_id FROM finance.broker_debit_proposals")
            .fetch_one(&pool)
            .await
            .unwrap();
    let commissions = pg_repositories(&pool).commissions;
    let list = async |company: Uuid, filter: BrokerDebitFilter| {
        let page = PageRequest::new(None, None).unwrap();
        let listed = commissions
            .list_broker_debits(company, &filter, &page)
            .await;
        let listed = listed.unwrap();
        assert_eq!(listed.items.len() as i64, listed.total);
        listed.items
    };

    let line = list(company, BrokerDebitFilter::default()).await.remove(0);
    assert_eq!(line.proposal_id, proposal);
    assert_eq!(
        (line.commission_amount, line.proposed_amount),
        (5_000, 5_000)
    );
    assert_eq!(
        (line.sold_on, line.quantity),
        (date("2026-03-07"), sacks(500))
    );
    assert_eq!(line.undone_reason, ReversalReason::TicketReversed);
    assert!(line.events.is_empty());
    let stranger = BrokerDebitFilter {
        broker_id: Some(Uuid::now_v7()),
        ..BrokerDebitFilter::default()
    };
    assert!(list(company, stranger).await.is_empty());
    let another = list(Uuid::now_v7(), BrokerDebitFilter::default()).await;
    assert!(another.is_empty());

    let confirmed = format!(
        "'confirmed', NULL, 2000,
         (SELECT id FROM finance.titles WHERE company_id = '{company}' LIMIT 1), NULL,
         gen_random_uuid()"
    );
    let (waiting, declined) = (BrokerDebitStatus::Waiting, BrokerDebitStatus::Declined);
    let (yes, canceled) = (BrokerDebitStatus::Confirmed, BrokerDebitStatus::Canceled);
    for (seq, change, status, to_check) in [
        (1, LOWERED, waiting, false),
        (2, DECLINED, declined, false),
        (
            3,
            "'reopened', NULL, 2000, NULL, NULL, gen_random_uuid()",
            waiting,
            false,
        ),
        (4, confirmed.as_str(), yes, false),
        (
            5,
            "'to_check', 'load_back', 500, NULL, NULL, NULL",
            yes,
            true,
        ),
        (
            6,
            "'canceled', 'payment_undone', 0, NULL, NULL, NULL",
            canceled,
            false,
        ),
    ] {
        let event = format!(
            "INSERT INTO finance.broker_debit_events
               (id, company_id, proposal_id, seq, kind, cause, amount, title_id, reason, created_by,
                created_at)
             VALUES (gen_random_uuid(), '{company}', '{proposal}', {seq}, {change}, now());"
        );
        run(&pool, event).await.unwrap();
        for wanted in BrokerDebitStatus::ALL {
            let filter = BrokerDebitFilter {
                proposal_id: Some(proposal),
                status: Some(*wanted),
                ..BrokerDebitFilter::default()
            };
            let found = list(company, filter).await;
            assert_eq!(found.len(), usize::from(*wanted == status), "{change}");
            for line in found {
                assert_eq!(line.status, status);
                assert_eq!(line.events.len(), seq);
                let typed = line.events.iter().find_map(|event| event.reason.as_deref());
                assert_eq!(typed, (seq > 1).then_some("Acertado por fora"));
            }
        }
        let filter = BrokerDebitFilter {
            to_check: true,
            ..BrokerDebitFilter::default()
        };
        assert_eq!(list(company, filter).await.len(), usize::from(to_check));
    }
}

/// What the receivables of the debits add up to, with how many there are.
async fn debit_bills(pool: &PgPool) -> (i64, i64) {
    sqlx::query_as(
        "SELECT count(DISTINCT t.id), COALESCE(sum(i.amount), 0)::bigint
         FROM finance.titles t JOIN finance.installments i ON i.title_id = t.id
         WHERE t.origin = 'broker_debit' AND t.deleted_at IS NULL",
    )
    .fetch_one(pool)
    .await
    .unwrap()
}

#[sqlx::test(migrations = false)]
async fn two_confirmations_create_one_bill_and_the_next_debit_shares_the_category(pool: PgPool) {
    migrate(&pool).await;
    let repositories = Some(pg_repositories(&pool));
    let rate = CommissionRate::PerSack(10);
    let scene = Scene::new(repositories, ContractKind::Sale, rate, 10_000).await;
    scene.undo(scene.loads[0]).await;

    let (one, other) = tokio::join!(Box::pin(scene.confirm(0)), Box::pin(scene.confirm(0)));

    assert_eq!(usize::from(one.is_ok()) + usize::from(other.is_ok()), 1);
    assert_eq!(debit_bills(&pool).await, (1, 5_000));
    let named: Vec<(String, i64, bool)> = sqlx::query_as(
        "SELECT e.kind, e.amount, t.origin_id = e.proposal_id
         FROM finance.broker_debit_events e JOIN finance.titles t ON t.id = e.title_id",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(named, [("confirmed".to_string(), 5_000, true)]);

    scene.undo(scene.loads[1]).await;
    scene.confirm(1).await.unwrap();

    assert_eq!(debit_bills(&pool).await, (2, 10_000));
    let categories: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM finance.categories WHERE name = 'Devolução de comissão'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(categories, 1);
}

#[sqlx::test(migrations = false)]
async fn a_confirmation_and_an_undone_payment_never_leave_a_bill_too_high(pool: PgPool) {
    migrate(&pool).await;
    let repositories = Some(pg_repositories(&pool));
    let rate = CommissionRate::PerSack(10);
    let scene = Scene::new(repositories, ContractKind::Sale, rate, 9_000).await;
    let payment = scene.pay_from_account(1_000).await;
    scene.undo(scene.loads[0]).await;
    assert_eq!(scene.debits().await, [5_000]);

    let (confirmed, undone) = tokio::join!(
        Box::pin(scene.confirm(0)),
        Box::pin(scene.reverse_payment(payment))
    );

    let owed = match (confirmed.is_ok(), undone.is_ok()) {
        (true, true) => (1, 4_000),
        (true, false) => (1, 5_000),
        (false, true) => (0, 0),
        (false, false) => panic!("{confirmed:?} {undone:?}"),
    };
    assert_eq!(debit_bills(&pool).await, owed);
}

#[sqlx::test(migrations = false)]
async fn a_load_not_charged_twice_at_once_charges_its_broker_once(pool: PgPool) {
    migrate(&pool).await;
    let repositories = Some(pg_repositories(&pool));
    let rate = CommissionRate::PerSack(10);
    let scene = Scene::new(repositories, ContractKind::Sale, rate, 10_000).await;
    let load = scene.loads[0];

    let (one, other) = tokio::join!(Box::pin(scene.waive(load)), Box::pin(scene.waive(load)));

    assert_eq!(usize::from(one.is_ok()) + usize::from(other.is_ok()), 1);
    assert_eq!(scene.debits().await, [5_000]);
    assert_eq!(debit_bills(&pool).await, (1, 5_000));
}

#[sqlx::test(migrations = false)]
async fn a_waiting_debit_blocks_the_partners_purge_once_it_can_be_decided(pool: PgPool) {
    migrate(&pool).await;
    let broker = Broker::new(&pool, Uuid::now_v7()).await;
    let (_, proposal) = broker.reverse(&pool).await;
    let paid = "UPDATE finance.installments SET settled = amount";
    run(&pool, paid.to_string()).await.unwrap();
    let open = async |company: Uuid, debits: bool| {
        partner_open_items(&pool, company, broker.broker, debits)
            .await
            .unwrap()
            .title
    };

    assert!(open(broker.company, true).await);
    assert!(!open(broker.company, false).await);
    assert!(!open(Uuid::now_v7(), true).await);
    run(&pool, broker.event(proposal, 1, LOWERED))
        .await
        .unwrap();
    assert!(open(broker.company, true).await);
    run(&pool, broker.event(proposal, 2, DECLINED))
        .await
        .unwrap();
    assert!(!open(broker.company, true).await);
}

/// The purge of the version before knows only the proposals.
#[sqlx::test(migrations = false)]
async fn the_debits_history_leaves_with_its_proposal(pool: PgPool) {
    migrate(&pool).await;
    let broker = Broker::new(&pool, Uuid::now_v7()).await;
    let (_, proposal) = broker.reverse(&pool).await;
    run(&pool, broker.event(proposal, 1, LOWERED))
        .await
        .unwrap();

    let purge = format!(
        "SELECT set_config('finance.purging_company', '{0}:' || txid_current(), true);
         DELETE FROM finance.broker_debit_proposals WHERE company_id = '{0}';",
        broker.company
    );
    run(&pool, purge).await.unwrap();

    assert!(rows(&pool, "broker_debit_events").await.is_empty());
}

#[sqlx::test(migrations = false)]
async fn a_forgotten_broker_keeps_the_debit_without_the_typed_reason(pool: PgPool) {
    migrate(&pool).await;
    let kit = Kit::new();
    let his = Broker::new(&pool, kit.company_id).await;
    let anothers = Broker::new(&pool, kit.company_id).await;
    for broker in [&his, &anothers] {
        let (reversal, proposal) = (Uuid::now_v7(), Uuid::now_v7());
        let sql = [
            broker.reversal(reversal, broker.company),
            broker.mark(),
            broker.proposal(proposal, reversal, broker.broker),
            broker.event(proposal, 1, LOWERED),
            broker.event(proposal, 2, DECLINED),
        ]
        .concat();
        run(&pool, sql).await.unwrap();
    }

    ForgetEncontroReasonsUseCase::new(pg_repositories(&pool))
        .handle(&kit.system(), his.broker, inbox("finance.PartnerPurged"))
        .await
        .unwrap();

    for (broker, expected) in [
        (&his, "Removido a pedido do titular"),
        (&anothers, "Acertado por fora"),
    ] {
        let reasons: Vec<Option<String>> = sqlx::query_scalar(
            "SELECT e.reason FROM finance.broker_debit_events e
             JOIN finance.broker_debit_proposals p ON p.id = e.proposal_id
             WHERE p.broker_id = $1 ORDER BY e.seq",
        )
        .bind(broker.broker)
        .fetch_all(&pool)
        .await
        .unwrap();
        assert_eq!(reasons, [None, Some(expected.to_string())]);
    }
}

#[sqlx::test(migrations = false)]
async fn the_export_lists_every_change_of_the_companys_debits(pool: PgPool) {
    migrate(&pool).await;
    let broker = Broker::new(&pool, Uuid::now_v7()).await;
    let another = Broker::new(&pool, Uuid::now_v7()).await;
    let (_, foreign) = another.reverse(&pool).await;
    run(&pool, another.event(foreign, 1, LOWERED))
        .await
        .unwrap();
    let (_, proposal) = broker.reverse(&pool).await;
    let paid = Broker::new(&pool, broker.company).await;
    let found = Uuid::now_v7();
    let sql = [
        broker.event(proposal, 1, LOWERED),
        broker.event(proposal, 2, DECLINED),
        paid.reversal_that_found(found, true),
        paid.mark(),
    ]
    .concat();
    run(&pool, sql).await.unwrap();

    let files = export_company(&pool, broker.company).await.unwrap();

    let texts: Vec<(String, String)> = files
        .into_iter()
        .map(|entry| entry.into_parts())
        .filter(|(path, _)| path.ends_with("_dos_corretores.csv") || path.contains("estornos_das"))
        .map(|(path, bytes)| (path, String::from_utf8(bytes).unwrap()))
        .collect();
    let text = |name: &str| {
        let path = format!("financeiro/{name}.csv");
        let found = texts.iter().find(|(file, _)| *file == path);
        found.unwrap_or_else(|| panic!("{path}")).1.as_str()
    };
    let history = text("historico_dos_debitos_dos_corretores");
    assert_eq!(history.lines().count(), 3, "{history}");
    for line in [
        format!(";{proposal};1;Reduzido;Pagamento ao corretor estornado;20,00;;;;"),
        format!(";{proposal};2;Recusado;;20,00;;Acertado por fora;"),
    ] {
        assert!(history.contains(&line), "{history}");
    }
    let reversals = text("estornos_das_comissoes");
    let line = reversals
        .lines()
        .find(|line| line.starts_with(&found.to_string()));
    assert!(
        line.is_some_and(|line| line.ends_with(";Sim")),
        "{reversals}"
    );
}

#[sqlx::test(migrations = false)]
async fn the_debits_history_goes_back_and_comes_again_only_while_unused(pool: PgPool) {
    migrate(&pool).await;
    let broker = Broker::new(&pool, Uuid::now_v7()).await;
    let (_, proposal) = broker.reverse(&pool).await;
    let stored = async || {
        [
            rows(&pool, "commission_reversals").await,
            rows(&pool, "broker_debit_proposals").await,
        ]
    };
    let before = stored().await;

    revert_after(&pool, BEFORE_DEBIT_EVENTS).await;
    reapply_after(&pool, BEFORE_DEBIT_EVENTS).await;

    assert_eq!(stored().await, before);
    run(&pool, broker.event(proposal, 1, LOWERED))
        .await
        .unwrap();
    refused(&pool, DEBIT_EVENTS_DOWN.to_string(), "would be lost").await;
    let later = Broker::new(&pool, broker.company).await;
    let sql = [
        "DELETE FROM finance.broker_debit_events;".to_string(),
        later.reversal_that_found(Uuid::now_v7(), false),
        later.mark(),
    ]
    .concat();
    run(&pool, sql).await.unwrap();
    refused(&pool, DEBIT_EVENTS_DOWN.to_string(), "would be lost").await;
}

/// Of the 5,000 settled, an encontro paid 3,000, proposed as a debit; the broker forgave the rest.
#[sqlx::test(migrations = false)]
async fn a_forgiven_and_reversed_commission_never_shows_the_next_one_as_paid(pool: PgPool) {
    migrate(&pool).await;
    let kit = Kit::new();
    let repositories = pg_repositories(&pool);
    let broker = Broker::new(&pool, kit.company_id).await;
    broker.reverse(&pool).await;
    let (category, title, encontro) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
    let payable = format!(
        "UPDATE finance.brokerages SET due_on = '2026-06-30' WHERE id = '{1}';
         INSERT INTO finance.categories (id, company_id, name, kind, created_at)
         VALUES ('{category}', '{0}', 'Comissão Exemplo', 'expense', now());
         INSERT INTO finance.titles
           (id, company_id, kind, partner_id, description, category_id, origin, origin_id,
            created_at)
         VALUES ('{title}', '{0}', 'payable', '{2}', 'Corretagem', '{category}', 'brokerage',
                 '{1}', now());
         INSERT INTO finance.installments (title_id, company_id, number, due_on, amount, settled)
         VALUES ('{title}', '{0}', 1, '2026-06-30', 10000, 5000);
         INSERT INTO finance.offsets
           (id, company_id, amount, settled_on, created_at, purpose, reason, created_by)
         VALUES ('{encontro}', '{0}', 3000, '2026-04-01', now(), 'encontro',
                 'Encontro de contas', gen_random_uuid());
         INSERT INTO finance.settlements
           (id, company_id, title_id, installment_number, amount, interest, discount,
            settled_on, created_at, kind, offset_id)
         VALUES (gen_random_uuid(), '{0}', '{title}', 1, 3000, 0, 0, '2026-04-01', now(),
                 'offset', '{encontro}');",
        broker.company, broker.brokerage, broker.broker
    );
    let later = Uuid::now_v7();
    run(&pool, [broker.earn(later), payable].concat())
        .await
        .unwrap();

    let page = list(&repositories, kit.company_id, None).await;

    let totals = page.totals;
    assert_eq!(
        (totals.earned, totals.settled, totals.open),
        (5_000, 0, 5_000)
    );
    assert_eq!(totals.settled_by_encontro, 0);
    let (listed, _) = views(&repositories, &kit.ports, kit.company_id, page.items)
        .await
        .unwrap();
    let open: Vec<(Uuid, Option<i64>)> = listed
        .iter()
        .filter(|view| view.commission.status().counts())
        .map(|view| (view.commission.id(), view.open))
        .collect();
    assert_eq!(open, [(later, Some(5_000))]);
}

#[sqlx::test(migrations = false)]
async fn a_reversal_and_its_proposal_are_insert_only(pool: PgPool) {
    migrate(&pool).await;
    let broker = Broker::new(&pool, Uuid::now_v7()).await;
    broker.reverse(&pool).await;

    for table in ["commission_reversals", "broker_debit_proposals"] {
        for sql in [
            format!("UPDATE finance.{table} SET amount = amount + 1"),
            format!("DELETE FROM finance.{table}"),
            format!("TRUNCATE finance.{table} CASCADE"),
        ] {
            refused(&pool, sql, "is not allowed").await;
        }
    }
    let again = broker.reversal(Uuid::now_v7(), broker.company);
    refused(&pool, again, "commission_reversals_commission_key").await;
}

#[sqlx::test(migrations = false)]
async fn a_reversed_commission_never_changes_and_needs_its_reversal(pool: PgPool) {
    migrate(&pool).await;
    let broker = Broker::new(&pool, Uuid::now_v7()).await;
    refused(&pool, broker.mark(), "has no reversal").await;
    broker.reverse(&pool).await;

    for sql in [
        "UPDATE finance.commissions SET status = 'earned'",
        "UPDATE finance.commissions SET value = 1",
        "DELETE FROM finance.commissions",
    ] {
        refused(&pool, sql.to_string(), "of the reversed commission").await;
    }
    run(&pool, broker.mark()).await.unwrap();
}

#[sqlx::test(migrations = false)]
async fn a_reversal_and_a_proposal_stay_inside_their_company_and_brokerage(pool: PgPool) {
    migrate(&pool).await;
    let broker = Broker::new(&pool, Uuid::now_v7()).await;
    let reversal = Uuid::now_v7();
    let foreign = broker.reversal(reversal, Uuid::now_v7());
    refused(&pool, foreign, "is not of the company").await;
    let own = [broker.reversal(reversal, broker.company), broker.mark()].concat();
    run(&pool, own).await.unwrap();

    let other_broker = broker.proposal(Uuid::now_v7(), reversal, Uuid::now_v7());

    refused(&pool, other_broker, "belong together").await;
}

#[sqlx::test(migrations = false)]
async fn the_company_purge_removes_reversals_and_proposals_and_keeps_another_ones(pool: PgPool) {
    migrate(&pool).await;
    let kit = Kit::new();
    let gone = Broker::new(&pool, kit.company_id).await;
    let kept = Broker::new(&pool, Uuid::now_v7()).await;
    for broker in [&gone, &kept] {
        let (_, proposal) = broker.reverse(&pool).await;
        let confirmed = format!(
            "'confirmed', NULL, 3000, (SELECT id FROM finance.titles WHERE origin_id = '{proposal}'),
             NULL, gen_random_uuid()"
        );
        run(&pool, broker.event(proposal, 1, &confirmed))
            .await
            .unwrap();
    }

    PurgeCompanyFinanceUseCase::new(
        Arc::new(PgCompanyDataRepository::new(pool.clone())),
        pg_repositories(&pool).unit_of_work.clone(),
        kit.storage.clone(),
    )
    .handle(
        &kit.system(),
        PurgeCompanyFinanceRequest {
            inbox: inbox("finance.CompanyPurged"),
        },
    )
    .await
    .unwrap();

    for table in [
        "broker_debit_events",
        "broker_debit_proposals",
        "commission_reversals",
        "commissions",
        "titles",
    ] {
        let left = rows(&pool, table).await;
        assert_eq!(left.len(), 1, "{table}");
        assert!(left[0].contains(&kept.company.to_string()), "{table}");
    }
}

#[sqlx::test(migrations = false)]
async fn the_export_carries_the_reversal_and_the_proposal(pool: PgPool) {
    migrate(&pool).await;
    let company = Uuid::now_v7();
    let broker = Broker::new(&pool, company).await;
    let (reversal, proposal) = broker.reverse(&pool).await;

    let files = export_company(&pool, company).await.unwrap();

    let texts: Vec<(String, String)> = files
        .into_iter()
        .map(|entry| entry.into_parts())
        .filter(|(path, _)| path.ends_with(".csv"))
        .map(|(path, bytes)| (path, String::from_utf8(bytes).unwrap()))
        .collect();
    for (file, id, expected) in [
        (
            "financeiro/comissoes.csv",
            broker.commission,
            ";50,00;Estornada;02/04/2026;Ticket estornado".to_string(),
        ),
        (
            "financeiro/estornos_das_comissoes.csv",
            reversal,
            format!(
                ";{};50,00;ticket_reversed;Ticket estornado;02/04/2026;;",
                broker.commission
            ),
        ),
        (
            "financeiro/debitos_dos_corretores.csv",
            proposal,
            format!(";{};{reversal};30,00;", broker.commission),
        ),
    ] {
        let (_, text) = texts.iter().find(|(path, _)| path == file).unwrap();
        let line = text
            .split("\r\n")
            .find(|line| line.starts_with(&id.to_string()))
            .unwrap_or_else(|| panic!("{file}: {text}"));
        assert!(line.contains(&expected), "{file}: {line}");
    }
}

#[sqlx::test(migrations = false)]
async fn two_payments_marking_one_commission_at_once_pay_it_once_and_the_list_counts_the_mark(
    pool: PgPool,
) {
    migrate(&pool).await;
    let kit = Kit::new();
    let repositories = pg_repositories(&pool);
    let broker = Broker::new(&pool, kit.company_id).await;
    let (newest, category, title) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
    let second = broker
        .earn(newest)
        .replace(&broker.sale.to_string(), &Uuid::now_v7().to_string())
        .replace("2026-03-11", "2026-04-11");
    run(
        &pool,
        format!(
            "{second}
             UPDATE finance.brokerages SET due_on = '2026-05-10';
             INSERT INTO finance.categories (id, company_id, name, kind, created_at)
             VALUES ('{category}', '{0}', 'Categoria Exemplo', 'expense', now());
             INSERT INTO finance.titles
               (id, company_id, kind, partner_id, description, category_id, origin, origin_id,
                created_at)
             VALUES ('{title}', '{0}', 'payable', '{1}', 'Comissão', '{category}', 'brokerage',
                     '{2}', now());
             INSERT INTO finance.installments
               (title_id, company_id, number, due_on, amount, settled)
             VALUES ('{title}', '{0}', 1, '2026-05-10', 10000, 0);",
            broker.company, broker.broker, broker.brokerage
        ),
    )
    .await
    .unwrap();
    let account = kit.account("Caixa", 0);
    let mut seed = Changes::audited(ActionPerformed::new(
        &kit.owner(),
        "test.seed",
        "account",
        account.id(),
    ));
    seed.accounts.push(Stored::New(account.clone()));
    assert!(repositories.unit_of_work.commit(seed).await.unwrap());
    let owner = kit.owner();
    let pay = || async {
        RegisterSettlementUseCase::new(repositories.clone(), kit.ports.clone())
            .with_commissions(vec![(newest, 5_000)])
            .handle(
                &owner,
                RegisterSettlementRequest {
                    card_id: None,
                    installments: None,
                    retry: None,
                    title_id: title,
                    version: None,
                    installment_number: 1,
                    account_id: account.id(),
                    amount: 5_000,
                    interest: 0,
                    discount: 0,
                    settled_on: today(),
                },
            )
            .await
    };

    let (first, other) = tokio::join!(pay(), pay());

    assert_eq!(usize::from(first.is_ok()) + usize::from(other.is_ok()), 1);
    let marks = repositories
        .commissions
        .paid_marks(kit.company_id, &[broker.brokerage])
        .await
        .unwrap();
    assert_eq!(marks.len(), 1);
    assert_eq!((marks[0].commission_id, marks[0].amount), (newest, 5_000));
    let april = CommissionFilter {
        period: DatePeriod::new("2026-04-01".parse().ok(), None).unwrap(),
        ..CommissionFilter::default()
    };
    let totals = repositories
        .commissions
        .list(
            kit.company_id,
            &april,
            &PageRequest::new(None, None).unwrap(),
        )
        .await
        .unwrap()
        .totals;
    assert_eq!((totals.settled, totals.open), (5_000, 0));
}

const BEFORE_NOT_CHARGED: &str = "20270120100000";
const NOT_CHARGED_DOWN: &str =
    include_str!("../../../migrations/20270130100000_add_commission_reversals_offset.down.sql");

fn not_charged_offset(id: Uuid, company: Uuid) -> String {
    format!(
        "INSERT INTO finance.offsets
           (id, company_id, amount, settled_on, created_at, purpose, reason, created_by)
         VALUES ('{id}', '{company}', 9000, '2026-04-02', now(), 'not_charged',
                 'Combinado com o dono.', gen_random_uuid());"
    )
}

impl Broker {
    fn reversal_with(&self, reason_code: &str, offset: Option<Uuid>) -> String {
        let offset = offset.map_or("NULL".to_string(), |id| format!("'{id}'"));
        format!(
            "INSERT INTO finance.commission_reversals
               (id, company_id, commission_id, amount, reason_code, reason, reversed_on, created_at,
                offset_id)
             VALUES (gen_random_uuid(), '{}', '{}', 5000, '{reason_code}', 'Não cobrado',
                     '2026-04-02', now(), {offset});",
            self.company, self.commission
        )
    }
}

#[sqlx::test(migrations = false)]
async fn a_reversal_of_a_not_charged_bill_names_its_offset_of_the_same_company(pool: PgPool) {
    migrate(&pool).await;
    let broker = Broker::new(&pool, Uuid::now_v7()).await;
    let (own, other) = (Uuid::now_v7(), Uuid::now_v7());
    let company = Uuid::now_v7();

    for (sql, with) in [
        (
            broker.reversal_with("not_charged", None),
            "commission_reversals_offset_check",
        ),
        (
            broker.reversal_with("sale_canceled", Some(own)),
            "commission_reversals_offset_check",
        ),
        (
            broker.reversal_with("anything", None),
            "commission_reversals_reason_check",
        ),
        (
            [
                not_charged_offset(other, company),
                broker.reversal_with("not_charged", Some(other)),
                broker.mark(),
            ]
            .concat(),
            "commission_reversals_offset_fkey",
        ),
    ] {
        refused(&pool, sql, with).await;
    }
    assert!(rows(&pool, "commission_reversals").await.is_empty());
}

#[sqlx::test(migrations = false)]
async fn the_not_charged_reason_keeps_the_reversals_there_were_and_holds_the_down(pool: PgPool) {
    migrate(&pool).await;
    revert_after(&pool, BEFORE_NOT_CHARGED).await;
    let old = Broker::new(&pool, Uuid::now_v7()).await;
    old.reverse(&pool).await;

    reapply_after(&pool, BEFORE_NOT_CHARGED).await;

    let kept: Vec<(String, Option<Uuid>)> =
        sqlx::query_as("SELECT reason_code, offset_id FROM finance.commission_reversals")
            .fetch_all(&pool)
            .await
            .unwrap();
    assert_eq!(kept, [("ticket_reversed".to_string(), None)]);
    let broker = Broker::new(&pool, Uuid::now_v7()).await;
    let offset = Uuid::now_v7();
    let written = [
        broker.reversal_with("not_charged", Some(offset)),
        broker.mark(),
        not_charged_offset(offset, broker.company),
    ]
    .concat();
    run(&pool, written).await.unwrap();

    refused(
        &pool,
        NOT_CHARGED_DOWN.to_string(),
        "would lose their reason",
    )
    .await;

    assert_eq!(rows(&pool, "commission_reversals").await.len(), 2);
}

#[sqlx::test(migrations = false)]
async fn the_not_charged_reason_goes_back_and_comes_again_while_unused(pool: PgPool) {
    migrate(&pool).await;
    let broker = Broker::new(&pool, Uuid::now_v7()).await;
    broker.reverse(&pool).await;

    revert_after(&pool, BEFORE_NOT_CHARGED).await;
    let refused_code = broker
        .reversal(Uuid::now_v7(), broker.company)
        .replace("ticket_reversed", "not_charged");
    refused(&pool, refused_code, "commission_reversals_reason_check").await;
    reapply_after(&pool, BEFORE_NOT_CHARGED).await;

    assert_eq!(rows(&pool, "commission_reversals").await.len(), 1);
}

const BEFORE_FIXATION_RELEASED: &str = "20270306100000";
const FIXATION_RELEASED_DOWN: &str = include_str!(
    "../../../migrations/20270307100000_add_commission_reversals_fixation_released.down.sql"
);

#[sqlx::test(migrations = false)]
async fn a_removed_fixation_takes_back_the_percentage_commissions_of_its_loads(pool: PgPool) {
    migrate(&pool).await;
    let (kind, rate) = (ContractKind::Sale, CommissionRate::Percentage(10));
    let repositories = Some(pg_repositories(&pool));
    let scene = Scene::empty(repositories, kind, Pricing::ToBeFixed, rate).await;
    scene.launch(Uuid::now_v7(), DAYS[0], 500).await;
    let fixation = scene.fix().await;
    assert_eq!(scene.owed().await, (5_000, 0));

    scene.unfix(fixation).await;

    assert_eq!(scene.owed().await, (0, 0));
    let reversals: Vec<(String, i64)> =
        sqlx::query_as("SELECT reason_code, amount FROM finance.commission_reversals")
            .fetch_all(&pool)
            .await
            .unwrap();
    assert_eq!(reversals, [("fixation_released".to_string(), 5_000)]);
    refused(
        &pool,
        FIXATION_RELEASED_DOWN.to_string(),
        "would lose their reason",
    )
    .await;

    scene.fix().await;
    assert_eq!(scene.owed().await, (5_000, 0));
}

#[sqlx::test(migrations = false)]
async fn a_removed_fixation_asks_back_a_commission_already_paid(pool: PgPool) {
    migrate(&pool).await;
    let (kind, rate) = (ContractKind::Sale, CommissionRate::Percentage(10));
    let repositories = Some(pg_repositories(&pool));
    let scene = Scene::empty(repositories, kind, Pricing::ToBeFixed, rate).await;
    scene.launch(Uuid::now_v7(), DAYS[0], 500).await;
    let fixation = scene.fix().await;
    scene.pay(3_000).await;

    scene.unfix(fixation).await;

    assert_eq!(scene.debits().await, [3_000]);
    let reversals: Vec<(String, i64, Option<bool>)> =
        sqlx::query_as("SELECT reason_code, amount, had_payment FROM finance.commission_reversals")
            .fetch_all(&pool)
            .await
            .unwrap();
    assert_eq!(
        reversals,
        [("fixation_released".to_string(), 5_000, Some(true))]
    );
}

#[sqlx::test(migrations = false)]
async fn the_reason_of_a_removed_fixation_goes_back_and_comes_again_while_unused(pool: PgPool) {
    migrate(&pool).await;
    let old = Broker::new(&pool, Uuid::now_v7()).await;
    old.reverse(&pool).await;
    let broker = Broker::new(&pool, Uuid::now_v7()).await;

    revert_after(&pool, BEFORE_FIXATION_RELEASED).await;
    refused(
        &pool,
        broker.reversal_with("fixation_released", None),
        "commission_reversals_reason_check",
    )
    .await;
    reapply_after(&pool, BEFORE_FIXATION_RELEASED).await;

    run(
        &pool,
        [
            broker.reversal_with("fixation_released", None),
            broker.mark(),
        ]
        .concat(),
    )
    .await
    .unwrap();
    assert_eq!(rows(&pool, "commission_reversals").await.len(), 2);
}
