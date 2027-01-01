use std::collections::HashMap;

use chrono::{DateTime, Days, NaiveDate, Utc};
use shared_kernel::Actor;
use shared_kernel::value_objects::CompanyKind;
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use super::dashboard_queries::{
    AccountName, AccountProblem, CategoryName, ContractOpenQuantities, DashboardTitleTotals,
    HarvestTradeTotals, ReceivingCapacityTotals, ThirdPartyBalance, TitleAmounts, TradedTotals,
    count_unsigned_contracts, find_account_balance_total, find_account_names, find_category_names,
    find_contract_open_quantities, find_harvest_trade_totals, find_receiving_capacity_totals,
    find_title_totals,
};
use super::queries::{find_board_prices_in_effect, find_shareholder_ids};
use super::repositories;
use super::testing::migrate;
use crate::application::ports::stock_directory::GrainBalance;
use crate::application::queries::board_price::BoardPriceInEffect;
use crate::application::usecases::Repositories;
use crate::application::usecases::account::list::{ListAccountsRequest, ListAccountsUseCase};
use crate::application::usecases::board_price::list::{
    ListBoardPricesRequest, ListBoardPricesUseCase,
};
use crate::application::usecases::contract::list::{
    ContractFilterInput, ListContractsRequest, ListContractsUseCase,
};
use crate::application::usecases::contracts_totals::{
    ContractsTotalsRequest, ContractsTotalsUseCase, Side,
};
use crate::application::usecases::fixtures::{Kit, owner};
use crate::application::usecases::harvest_position::{
    HarvestPositionRequest, HarvestPositionUseCase,
};
use crate::application::usecases::receiving_capacity::{
    ReceivingCapacityRequest, ReceivingCapacityUseCase,
};
use crate::application::usecases::title::list::{ListTitlesRequest, ListTitlesUseCase};
use crate::enterprise::value_objects::calendar;
use crate::enterprise::value_objects::category_kind::CategoryKind;
use crate::enterprise::value_objects::money::{GRAMS_PER_SACK, round_div};

const ROWS: i64 = 240;

const HELPERS: &str = "
    CREATE FUNCTION public.pick(seed text, n bigint, modulo bigint) RETURNS bigint
      LANGUAGE sql IMMUTABLE PARALLEL SAFE
      AS $$ SELECT (hashtext(seed || n)::bigint & 2147483647) % modulo $$;
    CREATE FUNCTION public.uid(company uuid, name text, n bigint) RETURNS uuid
      LANGUAGE sql IMMUTABLE PARALLEL SAFE
      AS $$ SELECT md5(company::text || name || n)::uuid $$;
    CREATE FUNCTION public.item_value(quantity bigint, price bigint) RETURNS bigint
      LANGUAGE sql IMMUTABLE PARALLEL SAFE
      AS $$ SELECT div(quantity::numeric * price + 30000, 60000)::bigint $$;";

