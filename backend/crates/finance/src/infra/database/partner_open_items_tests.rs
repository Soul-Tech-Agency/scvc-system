use sqlx::PgPool;
use uuid::Uuid;

use super::queries::find_partner_open_items;
use super::testing::migrate;
use crate::application::queries::partner_open_items::PartnerOpenItems;

const NOTHING: PartnerOpenItems = PartnerOpenItems {
    title: false,
    contract: false,
};
const TITLE: PartnerOpenItems = PartnerOpenItems {
    title: true,
    contract: false,
};
const CONTRACT: PartnerOpenItems = PartnerOpenItems {
    title: false,
    contract: true,
};

async fn title(
    pool: &PgPool,
    company_id: Uuid,
    partner_id: Uuid,
    kind: &str,
    installments: &[(i64, i64)],
) -> Uuid {
    let (id, category_id) = (Uuid::now_v7(), Uuid::now_v7());
    let category_kind = if kind == "payable" {
        "expense"
    } else {
        "income"
    };
    sqlx::query(
        "INSERT INTO finance.categories (id, company_id, name, kind, created_at)
         VALUES ($1, $2, $1::text, $3, now())",
    )
    .bind(category_id)
    .bind(company_id)
    .bind(category_kind)
    .execute(pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO finance.titles
           (id, company_id, kind, partner_id, description, category_id, origin, created_at)
         VALUES ($1, $2, $3, $4, 'Conta', $5, 'manual', now())",
    )
    .bind(id)
    .bind(company_id)
    .bind(kind)
    .bind(partner_id)
    .bind(category_id)
    .execute(pool)
    .await
    .unwrap();
    for (index, (amount, settled)) in installments.iter().enumerate() {
        sqlx::query(
            "INSERT INTO finance.installments
               (title_id, company_id, number, due_on, amount, settled)
             VALUES ($1, $2, $3, '2026-12-20', $4, $5)",
        )
        .bind(id)
        .bind(company_id)
        .bind(index as i16 + 1)
        .bind(amount)
        .bind(settled)
        .execute(pool)
        .await
        .unwrap();
    }
    id
}

async fn contract(pool: &PgPool, company_id: Uuid, partner_id: Uuid, kind: &str) -> Uuid {
    let id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO finance.contracts
           (id, company_id, kind, partner_id, product_id, harvest_id, quantity, pricing,
            price_per_sack, payment_modality, delivery_from, delivery_until, created_at)
         VALUES ($1, $2, $3, $4, $5, $6, 60000, 'fixed', 12000, 'on_delivery',
                 '2026-01-01', '2026-12-31', now())",
    )
    .bind(id)
    .bind(company_id)
    .bind(kind)
    .bind(partner_id)
    .bind(Uuid::now_v7())
    .bind(Uuid::now_v7())
    .execute(pool)
    .await
    .unwrap();
    id
}

async fn partner_contract(pool: &PgPool, company_id: Uuid, seller: Uuid, buyer: Uuid) -> Uuid {
    let id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO finance.partner_contracts
           (id, company_id, number, seller_id, buyer_id, product_id, harvest_id, quantity,
            price_per_sack, delivery_from, delivery_until, created_at, created_by)
         VALUES ($1, $2, $1::text, $3, $4, $5, $6, 60000, 12000, '2026-01-01', '2026-12-31',
                 now(), $7)",
    )
    .bind(id)
    .bind(company_id)
    .bind(seller)
    .bind(buyer)
    .bind(Uuid::now_v7())
    .bind(Uuid::now_v7())
    .bind(Uuid::now_v7())
    .execute(pool)
    .await
    .unwrap();
    id
}

async fn service_contract(pool: &PgPool, company_id: Uuid, partner_id: Uuid) -> Uuid {
    let id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO finance.service_contracts
           (id, company_id, number, partner_id, product_id, harvest_id, billing_basis,
            payment_modality, delivery_from, delivery_until, created_at)
         VALUES ($1, $2, right($1::text, 12), $3, $4, $5, 'net_before_discounts', 'on_delivery',
                 '2026-01-01', '2026-12-31', now())",
    )
    .bind(id)
    .bind(company_id)
    .bind(partner_id)
    .bind(Uuid::now_v7())
    .bind(Uuid::now_v7())
    .execute(pool)
    .await
    .unwrap();
    id
}

async fn stamp(pool: &PgPool, sql: &'static str, id: Uuid) {
    let changed = sqlx::query(sql).bind(id).execute(pool).await.unwrap();
    assert_eq!(changed.rows_affected(), 1);
}

