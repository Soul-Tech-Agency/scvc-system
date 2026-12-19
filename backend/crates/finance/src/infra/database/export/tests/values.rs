use std::collections::{BTreeMap, HashMap};

use rust_decimal::Decimal;
use shared_kernel::RepositoryError;
use shared_kernel::export::ExportEntry;
use sqlx::PgPool;
use uuid::Uuid;

use super::{BOM, exec, file, migrate};
use crate::infra::database::export::export_company;

fn parse(text: &str) -> Vec<Vec<String>> {
    let mut rows = Vec::new();
    let mut row = Vec::new();
    let mut cell = String::new();
    let mut quoted = false;
    let mut chars = text.trim_start_matches(BOM).chars().peekable();
    while let Some(character) = chars.next() {
        match (quoted, character) {
            (true, '"') if chars.peek() == Some(&'"') => {
                chars.next();
                cell.push('"');
            }
            (true, '"') => quoted = false,
            (true, other) => cell.push(other),
            (false, '"') => quoted = true,
            (false, ';') => row.push(std::mem::take(&mut cell)),
            (false, '\r') => {}
            (false, '\n') => {
                row.push(std::mem::take(&mut cell));
                rows.push(std::mem::take(&mut row));
            }
            (false, other) => cell.push(other),
        }
    }
    rows
}

fn rows(files: &[ExportEntry], path: &str) -> Vec<HashMap<String, String>> {
    let parsed = parse(&file(files, path));
    let header = parsed[0].clone();
    parsed[1..]
        .iter()
        .map(|row| header.iter().cloned().zip(row.iter().cloned()).collect())
        .collect()
}

fn column(files: &[ExportEntry], path: &str, name: &str) -> BTreeMap<String, String> {
    rows(files, path)
        .into_iter()
        .map(|row| (row["Id"].clone(), row[name].clone()))
        .collect()
}