const SEED: &str = "
    INSERT INTO finance.categories (id, company_id, name, kind, created_at)
    VALUES (uid(:company, 'category', 1), :company, 'Geral', 'expense', now());

    INSERT INTO finance.accounts
      (id, company_id, name, kind, opening_balance, opening_on, created_at, deleted_at)
    SELECT uid(:company, 'account', n), :company, 'Conta ' || n, 'cash',
           pick('opening', n, 900001) - 300000, :today - 900, now(),
           CASE WHEN n = 6 THEN now() END
    FROM generate_series(1, 6) n;

    INSERT INTO finance.transactions
      (id, company_id, account_id, direction, amount, occurred_on, description, origin,
       category_id, created_at, deleted_at)
    SELECT uid(:company, 'transaction', n), :company,
           uid(:company, 'account', 1 + pick('account', n, 6)),
           CASE WHEN pick('direction', n, 2) = 0 THEN 'in' ELSE 'out' END,
           1 + pick('amount', n, 500000), :today - pick('day', n, 900)::int, 'Lançamento', 'manual',
           uid(:company, 'category', 1), now(),
           CASE WHEN pick('gone', n, 9) = 0 THEN now() END
    FROM generate_series(1, :rows * 2) n;

    INSERT INTO finance.titles
      (id, company_id, kind, partner_id, description, category_id, origin, origin_id, created_at,
       deleted_at)
    SELECT uid(:company, 'title', n), :company,
           CASE WHEN k < 5 THEN 'receivable' ELSE 'payable' END,
           uid(:company, 'partner', pick('partner', n, 50)), 'Conta ' || n,
           uid(:company, 'category', 1),
           (ARRAY['sale', 'fixation', 'manual', 'sale_allocation', 'brokerage',
                  'purchase', 'manual', 'freight', 'purchase', 'input_purchase'])[k + 1],
           CASE WHEN k NOT IN (2, 6) THEN uid(:company, 'origin', n) END, now(),
           CASE WHEN pick('gone', n, 9) = 0 THEN now() END
    FROM (SELECT n, pick('kind', n, 10) AS k FROM generate_series(1, :rows) n) t;

    INSERT INTO finance.installments (title_id, company_id, number, due_on, amount, settled)
    SELECT uid(:company, 'title', n), :company, i,
           :today - :past::int + pick('due', n, :past + 60)::int + (i - 1) * 30, a.amount,
           CASE WHEN n <= :rows * 9 / 10 - 90 THEN a.amount
                ELSE CASE pick('settled', n * 10 + i, 3)
                       WHEN 0 THEN 0 WHEN 1 THEN a.amount / 3 ELSE a.amount END END
    FROM generate_series(1, :rows) n
    CROSS JOIN LATERAL generate_series(1, 1 + pick('parts', n, 3)::int) i
    CROSS JOIN LATERAL (SELECT 3 + pick('installment', n * 10 + i, 900000) AS amount) a;

    INSERT INTO finance.contracts
      (id, company_id, kind, partner_id, product_id, harvest_id, quantity, pricing, price_per_sack,
       premium, payment_modality, delivery_from, delivery_until, closed_at, created_at, deleted_at,
       number)
    SELECT uid(:company, 'contract', n), :company, kind,
           uid(:company, 'partner', pick('partner', n, 50)),
           (:products)[1 + n % 2], (:harvests)[1 + pick('harvest', n, 2)],
           CASE WHEN pick('tie', n, 4) = 0 THEN 30000 ELSE 1 + pick('quantity', n, 90000000) END,
           CASE WHEN fixed THEN 'fixed' ELSE 'to_be_fixed' END,
           CASE WHEN fixed THEN 1 + 2 * pick('price', n, 7000) END,
           CASE WHEN kind = 'purchase' AND NOT fixed THEN 0 END,
           'on_delivery', :today - 200, :today + 100,
           CASE WHEN pick('closed', n, 5) = 0 THEN now() END, now() - make_interval(secs => n),
           CASE WHEN pick('gone', n, 9) = 0 THEN now() END, 'C-' || n
    FROM (SELECT n, CASE WHEN n % 4 < 2 THEN 'sale' ELSE 'purchase' END AS kind,
                 pick('fixed', n, 2) = 0 AS fixed
          FROM generate_series(1, :rows / 4) n) c;

    INSERT INTO finance.contract_attachments
      (id, company_id, contract_id, kind, content_type, size_bytes, sha256, uploaded_by,
       uploaded_at, removed_by, removed_at)
    SELECT uid(:company, 'attachment', n * 10 + i), :company, uid(:company, 'contract', n),
           'document', 'application/pdf', 100, encode(sha256((n || '-' || i)::bytea), 'hex'),
           uid(:company, 'user', 1), now(),
           CASE WHEN gone THEN uid(:company, 'user', 1) END, CASE WHEN gone THEN now() END
    FROM generate_series(1, :rows / 4) n
    CROSS JOIN LATERAL generate_series(1, pick('attachments', n, 3)::int) i
    CROSS JOIN LATERAL (SELECT pick('attachment gone', n * 10 + i, 2) = 0 AS gone) g;

    INSERT INTO finance.fixations
      (id, company_id, contract_id, quantity, price_per_sack, fixed_on, created_at)
    SELECT uid(:company, 'fixation', row_number() OVER (ORDER BY c.id, i)), :company, c.id,
           CASE WHEN i = 1 THEN 30000 ELSE 1 + c.quantity / 3 END,
           1 + 2 * (hashtext(c.id::text || i)::bigint & 4095), :today - 30, now()
    FROM finance.contracts c CROSS JOIN generate_series(1, 2) i
    WHERE c.company_id = :company AND c.pricing = 'to_be_fixed';

    INSERT INTO finance.purchases
      (id, company_id, producer_id, product_id, quantity, purchased_on, harvest_id, contract_id,
       status, created_at)
    SELECT uid(:company, 'purchase', n), :company,
           uid(:company, 'partner', pick('partner', n, 50)), (:products)[1 + n % 2], p.quantity,
           :today - pick('day', n, 900)::int,
           CASE WHEN pick('harvest', n, 9) > 0 THEN (:harvests)[1 + pick('harvest', n, 2)] END,
           c.id,
           (ARRAY['pending', 'priced', 'priced', 'priced', 'canceled', 'reverted'])
             [1 + pick('status', n, 6)],
           now()
    FROM (SELECT n, 1 + pick('purchase', n, 9000000) AS quantity
          FROM generate_series(1, :rows) n) p
    LEFT JOIN finance.contracts c
      ON c.id = uid(:company, 'contract', 1 + pick('contract', n, :rows / 4))
     AND c.kind = 'purchase' AND c.product_id = (:products)[1 + n % 2];

    INSERT INTO finance.purchase_items (purchase_id, line, quantity, price_per_sack, value)
    SELECT p.id, 1, p.quantity, x.price, item_value(p.quantity, x.price)
    FROM finance.purchases p
    CROSS JOIN LATERAL (SELECT CASE WHEN p.status <> 'pending'
      THEN 5001 + 2 * (hashtext(p.id::text)::bigint & 2047) END AS price) x
    WHERE p.company_id = :company;

    INSERT INTO finance.sales
      (id, company_id, movement_id, movement_kind, buyer_id, product_id, quantity, sold_on,
       occurred_at, harvest_id, status, created_at)
    SELECT uid(:company, 'sale', n), :company, uid(:company, 'movement', n), 'exit',
           uid(:company, 'partner', pick('buyer', n, 50)), (:products)[1 + n % 2],
           20 + pick('sale', n, 9000000), :today - pick('sold', n, 900)::int, now(),
           CASE WHEN pick('sold in', n, 9) > 0 THEN (:harvests)[1 + pick('sold in', n, 2)] END,
           (ARRAY['pending', 'priced', 'priced', 'priced', 'canceled', 'reverted'])
             [1 + pick('sale status', n, 6)],
           now()
    FROM generate_series(1, :rows) n;

    INSERT INTO finance.sale_allocations
      (id, company_id, sale_id, contract_id, quantity, created_at, position, ended_at, end_reason)
    SELECT uid(:company, 'allocation', n), :company, s.id, c.id, 1 + s.quantity / 2, now(), 1,
           CASE WHEN ended THEN now() END, CASE WHEN ended THEN 'replaced' END
    FROM (SELECT n, pick('ended', n, 4) = 0 AS ended FROM generate_series(1, :rows) n) a
    JOIN finance.sales s ON s.id = uid(:company, 'sale', n)
    JOIN finance.contracts c
      ON c.id = uid(:company, 'contract', 1 + pick('allocated', n, :rows / 4))
     AND c.kind = 'sale' AND c.product_id = s.product_id;

    INSERT INTO finance.sale_items (sale_id, line, quantity, price_per_sack, fixation_id, value)
    SELECT s.id, i.line, i.quantity, x.price, CASE WHEN x.price IS NOT NULL THEN f.id END,
           item_value(i.quantity, x.price)
    FROM generate_series(1, :rows) n
    JOIN finance.sales s ON s.id = uid(:company, 'sale', n)
    CROSS JOIN LATERAL (VALUES (1, s.quantity / 3), (2, s.quantity - s.quantity / 3))
      AS i (line, quantity)
    CROSS JOIN LATERAL (SELECT CASE WHEN s.status <> 'pending' OR i.line = 1
      THEN 5001 + 2 * pick('sale price', n * 10 + i.line, 2048) END AS price) x
    LEFT JOIN finance.fixations f
      ON f.id = uid(:company, 'fixation', 1 + pick('fixation', n * 10 + i.line, :rows / 4));

    INSERT INTO finance.board_prices
      (id, company_id, product_id, effective_at, price_per_sack, created_at)
    SELECT uid(:company, 'board price', d * 10 + p), :company, (:products)[p],
           now() + make_interval(days => 3 - d::int, mins => 5), 9001 + 2 * pick('lousa', d * 10 + p, 3000), now()
    FROM generate_series(1, :rows / 8) d CROSS JOIN generate_series(1, 2) p;

    INSERT INTO finance.settings (company_id, withdrawal_markup_per_sack) VALUES (:company, 0);
    INSERT INTO finance.settings_shareholders (company_id, partner_id)
    SELECT :company, uid(:company, 'partner', n) FROM generate_series(1, 2) n;

    INSERT INTO finance.service_contracts
      (id, company_id, number, partner_id, product_id, harvest_id, billing_basis,
       payment_modality, delivery_from, delivery_until, closed_at, created_at, deleted_at)
    SELECT uid(:company, 'service', n), :company, 'S-' || n, uid(:company, 'partner', n + 2),
           (:products)[1], (:harvests)[1], 'net_before_discounts', 'on_delivery', :today - 10,
           :today + 10, CASE WHEN n = 2 THEN now() END, now(), CASE WHEN n = 3 THEN now() END
    FROM generate_series(1, 4) n;";

