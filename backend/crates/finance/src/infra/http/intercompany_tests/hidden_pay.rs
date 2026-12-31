//! #158, slices 2 and 3: who sees the bills and not each person's pay finds no payroll bill, no bill
//! between companies of a payroll payment, no payroll category, and no payment of one of them.
use std::collections::HashSet;

use super::*;
use crate::application::usecases::fixtures::WITHOUT_PAY;
use crate::infra::database::queries::{find_pay_in_history, find_payroll_among};
use crate::infra::http::{NotChargedPreviewKey, intercompany_not_charged_router};

const CARLA: Who<'static> = Who::Member(&[
    "title:read",
    "title:create",
    "title:update",
    "title:delete",
    "settlement:create",
    "shared_account:use",
    "account:read",
    "category:read",
    "category:update",
    "category:delete",
    "transaction:create",
    "transaction:update",
    "transaction:read",
    "transaction:delete",
    "settlement:read",
    "settlement:update",
    "settlement:delete",
    WITHOUT_PAY,
]);
const BOTH_SIDES: &str = "/intercompany-settlements/both-sides";

type Ask<'a> = (&'a Router, Method, String, Option<Value>);

async fn make_payroll(api: &Api, title: Uuid) -> Uuid {
    sqlx::query_scalar(
        "UPDATE finance.categories SET is_payroll = true
         WHERE id = (SELECT category_id FROM finance.titles WHERE id = $1) RETURNING id",
    )
    .bind(title)
    .fetch_one(&api.pool)
    .await
    .unwrap()
}

/// The ids of a list, sorted, and its `meta`.
async fn listed(api: &Api, company_id: Uuid, who: Who<'_>, uri: &str) -> (Vec<Uuid>, Value) {
    let (status, body) = api
        .send(&api.finance, company_id, who, Method::GET, uri, None)
        .await;
    assert_eq!(status, StatusCode::OK, "{uri}: {body}");
    let mut ids: Vec<Uuid> = body["data"]
        .as_array()
        .unwrap()
        .iter()
        .map(|line| match line["title"].is_object() {
            true => id(&line["title"]["id"]),
            false => id(&line["id"]),
        })
        .collect();
    ids.sort();
    (ids, body["meta"].clone())
}

/// Carla gets, for the first of each pair, the answer of the second, which names nothing that
/// exists.
async fn same_as_unknown(api: &Api, hidden: Vec<Ask<'_>>, unknown: Vec<Ask<'_>>) {
    let before = api.rows().await;
    for (hidden, unknown) in hidden.into_iter().zip(unknown) {
        let context = format!("{} {}", hidden.1, hidden.2);
        let mut answers = Vec::new();
        for (router, method, uri, body) in [hidden, unknown] {
            answers.push(api.send(router, api.grain, CARLA, method, &uri, body).await);
        }
        assert_eq!(answers[0].0, StatusCode::NOT_FOUND, "{context}");
        assert_eq!(answers[0], answers[1], "{context}");
    }
    assert_eq!(api.rows().await, before);
}

