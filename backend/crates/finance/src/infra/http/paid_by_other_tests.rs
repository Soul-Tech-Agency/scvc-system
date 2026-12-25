use super::*;

const PERSON: &str = "Cerealista Boa Safra";
const JANUARY: &str = "from=2026-01-01&to=2026-01-31";

impl Api {
    async fn label(&self, name: &str) -> Value {
        self.created("/card-labels", json!({ "name": name })).await
    }

    async fn store_bill(&self) -> Value {
        self.created(
            "/titles",
            json!({
                "kind": "payable", "description": "Peça", "partner_id": self.supplier,
                "category_id": self.category("Energia").await,
                "installments": [{ "due_on": "2026-01-10", "amount": 9_000 }]
            }),
        )
        .await
    }

    async fn title(&self, title: &Value) -> Value {
        self.ok(Method::GET, &at("titles", title), None).await["data"].clone()
    }

    async fn undo_other(&self, title: &Value) -> (StatusCode, String) {
        self.error(
            Method::DELETE,
            &format!("{}/paid-by-other/1", at("titles", title)),
            None,
        )
        .await
    }

    /// What Energia cost in January, and how much of it other people paid.
    async fn january(&self) -> (i64, i64) {
        let report = self
            .ok(
                Method::GET,
                &format!("/finance/reports/categories?{JANUARY}"),
                None,
            )
            .await;
        report["data"]
            .as_array()
            .unwrap()
            .iter()
            .find(|line| line["category_name"] == "Energia")
            .map_or((0, 0), |line| {
                (
                    line["done"].as_i64().unwrap(),
                    line["paid_by_other"].as_i64().unwrap(),
                )
            })
    }

    async fn owed_to(&self, partner: Uuid) -> i64 {
        self.ok(
            Method::GET,
            &format!("/titles?kind=payable&partner_id={partner}"),
            None,
        )
        .await["meta"]["totals"]["open_amount"]
            .as_i64()
            .unwrap()
    }

    async fn close_whole_month(&self, month: &str) {
        sqlx::query(
            "INSERT INTO finance.month_closes
               (id, company_id, month, closed_by, closed_at, close_cause)
             VALUES (gen_random_uuid(), $1, $2, gen_random_uuid(), now(), 'manual')",
        )
        .bind(self.company_id)
        .bind(date(month))
        .execute(&self.pool)
        .await
        .unwrap();
    }
}

fn by_label(label: &Value) -> Value {
    json!({
        "installment_number": 1, "paid_on": "2026-01-10", "reimburse": false,
        "label_id": label["id"]
    })
}

fn pay_back(partner: Uuid) -> Value {
    json!({
        "installment_number": 1, "paid_on": "2026-01-10", "reimburse": true,
        "partner_id": partner
    })
}

fn route(title: &Value) -> String {
    format!("{}/paid-by-other", at("titles", title))
}

#[sqlx::test(migrations = false)]
async fn ac_28_what_the_company_will_not_pay_back_is_an_expense_with_no_account(pool: PgPool) {
    let (api, bank, _) = with_card(&pool).await;
    let label = api.label("Cartão da Pessoa Exemplo").await;
    let title = api.store_bill().await;
    let balance = api.balance_of(&bank["id"]).await;
    assert_eq!(api.january().await, (0, 0));

    let saved = api.created(&route(&title), by_label(&label)).await;

    assert_eq!(saved["amount"], 9_000);
    assert_eq!(saved["label_id"], label["id"]);
    assert_eq!(saved["partner_id"], Value::Null);
    assert_eq!(api.balance_of(&bank["id"]).await, balance);
    assert_eq!(api.january().await, (9_000, 9_000));
    let paid = api.title(&title).await;
    assert_eq!(paid["installments"][0]["open"], 0);
    assert_eq!(paid["installments"][0]["reimbursement"], Value::Null);
    let settlements = api
        .ok(
            Method::GET,
            &format!("/settlements?title_id={}", id(&title)),
            None,
        )
        .await;
    let settlement = &settlements["data"][0];
    assert_eq!(settlement["offset_purpose"], "paid_by_other");
    assert_eq!(settlement["card_label"]["name"], "Cartão da Pessoa Exemplo");
    assert_eq!(
        api.error(
            Method::DELETE,
            &format!("/settlements/{}", id(settlement)),
            None
        )
        .await,
        refused("settlement_paid_by_other")
    );
    assert_eq!(
        api.error(
            Method::PATCH,
            &format!("/settlements/{}", id(settlement)),
            Some(json!({ "amount": 100 }))
        )
        .await,
        refused("settlement_paid_by_other")
    );

    assert_eq!(api.undo_other(&title).await, ok_code());
    assert_eq!(api.january().await, (0, 0));
    assert_eq!(api.undo_other(&title).await, not_found());
    let again = api.created(&route(&title), by_label(&label)).await;
    assert_ne!(again["id"], saved["id"]);
}