pub(super) async fn seed(pool: &PgPool, company_id: Uuid, kit: &Kit, rows: i64) {
    let sql = SEED
        .replace(":company", &format!("'{company_id}'::uuid"))
        .replace(":today", &format!("DATE '{}'", calendar::today()))
        .replace(":rows", &rows.to_string())
        .replace(":past", "120")
        .replace(
            ":products",
            &format!("ARRAY['{}', '{}']::uuid[]", kit.soybean.id, kit.corn.id),
        )
        .replace(
            ":harvests",
            &format!(
                "ARRAY['{}', '{}']::uuid[]",
                kit.harvest.id, kit.old_harvest.id
            ),
        );
    sqlx::raw_sql(sqlx::AssertSqlSafe(sql))
        .execute(pool)
        .await
        .unwrap();
}

pub(super) async fn prepare(pool: &PgPool) -> Kit {
    migrate(pool).await;
    sqlx::raw_sql(HELPERS).execute(pool).await.unwrap();
    let kit = Kit::new();
    seed(pool, kit.company_id, &kit, ROWS).await;
    for balance in balances(pool, &kit).await {
        kit.stock.set(
            kit.company_id,
            balance.product_id,
            balance.owner_id,
            balance.harvest_id,
            balance.quantity,
        );
    }
    kit
}

