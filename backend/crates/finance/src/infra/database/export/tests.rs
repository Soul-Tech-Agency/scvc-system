use chrono::{DateTime, NaiveDate, Utc};
use rust_decimal::Decimal;
use shared_kernel::export::ExportEntry;
use sqlx::postgres::PgArguments;
use sqlx::query::Query;
use sqlx::{PgPool, Postgres};
use uuid::Uuid;

use super::{count_export_rows, export_company};
use crate::application::repositories::traits::settings_repository::SettingsRepository;
use crate::infra::database::settings_repository::PgSettingsRepository;
use crate::infra::database::testing::migrate;

const BOM: &str = "\u{feff}";

fn at(text: &str) -> DateTime<Utc> {
    text.parse().unwrap()
}

fn day(text: &str) -> NaiveDate {
    text.parse().unwrap()
}

fn csv(lines: &[String]) -> String {
    format!("{BOM}{}\r\n", lines.join("\r\n"))
}

fn file(entries: &[ExportEntry], path: &str) -> String {
    let entry = entries.iter().find(|entry| entry.path() == path).unwrap();
    String::from_utf8(entry.bytes().to_vec()).unwrap()
}

fn contents(entries: Vec<ExportEntry>) -> Vec<(String, String)> {
    entries
        .into_iter()
        .map(|entry| {
            let (path, bytes) = entry.into_parts();
            (path, String::from_utf8(bytes).unwrap())
        })
        .collect()
}

fn first_column(text: &str) -> Vec<String> {
    text.trim_start_matches(BOM)
        .split("\r\n")
        .skip(1)
        .filter(|line| !line.is_empty())
        .map(|line| line.split(';').next().unwrap().to_string())
        .collect()
}

async fn exec(pool: &PgPool, query: Query<'_, Postgres, PgArguments>) {
    query.execute(pool).await.unwrap();
}

struct Ids {
    company: Uuid,
    producer: Uuid,
    card: Uuid,
    buyer: Uuid,
    supplier: Uuid,
    carrier: Uuid,
    soy: Uuid,
    diesel: Uuid,
    bolt: Uuid,
    corn: Uuid,
    harvest: Uuid,
    sale_ticket: Uuid,
    withdrawal_ticket: Uuid,
    transfer: Uuid,
    purchase_movement: Uuid,
    sale_movement: Uuid,
    transfer_movement: Uuid,
    exit_movement: Uuid,
    company_withdrawal: Uuid,
    withdrawal_movement: Uuid,
    other_withdrawal_movement: Uuid,
    partner_contract: Uuid,
    partner_member: Uuid,
    grain_purchase: Uuid,
    grain_sale: Uuid,
    fee: Uuid,
    freight: Uuid,
    energy: Uuid,
    old_income: Uuid,
    bank: Uuid,
    cash: Uuid,
    payable: Uuid,
    manual: Uuid,
    receivable: Uuid,
    paid: Uuid,
    reversed: Uuid,
    light: Uuid,
    planting: Uuid,
    machine: Uuid,
    purchase_request: Uuid,
    transfer_out: Uuid,
    transfer_in: Uuid,
    deposit: Uuid,
    settled: Uuid,
    undone: Uuid,
    sale_contract: Uuid,
    purchase_contract: Uuid,
    removed_contract: Uuid,
    fixation: Uuid,
    link: Uuid,
    lousa: Uuid,
    later_lousa: Uuid,
    spot_purchase: Uuid,
    canceled_purchase: Uuid,
    pending_purchase: Uuid,
    contract_sale: Uuid,
    sale_allocation: Uuid,
    producer_sale: Uuid,
    canceled_sale: Uuid,
    charged: Uuid,
    uncharged: Uuid,
    supplies: Uuid,
    reverted_supplies: Uuid,
    per_ton: Uuid,
    informed: Uuid,
    fixed: Uuid,
    government: Uuid,
    funrural: Uuid,
    senar: Uuid,
    march: Uuid,
    broker: Uuid,
    brokerage: Uuid,
    ended_brokerage: Uuid,
    commission: Uuid,
    canceled_commission: Uuid,
    employee: Uuid,
    daily_wage: Uuid,
    canceled_salary: Uuid,
    first_closing: Uuid,
    second_closing: Uuid,
    closer: Uuid,
    sobra_movement: Uuid,
    sobra_ticket: Uuid,
    other_sobra_ticket: Uuid,
}

impl Ids {
    fn new() -> Self {
        let id = Uuid::now_v7;
        Self {
            company: id(),
            producer: id(),
            card: id(),
            buyer: id(),
            supplier: id(),
            carrier: id(),
            soy: id(),
            diesel: id(),
            bolt: id(),
            corn: id(),
            harvest: id(),
            sale_ticket: id(),
            withdrawal_ticket: id(),
            transfer: id(),
            purchase_movement: id(),
            sale_movement: id(),
            transfer_movement: id(),
            exit_movement: id(),
            company_withdrawal: id(),
            withdrawal_movement: id(),
            other_withdrawal_movement: id(),
            partner_contract: id(),
            partner_member: id(),
            grain_purchase: id(),
            grain_sale: id(),
            fee: id(),
            freight: id(),
            energy: id(),
            old_income: id(),
            bank: id(),
            cash: id(),
            payable: id(),
            manual: id(),
            receivable: id(),
            paid: id(),
            reversed: id(),
            light: id(),
            planting: id(),
            machine: id(),
            purchase_request: id(),
            transfer_out: id(),
            transfer_in: id(),
            deposit: id(),
            settled: id(),
            undone: id(),
            sale_contract: id(),
            purchase_contract: id(),
            removed_contract: id(),
            fixation: id(),
            link: id(),
            lousa: id(),
            later_lousa: id(),
            spot_purchase: id(),
            canceled_purchase: id(),
            pending_purchase: id(),
            contract_sale: id(),
            sale_allocation: id(),
            producer_sale: id(),
            canceled_sale: id(),
            charged: id(),
            uncharged: id(),
            supplies: id(),
            reverted_supplies: id(),
            per_ton: id(),
            informed: id(),
            fixed: id(),
            government: id(),
            funrural: id(),
            senar: id(),
            march: id(),
            broker: id(),
            brokerage: id(),
            ended_brokerage: id(),
            commission: id(),
            canceled_commission: id(),
            employee: id(),
            daily_wage: id(),
            canceled_salary: id(),
            first_closing: id(),
            second_closing: id(),
            closer: id(),
            sobra_movement: id(),
            sobra_ticket: id(),
            other_sobra_ticket: id(),
        }
    }

    fn all(&self) -> Vec<Uuid> {
        vec![
            self.company,
            self.grain_purchase,
            self.grain_sale,
            self.fee,
            self.freight,
            self.energy,
            self.old_income,
            self.bank,
            self.cash,
            self.payable,
            self.manual,
            self.receivable,
            self.paid,
            self.reversed,
            self.light,
            self.planting,
            self.machine,
            self.purchase_request,
            self.transfer_out,
            self.transfer_in,
            self.deposit,
            self.settled,
            self.undone,
            self.sale_contract,
            self.purchase_contract,
            self.removed_contract,
            self.fixation,
            self.link,
            self.lousa,
            self.later_lousa,
            self.spot_purchase,
            self.canceled_purchase,
            self.pending_purchase,
            self.contract_sale,
            self.sale_allocation,
            self.producer_sale,
            self.canceled_sale,
            self.company_withdrawal,
            self.charged,
            self.uncharged,
            self.supplies,
            self.reverted_supplies,
            self.per_ton,
            self.informed,
            self.fixed,
            self.funrural,
            self.senar,
            self.march,
            self.brokerage,
            self.ended_brokerage,
            self.commission,
            self.canceled_commission,
            self.employee,
            self.daily_wage,
            self.canceled_salary,
            self.first_closing,
            self.second_closing,
            self.sobra_ticket,
            self.other_sobra_ticket,
        ]
    }
}

async fn categories(pool: &PgPool, s: &Ids) {
    for (id, name, kind, system_key, created_at, deleted_at) in [
        (
            s.grain_purchase,
            "Compra de soja",
            "expense",
            Some("grain_purchase"),
            "2026-03-01T12:00:00Z",
            None,
        ),
        (
            s.grain_sale,
            "Venda de grão",
            "income",
            Some("grain_sale"),
            "2026-03-01T12:01:00Z",
            None,
        ),
        (
            s.fee,
            "Taxa de secagem e limpeza",
            "income",
            Some("drying_cleaning_fee"),
            "2026-03-01T12:02:00Z",
            None,
        ),
        (
            s.freight,
            "Frete",
            "expense",
            Some("freight"),
            "2026-03-01T12:03:00Z",
            None,
        ),
        (
            s.energy,
            "Energia",
            "expense",
            None,
            "2026-03-01T12:04:00Z",
            None,
        ),
        (
            s.old_income,
            "=Receitas antigas",
            "income",
            None,
            "2026-03-01T12:05:00Z",
            Some("2026-03-02T15:30:00Z"),
        ),
    ] {
        exec(
            pool,
            sqlx::query(
                "INSERT INTO finance.categories
                   (id, company_id, name, kind, system_key, created_at, deleted_at)
                 VALUES ($1, $2, $3, $4, $5, $6, $7)",
            )
            .bind(id)
            .bind(s.company)
            .bind(name)
            .bind(kind)
            .bind(system_key)
            .bind(at(created_at))
            .bind(deleted_at.map(at)),
        )
        .await;
    }
}

async fn accounts(pool: &PgPool, s: &Ids) {
    for (id, name, kind, opening_balance, created_at, deleted_at, restored_at) in [
        (
            s.bank,
            "Banco do Brasil",
            "bank",
            1_000_000,
            "2026-03-01T12:10:00Z",
            None,
            Some("2026-03-25T14:00:00Z"),
        ),
        (
            s.cash,
            "Caixa da balança",
            "cash",
            -5_050,
            "2026-03-01T12:11:00Z",
            Some("2026-03-20T13:00:00Z"),
            None,
        ),
    ] {
        exec(
            pool,
            sqlx::query(
                "INSERT INTO finance.accounts
                   (id, company_id, name, kind, opening_balance, opening_on, created_at,
                    deleted_at, restored_at)
                 VALUES ($1, $2, $3, $4, $5, '2026-03-01', $6, $7, $8)",
            )
            .bind(id)
            .bind(s.company)
            .bind(name)
            .bind(kind)
            .bind(opening_balance)
            .bind(at(created_at))
            .bind(deleted_at.map(at))
            .bind(restored_at.map(at)),
        )
        .await;
    }
    exec(
        pool,
        sqlx::query(
            "INSERT INTO finance.bank_accounts (account_id, bank_code, branch, number)
             VALUES ($1, '001', '1234-5', '98765-0')",
        )
        .bind(s.bank),
    )
    .await;
}

async fn titles(pool: &PgPool, s: &Ids) {
    for (id, kind, partner_id, description, category_id, origin, created_at, deleted_at) in [
        (
            s.payable,
            "payable",
            s.producer,
            "Compra de grão em 05/03/2026",
            s.grain_purchase,
            ("purchase", Some(s.spot_purchase)),
            "2026-03-05T12:00:00Z",
            None,
        ),
        (
            s.manual,
            "payable",
            s.supplier,
            "Energia de março",
            s.energy,
            ("manual", None),
            "2026-03-06T12:00:00Z",
            Some("2026-03-06T13:00:00Z"),
        ),
        (
            s.receivable,
            "receivable",
            s.producer,
            "Taxa de secagem e limpeza",
            s.fee,
            ("withdrawal", Some(s.charged)),
            "2026-03-14T12:00:00Z",
            None,
        ),
    ] {
        exec(
            pool,
            sqlx::query(
                "INSERT INTO finance.titles
                   (id, company_id, kind, partner_id, description, category_id, origin, origin_id,
                    created_at, deleted_at)
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)",
            )
            .bind(id)
            .bind(s.company)
            .bind(kind)
            .bind(partner_id)
            .bind(description)
            .bind(category_id)
            .bind(origin.0)
            .bind(origin.1)
            .bind(at(created_at))
            .bind(deleted_at.map(at)),
        )
        .await;
    }
    for (title_id, number, due_on, amount, settled) in [
        (s.payable, 1_i16, "2026-04-05", 4_000_000_i64, 4_000_000_i64),
        (s.payable, 2, "2026-05-05", 2_575_000, 0),
        (s.manual, 1, "2026-03-31", 35_000, 0),
        (s.receivable, 1, "2026-03-14", 12_500, 0),
    ] {
        exec(
            pool,
            sqlx::query(
                "INSERT INTO finance.installments
                   (title_id, company_id, number, due_on, amount, settled)
                 VALUES ($1, $6, $2, $3, $4, $5)",
            )
            .bind(title_id)
            .bind(number)
            .bind(day(due_on))
            .bind(amount)
            .bind(settled)
            .bind(s.company),
        )
        .await;
    }
    for (id, number, amount, interest, discount, settled_on, created_at, deleted_at) in [
        (
            s.paid,
            1_i16,
            4_000_000_i64,
            1_000_i64,
            500_i64,
            "2026-04-05",
            "2026-04-05T13:00:00Z",
            None,
        ),
        (
            s.reversed,
            2,
            100_000,
            0,
            0,
            "2026-04-06",
            "2026-04-06T13:00:00Z",
            Some("2026-04-07T12:00:00Z"),
        ),
    ] {
        exec(
            pool,
            sqlx::query(
                "INSERT INTO finance.settlements
                   (id, company_id, title_id, installment_number, account_id, amount, interest,
                    discount, settled_on, created_at, deleted_at)
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11)",
            )
            .bind(id)
            .bind(s.company)
            .bind(s.payable)
            .bind(number)
            .bind(s.bank)
            .bind(amount)
            .bind(interest)
            .bind(discount)
            .bind(day(settled_on))
            .bind(at(created_at))
            .bind(deleted_at.map(at)),
        )
        .await;
    }
}

