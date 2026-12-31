use shared_kernel::events::ActionPerformed;
use shared_kernel::{Caller, RepositoryError};
use sqlx::PgPool;
use uuid::Uuid;

use super::company_data_repository::PgCompanyDataRepository;
use super::export::export_company;
use super::repositories as pg_repositories;
use super::shareholder_repository::PgShareholderRepository;
use super::testing::migrate;
use crate::application::repositories::traits::company_data_repository::CompanyDataRepository;
use crate::application::repositories::traits::shareholder_repository::{
    LIVE_MARK_KEY, ShareholderRepository,
};
use crate::application::repositories::traits::unit_of_work::{Changes, Stored};
use crate::application::usecases::Repositories;
use crate::application::usecases::fixtures::{date, inbox};
use crate::application::usecases::shareholder::fixtures::Shareholders;
use crate::enterprise::entities::intercompany_payment::IntercompanyPayment;
use crate::enterprise::entities::intercompany_refund::IntercompanyRefund;
use crate::enterprise::entities::settlement::{Settlement, SettlementDraft};
use crate::enterprise::entities::shareholder_bill_mark::ShareholderBillMark;
use crate::enterprise::entities::shareholder_reference_price::ShareholderReferencePrice;
use crate::enterprise::entities::title::Title;
use crate::enterprise::value_objects::contract_kind::ContractKind;
use crate::enterprise::value_objects::title_kind::TitleKind;
use crate::enterprise::value_objects::title_origin::{TitleOrigin, TitleOriginKind};

fn audited() -> Changes {
    Changes::audited(ActionPerformed::new(
        &Caller::system(None),
        "finance.test",
        "test",
        Uuid::now_v7(),
    ))
}

async fn mirror(pool: &PgPool, kit: &Shareholders) -> Repositories {
    let repositories = pg_repositories(pool);
    let (contracts, transactions, advances, moves) = {
        let state = kit.kit.store.state();
        (
            state.contracts.clone(),
            state.transactions.clone(),
            state.contract_advances.clone(),
            state.contract_advance_moves.clone(),
        )
    };
    let (accounts, categories, titles, settlements, marks, prices) = {
        let state = kit.kit.store.state();
        (
            state.accounts.clone(),
            state.categories.clone(),
            state.titles.clone(),
            state.settlements.clone(),
            state.shareholder_marks.clone(),
            state.shareholder_prices.clone(),
        )
    };
    let mut first = audited();
    first.accounts = accounts.into_iter().map(Stored::New).collect();
    first.categories = categories.into_iter().map(Stored::New).collect();
    assert!(repositories.unit_of_work.commit(first).await.unwrap());
    let mut second = audited();
    second.titles = titles.into_iter().map(Stored::New).collect();
    second.settlements = settlements.into_iter().map(Stored::New).collect();
    second.shareholder.reference_prices = prices;
    second.contracts = contracts.into_iter().map(Stored::New).collect();
    second.transactions = transactions.into_iter().map(Stored::New).collect();
    assert!(repositories.unit_of_work.commit(second).await.unwrap());
    let mut third = audited();
    third.contract_advances = advances.into_iter().map(Stored::New).collect();
    assert!(repositories.unit_of_work.commit(third).await.unwrap());
    let mut fourth = audited();
    fourth.contract_advance_moves = moves.into_iter().map(Stored::New).collect();
    assert!(repositories.unit_of_work.commit(fourth).await.unwrap());
    for mark in marks {
        let mut inserted = audited();
        inserted
            .shareholder
            .bill_marks
            .push(Stored::New(mark.clone()));
        assert!(repositories.unit_of_work.commit(inserted).await.unwrap());
        if !mark.is_live() {
            let mut unmarked = audited();
            unmarked.shareholder.bill_marks.push(Stored::Changed(mark));
            assert!(repositories.unit_of_work.commit(unmarked).await.unwrap());
        }
    }
    for partner in [kit.magno, kit.clovis] {
        sqlx::query(
            "INSERT INTO finance.settings_shareholders (company_id, partner_id) VALUES ($1, $2)",
        )
        .bind(kit.kit.company_id)
        .bind(partner)
        .execute(pool)
        .await
        .unwrap();
    }
    repositories
}