async fn balances(pool: &PgPool, kit: &Kit) -> Vec<GrainBalance> {
    let mut found = Vec::new();
    for (index, quantity) in [30_000, 7_000_001, 4_500_000, 900_000, 1_234_567, -800_000]
        .into_iter()
        .enumerate()
    {
        let owner: Uuid = sqlx::query_scalar("SELECT public.uid($1, 'partner', $2)")
            .bind(kit.company_id)
            .bind(index as i64 + 1)
            .fetch_one(pool)
            .await
            .unwrap();
        for (product, harvest) in [
            (&kit.soybean, Some(kit.harvest.id)),
            (&kit.soybean, None),
            (&kit.corn, Some(kit.old_harvest.id)),
        ] {
            found.push(GrainBalance {
                product_id: product.id,
                owner_id: Some(owner),
                harvest_id: harvest,
                quantity,
            });
        }
    }
    found.push(GrainBalance {
        product_id: kit.soybean.id,
        owner_id: None,
        harvest_id: Some(kit.harvest.id),
        quantity: 11_000_000,
    });
    found
}

fn third_party(balances: &[GrainBalance]) -> Vec<ThirdPartyBalance> {
    balances
        .iter()
        .filter(|balance| balance.quantity > 0)
        .filter_map(|balance| {
            Some(ThirdPartyBalance {
                product_id: balance.product_id,
                owner_id: balance.owner_id?,
                quantity: balance.quantity,
            })
        })
        .collect()
}

fn average(traded: &TradedTotals) -> Option<i64> {
    (traded.priced_quantity > 0).then(|| {
        round_div(traded.priced_value * GRAMS_PER_SACK, traded.priced_quantity)
            .try_into()
            .unwrap()
    })
}

#[derive(Debug, PartialEq)]
struct Figures {
    balance: Result<i64, AccountProblem>,
    titles: Vec<DashboardTitleTotals>,
    contracts: HashMap<Uuid, HashMap<Uuid, ContractOpenQuantities>>,
    unsigned: i64,
    position: HashMap<Uuid, HashMap<Uuid, HarvestTradeTotals>>,
    capacity: ReceivingCapacityTotals,
    board: HashMap<Uuid, BoardPriceInEffect>,
}

async fn figures(
    pool: &PgPool,
    company_id: Uuid,
    kit: &Kit,
    grain: &[ThirdPartyBalance],
    at: DateTime<Utc>,
) -> Figures {
    let mut conn = pool.acquire().await.unwrap();
    let today = calendar::today();
    let mut titles = Vec::new();
    for due_until in [None, Some(today), today.checked_add_days(Days::new(30))] {
        titles.push(
            find_title_totals(&mut conn, company_id, due_until, today)
                .await
                .unwrap(),
        );
    }
    Figures {
        balance: find_account_balance_total(&mut conn, company_id, None)
            .await
            .unwrap(),
        titles,
        contracts: find_contract_open_quantities(&mut conn, company_id, &[kit.harvest.id])
            .await
            .unwrap(),
        unsigned: count_unsigned_contracts(&mut conn, company_id)
            .await
            .unwrap(),
        position: find_harvest_trade_totals(&mut conn, company_id, &[kit.harvest.id])
            .await
            .unwrap(),
        capacity: find_receiving_capacity_totals(&mut conn, company_id, None, grain, at)
            .await
            .unwrap(),
        board: find_board_prices_in_effect(
            &mut *conn,
            company_id,
            &[kit.soybean.id, kit.corn.id],
            at,
        )
        .await
        .unwrap(),
    }
}

fn accounts_page(page: u32) -> ListAccountsRequest {
    ListAccountsRequest {
        kind: None,
        page: Some(page),
        per_page: Some(100),
    }
}

#[sqlx::test(migrations = false)]
async fn the_account_balance_equals_the_accounts_list(pool: PgPool) {
    let kit = prepare(&pool).await;
    let listed = ListAccountsUseCase::new(repositories(&pool))
        .handle(&kit.owner(), accounts_page(1))
        .await
        .unwrap()
        .data;
    let mut conn = pool.acquire().await.unwrap();

    assert_eq!(listed.len(), 5);
    let total = find_account_balance_total(&mut conn, kit.company_id, None)
        .await
        .unwrap();
    assert_eq!(total, Ok(listed.iter().map(|view| view.balance).sum()));
    for view in &listed {
        let balance =
            find_account_balance_total(&mut conn, kit.company_id, Some(view.account.id()))
                .await
                .unwrap();
        assert_eq!(balance, Ok(view.balance));
    }
}