async fn transactions(pool: &PgPool, s: &Ids) {
    for (
        id,
        account_id,
        direction,
        amount,
        occurred_on,
        description,
        origin,
        created_at,
        deleted_at,
    ) in [
        (
            s.light,
            s.bank,
            "out",
            25_000_i64,
            "2026-03-02",
            "Conta de luz; \"março\"",
            ("manual", None, Some(s.energy)),
            "2026-03-02T12:00:00Z",
            None,
        ),
        (
            s.transfer_out,
            s.bank,
            "out",
            10_000,
            "2026-03-03",
            "Transferência entre contas",
            ("transfer", Some(s.transfer), None),
            "2026-03-03T12:00:00Z",
            None,
        ),
        (
            s.transfer_in,
            s.cash,
            "in",
            10_000,
            "2026-03-03",
            "Transferência entre contas",
            ("transfer", Some(s.transfer), None),
            "2026-03-03T12:00:00Z",
            None,
        ),
        (
            s.deposit,
            s.bank,
            "in",
            5_000,
            "2026-03-04",
            "Depósito",
            ("manual", None, Some(s.old_income)),
            "2026-03-04T12:00:00Z",
            Some("2026-03-04T12:30:00Z"),
        ),
        (
            s.settled,
            s.bank,
            "out",
            4_000_500,
            "2026-04-05",
            "Compra de grão em 05/03/2026",
            ("settlement", Some(s.paid), None),
            "2026-04-05T13:00:00Z",
            None,
        ),
        (
            s.undone,
            s.bank,
            "out",
            100_000,
            "2026-04-06",
            "Compra de grão em 05/03/2026",
            ("settlement", Some(s.reversed), None),
            "2026-04-06T13:00:00Z",
            Some("2026-04-07T12:00:00Z"),
        ),
    ] {
        exec(
            pool,
            sqlx::query(
                "INSERT INTO finance.transactions
                   (id, company_id, account_id, direction, amount, occurred_on, description,
                    origin, origin_id, category_id, created_at, deleted_at)
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12)",
            )
            .bind(id)
            .bind(s.company)
            .bind(account_id)
            .bind(direction)
            .bind(amount)
            .bind(day(occurred_on))
            .bind(description)
            .bind(origin.0)
            .bind(origin.1)
            .bind(origin.2)
            .bind(at(created_at))
            .bind(deleted_at.map(at)),
        )
        .await;
    }
    for (query, id) in [
        (
            "UPDATE finance.titles SET planting_id = $1 WHERE id = $2",
            s.manual,
        ),
        (
            "UPDATE finance.transactions SET planting_id = $1 WHERE id = $2",
            s.light,
        ),
    ] {
        exec(pool, sqlx::query(query).bind(s.planting).bind(id)).await;
    }
    exec(
        pool,
        sqlx::query(
            "UPDATE finance.titles SET purchase_request_id = $1, machine_id = $3 WHERE id = $2",
        )
        .bind(s.purchase_request)
        .bind(s.manual)
        .bind(s.machine),
    )
    .await;
    exec(
        pool,
        sqlx::query(
            "INSERT INTO finance.cards
               (id, company_id, kind, name, brand, last_digits, bank_account_id, created_at)
             VALUES ($1, $2, 'debit', 'Cartão da fazenda', 'Visa', '0042', $3, $4)",
        )
        .bind(s.card)
        .bind(s.company)
        .bind(s.bank)
        .bind(at("2026-03-01T12:12:00Z")),
    )
    .await;
    exec(
        pool,
        sqlx::query(
            "INSERT INTO finance.transaction_cards (transaction_id, company_id, card_id, account_id)
             VALUES ($1, $2, $3, $4)",
        )
        .bind(s.settled)
        .bind(s.company)
        .bind(s.card)
        .bind(s.bank),
    )
    .await;
}

struct ContractSeed {
    id: Uuid,
    kind: &'static str,
    number: Option<&'static str>,
    partner_id: Uuid,
    quantity: i64,
    pricing: (&'static str, Option<i64>, Option<i64>),
    payment: (&'static str, Option<i32>, Option<&'static str>),
    delivery: (&'static str, &'static str),
    notes: Option<&'static str>,
    closed_at: Option<&'static str>,
    created_at: &'static str,
    deleted_at: Option<&'static str>,
}

async fn contracts(pool: &PgPool, s: &Ids) {
    for contract in [
        ContractSeed {
            id: s.sale_contract,
            kind: "sale",
            number: Some("004/2026"),
            partner_id: s.buyer,
            quantity: 60_000_000,
            pricing: ("to_be_fixed", None, None),
            payment: ("on_fixation", Some(0), None),
            delivery: ("2026-03-01", "2026-06-30"),
            notes: Some("- entregar em Paranaguá"),
            closed_at: None,
            created_at: "2026-03-06T12:00:00Z",
            deleted_at: None,
        },
        ContractSeed {
            id: s.purchase_contract,
            kind: "purchase",
            number: None,
            partner_id: s.producer,
            quantity: 30_000_000,
            pricing: ("fixed", Some(12_500), None),
            payment: ("term", Some(30), None),
            delivery: ("2026-03-01", "2026-04-30"),
            notes: None,
            closed_at: Some("2026-04-01T12:00:00Z"),
            created_at: "2026-03-06T12:01:00Z",
            deleted_at: None,
        },
        ContractSeed {
            id: s.removed_contract,
            kind: "purchase",
            number: Some("CT-7781"),
            partner_id: s.producer,
            quantity: 6_000_500,
            pricing: ("to_be_fixed", None, Some(150)),
            payment: ("term", None, Some("2026-07-15")),
            delivery: ("2026-05-01", "2026-05-31"),
            notes: None,
            closed_at: None,
            created_at: "2026-03-06T12:02:00Z",
            deleted_at: Some("2026-03-07T12:00:00Z"),
        },
    ] {
        exec(
            pool,
            sqlx::query(
                "INSERT INTO finance.contracts
                   (id, company_id, kind, partner_id, product_id, harvest_id, quantity, pricing,
                    price_per_sack, premium, payment_modality, payment_term_days, payment_due_on,
                    delivery_from, delivery_until, notes, closed_at, created_at, deleted_at, number)
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16,
                         $17, $18, $19, $20)",
            )
            .bind(contract.id)
            .bind(s.company)
            .bind(contract.kind)
            .bind(contract.partner_id)
            .bind(s.soy)
            .bind(s.harvest)
            .bind(contract.quantity)
            .bind(contract.pricing.0)
            .bind(contract.pricing.1)
            .bind(contract.pricing.2)
            .bind(contract.payment.0)
            .bind(contract.payment.1)
            .bind(contract.payment.2.map(day))
            .bind(day(contract.delivery.0))
            .bind(day(contract.delivery.1))
            .bind(contract.notes)
            .bind(contract.closed_at.map(at))
            .bind(at(contract.created_at))
            .bind(contract.deleted_at.map(at))
            .bind(contract.number),
        )
        .await;
    }
    exec(
        pool,
        sqlx::query(
            "INSERT INTO finance.fixations
               (id, company_id, contract_id, quantity, price_per_sack, fixed_on, created_at)
             VALUES ($1, $2, $3, 3000000, 14000, '2026-03-10', $4)",
        )
        .bind(s.fixation)
        .bind(s.company)
        .bind(s.sale_contract)
        .bind(at("2026-03-10T12:00:00Z")),
    )
    .await;
    exec(
        pool,
        sqlx::query(
            "INSERT INTO finance.contract_links
               (id, company_id, sale_contract_id, purchase_contract_id, quantity, created_at)
             VALUES ($1, $2, $3, $4, 30000000, $5)",
        )
        .bind(s.link)
        .bind(s.company)
        .bind(s.sale_contract)
        .bind(s.purchase_contract)
        .bind(at("2026-03-08T12:00:00Z")),
    )
    .await;
}

async fn board_prices(pool: &PgPool, s: &Ids) {
    for (id, effective_at, price, created_at) in [
        (
            s.lousa,
            "2026-03-05T11:00:30Z",
            13_000_i64,
            "2026-03-05T11:00:31Z",
        ),
        (
            s.later_lousa,
            "2026-03-05T11:00:45Z",
            13_100,
            "2026-03-05T11:00:46Z",
        ),
    ] {
        exec(
            pool,
            sqlx::query(
                "INSERT INTO finance.board_prices
                   (id, company_id, product_id, effective_at, price_per_sack, created_at)
                 VALUES ($1, $2, $3, $4, $5, $6)",
            )
            .bind(id)
            .bind(s.company)
            .bind(s.soy)
            .bind(at(effective_at))
            .bind(price)
            .bind(at(created_at)),
        )
        .await;
    }
}

async fn purchases(pool: &PgPool, s: &Ids) {
    for (
        id,
        quantity,
        purchased_on,
        harvest_id,
        contract_id,
        status,
        movement,
        rejection,
        created_at,
    ) in [
        (
            s.spot_purchase,
            30_000_000_i64,
            "2026-03-05",
            Some(s.harvest),
            None,
            "priced",
            Some(s.purchase_movement),
            None,
            "2026-03-05T12:00:00Z",
        ),
        (
            s.canceled_purchase,
            6_000_000,
            "2026-03-07",
            Some(s.harvest),
            Some(s.purchase_contract),
            "canceled",
            None,
            Some("insufficient_stock"),
            "2026-03-07T12:00:00Z",
        ),
        (
            s.pending_purchase,
            1_000,
            "2026-03-08",
            None,
            None,
            "pending",
            None,
            None,
            "2026-03-08T12:00:00Z",
        ),
    ] {
        exec(
            pool,
            sqlx::query(
                "INSERT INTO finance.purchases
                   (id, company_id, producer_id, product_id, quantity, purchased_on, harvest_id,
                    contract_id, status, stock_movement_id, rejection_code, created_at)
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12)",
            )
            .bind(id)
            .bind(s.company)
            .bind(s.producer)
            .bind(s.soy)
            .bind(quantity)
            .bind(day(purchased_on))
            .bind(harvest_id)
            .bind(contract_id)
            .bind(status)
            .bind(movement)
            .bind(rejection)
            .bind(at(created_at)),
        )
        .await;
    }
    exec(
        pool,
        sqlx::query("UPDATE finance.purchases SET purchased_at = $2, producer_note = 'with_note' WHERE id = $1")
            .bind(s.spot_purchase)
            .bind(at("2026-03-06T02:30:00Z")),
    )
    .await;
    exec(
        pool,
        sqlx::query(
            "INSERT INTO finance.purchase_fiscal_notes (purchase_id, company_id, invoice_id, number)
             VALUES ($1, $2, $3, '4821')",
        )
        .bind(s.spot_purchase)
        .bind(s.company)
        .bind(Uuid::now_v7()),
    )
    .await;
    exec(
        pool,
        sqlx::query(
            "INSERT INTO finance.purchase_spot_prices (purchase_id, board_price_id, board_price, premium)
             VALUES ($1, $2, 13000, 150)",
        )
        .bind(s.spot_purchase)
        .bind(s.lousa),
    )
    .await;
    for (purchase_id, quantity, price, board_price_id, value) in [
        (
            s.spot_purchase,
            30_000_000_i64,
            Some(13_150_i64),
            Some(s.lousa),
            Some(6_575_000_i64),
        ),
        (
            s.canceled_purchase,
            6_000_000,
            Some(12_500),
            None,
            Some(1_250_000),
        ),
        (s.pending_purchase, 1_000, None, None, None),
    ] {
        exec(
            pool,
            sqlx::query(
                "INSERT INTO finance.purchase_items
                   (purchase_id, line, quantity, price_per_sack, board_price_id, value)
                 VALUES ($1, 1, $2, $3, $4, $5)",
            )
            .bind(purchase_id)
            .bind(quantity)
            .bind(price)
            .bind(board_price_id)
            .bind(value),
        )
        .await;
    }
}

async fn sales(pool: &PgPool, s: &Ids) {
    for (
        id,
        movement,
        ticket_id,
        buyer_id,
        quantity,
        sold_on,
        occurred_at,
        harvest_id,
        price,
        contract_id,
        status,
    ) in [
        (
            s.contract_sale,
            (s.sale_movement, "exit"),
            Some(s.sale_ticket),
            Some(s.buyer),
            6_000_000_i64,
            "2026-03-11",
            "2026-03-12T01:30:00Z",
            Some(s.harvest),
            None,
            Some(s.sale_contract),
            "pending",
        ),
        (
            s.producer_sale,
            (s.transfer_movement, "transfer"),
            None,
            Some(s.producer),
            600_000,
            "2026-03-13",
            "2026-03-13T15:00:00Z",
            Some(s.harvest),
            None,
            None,
            "priced",
        ),
        (
            s.canceled_sale,
            (s.exit_movement, "exit"),
            None,
            None,
            1_500,
            "2026-03-15",
            "2026-03-15T12:00:00Z",
            None,
            Some(13_900_i64),
            None,
            "canceled",
        ),
    ] {
        let occurred_at = at(occurred_at);
        exec(
            pool,
            sqlx::query(
                "INSERT INTO finance.sales
                   (id, company_id, movement_id, movement_kind, ticket_id, buyer_id, product_id,
                    quantity, sold_on, occurred_at, harvest_id, price_per_sack, contract_id,
                    status, created_at)
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15)",
            )
            .bind(id)
            .bind(s.company)
            .bind(movement.0)
            .bind(movement.1)
            .bind(ticket_id)
            .bind(buyer_id)
            .bind(s.soy)
            .bind(quantity)
            .bind(day(sold_on))
            .bind(occurred_at)
            .bind(harvest_id)
            .bind(price)
            .bind(contract_id)
            .bind(status)
            .bind(occurred_at + chrono::Duration::minutes(1)),
        )
        .await;
    }
    exec(
        pool,
        sqlx::query(
            "INSERT INTO finance.sale_allocations
               (id, company_id, sale_id, contract_id, quantity, position, created_at)
             VALUES ($1, $2, $3, $4, 6000000, 1, $5)",
        )
        .bind(s.sale_allocation)
        .bind(s.company)
        .bind(s.contract_sale)
        .bind(s.sale_contract)
        .bind(at("2026-03-11T22:32:00Z")),
    )
    .await;
    for (sale_id, line, quantity, price, fixation_id, board_price_id, value) in [
        (
            s.contract_sale,
            1_i16,
            3_000_000_i64,
            Some(14_000_i64),
            Some(s.fixation),
            None,
            Some(700_000_i64),
        ),
        (s.contract_sale, 2, 3_000_000, None, None, None, None),
        (
            s.producer_sale,
            1,
            600_000,
            Some(14_100),
            None,
            Some(s.later_lousa),
            Some(141_000),
        ),
    ] {
        exec(
            pool,
            sqlx::query(
                "INSERT INTO finance.sale_items
                   (sale_id, line, quantity, price_per_sack, fixation_id, board_price_id, value,
                    allocation_id)
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
            )
            .bind(sale_id)
            .bind(line)
            .bind(quantity)
            .bind(price)
            .bind(fixation_id)
            .bind(board_price_id)
            .bind(value)
            .bind((sale_id == s.contract_sale).then_some(s.sale_allocation)),
        )
        .await;
    }
}

