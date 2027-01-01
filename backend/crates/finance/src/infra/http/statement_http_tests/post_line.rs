//! "Lançar" (#177): one call saves the lançamento of a line the system misses, with its match.
use std::time::Duration;

use shared_kernel::period_lock::hold_periods;

use super::*;
use crate::application::ports::planting_directory::PlantingInfo;
use crate::infra::database::export::export_company;

const POST: &str = "transaction:create";
const TEXT: &str = "Tarifa do pacote";
const NOT_SAVED: (i64, i64) = (0, 0);

/// The sample with other lines beside its own, each by its identifier, day and value.
fn ofx_with(lines: &[(&str, &str, &str)]) -> Vec<u8> {
    let text = String::from_utf8(ofx()).unwrap();
    let end = "</BANKTRANLIST>";
    let sample = &text[text.find("<STMTTRN>").unwrap()..text.find(end).unwrap()];
    let others: String = lines
        .iter()
        .map(|(fitid, day, amount)| {
            sample
                .replace("90000000017", fitid)
                .replace("20260727", day)
                .replace("-47.00", amount)
        })
        .collect();
    text.replacen(end, &format!("{others}{end}"), 1)
        .into_bytes()
}

async fn until_waiting(pool: &PgPool, requests: i64) {
    let waiting = async {
        loop {
            let found: i64 = sqlx::query_scalar(
                "SELECT count(*) FROM pg_stat_activity
                 WHERE datname = current_database() AND wait_event_type = 'Lock'",
            )
            .fetch_one(pool)
            .await
            .unwrap();
            if found >= requests {
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    };
    tokio::time::timeout(Duration::from_secs(30), waiting)
        .await
        .unwrap();
}

impl Api {
    fn clerk(&self) -> Actor {
        self.member(&readers(&[RECONCILE, POST]))
    }

    fn fee(&self) -> Value {
        json!({"category_id": self.category.id(), "description": TEXT})
    }

    fn line_path(&self, line: &Value) -> String {
        self.path(&format!(
            "/reconciliations/2026-07/lines/{}/transaction",
            line.as_str().unwrap()
        ))
    }

    async fn post_line(&self, actor: &Actor, line: &Value, body: Value) -> (StatusCode, Value) {
        self.call(actor, Method::POST, &self.line_path(line), Some(body))
            .await
    }

    async fn post_line_with(
        &self,
        actor: &Actor,
        key: Uuid,
        line: &Value,
        body: Value,
    ) -> (StatusCode, Value) {
        let request = Request::builder()
            .method(Method::POST)
            .uri(self.line_path(line))
            .header("content-type", "application/json")
            .header("idempotency-key", key.to_string())
            .body(Body::from(body.to_string()))
            .unwrap();
        self.send(actor, request).await
    }

    /// The line of this value in "No extrato, falta no sistema".
    async fn missing(&self, amount: i64) -> Value {
        let (status, body) = self.read(&self.owner()).await;
        assert_eq!(status, StatusCode::OK, "{body}");
        body["data"]["missing_in_system"]
            .as_array()
            .unwrap()
            .iter()
            .find(|line| line["amount_cents"] == amount)
            .unwrap()["id"]
            .clone()
    }

    /// The company's lançamentos and manual matches.
    async fn saved(&self) -> (i64, i64) {
        (
            self.rows("transactions").await,
            self.rows("statement_matches").await,
        )
    }

    async fn undo(&self, found: &Value) -> Value {
        let match_id = found["match_id"].as_str().unwrap();
        let path = self.path(&format!("/reconciliations/2026-07/matches/{match_id}"));
        let (status, body) = self.call(&self.owner(), Method::DELETE, &path, None).await;
        assert_eq!(status, StatusCode::OK, "{body}");
        body
    }

    async fn reverse(&self, entry: Uuid) {
        let stored = repositories(&self.pool);
        let mut transaction = stored
            .transactions
            .find(self.company_id, entry)
            .await
            .unwrap()
            .unwrap();
        transaction.reverse(Some("Lançada em dobro.".to_string()));
        let mut changes = Changes::audited(action(entry));
        changes.transactions.push(Stored::Changed(transaction));
        assert!(stored.unit_of_work.commit(changes).await.unwrap());
    }
}

fn id(value: &Value) -> Uuid {
    value.as_str().unwrap().parse().unwrap()
}

#[sqlx::test(migrations = false)]
async fn a_line_becomes_a_lancamento_already_matched(pool: PgPool) {
    let api = Api::new(&pool).await;
    api.transaction(CashDirection::In, 48_400, "2026-06-30")
        .await;
    let (_, uploaded) = api.upload(&api.owner(), &ofx()).await;
    assert_eq!(uploaded["data"]["balances"]["difference_cents"], -4_700);
    let line = api.missing(-4_700).await;
    let clerk = api.clerk();

    let (status, body) = api.post_line(&clerk, &line, api.fee()).await;

    assert_eq!(status, StatusCode::CREATED, "{body}");
    let data = &body["data"];
    assert_eq!(data["balances"]["system_cents"], 43_700);
    assert_eq!(data["balances"]["difference_cents"], 0);
    assert_eq!(data["missing_in_system"], json!([]));
    assert_eq!(data["missing_in_statement"], json!([]));
    let found = &data["matched"][0];
    assert_eq!(found["kind"], "manual");
    assert_eq!(found["lines"][0]["id"], line);
    let entry = &found["transactions"][0];
    assert_eq!(entry["occurred_on"], "2026-07-27");
    assert_eq!(entry["amount_cents"], -4_700);
    assert_eq!(entry["origin"], "manual");
    assert_eq!(entry["description"], TEXT);
    assert_eq!(entry["category_name"], "Tarifas");
    assert_eq!(api.saved().await, (2, 1));

    let (made_by, together): (Uuid, bool) = sqlx::query_as(
        "SELECT m.created_by, m.created_at = t.created_at
         FROM finance.statement_matches m
         JOIN finance.statement_match_transactions mt ON mt.match_id = m.id
         JOIN finance.transactions t ON t.id = mt.transaction_id",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!((Some(made_by), together), (clerk.user_id(), true));

    let registered = api.audits("finance.transaction.register").await;
    assert_eq!(registered.len(), 1);
    let registered = &registered[0]["payload"];
    assert_eq!(registered["after"]["statement_line_id"], line);
    assert_eq!(registered["after"]["description"], TEXT);
    assert_eq!(registered["personal_fields"], json!(["/description"]));
    let matched = api.audits("finance.statement_match.create").await;
    assert_eq!(matched.len(), 1);
    let after = &matched[0]["payload"]["after"];
    assert_eq!(after["line_ids"], json!([line]));
    assert_eq!(after["transaction_ids"], json!([entry["transaction_id"]]));
    assert_eq!(after["total"], -4_700);
    let leaked: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM outbox.events WHERE payload::text LIKE '%CESTA DE%'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(leaked, 0);

    let files = export_company(&pool, api.company_id).await.unwrap();
    for (path, value) in [
        ("financeiro/lancamentos.csv", TEXT),
        (
            "financeiro/conciliacoes.csv",
            entry["transaction_id"].as_str().unwrap(),
        ),
        ("financeiro/conciliacoes.csv", line.as_str().unwrap()),
    ] {
        let file = files.iter().find(|file| file.path() == path).unwrap();
        let text = String::from_utf8(file.bytes().to_vec()).unwrap();
        assert!(text.contains(value), "{path}: {value}");
    }
}

#[sqlx::test(migrations = false)]
async fn of_two_equal_lines_only_the_chosen_one_is_taken(pool: PgPool) {
    let api = Api::new(&pool).await;
    api.upload(&api.owner(), &ofx_with(&[("B1", "20260727", "-47.00")]))
        .await;
    let line = api.missing(-4_700).await;

    let (status, body) = api.post_line(&api.clerk(), &line, api.fee()).await;

    assert_eq!(status, StatusCode::CREATED, "{body}");
    assert_eq!(body["data"]["matched"][0]["lines"][0]["id"], line);
    let left = body["data"]["missing_in_system"].as_array().unwrap();
    assert_eq!(left.len(), 1);
    assert_ne!(left[0]["id"], line);
    let (status, body) = api.post_line(&api.clerk(), &left[0]["id"], api.fee()).await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    assert_eq!(api.saved().await, (2, 2));
}

#[sqlx::test(migrations = false)]
async fn the_sign_of_the_line_says_the_direction_and_a_saida_keeps_its_talhao(pool: PgPool) {
    let api = Api::new(&pool).await;
    let interest = Category::new(api.company_id, "Rendimentos", CategoryKind::Income).unwrap();
    let mut changes = Changes::audited(action(interest.id()));
    changes.categories.push(Stored::New(interest.clone()));
    assert!(
        repositories(&pool)
            .unit_of_work
            .commit(changes)
            .await
            .unwrap()
    );
    let planting_id = Uuid::now_v7();
    api.plantings.set(
        api.company_id,
        PlantingInfo {
            id: planting_id,
            field_name: "Talhão 1".to_string(),
            harvest_id: Uuid::now_v7(),
            removed: false,
        },
    );
    api.upload(&api.owner(), &ofx_with(&[("B1", "20260710", "100.00")]))
        .await;
    let (paid, received) = (api.missing(-4_700).await, api.missing(10_000).await);
    let mut fee = api.fee();
    fee["planting_id"] = json!(planting_id);
    let mut yields = json!({"category_id": interest.id(), "description": "Rendimento"});

    let (status, body) = api.post_line(&api.clerk(), &paid, fee).await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    yields["planting_id"] = json!(planting_id);
    let (status, body) = api.post_line(&api.clerk(), &received, yields.clone()).await;
    assert_eq!(
        (status, code(&body)),
        (StatusCode::UNPROCESSABLE_ENTITY, "invalid")
    );
    yields["planting_id"] = Value::Null;
    let (status, body) = api.post_line(&api.clerk(), &received, yields).await;
    assert_eq!(status, StatusCode::CREATED, "{body}");

    let stored: Vec<(String, i64, String, Option<Uuid>)> = sqlx::query_as(
        "SELECT direction, amount, to_char(occurred_on, 'YYYY-MM-DD'), planting_id
         FROM finance.transactions WHERE company_id = $1 ORDER BY amount",
    )
    .bind(api.company_id)
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(
        stored,
        [
            (
                "out".to_string(),
                4_700,
                "2026-07-27".to_string(),
                Some(planting_id)
            ),
            ("in".to_string(), 10_000, "2026-07-10".to_string(), None),
        ]
    );
}

#[sqlx::test(migrations = false)]
async fn two_people_on_one_line_make_one_lancamento(pool: PgPool) {
    let api = Api::new(&pool).await;
    api.upload(&api.owner(), &ofx()).await;
    let line = api.missing(-4_700).await;
    let (ana, bruno) = (api.clerk(), api.clerk());
    let mut held = pool.begin().await.unwrap();
    sqlx::query("LOCK TABLE finance.statement_matches IN SHARE MODE")
        .execute(&mut *held)
        .await
        .unwrap();

    let (first, second, ()) = tokio::join!(
        api.post_line(&ana, &line, api.fee()),
        api.post_line(&bruno, &line, api.fee()),
        async {
            until_waiting(&pool, 2).await;
            held.commit().await.unwrap();
        }
    );

    let (won, lost) = if first.0 == StatusCode::CREATED {
        (first, second)
    } else {
        (second, first)
    };
    assert_eq!(won.0, StatusCode::CREATED, "{}", won.1);
    assert_eq!(
        (lost.0, code(&lost.1)),
        (StatusCode::CONFLICT, "already_matched")
    );
    assert_eq!(
        lost.1["error"]["message"],
        "Esta linha ou este lançamento já está conciliado."
    );
    assert_eq!(api.saved().await, (1, 1));
}

#[sqlx::test(migrations = false)]
async fn a_line_the_system_already_paired_is_refused(pool: PgPool) {
    let api = Api::new(&pool).await;
    api.upload(&api.owner(), &ofx()).await;
    let line = api.missing(-4_700).await;
    api.transaction(CashDirection::Out, 4_700, "2026-07-28")
        .await;

    let (status, body) = api.post_line(&api.clerk(), &line, api.fee()).await;

    assert_eq!(
        (status, code(&body)),
        (StatusCode::CONFLICT, "already_matched")
    );
    assert_eq!(api.saved().await, (1, 0));
}

#[sqlx::test(migrations = false)]
async fn a_repeated_key_saves_once_and_serves_one_line(pool: PgPool) {
    let api = Api::new(&pool).await;
    api.upload(&api.owner(), &ofx_with(&[("B1", "20260710", "-12.00")]))
        .await;
    let (line, other) = (api.missing(-4_700).await, api.missing(-1_200).await);
    let (clerk, key) = (api.clerk(), Uuid::now_v7());

    let (status, first) = api.post_line_with(&clerk, key, &line, api.fee()).await;
    assert_eq!(status, StatusCode::CREATED, "{first}");
    let (status, again) = api.post_line_with(&clerk, key, &line, api.fee()).await;
    assert_eq!((status, &again), (StatusCode::OK, &first));
    let changed = json!({"category_id": api.category.id(), "description": "Outra tarifa"});
    for (line, body) in [(&line, changed), (&other, api.fee())] {
        let (status, refused) = api.post_line_with(&clerk, key, line, body).await;
        assert_eq!(
            (status, code(&refused)),
            (StatusCode::UNPROCESSABLE_ENTITY, "idempotency_key_reused")
        );
    }
    assert_eq!(api.saved().await, (1, 1));

    let entry = &first["data"]["matched"][0]["transactions"][0]["transaction_id"];
    api.reverse(id(entry)).await;
    let (status, refused) = api.post_line_with(&clerk, key, &line, api.fee()).await;
    assert_eq!(
        (status, code(&refused)),
        (
            StatusCode::UNPROCESSABLE_ENTITY,
            "idempotency_record_removed"
        )
    );
    assert_eq!(api.saved().await, (1, 0));
}

#[sqlx::test(migrations = false)]
async fn a_line_that_is_gone_or_of_another_company_is_not_found(pool: PgPool) {
    let api = Api::new(&pool).await;
    api.upload(&api.owner(), &ofx()).await;
    let line = api.missing(-4_700).await;
    let other = Api::new(&pool).await;
    other.upload(&other.owner(), &ofx()).await;

    let (status, body) = other
        .call(
            &other.owner(),
            Method::POST,
            &api.line_path(&line),
            Some(other.fee()),
        )
        .await;
    assert_eq!((status, code(&body)), (StatusCode::NOT_FOUND, "not_found"));
    let (status, body) = other.post_line(&other.owner(), &line, other.fee()).await;
    assert_eq!(
        (status, code(&body)),
        (StatusCode::NOT_FOUND, "statement_line_gone")
    );

    let replaced = String::from_utf8(ofx())
        .unwrap()
        .replace("-47.00", "-53.00")
        .into_bytes();
    api.upload(&api.owner(), &replaced).await;
    let (status, body) = api.post_line(&api.clerk(), &line, api.fee()).await;
    assert_eq!(
        (status, code(&body)),
        (StatusCode::NOT_FOUND, "statement_line_gone")
    );
    assert_eq!(
        body["error"]["message"],
        "Lançamento ou linha não encontrado neste mês."
    );
    let without_statement = api.path(&format!(
        "/reconciliations/2026-06/lines/{}/transaction",
        line.as_str().unwrap()
    ));
    let (status, body) = api
        .call(
            &api.clerk(),
            Method::POST,
            &without_statement,
            Some(api.fee()),
        )
        .await;
    assert_eq!((status, code(&body)), (StatusCode::NOT_FOUND, "not_found"));
    assert_eq!(api.saved().await, NOT_SAVED);
    assert_eq!(other.saved().await, NOT_SAVED);
}

#[sqlx::test(migrations = false)]
async fn what_any_lancamento_refuses_is_refused_and_saves_nothing(pool: PgPool) {
    let api = Api::new(&pool).await;
    api.upload(&api.owner(), &ofx_with(&[("B1", "20260710", "100.00")]))
        .await;
    let (paid, received) = (api.missing(-4_700).await, api.missing(10_000).await);
    let with = |field: &str, value: Value| {
        let mut body = api.fee();
        body[field] = value;
        body
    };
    let (invalid, missing) = (
        (StatusCode::UNPROCESSABLE_ENTITY, "invalid"),
        (StatusCode::NOT_FOUND, "not_found"),
    );
    let bad_request = (StatusCode::BAD_REQUEST, "bad_request");

    for (line, body, refusal) in [
        (
            &received,
            api.fee(),
            (StatusCode::UNPROCESSABLE_ENTITY, "category_kind_mismatch"),
        ),
        (&paid, with("category_id", json!(Uuid::now_v7())), missing),
        (&paid, with("planting_id", json!(Uuid::now_v7())), missing),
        (&paid, with("description", json!("  ")), invalid),
        (
            &paid,
            with("description", json!("x".repeat(10_001))),
            invalid,
        ),
        (&paid, with("amount", json!(1)), bad_request),
        (&paid, with("occurred_on", json!("2026-07-01")), bad_request),
    ] {
        let (status, refused) = api.post_line(&api.clerk(), line, body).await;
        assert_eq!((status, code(&refused)), refusal, "{refused}");
    }
    sqlx::query("UPDATE finance.accounts SET opening_on = '2026-07-28' WHERE id = $1")
        .bind(api.account.id())
        .execute(&pool)
        .await
        .unwrap();
    let (status, refused) = api.post_line(&api.clerk(), &paid, api.fee()).await;
    assert_eq!((status, code(&refused)), invalid);
    assert_eq!(refused["error"]["field"], "occurred_on");
    assert_eq!(api.saved().await, NOT_SAVED);
    assert!(api.audits("finance.transaction.register").await.is_empty());
}

#[sqlx::test(migrations = false)]
async fn a_closed_month_refuses_the_line_until_it_is_reopened(pool: PgPool) {
    let api = Api::new(&pool).await;
    api.upload(&api.owner(), &ofx()).await;
    let line = api.missing(-4_700).await;
    api.close("2026-07-01").await;

    let (status, body) = api.post_line(&api.clerk(), &line, api.fee()).await;
    assert_eq!(
        (status, code(&body)),
        (StatusCode::UNPROCESSABLE_ENTITY, "period_closed")
    );
    assert_eq!(
        body["error"]["message"],
        "A conta Sicredi está fechada em 07/2026. Para lançar ou corrigir nesse mês, o dono precisa reabrir a conta."
    );
    assert_eq!(api.saved().await, NOT_SAVED);

    let (status, body) = api.reopen_month(&api.owner(), "2026-07", REASON).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let (status, body) = api.post_line(&api.clerk(), &line, api.fee()).await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
}

#[sqlx::test(migrations = false)]
async fn a_month_closed_while_the_line_is_saved_refuses_it(pool: PgPool) {
    let api = Api::new(&pool).await;
    api.upload(&api.owner(), &ofx()).await;
    let line = api.missing(-4_700).await;
    let clerk = api.clerk();
    let mut closing = pool.begin().await.unwrap();
    hold_periods(&mut closing, &[(api.company_id, date("2026-07-01"))])
        .await
        .unwrap();

    let ((status, body), ()) = tokio::join!(api.post_line(&clerk, &line, api.fee()), async {
        until_waiting(&pool, 1).await;
        api.close("2026-07-01").await;
        closing.commit().await.unwrap();
    });

    assert_eq!(
        (status, code(&body)),
        (StatusCode::UNPROCESSABLE_ENTITY, "period_closed")
    );
    assert_eq!(api.saved().await, NOT_SAVED);
}

#[sqlx::test(migrations = false)]
async fn undone_the_pair_stays_apart_and_the_line_waits_for_its_lancamento(pool: PgPool) {
    let api = Api::new(&pool).await;
    api.upload(&api.owner(), &ofx()).await;
    let line = api.missing(-4_700).await;
    let clerk = api.clerk();
    let (_, posted) = api.post_line(&clerk, &line, api.fee()).await;
    let found = &posted["data"]["matched"][0];
    let entry = id(&found["transactions"][0]["transaction_id"]);

    let undone = api.undo(found).await;
    assert_eq!(undone["data"]["matched"], json!([]));
    assert_eq!(undone["data"]["missing_in_system"][0]["id"], line);
    assert_eq!(
        undone["data"]["missing_in_statement"][0]["transaction_id"],
        json!(entry)
    );

    let (status, refused) = api.post_line(&clerk, &line, api.fee()).await;
    assert_eq!(
        (status, code(&refused)),
        (StatusCode::CONFLICT, "line_already_posted")
    );
    assert_eq!(
        refused["error"]["message"],
        "Já existe um lançamento de R$ 47,00 em 27/07/2026 que foi separado desta linha. Concilie ou estorne esse lançamento antes de lançar de novo. Se for outro pagamento, use “Novo lançamento”."
    );
    assert_eq!(api.saved().await, (1, 0));

    let (status, by_hand) = api
        .matching(&clerk, std::slice::from_ref(&line), &[entry])
        .await;
    assert_eq!(status, StatusCode::CREATED, "{by_hand}");
    api.undo(&by_hand["data"]["matched"][0]).await;
    api.reverse(entry).await;
    let (status, body) = api.post_line(&clerk, &line, api.fee()).await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    assert_eq!(api.saved().await, (2, 1));
}

#[sqlx::test(migrations = false)]
async fn the_line_is_free_once_another_line_takes_its_lancamento(pool: PgPool) {
    let api = Api::new(&pool).await;
    api.upload(&api.owner(), &ofx_with(&[("B1", "20260727", "-47.00")]))
        .await;
    let line = api.missing(-4_700).await;
    let (_, posted) = api.post_line(&api.clerk(), &line, api.fee()).await;

    let undone = api.undo(&posted["data"]["matched"][0]).await;

    assert_eq!(undone["data"]["matched"][0]["kind"], "automatic");
    assert_eq!(undone["data"]["missing_in_system"][0]["id"], line);
    let (status, body) = api.post_line(&api.clerk(), &line, api.fee()).await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    assert_eq!(body["data"]["missing_in_system"], json!([]));
    assert_eq!(api.saved().await, (2, 1));
}

#[sqlx::test(migrations = false)]
async fn a_match_of_several_lancamentos_undone_pairs_none_of_them(pool: PgPool) {
    let api = Api::new(&pool).await;
    let mut entries = Vec::new();
    for (direction, amount) in [
        (CashDirection::Out, 4_700),
        (CashDirection::Out, 1_000),
        (CashDirection::In, 1_000),
    ] {
        entries.push(api.transaction(direction, amount, "2026-07-27").await.id());
    }
    let (_, uploaded) = api.upload(&api.owner(), &ofx()).await;
    let line = uploaded["data"]["matched"][0]["match_id"].clone();
    let (status, body) = api
        .matching(&api.clerk(), std::slice::from_ref(&line), &entries)
        .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");

    let undone = api.undo(&body["data"]["matched"][0]).await;

    assert_eq!(undone["data"]["matched"], json!([]));
    assert_eq!(undone["data"]["missing_in_statement_total"]["count"], 3);
    assert_eq!(api.rows("statement_auto_exclusions").await, 3);

    let (status, refused) = api.post_line(&api.clerk(), &line, api.fee()).await;
    assert_eq!(
        (status, code(&refused)),
        (StatusCode::CONFLICT, "line_already_posted")
    );
    assert_eq!(api.saved().await, (3, 0));
}

#[sqlx::test(migrations = false)]
async fn a_lancamento_of_another_day_taken_off_the_line_refuses_it_until_reversed(pool: PgPool) {
    let api = Api::new(&pool).await;
    let typed = api
        .transaction(CashDirection::Out, 4_700, "2026-07-26")
        .await
        .id();
    let (_, uploaded) = api.upload(&api.owner(), &ofx()).await;
    api.undo(&uploaded["data"]["matched"][0]).await;
    let line = api.missing(-4_700).await;

    let (status, refused) = api.post_line(&api.clerk(), &line, api.fee()).await;
    assert_eq!(
        (status, code(&refused)),
        (StatusCode::CONFLICT, "line_already_posted")
    );
    assert_eq!(
        refused["error"]["message"],
        "Já existe um lançamento de R$ 47,00 em 26/07/2026 que foi separado desta linha. Concilie ou estorne esse lançamento antes de lançar de novo. Se for outro pagamento, use “Novo lançamento”."
    );
    assert_eq!(api.saved().await, (1, 0));

    api.reverse(typed).await;
    let (status, body) = api.post_line(&api.clerk(), &line, api.fee()).await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
}

#[sqlx::test(migrations = false)]
async fn who_may_not_reconcile_or_register_is_refused(pool: PgPool) {
    let api = Api::new(&pool).await;
    api.upload(&api.owner(), &ofx()).await;
    let line = api.missing(-4_700).await;
    let everything = readers(&[RECONCILE, POST]);
    for actor in [
        api.member(&readers(&[RECONCILE])),
        api.member(&readers(&[POST])),
        api.member(&[RECONCILE, POST, "account:read"]),
        api.member(&[RECONCILE, POST, "transaction:read"]),
        api.key(&everything),
        api.owner().with_assistant_connection(Uuid::now_v7()),
        api.member(&everything)
            .with_assistant_connection(Uuid::now_v7()),
    ] {
        let (status, body) = api.post_line(&actor, &line, api.fee()).await;
        assert_eq!((status, code(&body)), (StatusCode::FORBIDDEN, "forbidden"));
    }
    assert_eq!(api.saved().await, NOT_SAVED);
}