async fn purchase(pool: &PgPool, kit: &Shareholders) -> Uuid {
    let id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO finance.purchases
           (id, company_id, producer_id, product_id, quantity, purchased_on, status, created_at)
         VALUES ($1, $2, $3, $4, 152485500, '2026-09-16', 'priced', now())",
    )
    .bind(id)
    .bind(kit.kit.company_id)
    .bind(kit.magno)
    .bind(kit.kit.corn.id)
    .execute(pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO finance.purchase_items (purchase_id, line, quantity, price_per_sack, value)
         VALUES ($1, 1, 152485500, 6000, 15248550)",
    )
    .bind(id)
    .execute(pool)
    .await
    .unwrap();
    let tax = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO finance.withholding_taxes
           (id, company_id, name, rate, withheld_by_default, active, payee_id, due_day,
            created_at)
         VALUES ($1, $2, 'Funrural', 163, true, true, $3, 20, now())",
    )
    .bind(tax)
    .bind(kit.kit.company_id)
    .bind(kit.kit.government)
    .execute(pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO finance.purchase_withholdings (purchase_id, tax_id, name, rate, amount, status)
         VALUES ($1, $2, 'Funrural', 163, 248550, 'withheld')",
    )
    .bind(id)
    .bind(tax)
    .execute(pool)
    .await
    .unwrap();
    id
}

fn reversed_settlement(kit: &Shareholders, title: &Title, amount: i64) -> Settlement {
    let mut settlement = Settlement::new(SettlementDraft {
        company_id: title.company_id(),
        title_id: title.id(),
        installment_number: 1,
        account_id: kit.account,
        amount,
        interest: 0,
        discount: 0,
        settled_on: date("2026-08-20"),
    })
    .unwrap();
    settlement.remove("Lançada em duplicidade.");
    settlement
}

#[sqlx::test(migrations = false)]
async fn the_position_reads_the_lines_the_totals_and_the_purchase_breakdown(pool: PgPool) {
    migrate(&pool).await;
    let kit = Shareholders::new();
    let purchase_id = Uuid::now_v7();
    let corn_payable = kit.title(
        TitleKind::Payable,
        Some(kit.magno),
        TitleOrigin::Purchase(purchase_id),
        15_000_000,
    );
    kit.title(
        TitleKind::Payable,
        Some(kit.magno),
        TitleOrigin::EmployeePayment(Uuid::now_v7()),
        9_000,
    );
    let paid_to_him = kit.open_payable(kit.magno, 4_000);
    kit.settle(&paid_to_him, 4_000, 0, 0, "2026-10-01");
    for origin in [
        TitleOrigin::Withdrawal(Uuid::now_v7()),
        TitleOrigin::ServiceStatement(Uuid::now_v7()),
        TitleOrigin::WaiverShortfallCharge(Uuid::now_v7()),
    ] {
        kit.title(TitleKind::Receivable, Some(kit.magno), origin, 7_000);
    }
    let quirera = kit.open_receivable(kit.magno, 2_500);
    let bill = kit.title(
        TitleKind::Payable,
        Some(kit.kit.supplier),
        TitleOrigin::Manual,
        10_000,
    );
    kit.settle(&bill, 6_000, 500, 0, "2026-08-01");
    kit.settle(&bill, 3_000, 0, 200, "2026-08-10");
    let reversed = reversed_settlement(&kit, &bill, 1_000);
    kit.kit.store.seed(|state| state.settlements.push(reversed));
    let mark = kit.mark(&bill, kit.magno);
    let unmarked_bill = kit.paid_bill(7_000);
    let mut unmarked = kit.mark(&unmarked_bill, kit.magno);
    unmarked.unmark(kit.clerk, "Engano").unwrap();
    kit.kit.store.seed(|state| {
        state
            .shareholder_marks
            .retain(|stored| stored.id() != unmarked.id());
        state.shareholder_marks.push(unmarked.clone());
    });
    kit.price(kit.magno, 5_000);
    let current = kit.price(kit.magno, 6_000);
    let other_company = Uuid::now_v7();
    let repositories = mirror(&pool, &kit).await;
    sqlx::query("UPDATE finance.titles SET origin_id = $2 WHERE id = $1")
        .bind(corn_payable.id())
        .bind(purchase(&pool, &kit).await)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO finance.settings_shareholders (company_id, partner_id) VALUES ($1, $2)",
    )
    .bind(other_company)
    .bind(kit.magno)
    .execute(&pool)
    .await
    .unwrap();

    let snapshot = repositories
        .shareholders
        .position(kit.kit.company_id, Some(kit.magno), 500)
        .await
        .unwrap();

    assert_eq!(snapshot.shareholder_ids, [kit.magno]);
    let lines = snapshot.lines_of(kit.magno);
    assert_eq!(lines.open_payables.count, 1);
    assert_eq!(lines.open_payables.total, 15_000_000);
    let payable = &lines.open_payables.items[0];
    assert_eq!(payable.title_id, corn_payable.id());
    assert_eq!(payable.origin, TitleOriginKind::Purchase);
    assert_eq!(payable.category_name.as_deref(), Some("Energia"));
    assert_eq!(payable.next_due_on, Some(date("2026-09-30")));
    assert_eq!(
        (payable.amount, payable.settled_amount, payable.open_amount),
        (15_000_000, 0, 15_000_000)
    );
    let breakdown = payable.purchase.as_ref().unwrap();
    assert_eq!(breakdown.occurred_on, date("2026-09-16"));
    assert_eq!(
        (breakdown.gross_value, breakdown.withheld),
        (15_248_550, 248_550)
    );
    assert_eq!(
        lines
            .open_receivables
            .items
            .iter()
            .map(|line| line.title_id)
            .collect::<Vec<_>>(),
        [quirera.id()]
    );
    assert_eq!(lines.open_receivables.total, 2_500);
    assert_eq!(lines.paid_bills.count, 1);
    let paid = &lines.paid_bills.items[0];
    assert_eq!(paid.mark_id, mark.id());
    assert_eq!(paid.payee_id, Some(kit.kit.supplier));
    assert_eq!(paid.paid_amount, 9_300);
    assert_eq!(paid.last_settled_on, Some(date("2026-08-10")));
    assert_eq!(lines.paid_bills.total, 9_300);
    assert_eq!(snapshot.prices.len(), 1);
    assert_eq!(snapshot.prices[0].id(), current.id());
    assert_eq!(snapshot.prices[0].price_per_sack(), 6_000);
}