async fn withdrawals(pool: &PgPool, s: &Ids) {
    for (id, movement_id, ticket_id, quantity, withdrawn_on, harvest_id, status, created_at) in [
        (
            s.charged,
            s.withdrawal_movement,
            Some(s.withdrawal_ticket),
            3_000_000_i64,
            "2026-03-14",
            Some(s.harvest),
            "priced",
            "2026-03-14T12:00:00Z",
        ),
        (
            s.uncharged,
            s.other_withdrawal_movement,
            None,
            600_000,
            "2026-03-15",
            None,
            "pending",
            "2026-03-15T12:00:00Z",
        ),
    ] {
        exec(
            pool,
            sqlx::query(
                "INSERT INTO finance.withdrawals
                   (id, company_id, movement_id, ticket_id, producer_id, product_id, quantity,
                    withdrawn_on, harvest_id, status, created_at)
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11)",
            )
            .bind(id)
            .bind(s.company)
            .bind(movement_id)
            .bind(ticket_id)
            .bind(s.producer)
            .bind(s.soy)
            .bind(quantity)
            .bind(day(withdrawn_on))
            .bind(harvest_id)
            .bind(status)
            .bind(at(created_at)),
        )
        .await;
    }
    exec(
        pool,
        sqlx::query(
            "INSERT INTO finance.withdrawal_charges (withdrawal_id, fee_per_sack, value)
             VALUES ($1, 250, 12500)",
        )
        .bind(s.charged),
    )
    .await;
    exec(
        pool,
        sqlx::query("UPDATE finance.withdrawals SET fee_exemption = 'shareholder' WHERE id = $1")
            .bind(s.charged),
    )
    .await;
    exec(
        pool,
        sqlx::query("UPDATE finance.withdrawals SET covered_quantity = 240000 WHERE id = $1")
            .bind(s.uncharged),
    )
    .await;
    exec(
        pool,
        sqlx::query(
            "INSERT INTO finance.company_withdrawals
               (id, company_id, movement_id, product_id, quantity, withdrawn_on, occurred_at,
                status, purpose, reason, recipient_id, answered_at, created_at)
             VALUES ($1, $2, $3, $4, 1500, '2026-03-15', '2026-03-15T12:00:00Z', 'answered',
                     'donation', 'Festa da comunidade', $5, '2026-03-16T12:00:00Z',
                     '2026-03-15T12:01:00Z')",
        )
        .bind(s.company_withdrawal)
        .bind(s.company)
        .bind(s.exit_movement)
        .bind(s.soy)
        .bind(s.producer),
    )
    .await;
}

async fn partner_contracts(pool: &PgPool, s: &Ids) {
    exec(
        pool,
        sqlx::query(
            "INSERT INTO finance.partner_contracts
               (id, company_id, number, seller_id, buyer_id, product_id, harvest_id, quantity,
                price_per_sack, delivery_from, delivery_until, notes, closed_at, closed_by,
                version, created_at, created_by)
             VALUES ($1, $2, '001/2026', $3, $4, $5, $6, 60000000, 13000, '2026-03-01',
                     '2026-05-31', 'Retirada pela Trading', $7, $8, 2, $9, $8)",
        )
        .bind(s.partner_contract)
        .bind(s.company)
        .bind(s.producer)
        .bind(s.buyer)
        .bind(s.soy)
        .bind(s.harvest)
        .bind(at("2026-03-20T12:00:00Z"))
        .bind(s.partner_member)
        .bind(at("2026-03-01T12:00:00Z")),
    )
    .await;
    exec(
        pool,
        sqlx::query(
            "UPDATE finance.withdrawals
             SET partner_contract_id = $1, partner_contract_linked_at = $2,
                 partner_contract_linked_by = $3
             WHERE id = $4",
        )
        .bind(s.partner_contract)
        .bind(at("2026-03-14T13:00:00Z"))
        .bind(s.partner_member)
        .bind(s.charged),
    )
    .await;
}

async fn employee_payments(pool: &PgPool, s: &Ids) {
    exec(
        pool,
        sqlx::query(
            r#"INSERT INTO finance.repeating_salary_lines (company_id, employee_id, periods)
               VALUES ($1, $2, '[{"first_month": "2026-09-01", "lines": [
                 {"name": "Plano", "kind": "deduct", "amount": 5000, "rate": null,
                  "notes": null, "last_month": "2026-12-01"},
                 {"name": "Bônus", "kind": "add", "amount": null, "rate": 750,
                  "notes": "Metas", "last_month": null}]}]')"#,
        )
        .bind(s.company)
        .bind(s.employee),
    )
    .await;
    for (id, kind, half_days, amount, notes, status, automatic) in [
        (
            s.daily_wage,
            "daily_wage",
            Some(9_i16),
            45_000_i64,
            Some("Colheita"),
            "registered",
            false,
        ),
        (
            s.canceled_salary,
            "salary",
            None,
            250_000,
            None,
            "canceled",
            true,
        ),
    ] {
        exec(
            pool,
            sqlx::query(
                "INSERT INTO finance.employee_payments
                   (id, company_id, employee_id, kind, reference_month, amount, half_days, due_on,
                    category_id, notes, status, created_at, origin, origin_id)
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14)",
            )
            .bind(id)
            .bind(s.company)
            .bind(s.employee)
            .bind(kind)
            .bind(day("2026-09-01"))
            .bind(amount)
            .bind(half_days)
            .bind(day("2026-10-05"))
            .bind(s.energy)
            .bind(notes)
            .bind(status)
            .bind(at("2026-10-01T12:00:00Z"))
            .bind(if automatic {
                "scheduled_salary"
            } else {
                "manual"
            })
            .bind(automatic.then_some(id)),
        )
        .await;
    }
}

async fn input_purchases(pool: &PgPool, s: &Ids) {
    for (id, invoice_number, purchased_on, status, created_at, purchase_request) in [
        (
            s.supplies,
            Some("NF 123"),
            "2026-03-16",
            "registered",
            "2026-03-16T12:00:00Z",
            Some(s.purchase_request),
        ),
        (
            s.reverted_supplies,
            None,
            "2026-03-17",
            "reverted",
            "2026-03-17T12:00:00Z",
            None,
        ),
    ] {
        exec(
            pool,
            sqlx::query(
                "INSERT INTO finance.input_purchases
                   (id, company_id, supplier_id, invoice_number, purchased_on, category_id,
                    status, created_at, purchase_request_id, freight_value)
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)",
            )
            .bind(id)
            .bind(s.company)
            .bind(s.supplier)
            .bind(invoice_number)
            .bind(day(purchased_on))
            .bind(s.energy)
            .bind(status)
            .bind(at(created_at))
            .bind(purchase_request)
            .bind(purchase_request.map(|_| 15_000_i64)),
        )
        .await;
    }
    exec(
        pool,
        sqlx::query(
            "INSERT INTO finance.input_purchase_fiscal_notes
               (input_purchase_id, company_id, invoice_id, number)
             VALUES ($1, $2, $3, '4821')",
        )
        .bind(s.supplies)
        .bind(s.company)
        .bind(Uuid::now_v7()),
    )
    .await;
    for (input_purchase_id, line, product_id, quantity, cost, package_grams) in [
        (
            s.supplies,
            1_i16,
            s.diesel,
            2_000_000_i64,
            1_200_000_i64,
            Some(20_500_i64),
        ),
        (s.supplies, 2, s.bolt, 40, 49_600, None),
        (s.reverted_supplies, 1, s.bolt, 5, 0, None),
    ] {
        exec(
            pool,
            sqlx::query(
                "INSERT INTO finance.input_purchase_items
                   (input_purchase_id, line, product_id, quantity, cost, package_grams)
                 VALUES ($1, $2, $3, $4, $5, $6)",
            )
            .bind(input_purchase_id)
            .bind(line)
            .bind(product_id)
            .bind(quantity)
            .bind(cost)
            .bind(package_grams),
        )
        .await;
    }
}

async fn freights(pool: &PgPool, s: &Ids) {
    for (id, ticket_id, terms, company_pays, informed_value, created_at, deleted_at) in [
        (
            s.per_ton,
            Some(s.sale_ticket),
            "cif",
            true,
            None,
            "2026-03-12T12:00:00Z",
            None,
        ),
        (
            s.informed,
            None,
            "fob",
            false,
            Some(45_000_i64),
            "2026-03-12T12:05:00Z",
            Some("2026-03-13T12:00:00Z"),
        ),
        (
            s.fixed,
            None,
            "cif",
            true,
            None,
            "2026-03-12T12:10:00Z",
            None,
        ),
    ] {
        exec(
            pool,
            sqlx::query(
                "INSERT INTO finance.freights
                   (id, company_id, ticket_id, carrier_id, terms, company_pays, informed_value,
                    created_at, deleted_at)
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)",
            )
            .bind(id)
            .bind(s.company)
            .bind(ticket_id)
            .bind(s.carrier)
            .bind(terms)
            .bind(company_pays)
            .bind(informed_value)
            .bind(at(created_at))
            .bind(deleted_at.map(at)),
        )
        .await;
    }
    for (freight_id, method, rate, measure, value, due_on) in [
        (
            s.per_ton,
            "per_ton",
            3_000_i64,
            Some(Decimal::new(18_250, 3)),
            54_750_i64,
            "2026-03-20",
        ),
        (s.fixed, "fixed", 80_000, None, 80_000, "2026-03-25"),
    ] {
        exec(
            pool,
            sqlx::query(
                "INSERT INTO finance.freight_payments
                   (freight_id, method, rate, measure, value, due_on)
                 VALUES ($1, $2, $3, $4, $5, $6)",
            )
            .bind(freight_id)
            .bind(method)
            .bind(rate)
            .bind(measure)
            .bind(value)
            .bind(day(due_on)),
        )
        .await;
    }
}

async fn withholdings(pool: &PgPool, s: &Ids) {
    for (id, name, rate, by_default, active, due_day, created_at, deleted_at) in [
        (
            s.funrural,
            "Funrural",
            163,
            true,
            true,
            20_i16,
            "2026-03-01T12:00:00Z",
            None,
        ),
        (
            s.senar,
            "Senar",
            20,
            false,
            false,
            31,
            "2026-03-01T12:05:00Z",
            Some("2026-03-02T12:00:00Z"),
        ),
    ] {
        exec(
            pool,
            sqlx::query(
                "INSERT INTO finance.withholding_taxes
                   (id, company_id, name, rate, withheld_by_default, active, payee_id, due_day,
                    created_at, deleted_at)
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)",
            )
            .bind(id)
            .bind(s.company)
            .bind(name)
            .bind(rate)
            .bind(by_default)
            .bind(active)
            .bind(s.government)
            .bind(due_day)
            .bind(at(created_at))
            .bind(deleted_at.map(at)),
        )
        .await;
    }
    exec(
        pool,
        sqlx::query(
            "UPDATE finance.withholding_taxes SET due_day_adjustment = 'none'
             WHERE id = $1 AND company_id = $2",
        )
        .bind(s.senar)
        .bind(s.company),
    )
    .await;
    exec(
        pool,
        sqlx::query(
            "INSERT INTO finance.producer_withholdings (company_id, producer_id, tax_id, withheld)
             VALUES ($1, $2, $3, false)",
        )
        .bind(s.company)
        .bind(s.producer)
        .bind(s.funrural),
    )
    .await;
    for (purchase_id, amount, status) in [
        (s.spot_purchase, Some(107_173_i64), "withheld"),
        (s.canceled_purchase, Some(20_375), "reverted"),
        (s.pending_purchase, None, "withheld"),
    ] {
        exec(
            pool,
            sqlx::query(
                "INSERT INTO finance.purchase_withholdings
                   (purchase_id, tax_id, name, rate, amount, status)
                 VALUES ($1, $2, 'Funrural', 163, $3, $4)",
            )
            .bind(purchase_id)
            .bind(s.funrural)
            .bind(amount)
            .bind(status),
        )
        .await;
    }
    exec(
        pool,
        sqlx::query(
            "INSERT INTO finance.monthly_withholdings
               (id, company_id, tax_id, month, payee_id, due_on)
             VALUES ($1, $2, $3, '2026-03-01', $4, '2026-04-20')",
        )
        .bind(s.march)
        .bind(s.company)
        .bind(s.funrural)
        .bind(s.government),
    )
    .await;
}

async fn quality(pool: &PgPool, s: &Ids) {
    for (position, name, kind, value, unit, allowed, text) in [
        (
            1_i16,
            "Umidade",
            "maximum",
            Some(Decimal::new(1_400, 2)),
            Some("percent"),
            None,
            None,
        ),
        (2, "Insetos vivos", "yes_no", None, None, Some(false), None),
        (
            3,
            "Tipo de produto",
            "text",
            None,
            None,
            None,
            Some("=Declarado Intacta"),
        ),
    ] {
        exec(
            pool,
            sqlx::query(
                "INSERT INTO finance.quality_standard_items
                   (company_id, product_id, position, name, limit_kind, max_value, unit, allowed,
                    text)
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)",
            )
            .bind(s.company)
            .bind(s.soy)
            .bind(position)
            .bind(name)
            .bind(kind)
            .bind(value)
            .bind(unit)
            .bind(allowed)
            .bind(text),
        )
        .await;
    }
    for (position, name, value, unit) in [
        (1_i16, "Temperatura", Decimal::new(305, 1), "celsius"),
        (2, "Sementes tóxicas", Decimal::ONE, "units"),
    ] {
        exec(
            pool,
            sqlx::query(
                "INSERT INTO finance.contract_quality_items
                   (contract_id, company_id, position, name, limit_kind, max_value, unit)
                 VALUES ($1, $2, $3, $4, 'maximum', $5, $6)",
            )
            .bind(s.sale_contract)
            .bind(s.company)
            .bind(position)
            .bind(name)
            .bind(value)
            .bind(unit),
        )
        .await;
    }
}

async fn brokerages(pool: &PgPool, s: &Ids) {
    for (id, kind, value, due_on, ended_at, created_at, leftover) in [
        (
            s.brokerage,
            "per_sack",
            10_i64,
            Some("2026-06-30"),
            None,
            "2026-03-06T12:30:00Z",
            None,
        ),
        (
            s.ended_brokerage,
            "percentage",
            50,
            None,
            Some("2026-03-06T12:30:00Z"),
            "2026-03-06T12:10:00Z",
            Some("passed"),
        ),
    ] {
        exec(
            pool,
            sqlx::query(
                "INSERT INTO finance.brokerages
                   (id, company_id, contract_id, broker_id, rate_kind, rate_value, due_on,
                    ended_at, created_at, leftover)
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)",
            )
            .bind(id)
            .bind(s.company)
            .bind(s.sale_contract)
            .bind(s.broker)
            .bind(kind)
            .bind(value)
            .bind(due_on.map(day))
            .bind(ended_at.map(at))
            .bind(at(created_at))
            .bind(leftover),
        )
        .await;
    }
    for (id, brokerage_id, origin_id, kind, rate, value, status) in [
        (
            s.commission,
            s.brokerage,
            s.contract_sale,
            "per_sack",
            10_i64,
            Some(1_000_i64),
            "earned",
        ),
        (
            s.canceled_commission,
            s.ended_brokerage,
            s.canceled_sale,
            "percentage",
            50,
            None,
            "canceled",
        ),
    ] {
        exec(
            pool,
            sqlx::query(
                "INSERT INTO finance.commissions
                   (id, company_id, brokerage_id, origin, origin_id, earned_on, rate_kind,
                    rate_value, value, status, created_at)
                 VALUES ($1, $2, $3, 'sale', $4, '2026-03-11', $5, $6, $7, $8, now())",
            )
            .bind(id)
            .bind(s.company)
            .bind(brokerage_id)
            .bind(origin_id)
            .bind(kind)
            .bind(rate)
            .bind(value)
            .bind(status),
        )
        .await;
    }
}

