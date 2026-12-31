use sqlx::PgPool;
use uuid::Uuid;

use super::{BOM, migrate};
use crate::infra::database::export::export_company;

struct Paged {
    path: &'static str,
    keys: &'static str,
    width: usize,
    rows: usize,
}

const PAGED: [Paged; 21] = [
    Paged {
        path: "financeiro/contas.csv",
        keys: "SELECT id::text FROM finance.accounts WHERE company_id = $1 ORDER BY id",
        width: 1,
        rows: 2_000,
    },
    Paged {
        path: "financeiro/lancamentos.csv",
        keys: "SELECT id::text FROM finance.transactions WHERE company_id = $1 ORDER BY id",
        width: 1,
        rows: 2_000,
    },
    Paged {
        path: "financeiro/categorias.csv",
        keys: "SELECT id::text FROM finance.categories WHERE company_id = $1 ORDER BY id",
        width: 1,
        rows: 2_000,
    },
    Paged {
        path: "financeiro/titulos.csv",
        keys: "SELECT id::text FROM finance.titles WHERE company_id = $1 ORDER BY id",
        width: 1,
        rows: 2_000,
    },
    Paged {
        path: "financeiro/parcelas.csv",
        keys: "SELECT i.title_id::text || ';' || i.number::text
               FROM finance.installments i
               JOIN finance.titles t ON t.id = i.title_id
               WHERE t.company_id = $1
               ORDER BY i.title_id, i.number",
        width: 2,
        rows: 3_001,
    },
    Paged {
        path: "financeiro/baixas.csv",
        keys: "SELECT id::text FROM finance.settlements WHERE company_id = $1 ORDER BY id",
        width: 1,
        rows: 2_000,
    },
    Paged {
        path: "financeiro/contratos.csv",
        keys: "SELECT id::text FROM finance.contracts WHERE company_id = $1 ORDER BY id",
        width: 1,
        rows: 2_000,
    },
    Paged {
        path: "financeiro/fixacoes.csv",
        keys: "SELECT id::text FROM finance.fixations WHERE company_id = $1 ORDER BY id",
        width: 1,
        rows: 2_000,
    },
    Paged {
        path: "financeiro/ligacoes_entre_contratos.csv",
        keys: "SELECT id::text FROM finance.contract_links WHERE company_id = $1 ORDER BY id",
        width: 1,
        rows: 1_999,
    },
    Paged {
        path: "financeiro/compras.csv",
        keys: "SELECT id::text FROM finance.purchases WHERE company_id = $1 ORDER BY id",
        width: 1,
        rows: 2_000,
    },
    Paged {
        path: "financeiro/itens_das_compras.csv",
        keys: "SELECT i.purchase_id::text || ';' || i.line::text
               FROM finance.purchase_items i
               JOIN finance.purchases p ON p.id = i.purchase_id
               WHERE p.company_id = $1
               ORDER BY i.purchase_id, i.line",
        width: 2,
        rows: 3_001,
    },
    Paged {
        path: "financeiro/vendas.csv",
        keys: "SELECT id::text FROM finance.sales WHERE company_id = $1 ORDER BY id",
        width: 1,
        rows: 2_000,
    },
    Paged {
        path: "financeiro/itens_das_vendas.csv",
        keys: "SELECT i.sale_id::text || ';' || i.line::text
               FROM finance.sale_items i
               JOIN finance.sales s ON s.id = i.sale_id
               WHERE s.company_id = $1
               ORDER BY i.sale_id, i.line",
        width: 2,
        rows: 3_001,
    },
    Paged {
        path: "financeiro/retiradas.csv",
        keys: "SELECT id::text FROM finance.withdrawals WHERE company_id = $1 ORDER BY id",
        width: 1,
        rows: 2_000,
    },
    Paged {
        path: "financeiro/compras_de_insumos.csv",
        keys: "SELECT id::text FROM finance.input_purchases WHERE company_id = $1 ORDER BY id",
        width: 1,
        rows: 2_000,
    },
    Paged {
        path: "financeiro/itens_das_compras_de_insumos.csv",
        keys: "SELECT i.input_purchase_id::text || ';' || i.line::text
               FROM finance.input_purchase_items i
               JOIN finance.input_purchases p ON p.id = i.input_purchase_id
               WHERE p.company_id = $1
               ORDER BY i.input_purchase_id, i.line",
        width: 2,
        rows: 3_001,
    },
    Paged {
        path: "financeiro/recebimentos_de_insumos.csv",
        keys: "SELECT id::text FROM finance.input_receipts WHERE company_id = $1 ORDER BY id",
        width: 1,
        rows: 2_000,
    },
    Paged {
        path: "financeiro/itens_dos_recebimentos_de_insumos.csv",
        keys: "SELECT i.input_receipt_id::text || ';' || i.input_purchase_id::text || ';'
                      || i.line::text
               FROM finance.input_receipt_items i
               JOIN finance.input_receipts r ON r.id = i.input_receipt_id
               WHERE r.company_id = $1
               ORDER BY i.input_receipt_id, i.line",
        width: 3,
        rows: 3_001,
    },
    Paged {
        path: "financeiro/encerramentos_das_compras_de_insumos.csv",
        keys: "SELECT id::text FROM finance.input_purchase_closings
               WHERE company_id = $1 ORDER BY id",
        width: 1,
        rows: 3_001,
    },
    Paged {
        path: "financeiro/lousas.csv",
        keys: "SELECT id::text FROM finance.board_prices WHERE company_id = $1 ORDER BY id",
        width: 1,
        rows: 2_000,
    },
    Paged {
        path: "financeiro/fretes.csv",
        keys: "SELECT id::text FROM finance.freights WHERE company_id = $1 ORDER BY id",
        width: 1,
        rows: 2_000,
    },
];