async fn insert_payment(pool: &PgPool, payment: &IntercompanyPayment) {
    let (expense, account) = (payment.expense(), payment.account());
    sqlx::query(
        "INSERT INTO finance.intercompany_payments
           (id, expense_company_id, settlement_id, payable_title_id, account_company_id,
            account_id, transaction_id, receivable_title_id, expense_company_name,
            account_company_name, account_name, description, net_amount, settled_on, created_by,
            created_at, deleted_at, deleted_by)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, 'Fazenda Exemplo', 'Cerealista Exemplo',
                 'Conta Exemplo', 'Peças', $9, $10, $11, now(), $12, $13)",
    )
    .bind(payment.id())
    .bind(expense.map(|side| side.company_id))
    .bind(expense.map(|side| side.settlement_id))
    .bind(expense.map(|side| side.payable_title_id))
    .bind(account.map(|side| side.company_id))
    .bind(account.map(|side| side.account_id))
    .bind(account.map(|side| side.transaction_id))
    .bind(account.map(|side| side.receivable_title_id))
    .bind(payment.net_amount())
    .bind(payment.settled_on())
    .bind(payment.created_by())
    .bind(payment.reversal().map(|reversal| reversal.deleted_at))
    .bind(payment.reversal().map(|reversal| reversal.deleted_by))
    .execute(pool)
    .await
    .unwrap();
}

/// The refund of a payment the other company's account made for this one.
async fn insert_refund(pool: &PgPool, refund: &IntercompanyRefund) {
    let (expense, account) = (refund.expense.unwrap(), refund.account.unwrap());
    sqlx::query(
        "INSERT INTO finance.intercompany_payments
           (id, expense_company_id, settlement_id, payable_title_id, account_company_id,
            account_id, transaction_id, receivable_title_id, expense_company_name,
            account_company_name, account_name, description, net_amount, settled_on, created_by,
            created_at)
         VALUES ($1, $2, gen_random_uuid(), gen_random_uuid(), $3, gen_random_uuid(),
                 gen_random_uuid(), gen_random_uuid(), 'Cerealista Exemplo', 'Fazenda Exemplo',
                 'Cartão Exemplo', 'Peças', $4, $5, gen_random_uuid(), now())",
    )
    .bind(refund.payment_id)
    .bind(expense.company_id)
    .bind(account.company_id)
    .bind(refund.amount)
    .bind(refund.refunded_on)
    .execute(pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO finance.intercompany_refunds
           (id, payment_id, amount, reduced_amount, payroll, refunded_on, expense_company_id,
            expense_refund_id, expense_receivable_id, account_company_id, account_transaction_id,
            account_payable_id, created_by, created_at, reversed_by, reversed_at)
         VALUES ($1, $2, $3, 0, false, $4, $5, $6, $7, $8, $9, $10, $11, now(), $12, $13)",
    )
    .bind(refund.id)
    .bind(refund.payment_id)
    .bind(refund.amount)
    .bind(refund.refunded_on)
    .bind(expense.company_id)
    .bind(expense.refund_id)
    .bind(expense.receivable_id)
    .bind(account.company_id)
    .bind(account.transaction_id)
    .bind(account.payable_id)
    .bind(refund.created_by)
    .bind(refund.reversal.map(|reversal| reversal.reversed_by))
    .bind(refund.reversal.map(|reversal| reversal.reversed_at))
    .execute(pool)
    .await
    .unwrap();
}