#[sqlx::test(migrations = false)]
async fn the_payroll_bills_leave_the_lists_and_both_totals(pool: PgPool) {
    let api = Api::new(&pool).await;
    let salary = api.payable(300_000).await;
    let power = api.payable(80_000).await;
    let payroll = make_payroll(&api, salary).await;
    let partner = Uuid::now_v7();
    sqlx::raw_sql(sqlx::AssertSqlSafe(format!(
        "UPDATE finance.installments SET due_on = '2026-01-10';
         UPDATE finance.titles SET partner_id = '{partner}'"
    )))
    .execute(&pool)
    .await
    .unwrap();

    for path in ["/titles", "/payables"] {
        for filter in [String::new(), format!("?partner_id={partner}")] {
            let uri = format!("{path}{filter}");
            let (ids, meta) = listed(&api, api.grain, CARLA, &uri).await;
            assert_eq!(ids, [power], "{uri}");
            assert_eq!(meta["total"], 1, "{uri}");
            assert_eq!(
                meta["totals"],
                json!({ "open_amount": 80_000, "overdue_amount": 80_000 }),
                "{uri}"
            );
            for who in [Who::Owner, Who::Member(&["title:read"])] {
                let (ids, meta) = listed(&api, api.grain, who, &uri).await;
                assert_eq!(ids.len(), 2, "{uri}");
                assert_eq!(meta["totals"]["open_amount"], 380_000, "{uri}");
            }
        }
        for filter in ["payroll=true".to_string(), format!("category_id={payroll}")] {
            let uri = format!("{path}?{filter}");
            let (ids, meta) = listed(&api, api.grain, CARLA, &uri).await;
            assert!(ids.is_empty(), "{uri}");
            assert_eq!(meta["totals"]["open_amount"], 0, "{uri}");
        }
    }
}

#[sqlx::test(migrations = false)]
async fn the_bills_between_companies_of_a_payroll_payment_leave_both_lists(pool: PgPool) {
    let api = Api::new(&pool).await;
    let (paid, payment) = api.pay(1_000).await;
    let payable = id(&payment["expense"]["payable_title_id"]);
    let (receivable, _) = api.receivable_of(payment["id"].as_str().unwrap()).await;
    let ordinary = api.payable(500).await;
    let of_the_farm = api.title(api.farm, TitleKind::Payable, 700).await;
    let sorted = |mut ids: Vec<Uuid>| {
        ids.sort();
        ids
    };
    assert_eq!(
        listed(&api, api.grain, CARLA, "/titles").await.0,
        sorted(vec![paid, payable, ordinary])
    );

    sqlx::raw_sql("UPDATE finance.intercompany_payments SET payroll = true")
        .execute(&pool)
        .await
        .unwrap();

    assert_eq!(
        listed(&api, api.grain, CARLA, "/titles").await.0,
        sorted(vec![paid, ordinary])
    );
    assert_eq!(
        listed(&api, api.farm, CARLA, "/titles").await.0,
        [of_the_farm]
    );
    assert_eq!(
        listed(&api, api.farm, Who::Owner, "/titles").await.0,
        sorted(vec![receivable, of_the_farm])
    );
}