async fn harvest_closings(pool: &PgPool, s: &Ids) {
    exec(
        pool,
        sqlx::query(
            "INSERT INTO finance.harvest_closings
               (id, company_id, harvest_id, closed_at, closed_by, partial, reopened_at,
                reopened_by, reopen_reason)
             VALUES ($1, $3, $4, '2026-04-30T15:00:00Z', $5, false, '2026-05-15T12:00:00Z', $5,
                     'Compra de 200 sc registrada depois do fechamento'),
                    ($2, $3, $4, '2026-05-16T13:30:00Z', $5, true, NULL, NULL, NULL)",
        )
        .bind(s.first_closing)
        .bind(s.second_closing)
        .bind(s.company)
        .bind(s.harvest)
        .bind(s.closer),
    )
    .await;
    exec(
        pool,
        sqlx::query(
            "INSERT INTO finance.harvest_closing_products
               (closing_id, product_id, bought, bought_unpriced, average_purchase_price, sold,
                sold_unpriced, average_sale_price, gain_per_sack, gross_result, to_deliver,
                to_receive, company_stock, uncovered, carried_surplus_quantity,
                carried_surplus_value, surplus_quantity, surplus_price_per_sack, surplus_value,
                surplus_status, surplus_movement_id, surplus_rejection_code, missing_quantity)
             VALUES
               ($1, $3, 240000000, 0, 11550, 240000000, 0, 12025, 475, 1900000, 60000000,
                30000000, 0, 30000000, 0, 0, 20799000, 12000, 4159800, 'recorded', $5, NULL,
                NULL),
               ($1, $4, 6000000, 1500500, 6000, 0, 0, NULL, NULL, NULL, 0, 0, 4500000, 0, 0, 0,
                600000, 5500, 55000, 'rejected', NULL, 'product_not_found', NULL),
               ($2, $3, 252000000, 0, 11600, 260799000, 0, 12030, 430, -12345, 0, 0, 0, 0,
                20799000, 4159800, 0, NULL, 0, NULL, NULL, NULL, 1500500),
               ($2, $4, 0, 0, NULL, 0, 0, NULL, NULL, NULL, 0, 0, 0, 0, 0, 0, 1000000, 5600,
                93333, 'requested', NULL, NULL, NULL)",
        )
        .bind(s.first_closing)
        .bind(s.second_closing)
        .bind(s.soy)
        .bind(s.corn)
        .bind(s.sobra_movement),
    )
    .await;
    exec(
        pool,
        sqlx::query(
            "INSERT INTO finance.harvest_closing_owners
               (closing_id, product_id, owner_id, quantity, owner_group)
             VALUES ($1, $3, NULL, 0, 'house'),
                    ($1, $3, $4, 1105800000, 'house'),
                    ($1, $3, $5, 48000000, 'third_party'),
                    ($2, $3, NULL, 120000, 'house')",
        )
        .bind(s.first_closing)
        .bind(s.second_closing)
        .bind(s.soy)
        .bind(s.producer)
        .bind(s.supplier),
    )
    .await;
    exec(
        pool,
        sqlx::query(
            "INSERT INTO finance.harvest_closing_tickets
               (closing_id, ticket_id, product_id, quantity, second_weighing_at, customer_id)
             VALUES ($1, $2, $3, 12000000, '2026-04-20T14:05:00Z', $4)",
        )
        .bind(s.first_closing)
        .bind(s.sobra_ticket)
        .bind(s.soy)
        .bind(s.buyer),
    )
    .await;
    exec(
        pool,
        sqlx::query(
            "INSERT INTO finance.harvest_closing_refused_tickets
               (closing_id, ticket_id, product_id, quantity, second_weighing_at, left_out)
             VALUES ($1, $2, $3, 8799000, '2026-04-21T10:30:00Z', true)",
        )
        .bind(s.first_closing)
        .bind(s.other_sobra_ticket)
        .bind(s.soy),
    )
    .await;
}

async fn seed(pool: &PgPool) -> Ids {
    let s = Ids::new();
    categories(pool, &s).await;
    accounts(pool, &s).await;
    titles(pool, &s).await;
    transactions(pool, &s).await;
    contracts(pool, &s).await;
    board_prices(pool, &s).await;
    purchases(pool, &s).await;
    sales(pool, &s).await;
    withdrawals(pool, &s).await;
    partner_contracts(pool, &s).await;
    input_purchases(pool, &s).await;
    freights(pool, &s).await;
    withholdings(pool, &s).await;
    brokerages(pool, &s).await;
    quality(pool, &s).await;
    employee_payments(pool, &s).await;
    harvest_closings(pool, &s).await;
    exec(
        pool,
        sqlx::query(
            "INSERT INTO finance.settings
               (company_id, withdrawal_markup_per_sack, drying_cleaning_fee_per_sack,
                buyer_payment_business_days, producer_payment_business_days,
                shareholder_withdrawals_fee_free)
             VALUES ($1, 1000, 250, 2, 3, true)",
        )
        .bind(s.company),
    )
    .await;
    exec(
        pool,
        sqlx::query(
            "INSERT INTO finance.settings_shareholders (company_id, partner_id) VALUES ($1, $2)",
        )
        .bind(s.company)
        .bind(s.producer),
    )
    .await;
    s
}

async fn scenario(pool: &PgPool) -> (Ids, Ids) {
    migrate(pool).await;
    let company = seed(pool).await;
    let other = seed(pool).await;
    (company, other)
}

const ACCOUNTS_HEADER: &str = "Id;Nome;Tipo;Código do banco;Agência;Número da conta;Saldo inicial;\
                               Data do saldo inicial;Criada em;Removida em;Restaurada em";
const TRANSACTIONS_HEADER: &str = "Id;Id da conta;Sentido;Valor;Data;Descrição;Origem;\
                                   Id da origem;Id da categoria;Id do plantio;Criado em;\
                                   Removido em;Pagamento para outra companhia;Motivo do estorno";
const CATEGORIES_HEADER: &str = "Id;Nome;Tipo;Categoria do sistema;Criada em;Removida em";
const TITLES_HEADER: &str = "Id;Tipo;Id do parceiro;Descrição;Id da categoria;Origem;\
                             Id da origem;Id do plantio;Id do pedido de compra;\
                             Criado em;Removido em;Companhia;Id da máquina";
const INSTALLMENTS_HEADER: &str =
    "Id do título;Número;Vencimento;Valor;Valor baixado;Valor estornado";
const SETTLEMENTS_HEADER: &str = "Id;Id do título;Número da parcela;Id da conta;Valor;\
                                  Juros e multa;Desconto;Data da baixa;Criada em;Estornada em;\
                                  Tipo;Id da compensação;Id do cartão;\
                                  Conta de outra companhia;Motivo do estorno;Motivo dos juros ou desconto";
const CARDS_HEADER: &str = "Id;Nome;Tipo;Bandeira;Últimos dígitos;Id da conta do banco;\
                            Criado em;Removido em;Id da conta do cartão;Controlado desde;Limite";
const CARD_TERMS_HEADER: &str = "Id do cartão;A partir do mês;Dia do fechamento;Dia do vencimento";
const CARD_BILLS_HEADER: &str = "Id;Id do cartão;Mês;Fechamento;Vencimento;Total;Pago;Passado para outra fatura;Crédito da fatura anterior;Em aberto;Criada em";
const CARD_ENTRIES_HEADER: &str = "Id;Id do cartão;Tipo;Id do lançamento;Número da parcela;Id da fatura;Valor;Criado em;Estornado em";
const CARD_PAYMENTS_HEADER: &str = "Id;Id da fatura;Data do pagamento;Valor;Id do lançamento da conta;Id do lançamento do cartão;Id do lançamento dos juros;Criado em;Estornado em";
const CARD_LABELS_HEADER: &str = "Id;Nome;Criado em;Removido em";
const CARD_LABEL_USES_HEADER: &str = "Id da compensação;Id do cartão de outra pessoa";
const REIMBURSEMENTS_HEADER: &str =
    "Id;Id do título;Número da parcela;Id do parceiro a reembolsar;Pago em;Criado em;Desfeito em";
const CREDIT_MOVES_HEADER: &str = "Id;Id do crédito;Id da baixa que virou crédito;Tipo;Id da compensação;Id do lançamento;Ids dos comprovantes da devolução;Valor;Data;Criado por;Criado em;Desfeito por;Desfeito em;Motivo de desfazer";
const CONTRACT_ADVANCES_HEADER: &str = "Id;Id do contrato;Id do lançamento;Lançamento já existente;Valor;Data;Observação;Criado por;Criado em;Estornado por;Estornado em;Motivo do estorno";
const ADVANCE_MOVES_HEADER: &str = "Id;Id do adiantamento;Tipo;Id da compensação;Id do lançamento;Valor;Data;Criado por;Criado em;Estornado por;Estornado em;Motivo do estorno";
const REFUNDS_HEADER: &str =
    "Id;Reembolso de;Id da origem;Id do lançamento do cartão;Data;Valor;Criado em;Estornado em";
const INTERCOMPANY_REFUNDS_HEADER: &str = "Id;Id do pagamento;Lado;Outra companhia;Data;Valor;Valor abatido da dívida;Id do reembolso da despesa;Id do lançamento do cartão;Id da compensação;Id da conta gerada;Criado em;Estornado em";
const INTERCOMPANY_SETTLEMENTS_HEADER: &str = "Id;Tipo;Outra companhia;Data;Valor;Motivo;Id da baixa;Id da compensação;Criado em;Estornado em;Motivo do estorno";
const CARD_CARRIES_HEADER: &str = "Id do lançamento da fatura;Id da fatura de origem;Valor";
const CONTRACTS_HEADER: &str = "Id;Tipo;Número;Id do parceiro;Id do produto;Id da safra;\
                                Quantidade (kg);Tipo de preço;Preço por saca;Adicional por saca;\
                                Modalidade de pagamento;Prazo (dias);Data de pagamento;\
                                Entrega de;Entrega até;Observações;Encerrado em;Criado em;\
                                Removido em;Contrato por;Valor do contrato;Preço de cada carga;\
                                Diferença tolerada em;Id de quem tolerou;Falta tolerada (kg ou R$);Tolerância (%);Reaberto em;Id de quem reabriu;Motivo da reabertura;Id de quem removeu;Motivo da remoção";
const FIXATIONS_HEADER: &str =
    "Id;Id do contrato;Quantidade (kg);Preço por saca;Data da fixação;Criada em";
const LINKS_HEADER: &str =
    "Id;Id do contrato de venda;Id do contrato de compra;Quantidade (kg);Criada em";
const PURCHASES_HEADER: &str = "Id;Id do produtor;Id do produto;Quantidade (kg);Data da compra;\
                                Id da safra;Id da lousa;Preço da lousa por saca;\
                                Adicional por saca;Id do contrato;Situação;\
                                Id do movimento do estoque;Motivo da recusa;Criada em;\
                                Competência;Origem da competência;Competência pendente;\
                                Hora da compra;Nota do produtor;Motivo do imposto tirado;\
                                Número da nota de origem";
const PURCHASE_ITEMS_HEADER: &str =
    "Id da compra;Linha;Quantidade (kg);Preço por saca;Id da lousa;Valor";
const SALES_HEADER: &str = "Id;Id do movimento;Tipo do movimento;Id do ticket;Id do comprador;\
                            Id do produto;Quantidade (kg);Data da venda;Aconteceu em;\
                            Id da safra;Preço por saca;Id do contrato;Situação;Criada em";
const SALE_ITEMS_HEADER: &str = "Id da venda;Linha;Quantidade (kg);Preço por saca;Id da fixação;\
                                 Id da lousa;Valor;Id da alocação";
const LEGACY_LINKS_HEADER: &str =
    "Id;Id da alocação;Id da venda;Id da conta;Id da comissão;Criado em";
const SALE_ALLOCATIONS_HEADER: &str = "Id;Id da venda;Id do contrato;Quantidade (kg);Posição;\
                                       Criada em;Criada por;Encerrada em;Encerrada por;\
                                       Motivo do encerramento;Nota da correção";
const WITHDRAWALS_HEADER: &str = "Id;Id do movimento;Id do ticket;Id do produtor;\
                                  Id do produto;Quantidade (kg);Data da retirada;Id da safra;\
                                  Taxa por saca;Valor da taxa;Situação;Criada em;\
                                  Id do contrato de sócio;Ligada ao contrato de sócio em;\
                                  Ligada ao contrato de sócio por;\
                                  Isenta pelo contrato de serviço;\
                                  Quantidade isenta (kg);Quantidade cobrada (kg);\
                                  Isenção da taxa;Quantidade coberta pelo saldo (kg)";
const COMPANY_WITHDRAWALS_HEADER: &str = "Id;Id do movimento;Id do ticket;Id do produto;\
                                          Id da safra;Quantidade (kg);Data da saída;Situação;\
                                          Para quê;Motivo;Id de quem recebeu;Respondido por;\
                                          Respondido em;Criada em";
const SERVICE_CONTRACTS_HEADER: &str = "Id;Número;Id do cliente;Id do produto;Id da safra;\
                                        Quantidade estimada (kg);Base de cobrança;Pagamento;\
                                        Dias de prazo;Vencimento;Período de;Período até;\
                                        Isenta taxa de retirada;Observações;Encerrado em;\
                                        Criado em;Removido em;Isenta até";
const SERVICE_LINES_HEADER: &str =
    "Id do contrato de serviço;Serviço;Cobrança;Preço;Umidade base (%)";
const SERVICE_LINKS_HEADER: &str =
    "Id;Id do contrato de serviço;Id do ticket;Id da medição;Vinculado em;Peso medido (kg)";
const SERVICE_STATEMENTS_HEADER: &str = "Id;Id do contrato de serviço;Data;Id da categoria;\
                                         Total;Situação;Estornada em;Criada em";
const SERVICE_ITEMS_HEADER: &str = "Id da medição;Id do ticket;Ticket;Pesagem em;Serviço;\
                                    Cobrança;Preço;Umidade base (%);Peso cobrado (kg);\
                                    Umidade medida (%);Pontos de umidade;Valor";
const WAIVER_ALLOCATIONS_HEADER: &str = "Id;Id da retirada;Id do contrato de serviço;\
                                         Quantidade isenta (kg);Posição;Criada em;Criada por;\
                                         Encerrada em;Encerrada por;Motivo do encerramento;\
                                         Nota da correção";
const SHORTFALL_CHARGES_HEADER: &str = "Id;Id do contrato de serviço;Id do cliente;Id do produto;\
                                        Quantidade (kg);Quantidade original (kg);Origem;\
                                        Id do ticket;Taxa por saca;Situação;Vencimento;\
                                        Decidida por;Decidida em;Motivo;Id do título;\
                                        Causa do cancelamento;Id do ticket do cancelamento;\
                                        Id da retirada do cancelamento;\
                                        Id do movimento do cancelamento;Criada por;Versão;\
                                        Criada em";