const STATEMENTS: [&str; 21] = [
    "INSERT INTO finance.accounts
       (id, company_id, name, kind, opening_balance, opening_on, created_at)
     SELECT gen_random_uuid(), $1, 'Conta ' || n, 'cash', n, '2026-01-01', '2026-01-01T12:00:00Z'
     FROM generate_series(1, 2000) AS n",
    "INSERT INTO finance.categories (id, company_id, name, kind, created_at)
     SELECT gen_random_uuid(), $1, 'Categoria ' || n, 'expense', '2026-01-01T12:00:00Z'
     FROM generate_series(1, 2000) AS n",
    "INSERT INTO finance.transactions
       (id, company_id, account_id, direction, amount, occurred_on, description, origin,
        category_id, created_at)
     SELECT gen_random_uuid(), $1, (SELECT id FROM finance.accounts WHERE company_id = $1 LIMIT 1),
            'out', n, '2026-01-02', 'Lançamento ' || n, 'manual',
            (SELECT id FROM finance.categories WHERE company_id = $1 LIMIT 1),
            '2026-01-02T12:00:00Z'
     FROM generate_series(1, 2000) AS n",
    "INSERT INTO finance.titles
       (id, company_id, kind, partner_id, description, category_id, origin, created_at)
     SELECT gen_random_uuid(), $1, 'payable', gen_random_uuid(), 'Conta ' || n,
            (SELECT id FROM finance.categories WHERE company_id = $1 LIMIT 1), 'manual',
            '2026-01-03T12:00:00Z'
     FROM generate_series(1, 2000) AS n",
    "INSERT INTO finance.installments (title_id, company_id, number, due_on, amount, settled)
     SELECT t.id, $1, n, '2026-02-01', 100, 0
     FROM (SELECT id, row_number() OVER (ORDER BY id) AS r
           FROM finance.titles WHERE company_id = $1 ORDER BY id LIMIT 3) t
     CROSS JOIN LATERAL generate_series(1, CASE t.r WHEN 1 THEN 1100 WHEN 2 THEN 1100 ELSE 801 END) AS n",
    "INSERT INTO finance.settlements
       (id, company_id, title_id, installment_number, account_id, amount, interest, discount,
        settled_on, created_at)
     SELECT gen_random_uuid(), $1,
            (SELECT id FROM finance.titles WHERE company_id = $1 ORDER BY id LIMIT 1), 1,
            (SELECT id FROM finance.accounts WHERE company_id = $1 LIMIT 1), n, 0, 0,
            '2026-02-02', '2026-02-02T12:00:00Z'
     FROM generate_series(1, 2000) AS n",
    "INSERT INTO finance.contracts
       (id, company_id, kind, partner_id, product_id, harvest_id, quantity, pricing,
        price_per_sack, payment_modality, delivery_from, delivery_until, created_at)
     SELECT gen_random_uuid(), $1, CASE WHEN n = 1 THEN 'sale' ELSE 'purchase' END,
            gen_random_uuid(), gen_random_uuid(), gen_random_uuid(), n * 1000, 'fixed', 100,
            'on_delivery', '2026-01-01', '2026-12-31', '2026-01-04T12:00:00Z'
     FROM generate_series(1, 2000) AS n",
    "INSERT INTO finance.fixations
       (id, company_id, contract_id, quantity, price_per_sack, fixed_on, created_at)
     SELECT gen_random_uuid(), $1,
            (SELECT id FROM finance.contracts WHERE company_id = $1 AND kind = 'sale'),
            n, 100, '2026-03-01', '2026-03-01T12:00:00Z'
     FROM generate_series(1, 2000) AS n",
    "INSERT INTO finance.contract_links
       (id, company_id, sale_contract_id, purchase_contract_id, quantity, created_at)
     SELECT gen_random_uuid(), $1,
            (SELECT id FROM finance.contracts WHERE company_id = $1 AND kind = 'sale'),
            p.id, 1000, '2026-03-02T12:00:00Z'
     FROM finance.contracts p
     WHERE p.company_id = $1 AND p.kind = 'purchase'",
    "INSERT INTO finance.purchases
       (id, company_id, producer_id, product_id, quantity, purchased_on, status, created_at)
     SELECT gen_random_uuid(), $1, gen_random_uuid(), gen_random_uuid(), n * 1000, '2026-03-03',
            'pending', '2026-03-03T12:00:00Z'
     FROM generate_series(1, 2000) AS n",
    "INSERT INTO finance.purchase_items (purchase_id, line, quantity)
     SELECT p.id, n, 1000
     FROM (SELECT id, row_number() OVER (ORDER BY id) AS r
           FROM finance.purchases WHERE company_id = $1 ORDER BY id LIMIT 3) p
     CROSS JOIN LATERAL generate_series(1, CASE p.r WHEN 1 THEN 1100 WHEN 2 THEN 1100 ELSE 801 END) AS n",
    "INSERT INTO finance.sales
       (id, company_id, movement_id, movement_kind, product_id, quantity, sold_on, occurred_at,
        status, created_at)
     SELECT gen_random_uuid(), $1, gen_random_uuid(), 'exit', gen_random_uuid(), n * 1000,
            '2026-03-04', '2026-03-04T12:00:00Z', 'pending', '2026-03-04T12:00:00Z'
     FROM generate_series(1, 2000) AS n",
    "INSERT INTO finance.sale_items (sale_id, line, quantity)
     SELECT s.id, n, 1000
     FROM (SELECT id, row_number() OVER (ORDER BY id) AS r
           FROM finance.sales WHERE company_id = $1 ORDER BY id LIMIT 3) s
     CROSS JOIN LATERAL generate_series(1, CASE s.r WHEN 1 THEN 1100 WHEN 2 THEN 1100 ELSE 801 END) AS n",
    "INSERT INTO finance.withdrawals
       (id, company_id, movement_id, producer_id, product_id, quantity, withdrawn_on, status,
        created_at)
     SELECT gen_random_uuid(), $1, gen_random_uuid(), gen_random_uuid(), gen_random_uuid(),
            n * 1000, '2026-03-05', 'pending', '2026-03-05T12:00:00Z'
     FROM generate_series(1, 2000) AS n",
    "INSERT INTO finance.input_purchases
       (id, company_id, supplier_id, purchased_on, category_id, status, created_at)
     SELECT gen_random_uuid(), $1, gen_random_uuid(), '2026-03-06',
            (SELECT id FROM finance.categories WHERE company_id = $1 LIMIT 1), 'registered',
            '2026-03-06T12:00:00Z'
     FROM generate_series(1, 2000) AS n",
    "INSERT INTO finance.input_purchase_items (input_purchase_id, line, product_id, quantity, cost)
     SELECT p.id, n, gen_random_uuid(), 1, 0
     FROM (SELECT id, row_number() OVER (ORDER BY id) AS r
           FROM finance.input_purchases WHERE company_id = $1 ORDER BY id LIMIT 3) p
     CROSS JOIN LATERAL generate_series(1, CASE p.r WHEN 1 THEN 1100 WHEN 2 THEN 1100 ELSE 801 END) AS n",
    "INSERT INTO finance.input_receipts
       (id, company_id, input_purchase_id, received_on, received_by, created_at)
     SELECT gen_random_uuid(), $1, id, '2026-03-07', gen_random_uuid(), '2026-03-07T12:00:00Z'
     FROM finance.input_purchases WHERE company_id = $1",
    "INSERT INTO finance.input_receipt_items
       (input_receipt_id, input_purchase_id, line, quantity, excess, cost)
     SELECT r.id, i.input_purchase_id, i.line, 1, 0, 0
     FROM finance.input_purchase_items i
     JOIN finance.input_receipts r ON r.input_purchase_id = i.input_purchase_id
     WHERE r.company_id = $1",
    "INSERT INTO finance.input_purchase_closings
       (id, company_id, input_purchase_id, line, quantity, cost, reason, closed_by, closed_at)
     SELECT gen_random_uuid(), $1, p.id, i.line, 1, 0, 'Não vem mais', gen_random_uuid(),
            '2026-03-08T12:00:00Z'
     FROM finance.input_purchase_items i
     JOIN finance.input_purchases p ON p.id = i.input_purchase_id
     WHERE p.company_id = $1",
    "INSERT INTO finance.board_prices
       (id, company_id, product_id, effective_at, price_per_sack, created_at)
     SELECT gen_random_uuid(), $1, '0192f1c2-7a3b-7c4d-8e5f-60718293a4b5',
            '2026-01-01T00:00:00Z'::timestamptz + n * interval '1 second', n,
            '2026-01-01T00:00:00Z'
     FROM generate_series(1, 2000) AS n",
    "INSERT INTO finance.freights (id, company_id, carrier_id, terms, company_pays, created_at)
     SELECT gen_random_uuid(), $1, gen_random_uuid(), 'fob', false, '2026-03-07T12:00:00Z'
     FROM generate_series(1, 2000) AS n",
];