type Expected = (&'static str, &'static str, Vec<(Uuid, &'static str)>);

fn id() -> Uuid {
    Uuid::now_v7()
}

async fn seed_every_stored_value(pool: &PgPool, company: Uuid) -> Vec<Expected> {
    let mut expected: Vec<Expected> = Vec::new();

    let accounts = [
        (id(), "bank", "Banco"),
        (id(), "cash", "Caixa"),
        (id(), "card", "Cartão"),
    ];
    for (account, kind, _) in accounts {
        exec(
            pool,
            sqlx::query(
                "INSERT INTO finance.accounts
                   (id, company_id, name, kind, opening_balance, opening_on, created_at)
                 VALUES ($1, $2, $3, $4, 0, '2026-01-01', '2026-01-01T12:00:00Z')",
            )
            .bind(account)
            .bind(company)
            .bind(format!("Conta {kind}"))
            .bind(kind),
        )
        .await;
    }
    expected.push((
        "financeiro/contas.csv",
        "Tipo",
        accounts.map(|(id, _, label)| (id, label)).to_vec(),
    ));

    let categories = [
        (
            id(),
            "expense",
            Some("grain_purchase"),
            "Despesa",
            "Compra de grão",
        ),
        (
            id(),
            "income",
            Some("grain_sale"),
            "Receita",
            "Venda de grão",
        ),
        (id(), "expense", Some("freight"), "Despesa", "Frete"),
        (
            id(),
            "income",
            Some("drying_cleaning_fee"),
            "Receita",
            "Taxa de secagem e limpeza",
        ),
        (id(), "income", None, "Receita", ""),
    ];
    for (category, kind, system_key, _, _) in categories {
        exec(
            pool,
            sqlx::query(
                "INSERT INTO finance.categories
                   (id, company_id, name, kind, system_key, created_at)
                 VALUES ($1, $2, $3, $4, $5, '2026-01-01T12:00:00Z')",
            )
            .bind(category)
            .bind(company)
            .bind(format!("Categoria {category}"))
            .bind(kind)
            .bind(system_key),
        )
        .await;
    }
    expected.push((
        "financeiro/categorias.csv",
        "Tipo",
        categories.map(|(id, _, _, kind, _)| (id, kind)).to_vec(),
    ));
    expected.push((
        "financeiro/categorias.csv",
        "Categoria do sistema",
        categories
            .map(|(id, _, _, _, system)| (id, system))
            .to_vec(),
    ));

    let transactions = [
        (
            id(),
            "out",
            "manual",
            Some(categories[0].0),
            None,
            "Saída",
            "Manual",
        ),
        (
            id(),
            "in",
            "settlement",
            None,
            Some(id()),
            "Entrada",
            "Baixa",
        ),
        (
            id(),
            "out",
            "transfer",
            None,
            Some(id()),
            "Saída",
            "Transferência",
        ),
    ];
    for (transaction, direction, origin, category, origin_id, _, _) in transactions {
        exec(
            pool,
            sqlx::query(
                "INSERT INTO finance.transactions
                   (id, company_id, account_id, direction, amount, occurred_on, description,
                    origin, origin_id, category_id, created_at)
                 VALUES ($1, $2, $3, $4, 100, '2026-01-02', 'Lançamento', $5, $6, $7,
                         '2026-01-02T12:00:00Z')",
            )
            .bind(transaction)
            .bind(company)
            .bind(accounts[0].0)
            .bind(direction)
            .bind(origin)
            .bind(origin_id)
            .bind(category),
        )
        .await;
    }
    expected.push((
        "financeiro/lancamentos.csv",
        "Sentido",
        transactions
            .map(|(id, _, _, _, _, direction, _)| (id, direction))
            .to_vec(),
    ));
    expected.push((
        "financeiro/lancamentos.csv",
        "Origem",
        transactions
            .map(|(id, _, _, _, _, _, origin)| (id, origin))
            .to_vec(),
    ));

    let titles = [
        (id(), "payable", "manual", None, "A pagar", "Manual"),
        (
            id(),
            "receivable",
            "purchase",
            Some(id()),
            "A receber",
            "Compra de grão",
        ),
        (id(), "payable", "sale", Some(id()), "A pagar", "Venda"),
        (
            id(),
            "receivable",
            "fixation",
            Some(id()),
            "A receber",
            "Fixação",
        ),
        (
            id(),
            "payable",
            "withdrawal",
            Some(id()),
            "A pagar",
            "Retirada",
        ),
        (
            id(),
            "receivable",
            "freight",
            Some(id()),
            "A receber",
            "Frete",
        ),
        (
            id(),
            "payable",
            "input_purchase",
            Some(id()),
            "A pagar",
            "Compra de insumos",
        ),
    ];
    for (title, kind, origin, origin_id, _, _) in titles {
        exec(
            pool,
            sqlx::query(
                "INSERT INTO finance.titles
                   (id, company_id, kind, partner_id, description, category_id, origin, origin_id,
                    created_at)
                 VALUES ($1, $2, $3, $4, 'Conta', $5, $6, $7, '2026-01-03T12:00:00Z')",
            )
            .bind(title)
            .bind(company)
            .bind(kind)
            .bind(id())
            .bind(categories[0].0)
            .bind(origin)
            .bind(origin_id),
        )
        .await;
    }
    expected.push((
        "financeiro/titulos.csv",
        "Tipo",
        titles.map(|(id, _, _, _, kind, _)| (id, kind)).to_vec(),
    ));
    expected.push((
        "financeiro/titulos.csv",
        "Origem",
        titles.map(|(id, _, _, _, _, origin)| (id, origin)).to_vec(),
    ));

    let contracts = [
        (
            id(),
            "sale",
            "to_be_fixed",
            None,
            None,
            "on_fixation",
            Some(0),
            ("Venda", "A fixar", "Por fixação"),
        ),
        (
            id(),
            "purchase",
            "fixed",
            Some(12_500_i64),
            None,
            "term",
            Some(30),
            ("Compra", "Preço fixo", "A prazo"),
        ),
        (
            id(),
            "purchase",
            "to_be_fixed",
            None,
            Some(0_i64),
            "on_delivery",
            None,
            ("Compra", "A fixar", "Sobre rodas"),
        ),
    ];
    for (contract, kind, pricing, price, premium, modality, days, _) in contracts {
        exec(
            pool,
            sqlx::query(
                "INSERT INTO finance.contracts
                   (id, company_id, kind, partner_id, product_id, harvest_id, quantity, pricing,
                    price_per_sack, premium, payment_modality, payment_term_days, delivery_from,
                    delivery_until, created_at)
                 VALUES ($1, $2, $3, $4, $5, $6, 1000000, $7, $8, $9, $10, $11, '2026-01-01',
                         '2026-12-31', '2026-01-04T12:00:00Z')",
            )
            .bind(contract)
            .bind(company)
            .bind(kind)
            .bind(id())
            .bind(id())
            .bind(id())
            .bind(pricing)
            .bind(price)
            .bind(premium)
            .bind(modality)
            .bind(days),
        )
        .await;
    }
    expected.push((
        "financeiro/contratos.csv",
        "Tipo",
        contracts
            .map(|(id, _, _, _, _, _, _, labels)| (id, labels.0))
            .to_vec(),
    ));
    expected.push((
        "financeiro/contratos.csv",
        "Tipo de preço",
        contracts
            .map(|(id, _, _, _, _, _, _, labels)| (id, labels.1))
            .to_vec(),
    ));
    expected.push((
        "financeiro/contratos.csv",
        "Modalidade de pagamento",
        contracts
            .map(|(id, _, _, _, _, _, _, labels)| (id, labels.2))
            .to_vec(),
    ));

    let purchases = [
        (id(), "pending", None, "Sem preço", ""),
        (id(), "priced", None, "Precificada", ""),
        (
            id(),
            "canceled",
            Some("insufficient_stock"),
            "Cancelada",
            "O produtor não tinha mais essa quantidade no estoque.",
        ),
        (
            id(),
            "canceled",
            Some("product_not_found"),
            "Cancelada",
            "O produto não existe mais no estoque.",
        ),
        (
            id(),
            "canceled",
            Some("owner_not_found"),
            "Cancelada",
            "O produtor não existe mais no sistema.",
        ),
        (
            id(),
            "canceled",
            Some("harvest_not_found"),
            "Cancelada",
            "A safra não existe mais, ou não é a do produto.",
        ),
        (
            id(),
            "canceled",
            Some("invalid"),
            "Cancelada",
            "A quantidade da compra é inválida.",
        ),
        (
            id(),
            "reverted",
            Some("insufficient_stock"),
            "Desfeita",
            "O produtor não tinha mais essa quantidade no estoque.",
        ),
    ];
    for (purchase, status, rejection, _, _) in purchases {
        exec(
            pool,
            sqlx::query(
                "INSERT INTO finance.purchases
                   (id, company_id, producer_id, product_id, quantity, purchased_on, status,
                    rejection_code, created_at)
                 VALUES ($1, $2, $3, $4, 1000, '2026-03-03', $5, $6, '2026-03-03T12:00:00Z')",
            )
            .bind(purchase)
            .bind(company)
            .bind(id())
            .bind(id())
            .bind(status)
            .bind(rejection),
        )
        .await;
    }
    expected.push((
        "financeiro/compras.csv",
        "Situação",
        purchases.map(|(id, _, _, label, _)| (id, label)).to_vec(),
    ));
    expected.push((
        "financeiro/compras.csv",
        "Motivo da recusa",
        purchases.map(|(id, _, _, _, text)| (id, text)).to_vec(),
    ));
    expected.push((
        "financeiro/compras.csv",
        "Origem da competência",
        purchases
            .map(|(id, _, _, _, _)| (id, "Data da compra"))
            .to_vec(),
    ));

    let sales = [
        (id(), "exit", "pending", "Saída", "Pendente"),
        (id(), "transfer", "priced", "Transferência", "Precificada"),
        (id(), "exit", "canceled", "Saída", "Cancelada"),
        (id(), "transfer", "reverted", "Transferência", "Desfeita"),
    ];
    for (sale, movement_kind, status, _, _) in sales {
        exec(
            pool,
            sqlx::query(
                "INSERT INTO finance.sales
                   (id, company_id, movement_id, movement_kind, product_id, quantity, sold_on,
                    occurred_at, status, created_at)
                 VALUES ($1, $2, $3, $4, $5, 1000, '2026-03-04', '2026-03-04T12:00:00Z', $6,
                         '2026-03-04T12:00:00Z')",
            )
            .bind(sale)
            .bind(company)
            .bind(id())
            .bind(movement_kind)
            .bind(id())
            .bind(status),
        )
        .await;
    }
    expected.push((
        "financeiro/vendas.csv",
        "Tipo do movimento",
        sales.map(|(id, _, _, kind, _)| (id, kind)).to_vec(),
    ));
    expected.push((
        "financeiro/vendas.csv",
        "Situação",
        sales.map(|(id, _, _, _, label)| (id, label)).to_vec(),
    ));

    let withdrawals = [
        (id(), "pending", "Sem taxa"),
        (id(), "priced", "Taxa definida"),
        (id(), "canceled", "Não cobrada"),
        (id(), "reverted", "Desfeita"),
    ];
    for (withdrawal, status, _) in withdrawals {
        exec(
            pool,
            sqlx::query(
                "INSERT INTO finance.withdrawals
                   (id, company_id, movement_id, producer_id, product_id, quantity, withdrawn_on,
                    status, created_at)
                 VALUES ($1, $2, $3, $4, $5, 1000, '2026-03-05', $6, '2026-03-05T12:00:00Z')",
            )
            .bind(withdrawal)
            .bind(company)
            .bind(id())
            .bind(id())
            .bind(id())
            .bind(status),
        )
        .await;
    }
    expected.push((
        "financeiro/retiradas.csv",
        "Situação",
        withdrawals.map(|(id, _, label)| (id, label)).to_vec(),
    ));

    let supplies = [
        (id(), "registered", "Registrada"),
        (id(), "canceled", "Cancelada"),
        (id(), "reverted", "Desfeita"),
    ];
    for (supply, status, _) in supplies {
        exec(
            pool,
            sqlx::query(
                "INSERT INTO finance.input_purchases
                   (id, company_id, supplier_id, purchased_on, category_id, status, created_at)
                 VALUES ($1, $2, $3, '2026-03-06', $4, $5, '2026-03-06T12:00:00Z')",
            )
            .bind(supply)
            .bind(company)
            .bind(id())
            .bind(categories[0].0)
            .bind(status),
        )
        .await;
    }
    expected.push((
        "financeiro/compras_de_insumos.csv",
        "Situação",
        supplies.map(|(id, _, label)| (id, label)).to_vec(),
    ));

    let freights = [
        (
            id(),
            "cif",
            true,
            Some(("per_km", 150_i64, Some(Decimal::new(125, 1)))),
            ("CIF", "Sim", "Por km", "1,50", "12,5"),
        ),
        (id(), "fob", false, None, ("FOB", "Não", "", "", "")),
        (
            id(),
            "cif",
            true,
            Some(("per_ton", 3_000, Some(Decimal::new(18_250, 3)))),
            ("CIF", "Sim", "Por tonelada", "30,00", "18,25"),
        ),
        (
            id(),
            "fob",
            true,
            Some(("per_hour", 4_500, Some(Decimal::new(3, 0)))),
            ("FOB", "Sim", "Por hora", "45,00", "3"),
        ),
        (
            id(),
            "cif",
            true,
            Some(("fixed", 80_000, None)),
            ("CIF", "Sim", "Valor fixo", "800,00", ""),
        ),
    ];
    for (freight, terms, company_pays, payment, _) in freights {
        exec(
            pool,
            sqlx::query(
                "INSERT INTO finance.freights
                   (id, company_id, carrier_id, terms, company_pays, created_at)
                 VALUES ($1, $2, $3, $4, $5, '2026-03-07T12:00:00Z')",
            )
            .bind(freight)
            .bind(company)
            .bind(id())
            .bind(terms)
            .bind(company_pays),
        )
        .await;
        if let Some((method, rate, measure)) = payment {
            exec(
                pool,
                sqlx::query(
                    "INSERT INTO finance.freight_payments (freight_id, method, rate, measure, value, due_on)
                     VALUES ($1, $2, $3, $4, $3, '2026-04-01')",
                )
                .bind(freight)
                .bind(method)
                .bind(rate)
                .bind(measure),
            )
            .await;
        }
    }
    for (name, pick) in [
        ("Condição do frete", 0),
        ("A companhia paga", 1),
        ("Forma de cobrança", 2),
        ("Tarifa", 3),
        ("Medida", 4),
    ] {
        expected.push((
            "financeiro/fretes.csv",
            name,
            freights
                .map(|(id, _, _, _, labels)| {
                    let label = [labels.0, labels.1, labels.2, labels.3, labels.4][pick];
                    (id, label)
                })
                .to_vec(),
        ));
    }

    let product = id();
    for (position, kind, value, unit, allowed, text) in [
        (
            1_i16,
            "maximum",
            Some(Decimal::ONE),
            Some("percent"),
            None,
            None,
        ),
        (
            2,
            "maximum",
            Some(Decimal::ONE),
            Some("celsius"),
            None,
            None,
        ),
        (3, "maximum", Some(Decimal::ONE), Some("units"), None, None),
        (4, "yes_no", None, None, Some(true), None),
        (5, "text", None, None, None, Some("Declarado Intacta")),
    ] {
        exec(
            pool,
            sqlx::query(
                "INSERT INTO finance.quality_standard_items
                   (company_id, product_id, position, name, limit_kind, max_value, unit, allowed,
                    text)
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)",
            )
            .bind(company)
            .bind(product)
            .bind(position)
            .bind(format!("Item {position}"))
            .bind(kind)
            .bind(value)
            .bind(unit)
            .bind(allowed)
            .bind(text),
        )
        .await;
    }

    expected
}

const RAW_CODES: [&str; 47] = [
    "bank",
    "cash",
    "in",
    "out",
    "manual",
    "settlement",
    "transfer",
    "payable",
    "receivable",
    "purchase",
    "sale",
    "fixation",
    "withdrawal",
    "freight",
    "input_purchase",
    "expense",
    "income",
    "grain_purchase",
    "grain_sale",
    "drying_cleaning_fee",
    "fixed",
    "to_be_fixed",
    "term",
    "on_fixation",
    "on_delivery",
    "pending",
    "priced",
    "canceled",
    "reverted",
    "registered",
    "exit",
    "entry",
    "cif",
    "fob",
    "per_km",
    "per_ton",
    "per_hour",
    "insufficient_stock",
    "product_not_found",
    "harvest_not_found",
    "invalid",
    "maximum",
    "yes_no",
    "text",
    "percent",
    "celsius",
    "units",
];

#[sqlx::test(migrations = false)]
async fn names_every_stored_value_of_every_enum_in_portuguese(pool: PgPool) {
    migrate(&pool).await;
    let company = id();
    let expected = seed_every_stored_value(&pool, company).await;

    let files = export_company(&pool, company).await.unwrap();

    for (path, name, labels) in expected {
        let labels: BTreeMap<String, String> = labels
            .into_iter()
            .map(|(id, label)| (id.to_string(), label.to_string()))
            .collect();
        assert_eq!(column(&files, path, name), labels, "{path} {name}");
    }
}

#[sqlx::test(migrations = false)]
async fn writes_no_raw_code_in_any_cell_of_any_file(pool: PgPool) {
    migrate(&pool).await;
    let company = id();
    seed_every_stored_value(&pool, company).await;

    let files = export_company(&pool, company).await.unwrap();

    for entry in &files {
        for cell in parse(std::str::from_utf8(entry.bytes()).unwrap())
            .into_iter()
            .flatten()
        {
            assert!(
                !RAW_CODES.contains(&cell.as_str()),
                "{}: {cell}",
                entry.path()
            );
        }
    }
}

#[sqlx::test(migrations = false)]
async fn guards_every_free_text_column_against_spreadsheet_formulas(pool: PgPool) {
    migrate(&pool).await;
    let company = id();
    let (account, plain, category, transaction, payable, contract, supplies, waived) =
        (id(), id(), id(), id(), id(), id(), id(), id());
    for (id, name) in [(account, "=1+1"), (plain, "Total = 10 - 5")] {
        exec(
            &pool,
            sqlx::query(
                "INSERT INTO finance.accounts
                   (id, company_id, name, kind, opening_balance, opening_on, created_at)
                 VALUES ($1, $2, $3, 'bank', 0, '2026-01-01', '2026-01-01T12:00:00Z')",
            )
            .bind(id)
            .bind(company)
            .bind(name),
        )
        .await;
    }
    exec(
        &pool,
        sqlx::query(
            "INSERT INTO finance.bank_accounts (account_id, bank_code, branch, number)
             VALUES ($1, '+55', '-1', '@SOMA(A1)')",
        )
        .bind(account),
    )
    .await;
    exec(
        &pool,
        sqlx::query(
            "INSERT INTO finance.categories (id, company_id, name, kind, created_at)
             VALUES ($1, $2, E'\\r=1', 'expense', '2026-01-01T12:00:00Z')",
        )
        .bind(category)
        .bind(company),
    )
    .await;
    exec(
        &pool,
        sqlx::query(
            "INSERT INTO finance.transactions
               (id, company_id, account_id, direction, amount, occurred_on, description, origin,
                category_id, created_at)
             VALUES ($1, $2, $3, 'out', 100, '2026-01-02', E'\\t=1', 'manual', $4,
                     '2026-01-02T12:00:00Z')",
        )
        .bind(transaction)
        .bind(company)
        .bind(account)
        .bind(category),
    )
    .await;
    exec(
        &pool,
        sqlx::query(
            "INSERT INTO finance.titles
               (id, company_id, kind, partner_id, description, category_id, origin, created_at)
             VALUES ($1, $2, 'payable', $3, '@SOMA(A1)', $4, 'manual', '2026-01-03T12:00:00Z')",
        )
        .bind(payable)
        .bind(company)
        .bind(id())
        .bind(category),
    )
    .await;
    exec(
        &pool,
        sqlx::query(
            "INSERT INTO finance.contracts
               (id, company_id, kind, partner_id, product_id, harvest_id, quantity, pricing,
                price_per_sack, payment_modality, delivery_from, delivery_until, notes, created_at)
             VALUES ($1, $2, 'sale', $3, $4, $5, 1000, 'fixed', 100, 'on_delivery', '2026-01-01',
                     '2026-12-31', '+55 14 99999-9999', '2026-01-04T12:00:00Z')",
        )
        .bind(contract)
        .bind(company)
        .bind(id())
        .bind(id())
        .bind(id()),
    )
    .await;
    exec(
        &pool,
        sqlx::query(
            "INSERT INTO finance.input_purchases
               (id, company_id, supplier_id, invoice_number, purchased_on, category_id, status,
                created_at)
             VALUES ($1, $2, $3, '-123', '2026-03-06', $4, 'registered', '2026-03-06T12:00:00Z')",
        )
        .bind(supplies)
        .bind(company)
        .bind(id())
        .bind(category),
    )
    .await;
    exec(
        &pool,
        sqlx::query(
            "INSERT INTO finance.offsets
               (id, company_id, amount, settled_on, created_at, purpose, reason, created_by,
                deleted_at, reversed_by, reversal_reason)
             VALUES ($1, $2, 500, '2026-03-07', '2026-03-07T12:00:00Z', 'not_charged',
                     '=1+1 combinado com o dono', $3, '2026-03-08T12:00:00Z', $3,
                     '@SOMA(A1) lançado por engano')",
        )
        .bind(waived)
        .bind(company)
        .bind(id()),
    )
    .await;

    let files = export_company(&pool, company).await.unwrap();

    let cell = |path: &str, id: Uuid, name: &str| {
        rows(&files, path)
            .into_iter()
            .find(|row| row["Id"] == id.to_string())
            .map(|row| row[name].clone())
    };
    let accounts = "financeiro/contas.csv";
    assert_eq!(cell(accounts, account, "Nome").as_deref(), Some("'=1+1"));
    assert_eq!(
        cell(accounts, account, "Código do banco").as_deref(),
        Some("'+55")
    );
    assert_eq!(cell(accounts, account, "Agência").as_deref(), Some("'-1"));
    assert_eq!(
        cell(accounts, account, "Número da conta").as_deref(),
        Some("'@SOMA(A1)")
    );
    assert_eq!(
        cell(accounts, plain, "Nome").as_deref(),
        Some("Total = 10 - 5")
    );
    assert_eq!(
        cell("financeiro/categorias.csv", category, "Nome").as_deref(),
        Some("'\r=1")
    );
    assert_eq!(
        cell("financeiro/lancamentos.csv", transaction, "Descrição").as_deref(),
        Some("'\t=1")
    );
    assert_eq!(
        cell("financeiro/titulos.csv", payable, "Descrição").as_deref(),
        Some("'@SOMA(A1)")
    );
    assert_eq!(
        cell("financeiro/contratos.csv", contract, "Observações").as_deref(),
        Some("'+55 14 99999-9999")
    );
    assert_eq!(
        cell("financeiro/compras_de_insumos.csv", supplies, "Nota").as_deref(),
        Some("'-123")
    );
    let offsets = "financeiro/compensacoes.csv";
    assert_eq!(
        cell(offsets, waived, "Motivo").as_deref(),
        Some("'=1+1 combinado com o dono")
    );
    assert_eq!(
        cell(offsets, waived, "Motivo do estorno").as_deref(),
        Some("'@SOMA(A1) lançado por engano")
    );
}

#[sqlx::test(migrations = false)]
async fn writes_the_largest_and_the_smallest_amounts_exactly(pool: PgPool) {
    migrate(&pool).await;
    let company = id();
    let accounts = [
        (id(), i64::MIN, "-92233720368547758,08"),
        (id(), i64::MAX, "92233720368547758,07"),
        (id(), 5, "0,05"),
        (id(), -5, "-0,05"),
        (id(), 0, "0,00"),
    ];
    for (account, balance, _) in accounts {
        exec(
            &pool,
            sqlx::query(
                "INSERT INTO finance.accounts
                   (id, company_id, name, kind, opening_balance, opening_on, created_at)
                 VALUES ($1, $2, $3, 'cash', $4, '2026-01-01', '2026-01-01T12:00:00Z')",
            )
            .bind(account)
            .bind(company)
            .bind(format!("Conta {account}"))
            .bind(balance),
        )
        .await;
    }
    let contracts = [
        (id(), i64::MAX, "9223372036854775,807"),
        (id(), 1, "0,001"),
        (id(), 999, "0,999"),
        (id(), 1_000, "1"),
        (id(), 1_500, "1,5"),
    ];
    for (contract, quantity, _) in contracts {
        exec(
            &pool,
            sqlx::query(
                "INSERT INTO finance.contracts
                   (id, company_id, kind, partner_id, product_id, harvest_id, quantity, pricing,
                    price_per_sack, payment_modality, delivery_from, delivery_until, created_at)
                 VALUES ($1, $2, 'sale', $3, $4, $5, $6, 'fixed', $7, 'on_delivery', '2026-01-01',
                         '2026-12-31', '2026-01-04T12:00:00Z')",
            )
            .bind(contract)
            .bind(company)
            .bind(id())
            .bind(id())
            .bind(id())
            .bind(quantity)
            .bind(i64::MAX),
        )
        .await;
    }
    let (title, category, freight, withdrawal) = (id(), id(), id(), id());
    exec(
        &pool,
        sqlx::query(
            "INSERT INTO finance.categories (id, company_id, name, kind, created_at)
             VALUES ($1, $2, 'Categoria', 'expense', '2026-01-01T12:00:00Z')",
        )
        .bind(category)
        .bind(company),
    )
    .await;
    exec(
        &pool,
        sqlx::query(
            "INSERT INTO finance.titles
               (id, company_id, kind, partner_id, description, category_id, origin, created_at)
             VALUES ($1, $2, 'payable', $3, 'Conta', $4, 'manual', '2026-01-03T12:00:00Z')",
        )
        .bind(title)
        .bind(company)
        .bind(id())
        .bind(category),
    )
    .await;
    exec(
        &pool,
        sqlx::query(
            "INSERT INTO finance.installments (title_id, company_id, number, due_on, amount, settled)
             VALUES ($1, $3, 1, '2026-02-01', $2, $2)",
        )
        .bind(title)
        .bind(i64::MAX)
        .bind(company),
    )
    .await;
    exec(
        &pool,
        sqlx::query(
            "INSERT INTO finance.freights (id, company_id, carrier_id, terms, company_pays, created_at)
             VALUES ($1, $2, $3, 'cif', true, '2026-03-07T12:00:00Z')",
        )
        .bind(freight)
        .bind(company)
        .bind(id()),
    )
    .await;
    exec(
        &pool,
        sqlx::query(
            "INSERT INTO finance.freight_payments (freight_id, method, rate, measure, value, due_on)
             VALUES ($1, 'per_km', $2, $3, $2, '2026-04-01')",
        )
        .bind(freight)
        .bind(i64::MAX)
        .bind(Decimal::new(999_999_999_999, 3)),
    )
    .await;
    exec(
        &pool,
        sqlx::query(
            "INSERT INTO finance.withdrawals
               (id, company_id, movement_id, producer_id, product_id, quantity, withdrawn_on,
                status, created_at)
             VALUES ($1, $2, $3, $4, $5, 1, '2026-03-05', 'priced', '2026-03-05T12:00:00Z')",
        )
        .bind(withdrawal)
        .bind(company)
        .bind(id())
        .bind(id())
        .bind(id()),
    )
    .await;
    exec(
        &pool,
        sqlx::query(
            "INSERT INTO finance.withdrawal_charges (withdrawal_id, fee_per_sack, value)
             VALUES ($1, 0, 0)",
        )
        .bind(withdrawal),
    )
    .await;
    exec(
        &pool,
        sqlx::query(
            "INSERT INTO finance.settings
               (company_id, withdrawal_markup_per_sack, drying_cleaning_fee_per_sack)
             VALUES ($1, 0, 0)",
        )
        .bind(company),
    )
    .await;

    let files = export_company(&pool, company).await.unwrap();

    let balances: BTreeMap<String, String> = accounts
        .iter()
        .map(|(id, _, text)| (id.to_string(), text.to_string()))
        .collect();
    assert_eq!(
        column(&files, "financeiro/contas.csv", "Saldo inicial"),
        balances
    );
    let quantities: BTreeMap<String, String> = contracts
        .iter()
        .map(|(id, _, text)| (id.to_string(), text.to_string()))
        .collect();
    assert_eq!(
        column(&files, "financeiro/contratos.csv", "Quantidade (kg)"),
        quantities
    );
    let largest = "92233720368547758,07";
    let contract_prices = column(&files, "financeiro/contratos.csv", "Preço por saca");
    assert!(contract_prices.values().all(|price| price == largest));
    let installments = rows(&files, "financeiro/parcelas.csv");
    assert_eq!(installments[0]["Valor"], largest);
    assert_eq!(installments[0]["Valor baixado"], largest);
    let freights = rows(&files, "financeiro/fretes.csv");
    assert_eq!(freights[0]["Tarifa"], largest);
    assert_eq!(freights[0]["Valor do frete"], largest);
    assert_eq!(freights[0]["Medida"], "999999999,999");
    let withdrawals = rows(&files, "financeiro/retiradas.csv");
    assert_eq!(withdrawals[0]["Taxa por saca"], "0,00");
    assert_eq!(withdrawals[0]["Valor da taxa"], "0,00");
    let settings = rows(&files, "financeiro/configuracoes.csv");
    assert_eq!(
        settings[0]["Acréscimo na compra para retirada (por saca)"],
        "0,00"
    );
    assert_eq!(settings[0]["Taxa de secagem e limpeza (por saca)"], "0,00");
}

#[sqlx::test(migrations = false)]
async fn refuses_an_unknown_stored_value_instead_of_writing_it_raw(pool: PgPool) {
    migrate(&pool).await;
    let company = id();
    exec(
        &pool,
        sqlx::query("ALTER TABLE finance.accounts DROP CONSTRAINT accounts_kind_check"),
    )
    .await;
    exec(
        &pool,
        sqlx::query(
            "INSERT INTO finance.accounts
               (id, company_id, name, kind, opening_balance, opening_on, created_at)
             VALUES ($1, $2, 'Conta', 'segredo-estranho', 0, '2026-01-01', '2026-01-01T12:00:00Z')",
        )
        .bind(id())
        .bind(company),
    )
    .await;

    let error = export_company(&pool, company).await.unwrap_err();

    assert!(matches!(error, RepositoryError::Unexpected(_)));
    assert!(!format!("{error:?}").contains("segredo-estranho"));
    assert!(!error.to_string().contains("segredo-estranho"));
}
