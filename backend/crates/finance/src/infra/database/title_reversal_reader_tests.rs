use std::collections::HashMap;

use chrono::{Duration, Utc};
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Caller, PageRequest};
use sqlx::PgPool;
use uuid::Uuid;

use super::dashboard_queries::{find_receiving_capacity_totals, find_title_totals};
use super::queries::{find_category_expenses, find_sale_titles_by_movement, find_sales};
use super::repositories as pg_repositories;
use super::testing::migrate;
use super::ticket_links::ticket_commercial_links;
use crate::application::repositories::traits::title_repository::{TitleFilter, TitleStatusFilter};
use crate::application::repositories::traits::unit_of_work::{Changes, Stored};
use crate::application::usecases::Repositories;
use crate::application::usecases::fixtures::{Kit, sacks};
use crate::enterprise::entities::offset::ReversalDraft;
use crate::enterprise::entities::title::{InstallmentDraft, Title, TitleDraft};
use crate::enterprise::value_objects::calendar::today;
use crate::enterprise::value_objects::reversal_reason::ReversalReason;
use crate::enterprise::value_objects::title_kind::TitleKind;
use crate::enterprise::value_objects::title_origin::TitleOrigin;

fn audited() -> Changes {
    Changes::audited(ActionPerformed::new(
        &Caller::system(None),
        "finance.test",
        "test",
        Uuid::now_v7(),
    ))
}

/// One sale of a ticket whose receivable was priced at 1,000, 1,100 and 1,200 cents: the first two
/// titles are reversed, the third is active.
struct Repriced {
    kit: Kit,
    repositories: Repositories,
    sale_id: Uuid,
    movement_id: Uuid,
    ticket_id: Uuid,
    titles: Vec<Title>,
}

impl Repriced {
    async fn new(pool: &PgPool) -> Self {
        migrate(pool).await;
        let kit = Kit::new();
        let repositories = pg_repositories(pool);
        kit.income();
        let mut seed = audited();
        seed.categories = kit
            .store
            .state()
            .categories
            .clone()
            .into_iter()
            .map(Stored::New)
            .collect();
        assert!(repositories.unit_of_work.commit(seed).await.unwrap());

        let (sale_id, movement_id, ticket_id) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
        sqlx::query(
            "INSERT INTO finance.sales
               (id, company_id, movement_id, movement_kind, ticket_id, buyer_id, product_id,
                quantity, sold_on, occurred_at, harvest_id, status, created_at)
             VALUES ($1, $2, $3, 'exit', $4, $5, $6, $7, '2026-03-20', now(), $8, 'priced',
                     now())",
        )
        .bind(sale_id)
        .bind(kit.company_id)
        .bind(movement_id)
        .bind(ticket_id)
        .bind(kit.buyer)
        .bind(kit.soybean.id)
        .bind(sacks(10))
        .bind(kit.harvest.id)
        .execute(pool)
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO finance.sale_items (sale_id, line, quantity, price_per_sack, value)
             VALUES ($1, 1, $2, 120, 1200)",
        )
        .bind(sale_id)
        .bind(sacks(10))
        .execute(pool)
        .await
        .unwrap();

