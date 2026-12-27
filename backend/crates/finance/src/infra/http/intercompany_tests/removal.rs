//! ADR 0025 S4 (AC-21 to AC-23): what stays of a payment when the link, or one of the companies,
//! is removed or purged.
use super::*;

struct Paid {
    title: Uuid,
    payment: Value,
    settlement: Uuid,
    payable: Uuid,
    transaction: Uuid,
    receivable: Uuid,
}

impl Paid {
    async fn new(api: &Api) -> Self {
        let (title, payment) = api.pay(1_000).await;
        let (receivable, view) = api.receivable_of(payment["id"].as_str().unwrap()).await;
        Self {
            title,
            settlement: id(&payment["expense"]["settlement_id"]),
            payable: id(&payment["expense"]["payable_title_id"]),
            transaction: id(&view["data"]["account"]["transaction_id"]),
            receivable,
            payment,
        }
    }

    /// Everything the company reads of the payment.
    async fn read(&self, api: &Api, company_id: Uuid) -> Vec<Value> {
        let uri = format!("{PAY}/{}", id(&self.payment["id"]));
        let (status, view) = api
            .call(company_id, Who::Owner, Method::GET, &uri, None)
            .await;
        assert_eq!(status, StatusCode::OK, "{view}");
        let mut seen = vec![view];
        let uris = if company_id == api.grain {
            vec![
                format!("/titles/{}", self.title),
                format!("/titles/{}", self.payable),
            ]
        } else {
            vec![
                format!("/titles/{}", self.receivable),
                format!("/transactions?account_id={}", api.card),
            ]
        };
        for uri in uris {
            seen.push(api.read(company_id, &uri).await);
        }
        seen
    }
}

#[sqlx::test(migrations = false)]
async fn ac21_a_removed_link_and_then_a_removed_company_leave_the_past_reading_the_same(
    pool: PgPool,
) {
    let api = Api::new(&pool).await;
    let paid = Paid::new(&api).await;
    let open = api.payable(500).await;
    let in_b = paid.read(&api, api.grain).await;
    let in_a = paid.read(&api, api.farm).await;
    let rows = api.rows().await;

    let (status, _) = api
        .call(
            api.farm,
            Who::Owner,
            Method::DELETE,
            &format!("/sharing-links/{}", api.link),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    assert_eq!(paid.read(&api, api.grain).await, in_b);
    assert_eq!(paid.read(&api, api.farm).await, in_a);

    api.owners.remove_company(api.farm);
    assert_eq!(paid.read(&api, api.grain).await, in_b);
    let (status, body) = api.pay_as(PAYER, Api::body(open, api.card, 500)).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(code(&body), "account_not_offered");
    let (status, body) = api.reverse(api.grain, REVERSER, &paid.payment["id"]).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(code(&body), "account_not_offered");
    assert_eq!(api.rows().await, rows);
}

#[sqlx::test(migrations = false)]
async fn ac23_a_purge_leaves_the_other_company_the_name_and_no_id_in_any_table(pool: PgPool) {
    for purge_the_farm in [true, false] {
        let api = Api::new(&pool).await;
        let paid = Paid::new(&api).await;
        let (purged, kept, name, gone, left) = if purge_the_farm {
            (
                api.farm,
                api.grain,
                "Fazenda São Carlos",
                vec![api.card, paid.transaction, paid.receivable],
                vec![paid.title, paid.settlement, paid.payable],
            )
        } else {
            (
                api.grain,
                api.farm,
                "Cerealista Pioneiro",
                vec![paid.title, paid.settlement, paid.payable],
                vec![paid.transaction, paid.receivable],
            )
        };
        let before = super::export::whole(&pool, purged).await;
        for id in &gone {
            assert!(
                before.contains(&id.to_string()),
                "{id} is in its own export"
            );
        }
        let kept_before = super::export::whole(&pool, kept).await;

        api.purge(purged).await;

        let tables: Vec<String> = sqlx::query_scalar(
            "SELECT c.relname::text FROM pg_class c JOIN pg_namespace n ON n.oid = c.relnamespace
             WHERE n.nspname = 'finance' AND c.relkind = 'r'",
        )
        .fetch_all(&pool)
        .await
        .unwrap();
        assert!(!tables.is_empty());
        for table in tables {
            for id in gone.iter().chain([&purged, &api.link]) {
                let sql = format!(
                    "SELECT count(*) FROM finance.\"{table}\" kept WHERE kept::text LIKE '%{id}%'"
                );
                assert_eq!(api.scalar(&sql).await, 0, "{id} in {table}");
            }
        }
        let after = super::export::whole(&pool, kept).await;
        assert_eq!(after, kept_before);
        assert!(after.contains(name), "{after}");
        for id in &left {
            assert!(after.contains(&id.to_string()), "{id} stays");
        }
    }
}