const SHORTFALL_REDUCTIONS_HEADER: &str = "Id;Id da cobrança;Quantidade antes (kg);\
                                           Quantidade depois (kg);Causa;Id do ticket;\
                                           Id da retirada;Id do movimento;Criada em;Criada por";
const SHAREHOLDER_PRICES_HEADER: &str =
    "Id;Id do sócio;Id do produto;Preço por saca;Definido por;Definido em";
const SHAREHOLDER_MARKS_HEADER: &str = "Id;Id da conta;Id do sócio;Marcada por;Marcada em;\
                                        Desmarcada por;Desmarcada em;Motivo para desmarcar";
const SERVICE_ATTACHMENTS_HEADER: &str = "Id;Id do contrato de serviço;Número do contrato;\
                                          Caminho no arquivo;Tipo;Formato;Tamanho em bytes;\
                                          SHA-256;Enviado por;Enviado em;Removido por;\
                                          Removido em;Nome original";
const INPUT_PURCHASES_HEADER: &str = "Id;Id do fornecedor;Nota;Data da compra;Id da categoria;Situação;Id do pedido de compra;Criada em;Frete;Id do frete;Estornada em;Estornada por;Motivo do estorno;Entrada no estoque;Número da nota de origem";
const INPUT_PURCHASE_ITEMS_HEADER: &str = "Id da compra de insumos;Linha;Id do produto;Quantidade (g, mL ou un);Custo;Quilos por embalagem";
const INPUT_RECEIPTS_HEADER: &str = "Id;Id da compra de insumos;Data do recebimento;Motivo do que veio a mais;Recebido por;Criado em;Estornado por;Estornado em;Motivo do estorno";
const INPUT_RECEIPT_ITEMS_HEADER: &str = "Id do recebimento;Id da compra de insumos;Linha;Quantidade (g, mL ou un);A mais (g, mL ou un);Custo";
const INPUT_CLOSINGS_HEADER: &str = "Id;Id da compra de insumos;Linha;Quantidade (g, mL ou un);Custo;Motivo;Encerrado por;Encerrado em;Reaberto por;Reaberto em;Motivo da reabertura";
const BOARD_PRICES_HEADER: &str = "Id;Id do produto;Vale desde;Preço por saca;Criada em";
const FREIGHTS_HEADER: &str = "Id;Id do ticket;Id da transportadora;Condição do frete;\
                               A companhia paga;Forma de cobrança;Tarifa;Medida;\
                               Valor do frete;Vencimento;Valor informado pela transportadora;\
                               Criado em;Removido em";
const SETTINGS_HEADER: &str = "Id da companhia;Acréscimo na compra para retirada (por saca);\
                               Taxa de secagem e limpeza (por saca);\
                               Prazo do comprador (dias úteis);Prazo do produtor (dias úteis);\
                               Prazo da cobrança de isenção (dias úteis);\
                               Retiradas de sócios sem taxa";
const SHAREHOLDERS_HEADER: &str = "Id do sócio";
const WITHHOLDING_TAXES_HEADER: &str = "Id;Nome;Percentual;Retido por padrão;Ativo;\
                                        Id do favorecido;Dia de vencimento;Ajuste do vencimento;\
                                        Criado em;Removido em";
const PRODUCER_WITHHOLDINGS_HEADER: &str = "Id do produtor;Id do imposto;Retido";
const PURCHASE_WITHHOLDINGS_HEADER: &str = "Id da compra;Id do imposto;Nome do imposto;Percentual;\
                                            Valor retido;Situação;Id do título da guia";
const PURCHASE_WITHHOLDING_PARTS_HEADER: &str =
    "Id da compra;Id do imposto;Id do título da guia;Valor retido nesta guia";
const MONTHLY_WITHHOLDINGS_HEADER: &str = "Id;Id do imposto;Mês;Id do favorecido;Vencimento";
const BROKERAGES_HEADER: &str = "Id;Id do contrato;Id do corretor;Tipo de comissão;Comissão;\
                                 Data de pagamento;Encerrada em;Criada em;Percentual sobre;\
                                 O que faltava pagar";
const COMMISSIONS_HEADER: &str = "Id;Id da corretagem;Origem;Id da origem;Ganha em;\
                                  Tipo de comissão;Comissão;Valor;Situação;Estornada em;\
                                  Motivo do estorno";
const COMMISSION_REVERSALS_HEADER: &str = "Id;Id da comissão;Valor estornado;Código do motivo;\
                                           Motivo;Estornada em;Criado por;Criado em;\
                                           Id do Não cobrado;Já tinha algo pago";
const BROKER_DEBITS_HEADER: &str = "Id;Id do corretor;Id da corretagem;Id da comissão;\
                                    Id do estorno;Valor já pago;Criado em";
const BROKER_DEBIT_EVENTS_HEADER: &str = "Id;Id do débito;Ordem;Mudança;Causa;Valor depois da mudança;Id da conta a receber;Motivo;Criado por;Criado em";
const COMMISSION_PAYMENTS_HEADER: &str = "Id da baixa;Id da comissão;Valor";
const QUALITY_STANDARDS_HEADER: &str =
    "Id do produto;Posição;Item;Tipo;Valor máximo;Unidade;Permitido;Texto";
const CONTRACT_QUALITY_ITEMS_HEADER: &str =
    "Id do contrato;Posição;Item;Tipo;Valor máximo;Unidade;Permitido;Texto";
const EMPLOYEE_PAYMENTS_HEADER: &str = "Id;Id do funcionário;Tipo;Mês de referência;Valor;Dias;\
                                        Vencimento;Id da categoria;Observações;Situação;Criado em;\
                                        Lançado automaticamente;Id do lançamento;Valor bruto;\
                                        Descontado do salário;Id do salário do desconto;\
                                        Acréscimos e descontos";
const HARVEST_CLOSINGS_HEADER: &str = "Id do fechamento;Id da safra;Id do produto;Comprado (kg);\
                                       Comprado sem preço (kg);Preço médio de compra por saca;\
                                       Vendido (kg);Vendido sem preço (kg);\
                                       Preço médio de venda por saca;Ganho por saca;\
                                       Resultado bruto;A entregar (kg);A receber (kg);\
                                       Estoque da companhia (kg);\
                                       Falta para cobrir as vendas (kg);Sobra já lançada (kg);\
                                       Valor da sobra já lançada;Sobra técnica (kg);\
                                       Preço da sobra por saca;Valor da sobra;Situação da sobra;\
                                       Id do movimento da sobra;Código da recusa da sobra;\
                                       Parcial;Fechado em;Fechado por;Reaberto em;Reaberto por;\
                                       Motivo da reabertura;Falta entrada (kg)";
const HARVEST_CLOSING_OWNERS_HEADER: &str =
    "Id do fechamento;Id do produto;Id do dono;Quantidade (kg);Grupo";
const HARVEST_CLOSING_TICKETS_HEADER: &str = "Id do fechamento;Id do ticket;Id do produto;\
                                              Quantidade (kg);Data da 2ª pesagem;\
                                              Id do comprador;Continua recusada";
const BARTER_PURCHASES_HEADER: &str = "Id do contrato;Id da compra de insumos;Criada em";
const OFFSETS_HEADER: &str = "Id;Id do contrato;Id da venda;Valor;Data;Criada em;Estornada em;\
                              Finalidade;Motivo;Criada por;Estornada por;Motivo do estorno;Código do motivo;Id da conta a pagar;Conta a pagar;Parcela a pagar;Id da conta a receber;Conta a receber;Parcela a receber;Conta a pagar lançada por;Conta a pagar lançada em";
const CONTRACT_BUYERS_HEADER: &str = "Id do contrato;Id do comprador;Adicionado em";
const PARTNER_CONTRACTS_HEADER: &str = "Id;Número;Id do vendedor;Id do comprador;Id do produto;Id da safra;Quantidade (kg);Preço por saca;Entrega de;Entrega até;Observações;Encerrado em;Encerrado por;Removido em;Removido por;Criado em;Criado por";
const PARTNER_ATTACHMENTS_HEADER: &str = "Id;Id do contrato;Tipo do contrato;Número do contrato;Id da carga;Caminho no arquivo;Tipo;Formato;Tamanho em bytes;SHA-256;Enviado por;Enviado em;Removido por;Removido em";
const CONTRACT_ATTACHMENTS_HEADER: &str = "Id;Id do contrato;Tipo do contrato;Número do contrato;Caminho no arquivo;Tipo;Formato;Tamanho em bytes;SHA-256;Enviado por;Enviado em;Removido por;Removido em;Nome original";
const DOCUMENTS_HEADER: &str = "Id;Tipo;Nome do arquivo;Nome original;Foto tirada em;Descrição;Situação;Possível duplicidade;Chave de acesso;Número;Série;CPF/CNPJ do emitente;Emitente;CPF/CNPJ do destinatário;Data de emissão;Total;Assinatura;Linha digitável;Vencimento;Valor;Beneficiário;CPF/CNPJ do beneficiário ou estabelecimento;Data do pagamento;Banco;Identificador da transação;Estabelecimento;Chave da NFC-e;Origem dos campos;Nota fiscal no sistema;Criado por;Criado em;Eliminado em;Caminho no arquivo;Comprovante da devolução";
const DOCUMENT_LINKS_HEADER: &str = "Id;Id do documento;Destino;Id da conta;Id da baixa;Baixa estornada;Vinculado por;Vinculado em;Desvinculado por;Desvinculado em;Id do pagamento da fatura";
const DOCUMENT_VERSIONS_HEADER: &str = "Id;Id do documento;Número;Atual;Tipo de arquivo;Formato;Tamanho em bytes;SHA-256;Nome original;Foto tirada em;Enviado por;Enviado em;Substituído em;Eliminado em;Caminho no arquivo";

const STATEMENTS_HEADER: &str = "Id;Id da conta;Mês;Formato;Início do período;Fim do período;Saldo do banco;Data do saldo do banco;Saldo informado;Informado por;Informado em;Linhas no arquivo;Enviado por;Enviado em;Guardar até;SHA-256;Tamanho em bytes;Caminho no arquivo";
const STATEMENT_LINES_HEADER: &str =
    "Id;Id do extrato;Posição;Data;Valor;Identificador do banco;Histórico";
const STATEMENT_MATCHES_HEADER: &str = "Id da conciliação;Id do extrato;Id da conta;Mês;Lado;Id da linha ou do lançamento;Conciliada por;Conciliada em";
const ACCOUNT_CLOSES_HEADER: &str = "Id;Id da conta;Mês;Fechada por;Fechada em;Saldo do sistema;Saldo comparado;Origem do saldo comparado;Id do extrato;SHA-256 do extrato;Linhas conciliadas;Reaberta por;Reaberta em;Motivo da reabertura;Causa da reabertura";
const MONTH_CLOSES_HEADER: &str = "Id;Mês;Fechado por;Fechado em;Causa do fechamento;Reaberto por;Reaberto em;Motivo da reabertura;Causa da reabertura";

const MONTH_MARKS_HEADER: &str =
    "Id;Id do fechamento;Mês;Id da nota;Número da nota;Cancelada na SEFAZ em";