#[sqlx::test(migrations = false)]
async fn a_title_is_open_until_every_installment_is_settled_or_it_is_removed(pool: PgPool) {
    migrate(&pool).await;
    let company_id = Uuid::now_v7();
    for kind in ["payable", "receivable"] {
        for (installments, expected) in [
            (&[(100, 0)][..], TITLE),
            (&[(100, 40)][..], TITLE),
            (&[(100, 100), (100, 0)][..], TITLE),
            (&[(100, 100), (100, 100)][..], NOTHING),
        ] {
            let partner = Uuid::now_v7();
            let id = title(&pool, company_id, partner, kind, installments).await;
            assert_eq!(
                find_partner_open_items(&pool, company_id, partner)
                    .await
                    .unwrap(),
                expected,
                "{kind} {installments:?}"
            );
            stamp(
                &pool,
                "UPDATE finance.titles SET deleted_at = now() WHERE id = $1",
                id,
            )
            .await;
            assert_eq!(
                find_partner_open_items(&pool, company_id, partner)
                    .await
                    .unwrap(),
                NOTHING,
                "{kind} {installments:?} removed"
            );
        }
    }
}

#[sqlx::test(migrations = false)]
async fn an_installment_owed_to_who_paid_it_is_open_for_him_until_undone(pool: PgPool) {
    migrate(&pool).await;
    let (company_id, supplier, payer) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
    let title_id = title(&pool, company_id, supplier, "payable", &[(100, 0)]).await;
    let id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO finance.title_reimbursements
           (id, company_id, title_id, installment_number, partner_id, paid_on, created_at)
         VALUES ($1, $2, $3, 1, $4, '2026-12-20', now())",
    )
    .bind(id)
    .bind(company_id)
    .bind(title_id)
    .bind(payer)
    .execute(&pool)
    .await
    .unwrap();

    for partner in [supplier, payer] {
        assert_eq!(
            find_partner_open_items(&pool, company_id, partner)
                .await
                .unwrap(),
            TITLE
        );
    }
    stamp(
        &pool,
        "UPDATE finance.title_reimbursements SET undone_at = now() WHERE id = $1",
        id,
    )
    .await;
    assert_eq!(
        find_partner_open_items(&pool, company_id, payer)
            .await
            .unwrap(),
        NOTHING
    );
}

#[sqlx::test(migrations = false)]
async fn every_kind_of_contract_is_open_until_closed_or_removed(pool: PgPool) {
    migrate(&pool).await;
    let company_id = Uuid::now_v7();
    let [
        purchase_partner,
        sale_partner,
        extra_buyer,
        seller,
        buyer,
        client,
    ] = std::array::from_fn(|_| Uuid::now_v7());
    let purchase = contract(&pool, company_id, purchase_partner, "purchase").await;
    let sale = contract(&pool, company_id, sale_partner, "sale").await;
    sqlx::query(
        "INSERT INTO finance.contract_buyers (contract_id, partner_id, company_id, added_at)
         VALUES ($1, $2, $3, now())",
    )
    .bind(sale)
    .bind(extra_buyer)
    .bind(company_id)
    .execute(&pool)
    .await
    .unwrap();
    let between_partners = partner_contract(&pool, company_id, seller, buyer).await;
    let service = service_contract(&pool, company_id, client).await;

    for (id, partners, close, reopen, remove) in [
        (
            purchase,
            &[purchase_partner][..],
            "UPDATE finance.contracts SET closed_at = now() WHERE id = $1",
            "UPDATE finance.contracts SET closed_at = NULL WHERE id = $1",
            "UPDATE finance.contracts SET deleted_at = now() WHERE id = $1",
        ),
        (
            sale,
            &[sale_partner, extra_buyer][..],
            "UPDATE finance.contracts SET closed_at = now() WHERE id = $1",
            "UPDATE finance.contracts SET closed_at = NULL WHERE id = $1",
            "UPDATE finance.contracts SET deleted_at = now() WHERE id = $1",
        ),
        (
            between_partners,
            &[seller, buyer][..],
            "UPDATE finance.partner_contracts SET closed_at = now(), closed_by = id WHERE id = $1",
            "UPDATE finance.partner_contracts SET closed_at = NULL, closed_by = NULL WHERE id = $1",
            "UPDATE finance.partner_contracts SET removed_at = now(), removed_by = id WHERE id = $1",
        ),
        (
            service,
            &[client][..],
            "UPDATE finance.service_contracts SET closed_at = now() WHERE id = $1",
            "UPDATE finance.service_contracts SET closed_at = NULL WHERE id = $1",
            "UPDATE finance.service_contracts SET deleted_at = now() WHERE id = $1",
        ),
    ] {
        for (change, expected) in [
            (None, CONTRACT),
            (Some(close), NOTHING),
            (Some(reopen), CONTRACT),
            (Some(remove), NOTHING),
        ] {
            if let Some(change) = change {
                stamp(&pool, change, id).await;
            }
            for partner in partners {
                assert_eq!(
                    find_partner_open_items(&pool, company_id, *partner)
                        .await
                        .unwrap(),
                    expected,
                    "{change:?}"
                );
            }
        }
    }
}