        let mut titles: Vec<Title> = Vec::new();
        for amount in [1_000, 1_100, 1_200] {
            let mut next = Title::new(TitleDraft {
                company_id: kit.company_id,
                kind: TitleKind::Receivable,
                partner_id: Some(kit.buyer),
                description: "Venda de soja",
                category_id: kit.income().id(),
                origin: TitleOrigin::Sale(sale_id),
                installments: vec![InstallmentDraft {
                    due_on: today() + Duration::days(10),
                    amount,
                }],
            })
            .unwrap();
            let mut changes = audited();
            if let Some(last) = titles.last() {
                let mut last = repositories
                    .titles
                    .find(kit.company_id, last.id())
                    .await
                    .unwrap()
                    .unwrap();
                next.number_after(last.origin_seq()).unwrap();
                let planned = last
                    .reverse(ReversalDraft {
                        settled_on: today(),
                        reason: ReversalReason::RemainderRepriced,
                        month_closed: false,
                        created_by: None,
                        sale_id: Some(sale_id),
                        amount: None,
                        due_on: None,
                    })
                    .unwrap();
                changes.titles.push(Stored::Changed(last));
                changes.offsets.push(Stored::New(planned.offset));
                changes
                    .settlements
                    .extend(planned.settlements.into_iter().map(Stored::New));
            }
            changes.titles.push(Stored::New(next.clone()));
            assert!(repositories.unit_of_work.commit(changes).await.unwrap());
            titles.push(next);
        }
        Self {
            kit,
            repositories,
            sale_id,
            movement_id,
            ticket_id,
            titles,
        }
    }

    fn company(&self) -> Uuid {
        self.kit.company_id
    }

    fn ids(&self) -> Vec<Uuid> {
        self.titles.iter().map(Title::id).collect()
    }

    fn active(&self) -> Uuid {
        self.titles[2].id()
    }

    async fn note(&self, pool: &PgPool, sale_id: Option<Uuid>, title_id: Option<Uuid>) -> Uuid {
        let invoice = Uuid::now_v7();
        sqlx::query(
            "INSERT INTO finance.fiscal_notes
               (invoice_id, company_id, direction, status, operation, operation_id, title_id,
                source_version, updated_at)
             VALUES ($1, $2, 'issued', 'active', $3, $4, $5, 1, now())",
        )
        .bind(invoice)
        .bind(self.company())
        .bind(sale_id.map(|_| "sale"))
        .bind(sale_id)
        .bind(title_id)
        .execute(pool)
        .await
        .unwrap();
        invoice
    }

    async fn notes_of(&self, title_id: Uuid) -> Vec<Uuid> {
        self.repositories
            .documents
            .title_fiscal_notes(self.company(), title_id)
            .await
            .unwrap()
            .into_iter()
            .map(|(invoice_id, _)| invoice_id)
            .collect()
    }
}

#[sqlx::test(migrations = false)]
async fn by_origins_answers_the_active_title_and_the_history_answers_all_in_order(pool: PgPool) {
    let sale = Repriced::new(&pool).await;
    let origins = [TitleOrigin::Sale(sale.sale_id)];
    let ids = |titles: Vec<Title>| titles.iter().map(Title::id).collect::<Vec<_>>();

    let active = sale
        .repositories
        .titles
        .by_origins(sale.company(), &origins)
        .await
        .unwrap();
    let history = sale
        .repositories
        .titles
        .by_origins_with_history(sale.company(), &origins)
        .await
        .unwrap();
    let elsewhere = sale
        .repositories
        .titles
        .by_origins_with_history(Uuid::now_v7(), &origins)
        .await
        .unwrap();

    assert_eq!(ids(active), [sale.active()]);
    assert_eq!(
        history.iter().map(Title::origin_seq).collect::<Vec<_>>(),
        [1, 2, 3]
    );
    assert_eq!(ids(history), sale.ids());
    assert!(elsewhere.is_empty());
}

#[sqlx::test(migrations = false)]
async fn a_sales_installments_movement_and_ticket_lead_only_to_its_active_title(pool: PgPool) {
    let sale = Repriced::new(&pool).await;

    let summaries = find_sales(&pool, sale.company(), &[sale.sale_id])
        .await
        .unwrap();
    let by_movement = find_sale_titles_by_movement(&pool, sale.company(), &[sale.movement_id])
        .await
        .unwrap();
    let links = ticket_commercial_links(&pool, sale.company(), sale.ticket_id)
        .await
        .unwrap();

    assert_eq!(
        summaries[0]
            .installments
            .iter()
            .map(|installment| installment.amount)
            .collect::<Vec<_>>(),
        [1_200]
    );
    assert_eq!(
        by_movement,
        HashMap::from([(sale.movement_id, sale.active())])
    );
    assert_eq!(
        links
            .iter()
            .filter_map(|link| link.title.as_ref())
            .map(|title| (title.id, title.amount_cents, title.settled_cents))
            .collect::<Vec<_>>(),
        [(sale.active(), 1_200, 0)]
    );
    assert_eq!(links.len(), 1);
}