async fn seed_volume(pool: &PgPool, company: Uuid) {
    for statement in STATEMENTS {
        sqlx::query(statement)
            .bind(company)
            .execute(pool)
            .await
            .unwrap();
    }
}

fn keys(text: &str, width: usize) -> Vec<String> {
    text.trim_start_matches(BOM)
        .split("\r\n")
        .skip(1)
        .filter(|line| !line.is_empty())
        .map(|line| line.split(';').take(width).collect::<Vec<_>>().join(";"))
        .collect()
}

async fn stored(pool: &PgPool, paged: &Paged, company: Uuid) -> Vec<String> {
    sqlx::query_scalar(paged.keys)
        .bind(company)
        .fetch_all(pool)
        .await
        .unwrap()
}

#[sqlx::test(migrations = false)]
async fn pages_every_file_once_each_in_key_order_with_only_the_company_rows(pool: PgPool) {
    migrate(&pool).await;
    let company = Uuid::now_v7();
    let other = Uuid::now_v7();
    seed_volume(&pool, company).await;
    seed_volume(&pool, other).await;

    let files = export_company(&pool, company).await.unwrap();

    for paged in PAGED.iter() {
        let expected = stored(&pool, paged, company).await;
        assert_eq!(expected.len(), paged.rows, "{}", paged.path);
        let exported = keys(&super::file(&files, paged.path), paged.width);
        assert!(
            exported == expected,
            "{}: exported {} keys, stored {}",
            paged.path,
            exported.len(),
            expected.len()
        );
        let foreign = stored(&pool, paged, other).await;
        assert!(
            exported.iter().all(|key| !foreign.contains(key)),
            "{}",
            paged.path
        );
    }
}