#[sqlx::test(migrations = false)]
async fn a_payroll_bill_answers_as_one_that_does_not_exist(pool: PgPool) {
    let api = Api::new(&pool).await;
    let own = api.account(api.grain, "Caixa", "2026-01-01").await;
    let (_, payment) = api.pay(1_000).await;
    let between = id(&payment["expense"]["payable_title_id"]);
    sqlx::raw_sql("UPDATE finance.intercompany_payments SET payroll = true")
        .execute(&pool)
        .await
        .unwrap();
    let salary = api.payable(300_000).await;
    make_payroll(&api, salary).await;
    let receivable = api.title(api.grain, TitleKind::Receivable, 500).await;
    let partner = Uuid::now_v7();
    let pairs = intercompany_not_charged_router(
        pool.clone(),
        api.owners.clone(),
        NotChargedPreviewKey::new(&[7u8; 32]).unwrap(),
    );
    let settle = |title: Uuid, version: Option<i64>| {
        json!({
            "title_id": title, "version": version, "installment_number": 1, "account_id": own,
            "amount": 100, "settled_on": "2026-11-12",
        })
    };
    let asks = |title: Uuid| -> Vec<Ask<'_>> {
        vec![
            (&api.finance, Method::GET, format!("/titles/{title}"), None),
            (
                &api.finance,
                Method::PATCH,
                format!("/titles/{title}"),
                Some(json!({ "version": 999, "description": "Outra conta" })),
            ),
            (
                &api.finance,
                Method::DELETE,
                format!("/titles/{title}"),
                None,
            ),
            (
                &api.finance,
                Method::POST,
                "/settlements".to_string(),
                Some(settle(title, Some(999))),
            ),
            (
                &api.sharing,
                Method::POST,
                PAY.to_string(),
                Some(Api::body(title, api.card, 100)),
            ),
            (
                &pairs,
                Method::GET,
                format!("{BOTH_SIDES}?title_id={title}"),
                None,
            ),
            (
                &pairs,
                Method::POST,
                BOTH_SIDES.to_string(),
                Some(json!({
                    "title_id": title, "version": 999, "account_id": own,
                    "other_account_id": api.card, "amount": 100, "settled_on": "2026-11-12",
                })),
            ),
            (
                &api.docs,
                Method::GET,
                format!("/titles/{title}/documents"),
                None,
            ),
            (
                &api.finance,
                Method::GET,
                format!("/titles/{title}/encontro-candidates"),
                None,
            ),
            (
                &api.finance,
                Method::POST,
                "/offsets".to_string(),
                Some(json!({
                    "purpose": "encontro",
                    "payable": { "title_id": title, "installment_number": 1, "version": 999 },
                    "receivable": {
                        "title_id": receivable, "installment_number": 1, "version": 999,
                    },
                    "amount": 100, "settled_on": "2026-11-12", "reason": "Acordo com o parceiro",
                })),
            ),
            (
                &api.finance,
                Method::POST,
                format!("/titles/{title}/paid-by-other"),
                Some(json!({
                    "version": 999, "installment_number": 1, "paid_on": "2026-11-12",
                    "reimburse": true, "partner_id": partner,
                })),
            ),
            (
                &api.finance,
                Method::DELETE,
                format!("/titles/{title}/paid-by-other/1"),
                None,
            ),
        ]
    };

    for hidden in [salary, between] {
        same_as_unknown(&api, asks(hidden), asks(Uuid::now_v7())).await;
        api.read(api.grain, &format!("/titles/{hidden}")).await;
    }
    let (status, body) = api
        .send(
            &api.finance,
            api.grain,
            Who::Member(&["settlement:create"]),
            Method::POST,
            "/settlements",
            Some(settle(salary, None)),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "who has only Baixas: {body}");
}

#[sqlx::test(migrations = false)]
async fn a_payroll_category_answers_as_one_that_does_not_exist(pool: PgPool) {
    let api = Api::new(&pool).await;
    let account = api.account(api.grain, "Caixa", "2026-01-01").await;
    let salary = api.payable(300_000).await;
    let power = api.payable(80_000).await;
    let energy: Uuid = sqlx::query_scalar("SELECT category_id FROM finance.titles WHERE id = $1")
        .bind(power)
        .fetch_one(&pool)
        .await
        .unwrap();
    let payroll = make_payroll(&api, salary).await;
    let bill = |category: Uuid| {
        json!({
            "kind": "payable", "description": "Conta de março", "category_id": category,
            "installments": [{ "due_on": "2026-11-20", "amount": 1_000 }],
        })
    };
    let entry = |category: Uuid| {
        json!({
            "account_id": account, "direction": "out", "amount": 1_000,
            "occurred_on": "2026-11-12", "description": "Conta de março", "category_id": category,
        })
    };
    let (status, body) = api
        .finance(
            api.grain,
            Method::POST,
            "/transactions",
            Some(entry(energy)),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    let (stored, version) = (id(&body["data"]["id"]), body["data"]["version"].clone());
    let asks = |category: Uuid| -> Vec<Ask<'_>> {
        [
            (Method::GET, format!("/categories/{category}"), None),
            (
                Method::PATCH,
                format!("/categories/{category}"),
                Some(json!({ "name": "Outro nome" })),
            ),
            (Method::DELETE, format!("/categories/{category}"), None),
            (Method::POST, "/titles".to_string(), Some(bill(category))),
            (
                Method::PATCH,
                format!("/titles/{power}"),
                Some(json!({ "category_id": category })),
            ),
            (
                Method::POST,
                "/transactions".to_string(),
                Some(entry(category)),
            ),
            (
                Method::PATCH,
                format!("/transactions/{stored}"),
                Some(json!({ "version": version, "category_id": category })),
            ),
        ]
        .into_iter()
        .map(|(method, uri, body)| (&api.finance, method, uri, body))
        .collect()
    };

    same_as_unknown(&api, asks(payroll), asks(Uuid::now_v7())).await;

    let uri = "/categories?per_page=100";
    let (every, all) = listed(&api, api.grain, Who::Owner, uri).await;
    let (offered, meta) = listed(&api, api.grain, CARLA, uri).await;
    let payroll_ones: Vec<Uuid> = sqlx::query_scalar(
        "SELECT id FROM finance.categories
         WHERE company_id = $1 AND is_payroll AND deleted_at IS NULL",
    )
    .bind(api.grain)
    .fetch_all(&pool)
    .await
    .unwrap();
    assert!(every.contains(&payroll));
    assert_eq!(
        offered,
        every
            .iter()
            .copied()
            .filter(|category| !payroll_ones.contains(category))
            .collect::<Vec<_>>()
    );
    assert_eq!(
        meta["total"],
        all["total"].as_i64().unwrap() - payroll_ones.len() as i64
    );

    let pays_employees = Who::Member(&[
        "title:read",
        "category:read",
        "employee_payment:create",
        WITHOUT_PAY,
    ]);
    assert_eq!(listed(&api, api.grain, pays_employees, uri).await.0, every);

    let (status, body) = api
        .finance(api.grain, Method::POST, "/titles", Some(bill(payroll)))
        .await;
    assert_eq!(status, StatusCode::CREATED, "the owner: {body}");
}