#[sqlx::test(migrations = false)]
async fn what_each_company_owes_is_what_is_open_and_not_undone_as_in_the_fakes(pool: PgPool) {
    migrate(&pool).await;
    let kit = Shareholders::new();
    let (farm, other, gone) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
    let (partly, _) = kit.paid_for(farm, 10_000);
    kit.settle(&partly, 4_000, 0, 0, "2026-10-01");
    kit.refund_kept_by(farm, 700);
    kit.paid_for(other, 300);
    let (paid, _) = kit.paid_for(other, 900);
    kit.settle(&paid, 900, 0, 0, "2026-10-01");
    let (_, reversed) = kit.paid_for(farm, 2_000);
    let (_, undone) = kit.refund_kept_by(farm, 5_000);
    let (_, purged) = kit.paid_for(gone, 3_000);
    kit.kit.store.seed(|state| {
        for payment in &mut state.intercompany_payments {
            if payment.id() == reversed.id() {
                payment.reverse(kit.clerk, chrono::Utc::now());
            }
        }
        for refund in &mut state.intercompany_refunds {
            if refund.id == undone.id {
                refund.reverse(kit.clerk);
            }
        }
    });
    let repositories = mirror(&pool, &kit).await;
    let (payments, refunds) = {
        let state = kit.kit.store.state();
        (
            state.intercompany_payments.clone(),
            state.intercompany_refunds.clone(),
        )
    };
    for payment in &payments {
        insert_payment(&pool, payment).await;
    }
    for refund in &refunds {
        insert_refund(&pool, refund).await;
    }
    let company_id = kit.kit.company_id;
    let owed = async |repositories: &Repositories, company_id: Uuid| {
        repositories
            .shareholders
            .owed_by_companies(company_id)
            .await
            .unwrap()
    };

    let mut expected = vec![(farm, 6_700), (other, 300), (gone, 3_000)];
    expected.sort();
    assert_eq!(owed(&repositories, company_id).await, expected);
    assert_eq!(owed(&kit.kit.repositories, company_id).await, expected);
    assert!(owed(&repositories, farm).await.is_empty());

    sqlx::query(
        "UPDATE finance.intercompany_payments
         SET expense_company_id = NULL, settlement_id = NULL, payable_title_id = NULL
         WHERE id = $1",
    )
    .bind(purged.id())
    .execute(&pool)
    .await
    .unwrap();
    expected.retain(|(company, _)| *company != gone);
    assert_eq!(owed(&repositories, company_id).await, expected);
}

#[sqlx::test(migrations = false)]
async fn each_list_stops_at_its_limit_and_its_total_covers_every_line(pool: PgPool) {
    migrate(&pool).await;
    let kit = Shareholders::new();
    for amount in [100, 200, 300] {
        kit.open_payable(kit.magno, amount);
    }
    let repositories = mirror(&pool, &kit).await;

    let limited = repositories
        .shareholders
        .position(kit.kit.company_id, None, 2)
        .await
        .unwrap();
    let totals_only = repositories
        .shareholders
        .position(kit.kit.company_id, None, 0)
        .await
        .unwrap();

    let lines = limited.lines_of(kit.magno);
    assert_eq!(lines.open_payables.items.len(), 2);
    assert_eq!(lines.open_payables.count, 3);
    assert_eq!(lines.open_payables.total, 600);
    assert!(lines.open_payables.truncated());
    let totals = totals_only.lines_of(kit.magno);
    assert!(totals.open_payables.items.is_empty());
    assert_eq!(totals.open_payables.total, 600);
    assert_eq!(limited.shareholder_ids.len(), 2);
}

#[sqlx::test(migrations = false)]
async fn the_postgres_answer_matches_the_fakes(pool: PgPool) {
    migrate(&pool).await;
    let kit = Shareholders::new();
    kit.open_payable(kit.magno, 1_500);
    kit.open_receivable(kit.clovis, 700);
    kit.title(
        TitleKind::Receivable,
        Some(kit.clovis),
        TitleOrigin::ContractShortfall(Uuid::now_v7()),
        450_000,
    );
    kit.title(
        TitleKind::Receivable,
        Some(kit.clovis),
        TitleOrigin::BrokerDebit(Uuid::now_v7()),
        5_000,
    );
    let bill = kit.paid_bill(2_000);
    kit.mark(&bill, kit.clovis);
    let advance = kit.advance(ContractKind::Purchase, kit.magno, 2_000);
    kit.give_back(&advance, 500);
    kit.advance(ContractKind::Purchase, kit.magno, 300);
    let spent = kit.advance(ContractKind::Purchase, kit.magno, 700);
    kit.give_back(&spent, 700);
    kit.advance(ContractKind::Sale, kit.clovis, 900);
    kit.kit.store.seed(|state| state.contracts[0].close());
    let repositories = mirror(&pool, &kit).await;

    let fake = kit
        .kit
        .repositories
        .shareholders
        .position(kit.kit.company_id, None, 500)
        .await
        .unwrap();
    let postgres = repositories
        .shareholders
        .position(kit.kit.company_id, None, 500)
        .await
        .unwrap();

    for partner in [kit.magno, kit.clovis] {
        let (fake, postgres) = (fake.lines_of(partner), postgres.lines_of(partner));
        assert_eq!(fake.open_payables, postgres.open_payables);
        assert_eq!(fake.open_receivables, postgres.open_receivables);
        assert_eq!(fake.paid_bills.total, postgres.paid_bills.total);
        assert_eq!(fake.paid_bills.count, postgres.paid_bills.count);
        assert_eq!(fake.advances, postgres.advances);
    }
    assert_eq!(
        postgres.lines_of(kit.clovis).open_receivables.total,
        455_700
    );
    let advances = postgres.lines_of(kit.magno).advances;
    assert_eq!((advances.total, advances.count), (1_800, 2));
    for limit in [0, 1] {
        let cut = repositories
            .shareholders
            .position(kit.kit.company_id, None, limit)
            .await
            .unwrap()
            .lines_of(kit.magno)
            .advances;
        assert_eq!((cut.total, cut.count), (1_800, 2));
        assert_eq!(cut.items, advances.items[..limit]);
    }
}