fn headers() -> [(&'static str, &'static str); 86] {
    [
        ("financeiro/contas.csv", ACCOUNTS_HEADER),
        ("financeiro/cartoes.csv", CARDS_HEADER),
        ("financeiro/lancamentos.csv", TRANSACTIONS_HEADER),
        ("financeiro/categorias.csv", CATEGORIES_HEADER),
        ("financeiro/titulos.csv", TITLES_HEADER),
        ("financeiro/parcelas.csv", INSTALLMENTS_HEADER),
        ("financeiro/baixas.csv", SETTLEMENTS_HEADER),
        ("financeiro/contratos.csv", CONTRACTS_HEADER),
        ("financeiro/fixacoes.csv", FIXATIONS_HEADER),
        ("financeiro/ligacoes_entre_contratos.csv", LINKS_HEADER),
        ("financeiro/compras.csv", PURCHASES_HEADER),
        ("financeiro/itens_das_compras.csv", PURCHASE_ITEMS_HEADER),
        ("financeiro/vendas.csv", SALES_HEADER),
        ("financeiro/itens_das_vendas.csv", SALE_ITEMS_HEADER),
        (
            "financeiro/alocacoes_das_vendas.csv",
            SALE_ALLOCATIONS_HEADER,
        ),
        (
            "financeiro/vinculos_legados_alocacoes_das_vendas.csv",
            LEGACY_LINKS_HEADER,
        ),
        ("financeiro/retiradas.csv", WITHDRAWALS_HEADER),
        (
            "financeiro/retiradas_da_companhia.csv",
            COMPANY_WITHDRAWALS_HEADER,
        ),
        ("financeiro/compras_de_insumos.csv", INPUT_PURCHASES_HEADER),
        (
            "financeiro/itens_das_compras_de_insumos.csv",
            INPUT_PURCHASE_ITEMS_HEADER,
        ),
        (
            "financeiro/recebimentos_de_insumos.csv",
            INPUT_RECEIPTS_HEADER,
        ),
        (
            "financeiro/itens_dos_recebimentos_de_insumos.csv",
            INPUT_RECEIPT_ITEMS_HEADER,
        ),
        (
            "financeiro/encerramentos_das_compras_de_insumos.csv",
            INPUT_CLOSINGS_HEADER,
        ),
        ("financeiro/lousas.csv", BOARD_PRICES_HEADER),
        ("financeiro/fretes.csv", FREIGHTS_HEADER),
        ("financeiro/configuracoes.csv", SETTINGS_HEADER),
        ("financeiro/impostos_retidos.csv", WITHHOLDING_TAXES_HEADER),
        (
            "financeiro/retencoes_dos_produtores.csv",
            PRODUCER_WITHHOLDINGS_HEADER,
        ),
        (
            "financeiro/retencoes_das_compras.csv",
            PURCHASE_WITHHOLDINGS_HEADER,
        ),
        (
            "financeiro/partes_das_retencoes.csv",
            PURCHASE_WITHHOLDING_PARTS_HEADER,
        ),
        (
            "financeiro/retencoes_mensais.csv",
            MONTHLY_WITHHOLDINGS_HEADER,
        ),
        ("financeiro/corretagens.csv", BROKERAGES_HEADER),
        ("financeiro/comissoes.csv", COMMISSIONS_HEADER),
        (
            "financeiro/estornos_das_comissoes.csv",
            COMMISSION_REVERSALS_HEADER,
        ),
        (
            "financeiro/debitos_dos_corretores.csv",
            BROKER_DEBITS_HEADER,
        ),
        (
            "financeiro/historico_dos_debitos_dos_corretores.csv",
            BROKER_DEBIT_EVENTS_HEADER,
        ),
        (
            "financeiro/comissoes_das_baixas.csv",
            COMMISSION_PAYMENTS_HEADER,
        ),
        (
            "financeiro/padroes_de_classificacao.csv",
            QUALITY_STANDARDS_HEADER,
        ),
        (
            "financeiro/classificacao_dos_contratos.csv",
            CONTRACT_QUALITY_ITEMS_HEADER,
        ),
        (
            "financeiro/pagamentos_a_funcionarios.csv",
            EMPLOYEE_PAYMENTS_HEADER,
        ),
        (
            "financeiro/acrescimos_e_descontos_que_se_repetem.csv",
            "Id do funcionário;A partir de;Nome;Soma ou desconta;Valor;% do bruto;Último mês;Observação",
        ),
        (
            "financeiro/vales_descontados.csv",
            "Id do vale;Id do salário;Mês do salário;Valor",
        ),
        ("financeiro/socios.csv", SHAREHOLDERS_HEADER),
        (
            "financeiro/fechamentos_de_safra.csv",
            HARVEST_CLOSINGS_HEADER,
        ),
        (
            "financeiro/saldos_dos_fechamentos.csv",
            HARVEST_CLOSING_OWNERS_HEADER,
        ),
        (
            "financeiro/tickets_das_sobras.csv",
            HARVEST_CLOSING_TICKETS_HEADER,
        ),
        ("financeiro/trocas.csv", BARTER_PURCHASES_HEADER),
        ("financeiro/compensacoes.csv", OFFSETS_HEADER),
        (
            "financeiro/compradores_dos_contratos.csv",
            CONTRACT_BUYERS_HEADER,
        ),
        (
            "financeiro/contratos_de_socios.csv",
            PARTNER_CONTRACTS_HEADER,
        ),
        (
            "financeiro/contratos_de_servico.csv",
            SERVICE_CONTRACTS_HEADER,
        ),
        (
            "financeiro/linhas_dos_contratos_de_servico.csv",
            SERVICE_LINES_HEADER,
        ),
        (
            "financeiro/tickets_dos_contratos_de_servico.csv",
            SERVICE_LINKS_HEADER,
        ),
        ("financeiro/medicoes.csv", SERVICE_STATEMENTS_HEADER),
        ("financeiro/itens_das_medicoes.csv", SERVICE_ITEMS_HEADER),
        (
            "financeiro/alocacoes_de_isencao_das_retiradas.csv",
            WAIVER_ALLOCATIONS_HEADER,
        ),
        (
            "financeiro/cobrancas_de_isencao_excedida.csv",
            SHORTFALL_CHARGES_HEADER,
        ),
        (
            "financeiro/reducoes_das_cobrancas_de_isencao.csv",
            SHORTFALL_REDUCTIONS_HEADER,
        ),
        (
            "financeiro/socios_precos_de_referencia.csv",
            SHAREHOLDER_PRICES_HEADER,
        ),
        (
            "financeiro/socios_contas_pagas_em_nome.csv",
            SHAREHOLDER_MARKS_HEADER,
        ),
        ("financeiro/fechamento_dos_cartoes.csv", CARD_TERMS_HEADER),
        ("financeiro/faturas_dos_cartoes.csv", CARD_BILLS_HEADER),
        (
            "financeiro/lancamentos_das_faturas.csv",
            CARD_ENTRIES_HEADER,
        ),
        (
            "financeiro/pagamentos_das_faturas.csv",
            CARD_PAYMENTS_HEADER,
        ),
        (
            "financeiro/saldos_passados_entre_faturas.csv",
            CARD_CARRIES_HEADER,
        ),
        ("financeiro/reembolsos.csv", REFUNDS_HEADER),
        (
            "financeiro/reembolsos_entre_companhias.csv",
            INTERCOMPANY_REFUNDS_HEADER,
        ),
        (
            "financeiro/acertos_entre_companhias.csv",
            INTERCOMPANY_SETTLEMENTS_HEADER,
        ),
        (
            "financeiro/cartoes_de_outras_pessoas.csv",
            CARD_LABELS_HEADER,
        ),
        (
            "financeiro/pagos_com_cartao_de_outra_pessoa.csv",
            CARD_LABEL_USES_HEADER,
        ),
        ("financeiro/contas_a_reembolsar.csv", REIMBURSEMENTS_HEADER),
        (
            "financeiro/movimentos_dos_creditos_de_clientes.csv",
            CREDIT_MOVES_HEADER,
        ),
        (
            "financeiro/adiantamentos_dos_contratos.csv",
            CONTRACT_ADVANCES_HEADER,
        ),
        (
            "financeiro/movimentos_dos_adiantamentos.csv",
            ADVANCE_MOVES_HEADER,
        ),
        (
            "financeiro/anexos_dos_contratos.csv",
            CONTRACT_ATTACHMENTS_HEADER,
        ),
        (
            "financeiro/anexos_dos_contratos_de_socios.csv",
            PARTNER_ATTACHMENTS_HEADER,
        ),
        (
            "financeiro/anexos_dos_contratos_de_servico.csv",
            SERVICE_ATTACHMENTS_HEADER,
        ),
        ("financeiro/documentos.csv", DOCUMENTS_HEADER),
        ("financeiro/documentos_vinculos.csv", DOCUMENT_LINKS_HEADER),
        (
            "financeiro/documentos_versoes.csv",
            DOCUMENT_VERSIONS_HEADER,
        ),
        ("financeiro/extratos.csv", STATEMENTS_HEADER),
        ("financeiro/linhas_dos_extratos.csv", STATEMENT_LINES_HEADER),
        ("financeiro/conciliacoes.csv", STATEMENT_MATCHES_HEADER),
        (
            "financeiro/fechamentos_das_contas.csv",
            ACCOUNT_CLOSES_HEADER,
        ),
        ("financeiro/fechamentos_dos_meses.csv", MONTH_CLOSES_HEADER),
        (
            "financeiro/alteracoes_apos_o_fechamento.csv",
            MONTH_MARKS_HEADER,
        ),
    ]
}

fn with_header(header: &str, rows: Vec<String>) -> String {
    let mut lines = vec![header.to_string()];
    lines.extend(rows);
    csv(&lines)
}