#[sqlx::test(migrations = false)]
async fn ac_28b_what_the_company_pays_back_counts_once_when_it_pays(pool: PgPool) {
    let (api, bank, _) = with_card(&pool).await;
    let title = api.store_bill().await;
    assert_eq!(api.owed_to(api.supplier).await, 9_000);

    api.created(&route(&title), pay_back(api.buyer)).await;

    let marked = api.title(&title).await;
    assert_eq!(marked["installments"][0]["open"], 9_000);
    assert_eq!(marked["has_settlements"], false);
    assert_eq!(
        marked["installments"][0]["reimbursement"],
        json!({ "partner_id": api.buyer, "partner_name": PERSON, "paid_on": "2026-01-10" })
    );
    assert_eq!(api.owed_to(api.supplier).await, 0);
    assert_eq!(api.owed_to(api.buyer).await, 9_000);
    assert_eq!(api.january().await, (0, 0));

    let payment = api
        .created(
            "/settlements",
            json!({
                "title_id": title["id"], "installment_number": 1, "account_id": bank["id"],
                "amount": 9_000, "settled_on": "2026-01-20"
            }),
        )
        .await;

    assert_eq!(api.january().await, (9_000, 0));
    assert_eq!(api.owed_to(api.buyer).await, 0);
    assert_eq!(
        api.undo_other(&title).await,
        refused("reimbursement_has_payment")
    );
    api.owner(
        Method::DELETE,
        &format!("/settlements/{}", id(&payment)),
        None,
    )
    .await;
    assert_eq!(api.undo_other(&title).await, ok_code());
    assert_eq!(api.owed_to(api.supplier).await, 9_000);
}

#[sqlx::test(migrations = false)]
async fn the_same_request_again_saves_nothing_more(pool: PgPool) {
    let (api, ..) = with_card(&pool).await;
    let key = Uuid::now_v7();
    let named = json!({ "name": "Cartão da Pessoa Exemplo" });
    let (first, label) = api.keyed(None, "/card-labels", key, &named).await;
    let (second, again) = api.keyed(None, "/card-labels", key, &named).await;
    assert_eq!((first, second), (StatusCode::CREATED, StatusCode::OK));
    assert_eq!(label, again);
    assert_eq!(api.count("card_labels").await, 1);

    let label = &label["data"];
    for body in [by_label(label), pay_back(api.buyer)] {
        let title = api.store_bill().await;
        let key = Uuid::now_v7();
        let (first, saved) = api.keyed(None, &route(&title), key, &body).await;
        let (second, again) = api.keyed(None, &route(&title), key, &body).await;
        assert_eq!(
            (first, second),
            (StatusCode::CREATED, StatusCode::OK),
            "{again}"
        );
        assert_eq!(saved, again);

        let mut other = body.clone();
        other["paid_on"] = json!("2026-01-11");
        assert_eq!(
            code(api.keyed(None, &route(&title), key, &other).await),
            refused("idempotency_key_reused")
        );
        assert_eq!(api.undo_other(&title).await, ok_code());
        assert_eq!(
            code(api.keyed(None, &route(&title), key, &body).await),
            refused("idempotency_record_removed")
        );
    }
    assert_eq!(api.count("title_reimbursements").await, 1);
    assert_eq!(api.count("offset_card_labels").await, 1);
}

#[sqlx::test(migrations = false)]
async fn a_closed_month_refuses_what_another_person_paid(pool: PgPool) {
    let (api, ..) = with_card(&pool).await;
    let label = api.label("Cartão da Pessoa Exemplo").await;
    let title = api.store_bill().await;
    let closed = (StatusCode::CONFLICT, "period_closed".to_string());
    api.close_whole_month("2026-01-01").await;

    for body in [by_label(&label), pay_back(api.buyer)] {
        assert_eq!(
            api.error(Method::POST, &route(&title), Some(body)).await,
            closed
        );
    }
    assert_eq!(api.count("title_reimbursements").await, 0);
    assert_eq!(api.count("offset_card_labels").await, 0);
}