#[sqlx::test(migrations = false)]
async fn a_note_of_the_sale_covers_only_its_active_title_and_a_note_of_a_title_keeps_it(
    pool: PgPool,
) {
    let sale = Repriced::new(&pool).await;
    let of_the_sale = sale.note(&pool, Some(sale.sale_id), None).await;
    let of_the_first = sale.note(&pool, None, Some(sale.titles[0].id())).await;

    assert_eq!(sale.notes_of(sale.titles[0].id()).await, [of_the_first]);
    assert!(sale.notes_of(sale.titles[1].id()).await.is_empty());
    assert_eq!(sale.notes_of(sale.active()).await, [of_the_sale]);
}

#[sqlx::test(migrations = false)]
async fn the_titles_list_keeps_the_reversed_ones_and_owes_only_the_active_one(pool: PgPool) {
    let sale = Repriced::new(&pool).await;

    let page = sale
        .repositories
        .titles
        .list(
            sale.company(),
            &TitleFilter::default(),
            today(),
            &PageRequest::new(None, None).unwrap(),
        )
        .await
        .unwrap();

    let mut listed: Vec<Uuid> = page.items.iter().map(Title::id).collect();
    listed.sort();
    let mut every = sale.ids();
    every.sort();
    assert_eq!(listed, every);
    assert_eq!(page.open_amount, 1_200);
    for (status, mut expected) in [
        (TitleStatusFilter::Settled, Vec::new()),
        (TitleStatusFilter::Reversed, sale.ids()[..2].to_vec()),
    ] {
        let filter = TitleFilter {
            status: Some(status),
            ..TitleFilter::default()
        };
        let mut found: Vec<Uuid> = sale
            .repositories
            .titles
            .list(
                sale.company(),
                &filter,
                today(),
                &PageRequest::new(None, None).unwrap(),
            )
            .await
            .unwrap()
            .items
            .iter()
            .map(Title::id)
            .collect();
        found.sort();
        expected.sort();
        assert_eq!(found, expected, "{status:?}");
    }
    let missing: Vec<Uuid> = sqlx::query_scalar(
        "SELECT title_id FROM finance.titles_missing_invoice WHERE company_id = $1",
    )
    .bind(sale.company())
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(missing, [sale.active()]);
}

#[sqlx::test(migrations = false)]
async fn a_reversal_is_neither_owed_nor_received(pool: PgPool) {
    let sale = Repriced::new(&pool).await;
    let mut conn = pool.acquire().await.unwrap();

    let totals = find_title_totals(&mut conn, sale.company(), None, today())
        .await
        .unwrap();
    let capacity =
        find_receiving_capacity_totals(&mut conn, sale.company(), Some(0), &[], Utc::now())
            .await
            .unwrap();
    let report = sale
        .repositories
        .categories
        .report(sale.company(), today(), today())
        .await
        .unwrap();

    assert_eq!(totals.receivable.open_amount, 1_200);
    assert_eq!(capacity.total, Some(1_200));
    let sales = report
        .iter()
        .find(|line| line.category_id == sale.kit.income().id())
        .unwrap();
    assert_eq!(
        (sales.done, sales.not_charged, sales.reversed),
        (0, 0, 2_100)
    );
}

#[sqlx::test(migrations = false)]
async fn a_reversed_title_is_no_longer_expected(pool: PgPool) {
    let sale = Repriced::new(&pool).await;
    let category_id = sale.kit.income().id();
    let until = today() + Duration::days(10);

    let report = sale
        .repositories
        .categories
        .report(sale.company(), today(), until)
        .await
        .unwrap();
    let expected = find_category_expenses(&pool, sale.company(), &[category_id], today(), until)
        .await
        .unwrap();

    let sales = report
        .iter()
        .find(|line| line.category_id == category_id)
        .unwrap();
    assert_eq!(sales.due, 1_200);
    assert_eq!(expected.len(), 1);
    assert_eq!(expected[0].amount, 1_200);
}