fn expected(s: &Ids) -> Vec<(String, String)> {
    let rows: [Vec<String>; 86] = [
        vec![
            format!(
                "{};Banco do Brasil;Banco;001;1234-5;98765-0;10000,00;01/03/2026;\
                 01/03/2026 09:10;;25/03/2026 11:00",
                s.bank
            ),
            format!(
                "{};Caixa da balança;Caixa;;;;-50,50;01/03/2026;01/03/2026 09:11;\
                 20/03/2026 10:00;",
                s.cash
            ),
        ],
        vec![format!(
            "{};Cartão da fazenda;Débito;Visa;0042;{};01/03/2026 09:12;;;;",
            s.card, s.bank
        )],
        vec![
            format!(
                "{};{};Saída;250,00;02/03/2026;\"Conta de luz; \"\"março\"\"\";Manual;;{};{};\
                 02/03/2026 09:00;;;",
                s.light, s.bank, s.energy, s.planting
            ),
            format!(
                "{};{};Saída;100,00;03/03/2026;Transferência entre contas;Transferência;{};;;\
                 03/03/2026 09:00;;;",
                s.transfer_out, s.bank, s.transfer
            ),
            format!(
                "{};{};Entrada;100,00;03/03/2026;Transferência entre contas;Transferência;{};;;\
                 03/03/2026 09:00;;;",
                s.transfer_in, s.cash, s.transfer
            ),
            format!(
                "{};{};Entrada;50,00;04/03/2026;Depósito;Manual;;{};;04/03/2026 09:00;\
                 04/03/2026 09:30;;",
                s.deposit, s.bank, s.old_income
            ),
            format!(
                "{};{};Saída;40005,00;05/04/2026;Compra de grão em 05/03/2026;Baixa;{};;;\
                 05/04/2026 10:00;;;",
                s.settled, s.bank, s.paid
            ),
            format!(
                "{};{};Saída;1000,00;06/04/2026;Compra de grão em 05/03/2026;Baixa;{};;;\
                 06/04/2026 10:00;07/04/2026 09:00;;",
                s.undone, s.bank, s.reversed
            ),
        ],
        vec![
            format!(
                "{};Compra de soja;Despesa;Compra de grão;01/03/2026 09:00;",
                s.grain_purchase
            ),
            format!(
                "{};Venda de grão;Receita;Venda de grão;01/03/2026 09:01;",
                s.grain_sale
            ),
            format!(
                "{};Taxa de secagem e limpeza;Receita;Taxa de secagem e limpeza;\
                 01/03/2026 09:02;",
                s.fee
            ),
            format!("{};Frete;Despesa;Frete;01/03/2026 09:03;", s.freight),
            format!("{};Energia;Despesa;;01/03/2026 09:04;", s.energy),
            format!(
                "{};'=Receitas antigas;Receita;;01/03/2026 09:05;02/03/2026 12:30",
                s.old_income
            ),
        ],
        vec![
            format!(
                "{};A pagar;{};Compra de grão em 05/03/2026;{};Compra de grão;{};;;05/03/2026 09:00;;;",
                s.payable, s.producer, s.grain_purchase, s.spot_purchase
            ),
            format!(
                "{};A pagar;{};Energia de março;{};Manual;;{};{};06/03/2026 09:00;\
                 06/03/2026 10:00;;{}",
                s.manual, s.supplier, s.energy, s.planting, s.purchase_request, s.machine
            ),
            format!(
                "{};A receber;{};Taxa de secagem e limpeza;{};Retirada;{};;;14/03/2026 09:00;;;",
                s.receivable, s.producer, s.fee, s.charged
            ),
        ],
        vec![
            format!("{};1;05/04/2026;40000,00;40000,00;0,00", s.payable),
            format!("{};2;05/05/2026;25750,00;0,00;0,00", s.payable),
            format!("{};1;31/03/2026;350,00;0,00;0,00", s.manual),
            format!("{};1;14/03/2026;125,00;0,00;0,00", s.receivable),
        ],
        vec![
            format!(
                "{};{};1;{};40000,00;10,00;5,00;05/04/2026;05/04/2026 10:00;;Pagamento;;{};;;",
                s.paid, s.payable, s.bank, s.card
            ),
            format!(
                "{};{};2;{};1000,00;0,00;0,00;06/04/2026;06/04/2026 10:00;07/04/2026 09:00;\
                 Pagamento;;;;;",
                s.reversed, s.payable, s.bank
            ),
        ],
        vec![
            format!(
                "{};Venda;004/2026;{};{};{};60000;A fixar;;;Por fixação;0;;01/03/2026;\
                 30/06/2026;'- entregar em Paranaguá;;06/03/2026 09:00;;Quantidade de sacas;;;;;;;;;;;",
                s.sale_contract, s.buyer, s.soy, s.harvest
            ),
            format!(
                "{};Compra;;{};{};{};30000;Preço fixo;125,00;;A prazo;30;;01/03/2026;30/04/2026;;\
                 01/04/2026 09:00;06/03/2026 09:01;;Quantidade de sacas;;;;;;;;;;;",
                s.purchase_contract, s.producer, s.soy, s.harvest
            ),
            format!(
                "{};Compra;CT-7781;{};{};{};6000,5;A fixar;;1,50;A prazo;;15/07/2026;01/05/2026;\
                 31/05/2026;;;06/03/2026 09:02;07/03/2026 09:00;Quantidade de sacas;;;;;;;;;;;",
                s.removed_contract, s.producer, s.soy, s.harvest
            ),
        ],
        vec![format!(
            "{};{};3000;140,00;10/03/2026;10/03/2026 09:00",
            s.fixation, s.sale_contract
        )],
        vec![format!(
            "{};{};{};30000;08/03/2026 09:00",
            s.link, s.sale_contract, s.purchase_contract
        )],
        vec![
            format!(
                "{};{};{};30000;05/03/2026;{};{};130,00;1,50;;Precificada;{};;05/03/2026 09:00;03/2026;Data da compra;;23:30;Com nota;;4821",
                s.spot_purchase, s.producer, s.soy, s.harvest, s.lousa, s.purchase_movement
            ),
            format!(
                "{};{};{};6000;07/03/2026;{};;;;{};Cancelada;;\
                 O produtor não tinha mais essa quantidade no estoque.;07/03/2026 09:00;03/2026;Data da compra;;;;;",
                s.canceled_purchase, s.producer, s.soy, s.harvest, s.purchase_contract
            ),
            format!(
                "{};{};{};1;08/03/2026;;;;;;Sem preço;;;08/03/2026 09:00;03/2026;Data da compra;;;;;",
                s.pending_purchase, s.producer, s.soy
            ),
        ],
        vec![
            format!("{};1;30000;131,50;{};65750,00", s.spot_purchase, s.lousa),
            format!("{};1;6000;125,00;;12500,00", s.canceled_purchase),
            format!("{};1;1;;;", s.pending_purchase),
        ],
        vec![
            format!(
                "{};{};Saída;{};{};{};6000;11/03/2026;11/03/2026 22:30:00;{};;{};Pendente;\
                 11/03/2026 22:31",
                s.contract_sale,
                s.sale_movement,
                s.sale_ticket,
                s.buyer,
                s.soy,
                s.harvest,
                s.sale_contract
            ),
            format!(
                "{};{};Transferência;;{};{};600;13/03/2026;13/03/2026 12:00:00;{};;;Precificada;\
                 13/03/2026 12:01",
                s.producer_sale, s.transfer_movement, s.producer, s.soy, s.harvest
            ),
            format!(
                "{};{};Saída;;;{};1,5;15/03/2026;15/03/2026 09:00:00;;139,00;;Cancelada;\
                 15/03/2026 09:01",
                s.canceled_sale, s.exit_movement, s.soy
            ),
        ],
        vec![
            format!(
                "{};1;3000;140,00;{};;7000,00;{}",
                s.contract_sale, s.fixation, s.sale_allocation
            ),
            format!("{};2;3000;;;;;{}", s.contract_sale, s.sale_allocation),
            format!(
                "{};1;600;141,00;;{};1410,00;",
                s.producer_sale, s.later_lousa
            ),
        ],
        vec![format!(
            "{};{};{};6000;1;11/03/2026 19:32;;;;;",
            s.sale_allocation, s.contract_sale, s.sale_contract
        )],
        Vec::new(),
        vec![
            format!(
                "{};{};{};{};{};3000;14/03/2026;{};2,50;125,00;Taxa definida;14/03/2026 09:00;{};14/03/2026 10:00;{};;0;3000;Sócio;",
                s.charged,
                s.withdrawal_movement,
                s.withdrawal_ticket,
                s.producer,
                s.soy,
                s.harvest,
                s.partner_contract,
                s.partner_member
            ),
            format!(
                "{};{};;{};{};600;15/03/2026;;;;Sem taxa;15/03/2026 09:00;;;;;0;240;;240",
                s.uncharged, s.other_withdrawal_movement, s.producer, s.soy
            ),
        ],
        vec![format!(
            "{};{};;{};;1,5;15/03/2026;Com motivo;Doação;Festa da comunidade;{};;\
             16/03/2026 09:00;15/03/2026 09:01",
            s.company_withdrawal, s.exit_movement, s.soy, s.producer
        )],
        vec![
            format!(
                "{};{};NF 123;16/03/2026;{};Registrada;{};16/03/2026 09:00;150,00;;;;;Na compra;4821",
                s.supplies, s.supplier, s.energy, s.purchase_request
            ),
            format!(
                "{};{};;17/03/2026;{};Desfeita;;17/03/2026 09:00;;;;;;Na compra;",
                s.reverted_supplies, s.supplier, s.energy
            ),
        ],
        vec![
            format!("{};1;{};2000000;12000,00;20,5", s.supplies, s.diesel),
            format!("{};2;{};40;496,00;", s.supplies, s.bolt),
            format!("{};1;{};5;0,00;", s.reverted_supplies, s.bolt),
        ],
        Vec::new(),
        Vec::new(),
        Vec::new(),
        vec![
            format!(
                "{};{};05/03/2026 08:00:30;130,00;05/03/2026 08:00",
                s.lousa, s.soy
            ),
            format!(
                "{};{};05/03/2026 08:00:45;131,00;05/03/2026 08:00",
                s.later_lousa, s.soy
            ),
        ],
        vec![
            format!(
                "{};{};{};CIF;Sim;Por tonelada;30,00;18,25;547,50;20/03/2026;;\
                 12/03/2026 09:00;",
                s.per_ton, s.sale_ticket, s.carrier
            ),
            format!(
                "{};;{};FOB;Não;;;;;;450,00;12/03/2026 09:05;13/03/2026 09:00",
                s.informed, s.carrier
            ),
            format!(
                "{};;{};CIF;Sim;Valor fixo;800,00;;800,00;25/03/2026;;12/03/2026 09:10;",
                s.fixed, s.carrier
            ),
        ],
        vec![format!("{};10,00;2,50;2;3;;Sim", s.company)],
        vec![
            format!(
                "{};Funrural;1,63;Sim;Sim;{};20;Antecipa para o dia útil anterior;\
                 01/03/2026 09:00;",
                s.funrural, s.government
            ),
            format!(
                "{};Senar;0,2;Não;Não;{};31;Mantém o dia;01/03/2026 09:05;02/03/2026 09:00",
                s.senar, s.government
            ),
        ],
        vec![format!("{};{};Não", s.producer, s.funrural)],
        vec![
            format!(
                "{};{};Funrural;1,63;1071,73;Retida;",
                s.spot_purchase, s.funrural
            ),
            format!(
                "{};{};Funrural;1,63;203,75;Revertida;",
                s.canceled_purchase, s.funrural
            ),
            format!(
                "{};{};Funrural;1,63;;Retida;",
                s.pending_purchase, s.funrural
            ),
        ],
        Vec::new(),
        vec![format!(
            "{};{};03/2026;{};20/04/2026",
            s.march, s.funrural, s.government
        )],
        vec![
            format!(
                "{};{};{};Por saca;0,10;30/06/2026;;06/03/2026 09:30;;",
                s.brokerage, s.sale_contract, s.broker
            ),
            format!(
                "{};{};{};Percentual;0,5;;06/03/2026 09:30;06/03/2026 09:10;Valor bruto;\
                 Passado ao novo corretor",
                s.ended_brokerage, s.sale_contract, s.broker
            ),
        ],
        vec![
            format!(
                "{};{};Venda;{};11/03/2026;Por saca;0,10;10,00;Ganha;;",
                s.commission, s.brokerage, s.contract_sale
            ),
            format!(
                "{};{};Venda;{};11/03/2026;Percentual;0,5;;Cancelada;;",
                s.canceled_commission, s.ended_brokerage, s.canceled_sale
            ),
        ],
        vec![],
        vec![],
        vec![],
        vec![],
        vec![
            format!("{};1;Umidade;Máximo;14;%;;", s.soy),
            format!("{};2;Insetos vivos;Sim/não;;;Não;", s.soy),
            format!("{};3;Tipo de produto;Texto;;;;'=Declarado Intacta", s.soy),
        ],
        vec![
            format!("{};1;Temperatura;Máximo;30,5;°C;;", s.sale_contract),
            format!("{};2;Sementes tóxicas;Máximo;1;unidades;;", s.sale_contract),
        ],
        vec![
            format!(
                "{};{};Diária;09/2026;450,00;4,5;05/10/2026;{};Colheita;Registrado;\
                 01/10/2026 09:00;Não;;;;;",
                s.daily_wage, s.employee, s.energy
            ),
            format!(
                "{};{};Salário;09/2026;2500,00;;05/10/2026;{};;Cancelado;01/10/2026 09:00;Sim;{};;;;",
                s.canceled_salary, s.employee, s.energy, s.canceled_salary
            ),
        ],
        vec![
            format!("{};09/2026;Plano;Desconta;50,00;;12/2026;", s.employee),
            format!("{};09/2026;Bônus;Soma;;7,5;;Metas", s.employee),
        ],
        Vec::new(),
        vec![s.producer.to_string()],
        vec![
            format!(
                "{};{};{};240000;0;115,50;240000;0;120,25;4,75;19000,00;60000;30000;0;30000;0;\
                 0,00;20799;120,00;41598,00;Lançada no estoque;{};;Não;30/04/2026 12:00;{};\
                 15/05/2026 09:00;{};Compra de 200 sc registrada depois do fechamento;",
                s.first_closing, s.harvest, s.soy, s.sobra_movement, s.closer, s.closer
            ),
            format!(
                "{};{};{};6000;1500,5;60,00;0;0;;;;0;0;4500;0;0;0,00;600;55,00;550,00;\
                 Recusada pelo estoque;;product_not_found;Não;30/04/2026 12:00;{};\
                 15/05/2026 09:00;{};Compra de 200 sc registrada depois do fechamento;",
                s.first_closing, s.harvest, s.corn, s.closer, s.closer
            ),
            format!(
                "{};{};{};252000;0;116,00;260799;0;120,30;4,30;-123,45;0;0;0;0;20799;41598,00;\
                 0;;0,00;;;;Sim;16/05/2026 10:30;{};;;;1500,5",
                s.second_closing, s.harvest, s.soy, s.closer
            ),
            format!(
                "{};{};{};0;0;;0;0;;;;0;0;0;0;0;0,00;1000;56,00;933,33;Aguardando o estoque;;;\
                 Sim;16/05/2026 10:30;{};;;;",
                s.second_closing, s.harvest, s.corn, s.closer
            ),
        ],
        vec![
            format!("{};{};;0;Da casa", s.first_closing, s.soy),
            format!(
                "{};{};{};1105800;Da casa",
                s.first_closing, s.soy, s.producer
            ),
            format!(
                "{};{};{};48000;Terceiros",
                s.first_closing, s.soy, s.supplier
            ),
            format!("{};{};;120;Da casa", s.second_closing, s.soy),
        ],
        vec![
            format!(
                "{};{};{};12000;20/04/2026 11:05;{};Não",
                s.first_closing, s.sobra_ticket, s.soy, s.buyer
            ),
            format!(
                "{};{};{};8799;21/04/2026 07:30;;Deixada de fora",
                s.first_closing, s.other_sobra_ticket, s.soy
            ),
        ],
        Vec::new(),
        Vec::new(),
        Vec::new(),
        vec![format!(
            "{};001/2026;{};{};{};{};60000;130,00;01/03/2026;31/05/2026;Retirada pela Trading;\
             20/03/2026 09:00;{};;;01/03/2026 09:00;{}",
            s.partner_contract,
            s.producer,
            s.buyer,
            s.soy,
            s.harvest,
            s.partner_member,
            s.partner_member
        )],
        Vec::new(),
        Vec::new(),
        Vec::new(),
        Vec::new(),
        Vec::new(),
        Vec::new(),
        Vec::new(),
        Vec::new(),
        Vec::new(),
        Vec::new(),
        Vec::new(),
        Vec::new(),
        Vec::new(),
        Vec::new(),
        Vec::new(),
        Vec::new(),
        Vec::new(),
        Vec::new(),
        Vec::new(),
        Vec::new(),
        Vec::new(),
        Vec::new(),
        Vec::new(),
        Vec::new(),
        Vec::new(),
        Vec::new(),
        Vec::new(),
        Vec::new(),
        Vec::new(),
        Vec::new(),
        Vec::new(),
        Vec::new(),
        Vec::new(),
        Vec::new(),
        Vec::new(),
        Vec::new(),
    ];
    headers()
        .into_iter()
        .zip(rows)
        .map(|((path, header), rows)| (path.to_string(), with_header(header, rows)))
        .collect()
}

fn expected_file(s: &Ids, path: &str) -> String {
    expected(s)
        .into_iter()
        .find(|(name, _)| name == path)
        .unwrap()
        .1
}

async fn assert_files(pool: &PgPool, s: &Ids, paths: &[&str]) {
    let files = export_company(pool, s.company).await.unwrap();
    for path in paths {
        assert_eq!(file(&files, path), expected_file(s, path), "{path}");
    }
}

#[sqlx::test(migrations = false)]
async fn exports_the_accounts_with_their_bank_details_and_the_removed_ones(pool: PgPool) {
    let (company, _) = scenario(&pool).await;

    assert_files(&pool, &company, &["financeiro/contas.csv"]).await;
}

#[sqlx::test(migrations = false)]
async fn exports_the_cards_with_their_last_digits(pool: PgPool) {
    let (company, _) = scenario(&pool).await;

    assert_files(&pool, &company, &["financeiro/cartoes.csv"]).await;
}

#[sqlx::test(migrations = false)]
async fn exports_the_transactions_with_a_transfer_between_accounts_and_the_settlements_ones(
    pool: PgPool,
) {
    let (company, _) = scenario(&pool).await;

    assert_files(&pool, &company, &["financeiro/lancamentos.csv"]).await;
}

#[sqlx::test(migrations = false)]
async fn exports_the_categories_with_the_system_ones_and_the_removed_ones(pool: PgPool) {
    let (company, _) = scenario(&pool).await;

    assert_files(&pool, &company, &["financeiro/categorias.csv"]).await;
}

#[sqlx::test(migrations = false)]
async fn exports_the_titles_with_their_installments_and_settlements(pool: PgPool) {
    let (company, _) = scenario(&pool).await;

    assert_files(
        &pool,
        &company,
        &[
            "financeiro/titulos.csv",
            "financeiro/parcelas.csv",
            "financeiro/baixas.csv",
        ],
    )
    .await;
}

#[sqlx::test(migrations = false)]
async fn exports_the_contracts_with_their_fixations_and_links(pool: PgPool) {
    let (company, _) = scenario(&pool).await;

    assert_files(
        &pool,
        &company,
        &[
            "financeiro/contratos.csv",
            "financeiro/fixacoes.csv",
            "financeiro/ligacoes_entre_contratos.csv",
        ],
    )
    .await;
}

#[sqlx::test(migrations = false)]
async fn exports_the_purchases_with_their_spot_price_items_and_refusal(pool: PgPool) {
    let (company, _) = scenario(&pool).await;

    assert_files(
        &pool,
        &company,
        &["financeiro/compras.csv", "financeiro/itens_das_compras.csv"],
    )
    .await;
}

#[sqlx::test(migrations = false)]
async fn exports_the_sales_with_their_items(pool: PgPool) {
    let (company, _) = scenario(&pool).await;

    assert_files(
        &pool,
        &company,
        &["financeiro/vendas.csv", "financeiro/itens_das_vendas.csv"],
    )
    .await;
}

#[sqlx::test(migrations = false)]
async fn exports_the_withdrawals_with_their_fee(pool: PgPool) {
    let (company, _) = scenario(&pool).await;

    assert_files(&pool, &company, &["financeiro/retiradas.csv"]).await;
}

#[sqlx::test(migrations = false)]
async fn exports_the_grain_that_left_without_a_buyer_and_why(pool: PgPool) {
    let (company, _) = scenario(&pool).await;

    assert_files(&pool, &company, &["financeiro/retiradas_da_companhia.csv"]).await;
}

#[sqlx::test(migrations = false)]
async fn exports_the_input_purchases_with_their_items_in_the_smallest_unit(pool: PgPool) {
    let (company, _) = scenario(&pool).await;

    assert_files(
        &pool,
        &company,
        &[
            "financeiro/compras_de_insumos.csv",
            "financeiro/itens_das_compras_de_insumos.csv",
        ],
    )
    .await;
}

#[sqlx::test(migrations = false)]
async fn exports_what_came_and_what_will_not_come_of_an_input_purchase(pool: PgPool) {
    let (company, _) = scenario(&pool).await;
    let (receipt, closing, person) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
    let sql = format!(
        "INSERT INTO finance.input_receipts
           (id, company_id, input_purchase_id, received_on, excess_reason, received_by, created_at,
            undone_at, undone_by, undo_reason)
         VALUES ('{receipt}', '{company}', '{purchase}', '2026-03-18', 'Veio a mais', '{person}',
                 '2026-03-18T12:00:00Z', '2026-03-19T12:00:00Z', '{person}', 'Lançado errado');
         INSERT INTO finance.input_receipt_items
           (input_receipt_id, input_purchase_id, line, quantity, excess, cost)
         VALUES ('{receipt}', '{purchase}', 1, 2100000, 100000, 400000);
         INSERT INTO finance.input_purchase_closings
           (id, company_id, input_purchase_id, line, quantity, cost, reason, closed_by, closed_at,
            reopened_at, reopened_by, reopen_reason)
         VALUES ('{closing}', '{company}', '{purchase}', 2, 40, 49600, 'Acabou no fornecedor',
                 '{person}', '2026-03-20T12:00:00Z', '2026-03-21T12:00:00Z', '{person}',
                 'Vai chegar');
         UPDATE finance.input_purchases
         SET awaits_delivery = true, undone_at = '2026-03-22T12:00:00Z', undone_by = '{person}',
             undo_reason = 'Lançada em dobro'
         WHERE id = '{purchase}'",
        company = company.company,
        purchase = company.supplies,
    );
    sqlx::raw_sql(sqlx::AssertSqlSafe(sql))
        .execute(&pool)
        .await
        .unwrap();

    let files = export_company(&pool, company.company).await.unwrap();

    let purchase = company.supplies;
    for (path, row) in [
        (
            "financeiro/recebimentos_de_insumos.csv",
            format!(
                "{receipt};{purchase};18/03/2026;Veio a mais;{person};18/03/2026 09:00;{person};\
                 19/03/2026 09:00;Lançado errado"
            ),
        ),
        (
            "financeiro/itens_dos_recebimentos_de_insumos.csv",
            format!("{receipt};{purchase};1;2100000;100000;4000,00"),
        ),
        (
            "financeiro/encerramentos_das_compras_de_insumos.csv",
            format!(
                "{closing};{purchase};2;40;496,00;Acabou no fornecedor;{person};20/03/2026 09:00;\
                 {person};21/03/2026 09:00;Vai chegar"
            ),
        ),
        (
            "financeiro/compras_de_insumos.csv",
            format!("150,00;;22/03/2026 09:00;{person};Lançada em dobro;Na chegada;4821"),
        ),
    ] {
        let text = file(&files, path);
        assert!(text.contains(&row), "{path}: {text}");
    }
}