#[sqlx::test(migrations = false)]
async fn a_removed_label_pays_nothing_more_and_keeps_its_name_in_what_it_paid(pool: PgPool) {
    let (api, ..) = with_card(&pool).await;
    let label = api.label("Cartão da Pessoa Exemplo").await;
    let paid = api.store_bill().await;
    api.created(&route(&paid), by_label(&label)).await;
    let uri = at("card-labels", &label);
    assert_eq!(api.error(Method::DELETE, &uri, None).await, ok_code());

    let next = api.store_bill().await;
    assert_eq!(
        api.error(Method::POST, &route(&next), Some(by_label(&label)))
            .await,
        not_found()
    );
    api.ok(
        Method::PATCH,
        &uri,
        Some(json!({ "name": "Cartão de terceiro" })),
    )
    .await;
    let settlements = api
        .ok(
            Method::GET,
            &format!("/settlements?title_id={}", id(&paid)),
            None,
        )
        .await;
    assert_eq!(
        settlements["data"][0]["card_label"]["name"],
        "Cartão de terceiro"
    );
    let listed = api.ok(Method::GET, "/card-labels", None).await;
    assert_eq!(listed["meta"]["total"], 0);
}

#[sqlx::test(migrations = false)]
async fn another_company_neither_reads_nor_uses_them(pool: PgPool) {
    let (api, ..) = with_card(&pool).await;
    let label = api.label("Cartão da Pessoa Exemplo").await;
    let title = api.store_bill().await;
    api.created(&route(&title), pay_back(api.buyer)).await;

    let mut other = super::api(&pool).await;
    other.company_id = Uuid::now_v7();
    let uri = at("card-labels", &label);
    let listed = other.ok(Method::GET, "/card-labels", None).await;
    assert_eq!(listed["meta"]["total"], 0);
    assert_eq!(
        other
            .error(Method::PATCH, &uri, Some(json!({ "name": "Outro" })))
            .await,
        not_found()
    );
    assert_eq!(other.error(Method::DELETE, &uri, None).await, not_found());
    assert_eq!(
        other
            .error(Method::POST, &route(&title), Some(by_label(&label)))
            .await,
        not_found()
    );
    assert_eq!(other.undo_other(&title).await, not_found());
}

#[sqlx::test(migrations = false)]
async fn a_bill_owed_to_a_person_keeps_its_amount_and_is_not_removed(pool: PgPool) {
    let (api, ..) = with_card(&pool).await;
    let title = api.store_bill().await;
    api.created(&route(&title), pay_back(api.buyer)).await;
    let uri = at("titles", &title);

    assert_eq!(
        api.error(
            Method::PATCH,
            &uri,
            Some(json!({ "installments": [{ "due_on": "2026-01-10", "amount": 8_000 }] }))
        )
        .await,
        refused("title_has_settlements")
    );
    assert_eq!(
        api.error(Method::DELETE, &uri, None).await,
        refused("title_has_settlements")
    );
    assert_eq!(api.owed_to(api.buyer).await, 9_000);
}

#[sqlx::test(migrations = false)]
async fn the_export_and_the_purge_know_the_labels_and_the_reimbursements(pool: PgPool) {
    let (api, ..) = with_card(&pool).await;
    let label = api.label("Cartão da Pessoa Exemplo").await;
    let paid = api.store_bill().await;
    api.created(&route(&paid), by_label(&label)).await;
    let owed = api.store_bill().await;
    api.created(&route(&owed), pay_back(api.buyer)).await;

    let files = export_company(&pool, api.company_id).await.unwrap();
    for path in [
        "financeiro/cartoes_de_outras_pessoas.csv",
        "financeiro/pagos_com_cartao_de_outra_pessoa.csv",
        "financeiro/contas_a_reembolsar.csv",
    ] {
        let entry = files.iter().find(|entry| entry.path() == path).unwrap();
        let text = String::from_utf8(entry.bytes().to_vec()).unwrap();
        assert_eq!(text.lines().count(), 2, "{path}");
    }

    let repository = PgCompanyDataRepository::new(pool.clone());
    let counts = repository.count(api.company_id).await.unwrap();
    assert_eq!((counts.card_labels, counts.title_reimbursements), (1, 1));
    let done = repository
        .purge(
            api.company_id,
            &ActionPerformed::new(
                &api.as_owner(),
                "finance.company_purged",
                "company",
                api.company_id,
            ),
            &inbox("finance.company_purged"),
        )
        .await
        .unwrap();
    assert!(done);
    assert!(repository.count(api.company_id).await.unwrap().is_empty());
    assert_eq!(api.count("offset_card_labels").await, 0);
}