#[sqlx::test(migrations = false)]
async fn the_account_names_equal_the_accounts_list(pool: PgPool) {
    let kit = prepare(&pool).await;
    let other = Uuid::now_v7();
    seed(&pool, other, &kit, ROWS / 2).await;
    sqlx::query(
        "UPDATE finance.accounts SET name = 'Agência' WHERE company_id = $1 AND name = 'Conta 4'",
    )
    .bind(kit.company_id)
    .execute(&pool)
    .await
    .unwrap();

    for company_id in [kit.company_id, other] {
        let listed: Vec<AccountName> = ListAccountsUseCase::new(repositories(&pool))
            .handle(&owner(company_id), accounts_page(1))
            .await
            .unwrap()
            .data
            .into_iter()
            .map(|view| AccountName {
                id: view.account.id(),
                name: view.account.name().to_string(),
            })
            .collect();
        let found = find_account_names(&pool, company_id).await.unwrap();
        assert_eq!(found, listed);
        assert_eq!(found.len(), 5);
        assert!(found.iter().all(|account| account.name != "Conta 6"));
    }
    let names = find_account_names(&pool, kit.company_id).await.unwrap();
    assert_eq!(names[0].name, "Agência");
    let unknown = find_account_names(&pool, Uuid::now_v7()).await.unwrap();
    assert_eq!(unknown, []);
}

#[sqlx::test(migrations = false)]
async fn the_category_names_are_the_companys_own_and_in_use(pool: PgPool) {
    crate::migrate(&pool).await.unwrap();
    let (company_id, other) = (Uuid::now_v7(), Uuid::now_v7());
    let ids = [(); 6].map(|()| Uuid::now_v7());
    for (id, company, name, kind, payroll, system_key, removed) in [
        (ids[0], company_id, "Venda", "income", false, None, false),
        (ids[1], company_id, "Frete", "expense", false, None, false),
        (ids[2], company_id, "Salários", "expense", true, None, false),
        (ids[3], company_id, "Antiga", "expense", false, None, true),
        (
            ids[4],
            company_id,
            "Entre empresas",
            "expense",
            false,
            Some("intercompany_payable"),
            false,
        ),
        (ids[5], other, "Vizinha", "expense", false, None, false),
    ] {
        sqlx::query(
            "INSERT INTO finance.categories
               (id, company_id, name, kind, is_payroll, system_key, created_at, deleted_at)
             VALUES ($1, $2, $3, $4, $5, $6, now(), CASE WHEN $7 THEN now() END)",
        )
        .bind(id)
        .bind(company)
        .bind(name)
        .bind(kind)
        .bind(payroll)
        .bind(system_key)
        .bind(removed)
        .execute(&pool)
        .await
        .unwrap();
    }

    let found = find_category_names(&pool, company_id).await.unwrap();

    let expected = [
        (ids[1], "Frete", CategoryKind::Expense, false),
        (ids[2], "Salários", CategoryKind::Expense, true),
        (ids[0], "Venda", CategoryKind::Income, false),
    ]
    .map(|(id, name, kind, is_payroll)| CategoryName {
        id,
        name: name.to_string(),
        kind,
        is_payroll,
    });
    assert_eq!(found, expected);
}