#[sqlx::test(migrations = false)]
async fn the_records_that_show_a_persons_pay_are_found_by_their_ids(pool: PgPool) {
    let api = Api::new(&pool).await;
    let account = api.account(api.grain, "Caixa", "2026-01-01").await;
    let mut records = Vec::new();
    for amount in [300_000, 80_000] {
        let title = api.payable(amount).await;
        let (status, body) = api
            .finance(
                api.grain,
                Method::POST,
                "/settlements",
                Some(json!({
                    "title_id": title, "installment_number": 1, "account_id": account,
                    "amount": 100, "settled_on": "2026-11-12",
                })),
            )
            .await;
        assert_eq!(status, StatusCode::CREATED, "{body}");
        let settlement = id(&body["data"]["id"]);
        let (entry, category): (Uuid, Uuid) = sqlx::query_as(
            "SELECT x.id, t.category_id FROM finance.transactions x, finance.titles t
             WHERE x.origin_id = $1 AND t.id = $2",
        )
        .bind(settlement)
        .bind(title)
        .fetch_one(&pool)
        .await
        .unwrap();
        records.push([title, settlement, entry, category]);
    }
    make_payroll(&api, records[0][0]).await;
    let payment = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO finance.employee_payments
           (id, company_id, employee_id, kind, reference_month, amount, due_on, category_id,
            status, created_at)
         VALUES ($1, $2, $3, 'salary', '2026-10-01', 100, '2026-11-05', $4, 'registered', now())",
    )
    .bind(payment)
    .bind(api.grain)
    .bind(Uuid::now_v7())
    .bind(records[0][3])
    .execute(&pool)
    .await
    .unwrap();
    let mut asked = records.concat();
    asked.push(payment);

    let mut pay = records[0].to_vec();
    pay.push(payment);
    assert_eq!(
        find_payroll_among(&pool, api.grain, &asked).await.unwrap(),
        HashSet::from_iter(pay)
    );
    assert!(
        find_payroll_among(&pool, api.farm, &asked)
            .await
            .unwrap()
            .is_empty()
    );
}