#[sqlx::test(migrations = false)]
async fn what_is_open_in_another_company_or_for_another_partner_does_not_count(pool: PgPool) {
    migrate(&pool).await;
    let (company_id, other_company) = (Uuid::now_v7(), Uuid::now_v7());
    let (partner, other_partner) = (Uuid::now_v7(), Uuid::now_v7());
    title(&pool, other_company, partner, "payable", &[(100, 0)]).await;
    contract(&pool, other_company, partner, "sale").await;
    partner_contract(&pool, other_company, partner, other_partner).await;
    service_contract(&pool, other_company, partner).await;
    title(&pool, company_id, other_partner, "payable", &[(100, 0)]).await;
    contract(&pool, company_id, other_partner, "purchase").await;

    assert_eq!(
        find_partner_open_items(&pool, company_id, partner)
            .await
            .unwrap(),
        NOTHING
    );
}

const CLOSE_CONTRACT: &str = "UPDATE finance.contracts SET closed_at = now() WHERE id = $1";

/// An ended brokerage and its broker, with one commission when given.
async fn brokerage(
    pool: &PgPool,
    company_id: Uuid,
    contract_id: Uuid,
    rate_kind: &str,
    due_on: Option<&str>,
    commission: Option<(&str, Option<i64>)>,
) -> (Uuid, Uuid) {
    let (id, broker) = (Uuid::now_v7(), Uuid::now_v7());
    sqlx::query(
        "INSERT INTO finance.brokerages
           (id, company_id, contract_id, broker_id, rate_kind, rate_value, due_on, ended_at,
            created_at)
         VALUES ($1, $2, $3, $4, $5, 100, $6::date, now(), now())",
    )
    .bind(id)
    .bind(company_id)
    .bind(contract_id)
    .bind(broker)
    .bind(rate_kind)
    .bind(due_on)
    .execute(pool)
    .await
    .unwrap();
    if let Some((status, value)) = commission {
        sqlx::query(
            "INSERT INTO finance.commissions
               (id, company_id, brokerage_id, origin, earned_on, rate_kind, rate_value, value,
                status, created_at)
             VALUES ($1, $2, $3, 'fixed', '2026-03-10', $4, 100, $5, $6, now())",
        )
        .bind(Uuid::now_v7())
        .bind(company_id)
        .bind(id)
        .bind(rate_kind)
        .bind(value)
        .bind(status)
        .execute(pool)
        .await
        .unwrap();
    }
    (id, broker)
}

#[sqlx::test(migrations = false)]
async fn a_commission_waiting_for_its_date_is_still_owed_to_the_broker(pool: PgPool) {
    migrate(&pool).await;
    let (company_id, other_company) = (Uuid::now_v7(), Uuid::now_v7());
    let closed = contract(&pool, company_id, Uuid::now_v7(), "sale").await;
    stamp(&pool, CLOSE_CONTRACT, closed).await;
    let due = Some("2026-06-30");

    for (due_on, status, value, expected) in [
        (None, "earned", Some(100), TITLE),
        (None, "reverted", Some(100), TITLE),
        (None, "pending", None, TITLE),
        (due, "pending", None, TITLE),
        (None, "earned", Some(0), NOTHING),
        (None, "canceled", Some(100), NOTHING),
        (due, "earned", Some(100), NOTHING),
    ] {
        let earned = Some((status, value));
        let (_, broker) = brokerage(&pool, company_id, closed, "percentage", due_on, earned).await;
        for (company, expected) in [(company_id, expected), (other_company, NOTHING)] {
            assert_eq!(
                find_partner_open_items(&pool, company, broker)
                    .await
                    .unwrap(),
                expected,
                "{status} {value:?} {due_on:?}"
            );
        }
    }
}

#[sqlx::test(migrations = false)]
async fn an_open_contract_can_still_pay_a_replaced_broker_unless_his_rest_was_decided(
    pool: PgPool,
) {
    migrate(&pool).await;
    let company_id = Uuid::now_v7();
    let open = contract(&pool, company_id, Uuid::now_v7(), "sale").await;
    let due = Some("2026-06-30");
    let (_, per_sack) = brokerage(&pool, company_id, open, "per_sack", due, None).await;
    let (_, fixed) = brokerage(&pool, company_id, open, "fixed", due, None).await;
    let (passed, passed_on) = brokerage(&pool, company_id, open, "per_sack", due, None).await;
    stamp(
        &pool,
        "UPDATE finance.brokerages SET leftover = 'passed' WHERE id = $1",
        passed,
    )
    .await;
    let found = async |broker: Uuid| {
        find_partner_open_items(&pool, company_id, broker)
            .await
            .unwrap()
    };

    assert_eq!(found(per_sack).await, CONTRACT);
    assert_eq!(found(fixed).await, NOTHING);
    assert_eq!(found(passed_on).await, NOTHING);
    stamp(&pool, CLOSE_CONTRACT, open).await;
    assert_eq!(found(per_sack).await, NOTHING);
}