#[sqlx::test(migrations = false)]
async fn another_companys_title_or_mark_never_shows(pool: PgPool) {
    migrate(&pool).await;
    let kit = Shareholders::new();
    let other = Shareholders::new();
    other.open_payable(kit.magno, 5_000);
    let other_bill = other.paid_bill(1_000);
    other.mark(&other_bill, kit.magno);
    other.price(kit.magno, 7_000);
    other.advance(ContractKind::Purchase, kit.magno, 2_000);
    mirror(&pool, &other).await;
    let repositories = mirror(&pool, &kit).await;

    let snapshot = repositories
        .shareholders
        .position(kit.kit.company_id, Some(kit.magno), 500)
        .await
        .unwrap();

    let lines = snapshot.lines_of(kit.magno);
    assert!(lines.open_payables.items.is_empty());
    assert!(lines.paid_bills.items.is_empty());
    assert_eq!(lines.advances.total, 0);
    assert!(snapshot.prices.is_empty());
    assert!(
        repositories
            .shareholders
            .live_mark_of_title(kit.kit.company_id, other_bill.id())
            .await
            .unwrap()
            .is_none()
    );
}

#[sqlx::test(migrations = false)]
async fn a_mark_cannot_name_another_companys_title(pool: PgPool) {
    migrate(&pool).await;
    let kit = Shareholders::new();
    let other = Shareholders::new();
    let foreign = other.paid_bill(1_000);
    mirror(&pool, &other).await;

    let inserted = sqlx::query(
        "INSERT INTO finance.shareholder_bill_marks
           (id, company_id, title_id, partner_id, marked_by, marked_at)
         VALUES ($1, $2, $3, $4, $5, now())",
    )
    .bind(Uuid::now_v7())
    .bind(kit.kit.company_id)
    .bind(foreign.id())
    .bind(kit.magno)
    .bind(kit.clerk)
    .execute(&pool)
    .await;

    let error = inserted.unwrap_err();
    assert!(
        error
            .as_database_error()
            .is_some_and(|database| database.is_foreign_key_violation()),
        "{error}"
    );
}

#[sqlx::test(migrations = false)]
async fn a_reference_price_is_never_updated(pool: PgPool) {
    migrate(&pool).await;
    let kit = Shareholders::new();
    let price = kit.price(kit.magno, 6_000);
    mirror(&pool, &kit).await;

    let updated = sqlx::query(
        "UPDATE finance.shareholder_reference_prices SET price_per_sack = 1 WHERE id = $1",
    )
    .bind(price.id())
    .execute(&pool)
    .await;

    let error = updated.unwrap_err();
    assert_eq!(
        error
            .as_database_error()
            .and_then(|database| database.code())
            .as_deref(),
        Some("23001"),
        "{error}"
    );
    let stored: i64 = sqlx::query_scalar(
        "SELECT price_per_sack FROM finance.shareholder_reference_prices WHERE id = $1",
    )
    .bind(price.id())
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(stored, 6_000);
}