#[sqlx::test(migrations = false)]
async fn the_history_of_pay_is_found_with_its_documents_its_notes_and_the_purged_bills(
    pool: PgPool,
) {
    let api = Api::new(&pool).await;
    let account = api.account(api.grain, "Caixa", "2026-01-01").await;
    let mut histories = Vec::new();
    for amount in [300_000, 80_000] {
        let title = api.payable(amount).await;
        let paid = json!({
            "title_id": title, "installment_number": 1, "account_id": account,
            "amount": 100, "settled_on": "2026-11-12",
        });
        let (status, body) = api
            .finance(api.grain, Method::POST, "/settlements", Some(paid))
            .await;
        assert_eq!(status, StatusCode::CREATED, "{body}");
        let settlement = id(&body["data"]["id"]);
        let entry: Uuid =
            sqlx::query_scalar("SELECT id FROM finance.transactions WHERE origin_id = $1")
                .bind(settlement)
                .fetch_one(&pool)
                .await
                .unwrap();
        let [document, link, attached, tied, made] = std::array::from_fn(|_| Uuid::now_v7());
        for (statement, ids) in [
            (
                "INSERT INTO finance.documents
                   (id, company_id, doc_type, created_by, created_at, updated_at)
                 VALUES ($1, $2, 'nota_fiscal', $3, now(), now())",
                [document, api.grain, Uuid::now_v7()],
            ),
            (
                "INSERT INTO finance.document_invoices
                   (document_id, company_id, doc_type, source, fiscal_invoice_id)
                 VALUES ($1, $2, 'nota_fiscal', 'manual', $3)",
                [document, api.grain, attached],
            ),
            (
                "INSERT INTO finance.fiscal_notes
                   (invoice_id, company_id, direction, status, title_id, source_version,
                    updated_at)
                 VALUES ($1, $2, 'received', 'active', $3, 1, now())",
                [tied, api.grain, title],
            ),
            (
                "UPDATE finance.titles SET fiscal_invoice_id = $1
                 WHERE company_id = $2 AND id = $3",
                [made, api.grain, title],
            ),
        ] {
            sqlx::query(statement)
                .bind(ids[0])
                .bind(ids[1])
                .bind(ids[2])
                .execute(&pool)
                .await
                .unwrap();
        }
        sqlx::query(
            "INSERT INTO finance.document_links
               (id, company_id, document_id, doc_type, target, title_id, linked_by, linked_at,
                unlinked_by, unlinked_at)
             VALUES ($1, $2, $3, 'nota_fiscal', 'title', $4, $5, now(), $5, now())",
        )
        .bind(link)
        .bind(api.grain)
        .bind(document)
        .bind(title)
        .bind(Uuid::now_v7())
        .execute(&pool)
        .await
        .unwrap();
        histories.push([
            title, settlement, entry, document, link, attached, tied, made,
        ]);
    }
    make_payroll(&api, histories[0][0]).await;
    let note_of_the_purged = Uuid::now_v7();
    let purged = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO finance.fiscal_notes
           (invoice_id, company_id, direction, status, title_id, source_version, updated_at)
         VALUES ($1, $2, 'received', 'active', $3, 1, now())",
    )
    .bind(note_of_the_purged)
    .bind(api.grain)
    .bind(purged)
    .execute(&pool)
    .await
    .unwrap();
    let mut asked = histories.concat();
    asked.extend([note_of_the_purged, purged]);
    let mut pay = histories[0].to_vec();
    pay.push(note_of_the_purged);

    let found = find_pay_in_history(&pool, api.grain, &asked, &[]).await;
    assert_eq!(found.unwrap(), HashSet::from_iter(pay.clone()));
    let ordinary = &histories[1];
    let elsewhere = find_pay_in_history(&pool, api.farm, &asked, &ordinary[..4]).await;
    assert!(elsewhere.unwrap().is_empty());

    sqlx::query("UPDATE finance.transactions SET origin_id = $2 WHERE id = $1")
        .bind(ordinary[2])
        .bind(Uuid::now_v7())
        .execute(&pool)
        .await
        .unwrap();
    let bills = [ordinary[0], ordinary[1], ordinary[2], ordinary[3], purged];
    pay.extend([ordinary[2], purged]);
    let found = find_pay_in_history(&pool, api.grain, &asked, &bills).await;
    assert_eq!(found.unwrap(), HashSet::from_iter(pay));
}