#[sqlx::test(migrations = false)]
async fn an_account_removed_or_of_another_company_has_no_balance(pool: PgPool) {
    let kit = prepare(&pool).await;
    let removed: Uuid = sqlx::query_scalar(
        "SELECT id FROM finance.accounts WHERE company_id = $1 AND deleted_at IS NOT NULL",
    )
    .bind(kit.company_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    let kept: Uuid = sqlx::query_scalar(
        "SELECT id FROM finance.accounts WHERE company_id = $1 AND deleted_at IS NULL LIMIT 1",
    )
    .bind(kit.company_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    let mut conn = pool.acquire().await.unwrap();

    for (company_id, account_id) in [(kit.company_id, removed), (Uuid::now_v7(), kept)] {
        let balance = find_account_balance_total(&mut conn, company_id, Some(account_id))
            .await
            .unwrap();
        assert_eq!(balance, Err(AccountProblem::NotFound));
    }
}

async fn listed_titles(
    pool: &PgPool,
    kit: &Kit,
    kind: &str,
    due_until: Option<NaiveDate>,
) -> TitleAmounts {
    let totals = ListTitlesUseCase::new(repositories(pool), kit.ports.clone())
        .handle(
            &kit.owner(),
            ListTitlesRequest {
                kind: Some(kind.to_string()),
                to: due_until,
                ..ListTitlesRequest::default()
            },
        )
        .await
        .unwrap()
        .totals;
    TitleAmounts {
        open_amount: totals.open_amount,
        overdue_amount: totals.overdue_amount,
    }
}

#[sqlx::test(migrations = false)]
async fn the_title_totals_equal_the_titles_list(pool: PgPool) {
    let kit = prepare(&pool).await;
    let today = calendar::today();
    let mut conn = pool.acquire().await.unwrap();
    let mut seen = Vec::new();

    for due_until in [
        None,
        today.checked_sub_days(Days::new(60)),
        Some(today),
        today.checked_add_days(Days::new(30)),
    ] {
        let totals = find_title_totals(&mut conn, kit.company_id, due_until, today)
            .await
            .unwrap();
        assert_eq!(
            totals,
            DashboardTitleTotals {
                receivable: listed_titles(&pool, &kit, "receivable", due_until).await,
                payable: listed_titles(&pool, &kit, "payable", due_until).await,
            }
        );
        assert!(totals.receivable.open_amount > 0 && totals.payable.overdue_amount > 0);
        seen.push(totals.receivable.open_amount);
    }
    seen.dedup();
    assert_eq!(seen.len(), 4);

    let settled_first = "SELECT count(*) FROM finance.titles t
         JOIN finance.installments a ON a.title_id = t.id AND a.settled = a.amount
         WHERE t.company_id = $1 AND t.deleted_at IS NULL AND a.due_on <= $2
           AND EXISTS (SELECT 1 FROM finance.installments b WHERE b.title_id = t.id
                         AND b.settled < b.amount)
           AND NOT EXISTS (SELECT 1 FROM finance.installments b WHERE b.title_id = t.id
                             AND b.settled < b.amount AND b.due_on <= $2)";
    let count: i64 = sqlx::query_scalar(settled_first)
        .bind(kit.company_id)
        .bind(today)
        .fetch_one(&mut *conn)
        .await
        .unwrap();
    assert!(count > 0);
}

#[sqlx::test(migrations = false)]
async fn the_contract_quantities_equal_the_contracts_totals(pool: PgPool) {
    let kit = prepare(&pool).await;
    let mut conn = pool.acquire().await.unwrap();

    let harvest_ids = [kit.harvest.id, kit.old_harvest.id];
    let by_harvest = find_contract_open_quantities(&mut conn, kit.company_id, &harvest_ids)
        .await
        .unwrap();
    assert_eq!(by_harvest.len(), 2);

    for harvest_id in harvest_ids {
        let alone = find_contract_open_quantities(&mut conn, kit.company_id, &[harvest_id])
            .await
            .unwrap();
        let quantities = &by_harvest[&harvest_id];
        assert_eq!(alone, HashMap::from([(harvest_id, quantities.clone())]));
        let listed = ContractsTotalsUseCase::new(repositories(&pool), kit.ports.clone())
            .handle(
                &kit.owner(),
                ContractsTotalsRequest {
                    company_kind: CompanyKind::GrainMerchant,
                    filter: ContractFilterInput {
                        kind: None,
                        partner_id: None,
                        product_id: None,
                        harvest_id: Some(harvest_id),
                        payment_modality: None,
                        status: Some("open".to_string()),
                        number: None,
                        broker_id: None,
                        signed: None,
                        complete: None,
                    },
                },
            )
            .await
            .unwrap();
        let moved = |side: Option<Side>| side.map_or(0, |side| side.to_move.quantity);
        let left = |side: Option<Side>| side.map(|side| side.by_value).unwrap_or_default();
        let expected: HashMap<Uuid, ContractOpenQuantities> = listed.groups[0]
            .products
            .iter()
            .map(|product| {
                (
                    product.product_id,
                    ContractOpenQuantities {
                        to_deliver: moved(product.open.sale),
                        to_receive: moved(product.open.purchase),
                        to_deliver_by_value: left(product.open.sale),
                        to_receive_by_value: left(product.open.purchase),
                    },
                )
            })
            .collect();

        assert_eq!(quantities, &expected);
        assert_eq!(quantities.len(), 2);
        assert!(quantities.values().any(|open| open.to_deliver > 0));
        assert!(quantities.values().any(|open| open.to_receive > 0));
    }
}

#[sqlx::test(migrations = false)]
async fn the_unsigned_count_equals_the_contracts_list(pool: PgPool) {
    let kit = prepare(&pool).await;
    let listed = ListContractsUseCase::new(repositories(&pool), kit.ports.clone())
        .handle(
            &kit.owner(),
            ListContractsRequest {
                page: None,
                per_page: None,
                kind: None,
                partner_id: None,
                product_id: None,
                harvest_id: None,
                payment_modality: None,
                status: None,
                number: None,
                broker_id: None,
                signed: Some("false".to_string()),
                complete: None,
                advance_balance: None,
            },
        )
        .await
        .unwrap();
    let mut conn = pool.acquire().await.unwrap();

    let unsigned = count_unsigned_contracts(&mut conn, kit.company_id)
        .await
        .unwrap();

    assert_eq!(unsigned, listed.meta.total);
    assert!(unsigned > 0 && unsigned < ROWS / 4);
}

#[sqlx::test(migrations = false)]
async fn the_harvest_figures_equal_the_harvest_position(pool: PgPool) {
    let kit = prepare(&pool).await;
    let mut conn = pool.acquire().await.unwrap();

    let harvest_ids = [kit.harvest.id, kit.old_harvest.id];
    let by_harvest = find_harvest_trade_totals(&mut conn, kit.company_id, &harvest_ids)
        .await
        .unwrap();
    assert_eq!(by_harvest.len(), 2);

    for harvest_id in harvest_ids {
        let alone = find_harvest_trade_totals(&mut conn, kit.company_id, &[harvest_id])
            .await
            .unwrap();
        let figures = &by_harvest[&harvest_id];
        assert_eq!(alone, HashMap::from([(harvest_id, figures.clone())]));
        let report = HarvestPositionUseCase::new(repositories(&pool), kit.ports.clone())
            .handle(
                &kit.owner(),
                HarvestPositionRequest {
                    harvest_id: Some(harvest_id),
                },
            )
            .await
            .unwrap();

        assert_eq!(report.products.len(), 2);
        assert_eq!(figures.len(), 2);
        for product in &report.products {
            let found = &figures[&product.product_id];
            let position = &product.position;
            assert_eq!(
                found.bought.quantity,
                i128::from(position.bought.quantity())
            );
            assert_eq!(found.sold.quantity, i128::from(position.sold.quantity()));
            assert_eq!(average(&found.bought), position.bought.average_price());
            assert_eq!(average(&found.sold), position.sold.average_price());
            for (side, reported) in [(found.bought, position.bought), (found.sold, position.sold)] {
                assert_eq!(
                    side.priced_quantity,
                    i128::from(reported.quantity() - reported.unpriced())
                );
                assert!(side.priced_quantity > 0 && side.priced_quantity < side.quantity);
            }
        }
    }
}

async fn reported_capacity(
    repositories: Repositories,
    kit: &Kit,
    actor: &Actor,
) -> ReceivingCapacityTotals {
    let report = ReceivingCapacityUseCase::new(repositories, kit.ports.clone())
        .handle(actor, ReceivingCapacityRequest)
        .await
        .unwrap()
        .data;
    let mut missing_board_prices: Vec<Uuid> = report
        .missing_board_prices
        .into_iter()
        .map(|missing| missing.product_id)
        .collect();
    missing_board_prices.sort();
    ReceivingCapacityTotals {
        total: report.capacity,
        per_product: report
            .per_product
            .into_iter()
            .flatten()
            .map(|product| (product.product_id, product.quantity))
            .collect(),
        missing_board_prices,
    }
}

#[sqlx::test(migrations = false)]
async fn the_receiving_capacity_equals_the_report(pool: PgPool) {
    let kit = prepare(&pool).await;
    let grain = third_party(&balances(&pool, &kit).await);
    let mut conn = pool.acquire().await.unwrap();

    for (change, available) in [
        ("SELECT 1", true),
        (
            "UPDATE finance.accounts SET opening_balance = opening_balance + 900000000000",
            true,
        ),
        ("UPDATE finance.fixations SET quantity = quantity * 5", true),
        (
            "UPDATE finance.board_prices SET effective_at = effective_at + interval '10 years'
             WHERE product_id = (SELECT max(product_id::text)::uuid FROM finance.board_prices)",
            false,
        ),
        ("DELETE FROM finance.board_prices", false),
    ] {
        sqlx::raw_sql(change).execute(&pool).await.unwrap();
        let expected = reported_capacity(repositories(&pool), &kit, &kit.owner()).await;
        let balance = find_account_balance_total(&mut conn, kit.company_id, None)
            .await
            .unwrap()
            .unwrap();
        let mut found = ReceivingCapacityTotals::default();
        for known in [Some(balance), None] {
            found = find_receiving_capacity_totals(
                &mut conn,
                kit.company_id,
                known,
                &grain,
                Utc::now(),
            )
            .await
            .unwrap();
            assert_eq!(found, expected);
        }
        assert_eq!(found.total.is_some(), available);
        assert_eq!(found.missing_board_prices.is_empty(), available);
    }
}

#[sqlx::test(migrations = false)]
async fn the_board_prices_equal_the_list_in_effect(pool: PgPool) {
    let kit = prepare(&pool).await;
    let now = Utc::now();
    let listed = ListBoardPricesUseCase::new(repositories(&pool), kit.ports.clone())
        .handle(
            &kit.owner(),
            ListBoardPricesRequest {
                page: None,
                per_page: None,
                product_id: None,
                from: None,
                to: None,
                in_effect_at: Some(now),
                in_effect_on: None,
            },
        )
        .await
        .unwrap()
        .data;
    let mut conn = pool.acquire().await.unwrap();

    let found = find_board_prices_in_effect(
        &mut *conn,
        kit.company_id,
        &[kit.soybean.id, kit.corn.id],
        now,
    )
    .await
    .unwrap();

    assert_eq!(listed.len(), 2);
    assert_eq!(found.len(), 2);
    for entry in listed {
        let price = &found[&entry.product_id()];
        assert_eq!(price.board_price_id, entry.id());
        assert_eq!(price.price_per_sack, entry.price_per_sack());
    }
}

#[sqlx::test(migrations = false)]
async fn another_company_never_enters_the_figures(pool: PgPool) {
    let kit = prepare(&pool).await;
    let grain = third_party(&balances(&pool, &kit).await);
    let at = Utc::now();
    let before = figures(&pool, kit.company_id, &kit, &grain, at).await;

    let other = Uuid::now_v7();
    seed(&pool, other, &kit, ROWS / 2).await;

    assert_eq!(
        figures(&pool, kit.company_id, &kit, &grain, at).await,
        before
    );
    let others = figures(&pool, other, &kit, &grain, at).await;
    assert_ne!(others.balance, before.balance);
    assert_ne!(others.position, before.position);
    let empty = figures(&pool, Uuid::now_v7(), &kit, &[], at).await;
    assert_eq!(
        empty,
        Figures {
            balance: Ok(0),
            titles: vec![DashboardTitleTotals::default(); 3],
            contracts: HashMap::new(),
            unsigned: 0,
            position: HashMap::new(),
            capacity: ReceivingCapacityTotals {
                total: Some(0),
                ..ReceivingCapacityTotals::default()
            },
            board: HashMap::new(),
        }
    );
    assert_eq!(
        Ok(ListAccountsUseCase::new(repositories(&pool))
            .handle(&owner(other), accounts_page(1))
            .await
            .unwrap()
            .data
            .iter()
            .map(|view| view.balance)
            .sum::<i64>()),
        others.balance
    );
}

const EXECUTIONS: &str = "SELECT COALESCE(SUM(generic_plans + custom_plans), 0)::bigint,
            current_setting('statement_timeout')
     FROM pg_prepared_statements WHERE statement NOT LIKE '%pg_prepared_statements%'";

async fn assert_one_statement(conn: &mut PgConnection, executed: &mut i64, name: &str) {
    let (total, timeout): (i64, String) = sqlx::query_as(EXECUTIONS).fetch_one(conn).await.unwrap();
    assert_eq!(total - *executed, 1, "{name}");
    assert_eq!(timeout, "4321ms", "{name}");
    *executed = total;
}

#[sqlx::test(migrations = false)]
async fn each_query_is_one_statement_of_a_read_only_transaction_and_keeps_its_timeout(
    pool: PgPool,
) {
    let kit = prepare(&pool).await;
    let grain = third_party(&balances(&pool, &kit).await);
    let (company_id, harvest_ids) = (kit.company_id, [kit.harvest.id, kit.old_harvest.id]);
    let (today, now) = (calendar::today(), Utc::now());
    let mut transaction = pool
        .begin_with("BEGIN ISOLATION LEVEL REPEATABLE READ READ ONLY")
        .await
        .unwrap();
    let conn = &mut *transaction;
    sqlx::query("SET LOCAL statement_timeout = 4321")
        .execute(&mut *conn)
        .await
        .unwrap();
    let (mut executed, _): (i64, String) = sqlx::query_as(EXECUTIONS)
        .fetch_one(&mut *conn)
        .await
        .unwrap();

    find_account_balance_total(conn, company_id, None)
        .await
        .unwrap()
        .unwrap();
    assert_one_statement(conn, &mut executed, "account balance").await;
    find_title_totals(conn, company_id, Some(today), today)
        .await
        .unwrap();
    assert_one_statement(conn, &mut executed, "title totals").await;
    find_contract_open_quantities(conn, company_id, &harvest_ids)
        .await
        .unwrap();
    assert_one_statement(conn, &mut executed, "contract quantities").await;
    count_unsigned_contracts(conn, company_id).await.unwrap();
    assert_one_statement(conn, &mut executed, "unsigned contracts").await;
    find_harvest_trade_totals(conn, company_id, &harvest_ids)
        .await
        .unwrap();
    assert_one_statement(conn, &mut executed, "harvest figures").await;
    find_receiving_capacity_totals(conn, company_id, None, &grain, now)
        .await
        .unwrap();
    assert_one_statement(conn, &mut executed, "receiving capacity").await;
    find_board_prices_in_effect(&mut *conn, company_id, &[kit.soybean.id], now)
        .await
        .unwrap();
    assert_one_statement(conn, &mut executed, "board prices").await;
    let shareholders = find_shareholder_ids(&mut *conn, company_id).await.unwrap();
    assert_one_statement(conn, &mut executed, "shareholders").await;
    assert_eq!(shareholders.len(), 2);
}