#[sqlx::test(migrations = false)]
async fn two_marks_of_one_title_at_the_same_time_leave_one(pool: PgPool) {
    migrate(&pool).await;
    let kit = Shareholders::new();
    let bill = kit.paid_bill(1_000);
    let repositories = mirror(&pool, &kit).await;
    let commit = |partner_id: Uuid| {
        let repositories = repositories.clone();
        let company_id = kit.kit.company_id;
        let (title_id, clerk) = (bill.id(), kit.clerk);
        async move {
            let mut changes = audited();
            changes
                .shareholder
                .bill_marks
                .push(Stored::New(ShareholderBillMark::new(
                    company_id, title_id, partner_id, clerk,
                )));
            repositories.unit_of_work.commit(changes).await
        }
    };

    let (one, other) = tokio::join!(commit(kit.magno), commit(kit.clovis));

    let results = [one, other];
    assert_eq!(results.iter().filter(|result| result.is_ok()).count(), 1);
    assert!(results.iter().any(|result| matches!(
        result,
        Err(RepositoryError::Conflict(name)) if name == LIVE_MARK_KEY
    )));
    let live: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM finance.shareholder_bill_marks WHERE unmarked_at IS NULL",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(live, 1);
}

#[sqlx::test(migrations = false)]
async fn an_unmark_writes_once_and_keeps_the_row(pool: PgPool) {
    migrate(&pool).await;
    let kit = Shareholders::new();
    let bill = kit.paid_bill(1_000);
    let mut mark = kit.mark(&bill, kit.magno);
    let repositories = mirror(&pool, &kit).await;
    mark.unmark(kit.clerk, "Conta era da empresa").unwrap();
    let unmark = || {
        let mut changes = audited();
        changes
            .shareholder
            .bill_marks
            .push(Stored::Changed(mark.clone()));
        changes
    };

    repositories.unit_of_work.commit(unmark()).await.unwrap();
    let again = repositories.unit_of_work.commit(unmark()).await;

    assert!(matches!(
        again,
        Err(RepositoryError::Conflict(name)) if name == "finance.shareholder_bill_marks"
    ));
    let (reason, by): (Option<String>, Option<Uuid>) = sqlx::query_as(
        "SELECT unmark_reason, unmarked_by FROM finance.shareholder_bill_marks WHERE id = $1",
    )
    .bind(mark.id())
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(reason.as_deref(), Some("Conta era da empresa"));
    assert_eq!(by, Some(kit.clerk));
    let read = PgShareholderRepository::new(pool.clone());
    assert!(
        read.live_mark(kit.kit.company_id, mark.id())
            .await
            .unwrap()
            .is_none()
    );
}

#[sqlx::test(migrations = false)]
async fn the_company_purge_takes_the_prices_and_the_marks_before_the_titles(pool: PgPool) {
    migrate(&pool).await;
    let kit = Shareholders::new();
    let bill = kit.paid_bill(1_000);
    kit.mark(&bill, kit.magno);
    kit.price(kit.magno, 6_000);
    mirror(&pool, &kit).await;
    let purge = PgCompanyDataRepository::new(pool.clone());

    let before = purge.count(kit.kit.company_id).await.unwrap();
    let action = ActionPerformed::new(
        &Caller::system(None),
        "finance.company_purged",
        "company",
        kit.kit.company_id,
    );
    assert!(
        purge
            .purge(kit.kit.company_id, &action, &inbox("finance.test"))
            .await
            .unwrap()
    );
    let after = purge.count(kit.kit.company_id).await.unwrap();

    assert_eq!(
        (
            before.shareholder_reference_prices,
            before.shareholder_bill_marks
        ),
        (1, 1)
    );
    assert!(after.is_empty());
}

#[sqlx::test(migrations = false)]
async fn the_export_carries_every_price_and_every_mark(pool: PgPool) {
    migrate(&pool).await;
    let kit = Shareholders::new();
    let bill = kit.paid_bill(1_000);
    let mut mark = kit.mark(&bill, kit.magno);
    mark.unmark(kit.clerk, "Engano").unwrap();
    kit.kit
        .store
        .seed(|state| state.shareholder_marks = vec![mark.clone()]);
    let old = kit.price(kit.magno, 5_000);
    let new = ShareholderReferencePrice::new(
        kit.kit.company_id,
        kit.magno,
        kit.kit.corn.id,
        6_000,
        kit.clerk,
    )
    .unwrap();
    kit.kit
        .store
        .seed(|state| state.shareholder_prices.push(new.clone()));
    mirror(&pool, &kit).await;

    let files = export_company(&pool, kit.kit.company_id).await.unwrap();
    let text = |name: &str| {
        let entry = files.iter().find(|entry| entry.path() == name).unwrap();
        String::from_utf8(entry.bytes().to_vec()).unwrap()
    };

    let prices = text("financeiro/socios_precos_de_referencia.csv");
    let marks = text("financeiro/socios_contas_pagas_em_nome.csv");
    assert_eq!(prices.lines().count(), 3);
    assert!(prices.contains(&old.id().to_string()));
    assert!(prices.contains(&new.id().to_string()));
    assert_eq!(marks.lines().count(), 2);
    assert!(marks.contains(&mark.id().to_string()));
    assert!(marks.contains("Engano"));
}