#[sqlx::test(migrations = false)]
async fn exports_the_withheld_taxes_the_producer_settings_the_purchase_copies_and_the_months(
    pool: PgPool,
) {
    let (company, _) = scenario(&pool).await;

    assert_files(
        &pool,
        &company,
        &[
            "financeiro/impostos_retidos.csv",
            "financeiro/retencoes_dos_produtores.csv",
            "financeiro/retencoes_das_compras.csv",
            "financeiro/retencoes_mensais.csv",
        ],
    )
    .await;
}

#[sqlx::test(migrations = false)]
async fn the_export_ties_each_withheld_amount_to_its_guide(pool: PgPool) {
    let (company, _) = scenario(&pool).await;
    for made in [
        sqlx::query(
            "UPDATE finance.titles SET origin = 'monthly_withholding', origin_id = $1
             WHERE id = $2",
        )
        .bind(company.march)
        .bind(company.manual),
        sqlx::query(
            "UPDATE finance.purchase_withholdings SET guide_title_id = $1 WHERE purchase_id = $2",
        )
        .bind(company.manual)
        .bind(company.spot_purchase),
        sqlx::query(
            "INSERT INTO finance.purchase_withholding_parts
               (purchase_id, tax_id, guide_title_id, amount)
             SELECT purchase_id, tax_id, $1, 3260 FROM finance.purchase_withholdings
             WHERE purchase_id = $2",
        )
        .bind(company.manual)
        .bind(company.spot_purchase),
    ] {
        exec(&pool, made).await;
    }

    let files = export_company(&pool, company.company).await.unwrap();

    let path = "financeiro/retencoes_das_compras.csv";
    let on_its_guide = format!("1071,73;Retida;{}", company.manual);
    assert_eq!(
        file(&files, path),
        expected_file(&company, path).replace("1071,73;Retida;", &on_its_guide)
    );
    let parts = file(&files, "financeiro/partes_das_retencoes.csv");
    assert!(
        parts.contains(&company.spot_purchase.to_string()),
        "{parts}"
    );
    assert!(
        parts.contains(&format!("{};32,60", company.manual)),
        "{parts}"
    );
}

#[sqlx::test(migrations = false)]
async fn exports_the_quality_standards_and_the_sale_contracts_items(pool: PgPool) {
    let (company, _) = scenario(&pool).await;

    assert_files(
        &pool,
        &company,
        &[
            "financeiro/padroes_de_classificacao.csv",
            "financeiro/classificacao_dos_contratos.csv",
        ],
    )
    .await;
}

#[sqlx::test(migrations = false)]
async fn exports_the_board_prices_to_the_second_they_take_effect(pool: PgPool) {
    let (company, _) = scenario(&pool).await;

    assert_files(&pool, &company, &["financeiro/lousas.csv"]).await;
}

#[sqlx::test(migrations = false)]
async fn exports_the_freights_with_their_payment_and_the_removed_ones(pool: PgPool) {
    let (company, _) = scenario(&pool).await;

    assert_files(&pool, &company, &["financeiro/fretes.csv"]).await;
}

#[sqlx::test(migrations = false)]
async fn exports_the_settings(pool: PgPool) {
    let (company, _) = scenario(&pool).await;

    assert_files(
        &pool,
        &company,
        &["financeiro/configuracoes.csv", "financeiro/socios.csv"],
    )
    .await;
}

#[sqlx::test(migrations = false)]
async fn exports_the_employee_payments_with_the_days_of_a_daily_wage(pool: PgPool) {
    let (company, _) = scenario(&pool).await;

    assert_files(
        &pool,
        &company,
        &[
            "financeiro/pagamentos_a_funcionarios.csv",
            "financeiro/acrescimos_e_descontos_que_se_repetem.csv",
        ],
    )
    .await;
}

#[sqlx::test(migrations = false)]
async fn exports_every_part_of_an_advance_and_never_its_mark(pool: PgPool) {
    let (company, other) = scenario(&pool).await;
    let [advance, own, next] = [(); 3].map(|()| Uuid::now_v7());
    for (id, kind, month, amount) in [
        (own, "salary", "2026-11-01", 1_i64),
        (next, "salary", "2026-12-01", 219_999),
        (advance, "advance", "2026-11-01", 380_000),
    ] {
        sqlx::query(
            "INSERT INTO finance.employee_payments
               (id, company_id, employee_id, kind, reference_month, amount, due_on, category_id,
                status, created_at, origin, origin_id, deducted_from, deducted_amount)
             VALUES ($1, $2, $3, $4, $5, $6, $5, $7, 'registered', $8,
                     CASE WHEN $4 = 'salary' THEN 'scheduled_salary' ELSE 'manual' END,
                     CASE WHEN $4 = 'salary' THEN $1 END,
                     CASE WHEN $4 = 'advance' THEN $9 END,
                     CASE WHEN $4 = 'advance' THEN 299999 END)",
        )
        .bind(id)
        .bind(company.company)
        .bind(company.employee)
        .bind(kind)
        .bind(day(month))
        .bind(amount)
        .bind(company.energy)
        .bind(at("2026-11-10T12:00:00Z"))
        .bind(own)
        .execute(&pool)
        .await
        .unwrap();
    }
    sqlx::query(
        "INSERT INTO finance.salary_advance_parts (company_id, advance_id, salary_id, amount)
         VALUES ($1, $2, $2, 380000), ($1, $2, $3, 80001)",
    )
    .bind(company.company)
    .bind(advance)
    .bind(next)
    .execute(&pool)
    .await
    .unwrap();

    let path = "financeiro/vales_descontados.csv";
    let header = "Id do vale;Id do salário;Mês do salário;Valor";
    assert_eq!(
        file(&export_company(&pool, company.company).await.unwrap(), path),
        format!(
            "{BOM}{header}\r\n{advance};{own};11/2026;2999,99\r\n\
             {advance};{next};12/2026;800,01\r\n"
        )
    );
    assert_eq!(
        file(&export_company(&pool, other.company).await.unwrap(), path),
        format!("{BOM}{header}\r\n")
    );
}

#[sqlx::test(migrations = false)]
async fn exports_the_harvest_closings_with_their_sobra_balances_and_tickets(pool: PgPool) {
    let (company, _) = scenario(&pool).await;

    assert_files(
        &pool,
        &company,
        &[
            "financeiro/fechamentos_de_safra.csv",
            "financeiro/saldos_dos_fechamentos.csv",
            "financeiro/tickets_das_sobras.csv",
        ],
    )
    .await;
}

#[sqlx::test(migrations = false)]
async fn exports_every_file_in_order_with_only_the_company_data(pool: PgPool) {
    let (company, other) = scenario(&pool).await;

    let own = contents(export_company(&pool, company.company).await.unwrap());
    let theirs = contents(export_company(&pool, other.company).await.unwrap());

    assert_eq!(own, expected(&company));
    assert_eq!(theirs, expected(&other));
    for id in other.all() {
        let id = id.to_string();
        assert!(own.iter().all(|(_, text)| !text.contains(&id)), "{id}");
    }
}

#[sqlx::test(migrations = false)]
async fn counts_the_installments_and_the_owners_and_tickets_of_the_closings_of_one_company(
    pool: PgPool,
) {
    let (company, _) = scenario(&pool).await;

    let own = count_export_rows(&pool, company.company).await.unwrap();
    let nobodys = count_export_rows(&pool, Uuid::now_v7()).await.unwrap();

    assert_eq!((own, nobodys), (10, 0));
}

#[sqlx::test(migrations = false)]
async fn a_company_without_finance_data_gets_its_header_only_files_and_the_default_settings(
    pool: PgPool,
) {
    scenario(&pool).await;
    let company = Uuid::now_v7();

    let files = contents(export_company(&pool, company).await.unwrap());

    assert_eq!(
        files,
        headers()
            .map(|(path, header)| {
                let mut lines = vec![header.to_string()];
                if path == "financeiro/configuracoes.csv" {
                    lines.push(format!("{company};10,00;;;;;Não"));
                }
                (path.to_string(), csv(&lines))
            })
            .to_vec()
    );
}

#[sqlx::test(migrations = false)]
async fn a_company_that_never_saved_its_settings_exports_what_get_answers(pool: PgPool) {
    let (company, _) = scenario(&pool).await;
    sqlx::query("DELETE FROM finance.settings WHERE company_id = $1")
        .bind(company.company)
        .execute(&pool)
        .await
        .unwrap();
    let answered =
        SettingsRepository::get(&PgSettingsRepository::new(pool.clone()), company.company)
            .await
            .unwrap();

    let files = export_company(&pool, company.company).await.unwrap();

    assert_eq!(
        (
            answered.withdrawal_markup_per_sack(),
            answered.drying_cleaning_fee_per_sack()
        ),
        (1_000, None)
    );
    assert_eq!(
        file(&files, "financeiro/configuracoes.csv"),
        with_header(
            SETTINGS_HEADER,
            vec![format!("{};10,00;;;;;Não", company.company)]
        )
    );
}

#[sqlx::test(migrations = false)]
async fn exports_many_transactions_across_pages_once_each_in_id_order(pool: PgPool) {
    let (company, other) = scenario(&pool).await;
    let rows = 2_500;
    for s in [&company, &other] {
        sqlx::query(
            "INSERT INTO finance.transactions
               (id, company_id, account_id, direction, amount, occurred_on, description, origin,
                category_id, created_at)
             SELECT gen_random_uuid(), $1, $2, 'out', n, '2026-04-10', 'Tarifa ' || n, 'manual',
                    $3, '2026-04-10T12:00:00Z'
             FROM generate_series(1, $4::int) AS n",
        )
        .bind(s.company)
        .bind(s.bank)
        .bind(s.energy)
        .bind(rows)
        .execute(&pool)
        .await
        .unwrap();
    }
    let stored: Vec<Uuid> =
        sqlx::query_scalar("SELECT id FROM finance.transactions WHERE company_id = $1 ORDER BY id")
            .bind(company.company)
            .fetch_all(&pool)
            .await
            .unwrap();

    let files = export_company(&pool, company.company).await.unwrap();

    let ids = first_column(&file(&files, "financeiro/lancamentos.csv"));
    assert_eq!(ids.len(), 6 + rows as usize);
    assert_eq!(ids, stored.iter().map(Uuid::to_string).collect::<Vec<_>>());
    let again = export_company(&pool, company.company).await.unwrap();
    assert_eq!(
        file(&again, "financeiro/lancamentos.csv"),
        file(&files, "financeiro/lancamentos.csv")
    );
}

#[sqlx::test(migrations = false)]
async fn reads_every_file_from_one_snapshot_even_while_the_finance_changes(pool: PgPool) {
    let (company, _) = scenario(&pool).await;
    let before = contents(export_company(&pool, company.company).await.unwrap());
    let mut writer = pool.begin().await.unwrap();
    sqlx::query("LOCK TABLE finance.settings IN ACCESS EXCLUSIVE MODE")
        .execute(&mut *writer)
        .await
        .unwrap();
    let export = tokio::spawn({
        let pool = pool.clone();
        let company = company.company;
        async move { export_company(&pool, company).await }
    });

    tokio::time::timeout(std::time::Duration::from_secs(30), async {
        loop {
            let waiting: bool = sqlx::query_scalar(
                "SELECT EXISTS (
                   SELECT 1 FROM pg_locks
                   WHERE NOT granted AND relation = 'finance.settings'::regclass)",
            )
            .fetch_one(&pool)
            .await
            .unwrap();
            if waiting {
                break;
            }
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
    sqlx::query("UPDATE finance.accounts SET name = 'Outro nome' WHERE company_id = $1")
        .bind(company.company)
        .execute(&mut *writer)
        .await
        .unwrap();
    sqlx::query("UPDATE finance.settings SET withdrawal_markup_per_sack = 1 WHERE company_id = $1")
        .bind(company.company)
        .execute(&mut *writer)
        .await
        .unwrap();
    writer.commit().await.unwrap();

    let files = contents(export.await.unwrap().unwrap());

    assert_eq!(files, before);
    let current = contents(export_company(&pool, company.company).await.unwrap());
    assert_ne!(current, before);
}

mod paging;
mod values;

#[test]
fn a_settlement_is_typed_by_its_offset_purpose() {
    use super::settlement_type;

    let typed = |kind: &str, purpose: Option<&str>, title_kind: &str| {
        settlement_type(kind, purpose, title_kind).unwrap()
    };
    assert_eq!(typed("payment", None, "payable"), "Pagamento");
    assert_eq!(typed("intercompany", None, "payable"), "Pagamento");
    for (purpose, receivable, payable) in [
        ("barter", "Compensação na troca", "Compensação na troca"),
        ("encontro", "Encontro de contas", "Encontro de contas"),
        ("not_charged", "Não cobrado", "Não cobrado"),
        (
            "creditor_forgave",
            "Perdoado pelo credor",
            "Perdoado pelo credor",
        ),
        (
            "intercompany_not_charged",
            "Não cobrado entre companhias",
            "Não cobrado entre companhias",
        ),
        (
            "intercompany_offset",
            "Encontro entre companhias",
            "Encontro entre companhias",
        ),
        ("reversal", "Estorno", "Estorno"),
        (
            "transaction_link",
            "Recebido por lançamento",
            "Pago por lançamento",
        ),
        (
            "ledger",
            "Conta corrente de sócios",
            "Conta corrente de sócios",
        ),
        (
            "credit_use",
            "Crédito do cliente usado",
            "Crédito do cliente usado",
        ),
        (
            "contract_advance",
            "Adiantamento de contrato",
            "Adiantamento de contrato",
        ),
    ] {
        assert_eq!(typed("offset", Some(purpose), "receivable"), receivable);
        assert_eq!(typed("offset", Some(purpose), "payable"), payable);
    }
}

#[test]
fn an_unknown_purpose_or_an_offset_without_one_fails_the_export() {
    use super::settlement_type;

    assert!(settlement_type("offset", Some("waiver"), "receivable").is_err());
    assert!(settlement_type("offset", None, "receivable").is_err());
}

#[test]
fn every_purpose_of_the_domain_has_an_export_label() {
    use crate::enterprise::value_objects::offset_purpose::OffsetPurpose;

    for purpose in OffsetPurpose::ALL {
        assert!(
            super::ExportPurpose::parse(purpose.as_str()).is_ok(),
            "{purpose:?}"
        );
    }
}