#[sqlx::test(migrations = false)]
async fn what_pays_a_payroll_bill_answers_as_one_that_does_not_exist(pool: PgPool) {
    let api = Api::new(&pool).await;
    let account = api.account(api.grain, "Caixa", "2026-01-01").await;
    let mut paid = Vec::new();
    for amount in [300_000, 80_000] {
        let title = api.payable(amount).await;
        let (status, body) = api
            .finance(
                api.grain,
                Method::POST,
                "/settlements",
                Some(json!({
                    "title_id": title, "installment_number": 1, "account_id": account,
                    "amount": 100, "settled_on": "2026-11-12",
                })),
            )
            .await;
        assert_eq!(status, StatusCode::CREATED, "{body}");
        let settlement = id(&body["data"]["id"]);
        let entry: Uuid =
            sqlx::query_scalar("SELECT id FROM finance.transactions WHERE origin_id = $1")
                .bind(settlement)
                .fetch_one(&pool)
                .await
                .unwrap();
        paid.push((title, settlement, entry));
    }
    let [(salary, settlement, entry), (_, ordinary, _)] = paid[..] else {
        panic!("two bills were paid");
    };
    make_payroll(&api, salary).await;
    let of_settlement = |settlement: Uuid| -> Vec<Ask<'_>> {
        let uri = format!("/settlements/{settlement}");
        vec![
            (&api.finance, Method::GET, uri.clone(), None),
            (&api.finance, Method::PATCH, uri.clone(), Some(json!({}))),
            (&api.finance, Method::DELETE, uri.clone(), reversal()),
            (
                &api.finance,
                Method::DELETE,
                uri.clone(),
                Some(json!({ "reason": "" })),
            ),
            (&api.docs, Method::GET, format!("{uri}/documents"), None),
        ]
    };
    let of_entry = |entry: Uuid| -> Vec<Ask<'_>> {
        let uri = format!("/transactions/{entry}");
        vec![
            (&api.finance, Method::GET, uri.clone(), None),
            (
                &api.finance,
                Method::PATCH,
                uri.clone(),
                Some(json!({ "version": 999, "description": "Outra conta" })),
            ),
            (&api.finance, Method::DELETE, uri, reversal()),
        ]
    };

    let unknown = Uuid::now_v7();
    let mut hidden = of_settlement(settlement);
    let mut absent = of_settlement(unknown);
    let without_a_reason = [hidden.remove(3), absent.remove(3)];
    hidden.extend(of_entry(entry));
    absent.extend(of_entry(unknown));
    same_as_unknown(&api, hidden, absent).await;
    let mut refused = Vec::new();
    for (router, method, uri, body) in without_a_reason {
        refused.push(api.send(router, api.grain, CARLA, method, &uri, body).await);
    }
    assert_eq!(refused[0], refused[1]);

    let (ids, meta) = listed(&api, api.grain, CARLA, "/settlements").await;
    assert_eq!((ids, &meta["total"]), (vec![ordinary], &json!(1)));
    let of_the_bill = format!("/settlements?title_id={salary}");
    assert!(
        listed(&api, api.grain, CARLA, &of_the_bill)
            .await
            .0
            .is_empty()
    );
    for who in [Who::Owner, Who::Member(&["settlement:read"])] {
        assert_eq!(
            listed(&api, api.grain, who, "/settlements").await.0.len(),
            2
        );
        let uri = format!("/settlements/{settlement}");
        let (status, body) = api
            .send(&api.finance, api.grain, who, Method::GET, &uri, None)
            .await;
        assert_eq!(status, StatusCode::OK, "{body}");
    }
}