async fn purge(
    repositories: &Repositories,
    kit: &Shareholders,
    title: &Title,
) -> Result<(), shared_kernel::UseCaseError> {
    crate::application::usecases::title::purge::PurgeTitleUseCase::new(
        repositories.clone(),
        kit.kit.ports.clone(),
    )
    .handle(
        &kit.kit.owner(),
        crate::application::usecases::title::purge::PurgeTitleRequest { id: title.id() },
    )
    .await
    .map(|_| ())
}

async fn count(pool: &PgPool, table: &str, title: &Title) -> i64 {
    sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
        "SELECT count(*) FROM finance.{table} WHERE {} = $1",
        if table == "titles" { "id" } else { "title_id" }
    )))
    .bind(title.id())
    .fetch_one(pool)
    .await
    .unwrap()
}

#[sqlx::test(migrations = false)]
async fn a_live_mark_refuses_the_title_purge_with_nothing_written(pool: PgPool) {
    migrate(&pool).await;
    let kit = Shareholders::new();
    let title = kit.open_payable(kit.kit.supplier, 1_000);
    kit.mark(&title, kit.magno);
    let repositories = mirror(&pool, &kit).await;

    let refused = purge(&repositories, &kit, &title).await;

    assert!(matches!(
        refused,
        Err(shared_kernel::UseCaseError::Domain(
            shared_kernel::DomainError::Rule {
                code: "title_has_shareholder_mark",
                ..
            }
        ))
    ));
    assert_eq!(count(&pool, "titles", &title).await, 1);
    assert_eq!(count(&pool, "shareholder_bill_marks", &title).await, 1);
}

#[sqlx::test(migrations = false)]
async fn a_mark_made_live_after_the_check_still_refuses_the_purge_as_a_rule(pool: PgPool) {
    migrate(&pool).await;
    let kit = Shareholders::new();
    let title = kit.open_payable(kit.kit.supplier, 1_000);
    let repositories = mirror(&pool, &kit).await;
    let mut late = audited();
    late.shareholder
        .bill_marks
        .push(Stored::New(ShareholderBillMark::new(
            kit.kit.company_id,
            title.id(),
            kit.magno,
            kit.clerk,
        )));
    repositories.unit_of_work.commit(late).await.unwrap();
    let mut changes = audited();
    changes.purged_titles.push(title.clone());

    let refused = repositories.unit_of_work.commit(changes).await;

    assert!(matches!(
        refused,
        Err(RepositoryError::Conflict(name))
            if name == crate::application::repositories::traits::shareholder_repository::TITLE_HAS_SHAREHOLDER_MARK
    ));
    assert_eq!(count(&pool, "titles", &title).await, 1);
}

#[sqlx::test(migrations = false)]
async fn unmarked_marks_go_with_the_purged_title_never_as_a_conflict(pool: PgPool) {
    migrate(&pool).await;
    let kit = Shareholders::new();
    let title = kit.open_payable(kit.kit.supplier, 1_000);
    for partner in [kit.magno, kit.clovis] {
        let mut mark = kit.mark(&title, partner);
        mark.unmark(kit.clerk, "Engano").unwrap();
        kit.kit.store.seed(|state| {
            state
                .shareholder_marks
                .retain(|stored| stored.id() != mark.id());
            state.shareholder_marks.push(mark.clone());
        });
    }
    let repositories = mirror(&pool, &kit).await;

    purge(&repositories, &kit, &title).await.unwrap();

    assert_eq!(count(&pool, "titles", &title).await, 0);
    assert_eq!(count(&pool, "shareholder_bill_marks", &title).await, 0);
    let audited: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM outbox.events WHERE event_type = 'ActionPerformed'
           AND payload->'payload'->>'action' = 'finance.shareholder_bill_mark.purge'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(audited, 2);
}

#[sqlx::test(migrations = false)]
async fn a_live_mark_on_a_removed_title_is_unmarked(pool: PgPool) {
    migrate(&pool).await;
    let kit = Shareholders::new();
    let mut title = kit.paid_bill(1_000);
    let mut mark = kit.mark(&title, kit.magno);
    title.remove();
    kit.kit.store_title(&title);
    let repositories = mirror(&pool, &kit).await;
    mark.unmark(kit.clerk, "Conta removida").unwrap();
    let mut changes = audited();
    changes
        .shareholder
        .bill_marks
        .push(Stored::Changed(mark.clone()));

    repositories.unit_of_work.commit(changes).await.unwrap();

    assert!(
        repositories
            .shareholders
            .live_mark(kit.kit.company_id, mark.id())
            .await
            .unwrap()
            .is_none()
    );
}

const RAW_MARK: &str = "INSERT INTO finance.shareholder_bill_marks
    (id, company_id, title_id, partner_id, marked_by, marked_at)
    VALUES ($1, $2, $3, $4, $5, now())";