#[sqlx::test(migrations = false)]
async fn keeps_one_title_whose_installments_cross_a_page_in_number_order(pool: PgPool) {
    migrate(&pool).await;
    let company = Uuid::now_v7();
    seed_volume(&pool, company).await;
    let big: Uuid = sqlx::query_scalar(
        "SELECT title_id FROM finance.installments GROUP BY title_id
         HAVING count(*) = 1100 ORDER BY title_id LIMIT 1",
    )
    .fetch_one(&pool)
    .await
    .unwrap();

    let files = export_company(&pool, company).await.unwrap();

    let numbers: Vec<i64> = keys(&super::file(&files, "financeiro/parcelas.csv"), 2)
        .iter()
        .filter_map(|key| key.strip_prefix(&format!("{big};")))
        .map(|number| number.parse().unwrap())
        .collect();
    assert!(
        numbers == (1..=1_100).collect::<Vec<i64>>(),
        "exported {} installments of the title",
        numbers.len()
    );
}

#[sqlx::test(migrations = false)]
async fn an_export_repeated_over_many_pages_is_byte_for_byte_the_same(pool: PgPool) {
    migrate(&pool).await;
    let company = Uuid::now_v7();
    seed_volume(&pool, company).await;

    let first = export_company(&pool, company).await.unwrap();
    let second = export_company(&pool, company).await.unwrap();

    assert_eq!(first, second);
}