async fn wait_for_a_lock_wait(pool: &PgPool) {
    for _ in 0..20_000 {
        let waiting: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM pg_stat_activity
               WHERE datname = current_database() AND wait_event_type = 'Lock')",
        )
        .fetch_one(pool)
        .await
        .unwrap();
        if waiting {
            return;
        }
        tokio::task::yield_now().await;
    }
    panic!("the purge never waited for the uncommitted mark");
}

#[sqlx::test(migrations = false)]
async fn a_purge_that_waits_for_an_uncommitted_mark_is_refused_and_deletes_nothing(pool: PgPool) {
    migrate(&pool).await;
    let kit = Shareholders::new();
    let title = kit.open_payable(kit.kit.supplier, 1_000);
    let repositories = mirror(&pool, &kit).await;
    let mut marking = pool.begin().await.unwrap();
    sqlx::query(RAW_MARK)
        .bind(Uuid::now_v7())
        .bind(kit.kit.company_id)
        .bind(title.id())
        .bind(kit.magno)
        .bind(kit.clerk)
        .execute(&mut *marking)
        .await
        .unwrap();
    let purging = tokio::spawn({
        let repositories = repositories.clone();
        let mut changes = audited();
        changes.purged_titles.push(title.clone());
        async move { repositories.unit_of_work.commit(changes).await }
    });
    wait_for_a_lock_wait(&pool).await;

    marking.commit().await.unwrap();
    let refused = purging.await.unwrap();

    assert!(matches!(
        refused,
        Err(RepositoryError::Conflict(name))
            if name == crate::application::repositories::traits::shareholder_repository::TITLE_HAS_SHAREHOLDER_MARK
    ));
    assert_eq!(count(&pool, "titles", &title).await, 1);
    assert_eq!(count(&pool, "shareholder_bill_marks", &title).await, 1);
}

#[sqlx::test(migrations = false)]
async fn a_mark_that_loses_to_a_committed_purge_is_refused_by_the_foreign_key(pool: PgPool) {
    migrate(&pool).await;
    let kit = Shareholders::new();
    let title = kit.open_payable(kit.kit.supplier, 1_000);
    mirror(&pool, &kit).await;
    let mut purging = pool.begin().await.unwrap();
    sqlx::query("SELECT id FROM finance.titles WHERE id = $1 FOR UPDATE")
        .bind(title.id())
        .fetch_one(&mut *purging)
        .await
        .unwrap();
    let marking = tokio::spawn({
        let pool = pool.clone();
        let (company, partner, clerk, title) =
            (kit.kit.company_id, kit.magno, kit.clerk, title.id());
        async move {
            sqlx::query(RAW_MARK)
                .bind(Uuid::now_v7())
                .bind(company)
                .bind(title)
                .bind(partner)
                .bind(clerk)
                .execute(&pool)
                .await
        }
    });
    wait_for_a_lock_wait(&pool).await;

    sqlx::query("DELETE FROM finance.titles WHERE id = $1")
        .bind(title.id())
        .execute(&mut *purging)
        .await
        .unwrap();
    purging.commit().await.unwrap();
    let refused = marking.await.unwrap();

    assert!(
        matches!(refused, Err(sqlx::Error::Database(ref error)) if error.is_foreign_key_violation()),
        "{refused:?}"
    );
    assert_eq!(count(&pool, "titles", &title).await, 0);
    assert_eq!(count(&pool, "shareholder_bill_marks", &title).await, 0);
}

#[sqlx::test(migrations = false)]
async fn a_mark_and_the_removal_of_a_settled_title_in_one_commit_conflict_and_write_neither(
    pool: PgPool,
) {
    migrate(&pool).await;
    let kit = Shareholders::new();
    let bill = kit.paid_bill(1_000);
    let repositories = mirror(&pool, &kit).await;
    let mut removed = bill.clone();
    removed.remove();
    let mut changes = audited();
    changes
        .shareholder
        .bill_marks
        .push(Stored::New(ShareholderBillMark::new(
            kit.kit.company_id,
            bill.id(),
            kit.magno,
            kit.clerk,
        )));
    changes.titles.push(Stored::Changed(removed));

    let result = repositories.unit_of_work.commit(changes).await;

    assert!(result.is_err(), "{result:?}");
    let marks: i64 = sqlx::query_scalar("SELECT count(*) FROM finance.shareholder_bill_marks")
        .fetch_one(&pool)
        .await
        .unwrap();
    let removed_at: bool =
        sqlx::query_scalar("SELECT deleted_at IS NOT NULL FROM finance.titles WHERE id = $1")
            .bind(bill.id())
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(marks, 0);
    assert!(!removed_at);
}
