//! Backlog #174 over HTTP: the refusal of a closed month names the typed date, so that the form
//! says it in the right place, the same to a person and to an integration key.

use super::*;

const MONTH_CLOSED: &str = "O mês 11/2026 está fechado no financeiro. Para fazer esta alteração, o dono precisa reabrir o mês.";

/// November's refusal, with the typed date it names.
fn november(field: Option<&str>) -> Value {
    let mut error = json!({
        "code": "period_closed", "message": MONTH_CLOSED, "scope": "month", "month": "2026-11"
    });
    if let Some(field) = field {
        error["field"] = json!(field);
    }
    error
}

impl Scene {
    fn callers(&self) -> [Actor; 2] {
        let granted: BTreeSet<String> = ["employee_payment:create", "employee_payment:delete"]
            .map(str::to_string)
            .into();
        let company_id = self.api.company_id;
        [
            Actor::user(None, self.api.user_id, company_id, false, granted.clone()),
            Actor::integration(None, Uuid::now_v7(), company_id, granted),
        ]
    }

    async fn close_november(&self) {
        sqlx::query(
            "INSERT INTO finance.month_closes
               (id, company_id, month, closed_by, closed_at, close_cause)
             VALUES (gen_random_uuid(), $1, '2026-11-01', gen_random_uuid(), now(), 'manual')",
        )
        .bind(self.api.company_id)
        .execute(&self.api.pool)
        .await
        .unwrap();
    }

    async fn refusal(&self, actor: &Actor, uri: &str, body: Value) -> Value {
        let mut request = Request::builder()
            .method(Method::POST)
            .uri(uri)
            .header("content-type", "application/json")
            .body(Body::from(body.to_string()))
            .unwrap();
        request.extensions_mut().insert(actor.caller().clone());
        request.extensions_mut().insert(actor.clone());
        let response = self.api.router.clone().oneshot(request).await.unwrap();
        let status = response.status();
        let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        let answer: Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{answer}");
        answer["error"].clone()
    }
}

#[sqlx::test(migrations = false)]
async fn a_closed_month_names_the_typed_date_it_refused(pool: PgPool) {
    let s = scene(&pool).await;
    let restored = s
        .api
        .created(
            "/accounts",
            json!({ "name": "Banco antigo", "kind": "cash", "opening_balance": 0, "opening_on": "2026-01-01" }),
        )
        .await;
    s.api
        .ok(
            Method::DELETE,
            &format!("/accounts/{}", id(&restored)),
            None,
        )
        .await;
    let removed = s.api.ok(Method::GET, "/accounts/removed", None).await;
    s.api
        .ok(
            Method::POST,
            &format!("/accounts/{}/restore", id(&restored)),
            Some(json!({ "version": removed["data"][0]["version"] })),
        )
        .await;
    s.launch("2026-11").await;
    let mut october = s.launch_event("2026-10");
    october.due_on = "2026-11-06".parse().unwrap();
    s.api.deliver(&october).await;
    s.close_november().await;
    sqlx::query(
        "INSERT INTO finance.account_period_closes
           (id, company_id, account_id, month, closed_by, closed_at, system_balance,
            compared_balance, compared_source, matched_lines)
         VALUES (gen_random_uuid(), $1, $2::uuid, '2026-11-01', gen_random_uuid(), now(), 0, 0,
                 'counted', 0)",
    )
    .bind(s.api.company_id)
    .bind(&s.cash)
    .execute(&pool)
    .await
    .unwrap();
    let paid = |account: &str| json!({ "account_id": account, "settled_on": "2026-11-28" });

    for (case, answer) in [
        (
            json!({ "reference_month": "2026-11", "paid_from": paid(&s.cash) }),
            json!({
                "code": "period_closed",
                "message": "A conta Caixa está fechada em 11/2026. Para lançar ou corrigir nesse mês, o dono precisa reabrir a conta.",
                "scope": "account", "month": "2026-11", "account_id": s.cash,
                "field": "paid_from.settled_on"
            }),
        ),
        (
            json!({ "reference_month": "2026-11", "due_on": "2026-12-15" }),
            november(Some("reference_month")),
        ),
        (
            json!({ "reference_month": "2026-12", "paid_from": paid(&id(&restored)) }),
            november(Some("paid_from.settled_on")),
        ),
        (
            json!({ "reference_month": "2026-12", "due_on": "2026-11-28" }),
            november(Some("due_on")),
        ),
        (
            json!({ "kind": "salary", "reference_month": "2026-10", "due_on": "2026-12-05" }),
            november(None),
        ),
        (
            json!({ "kind": "salary", "reference_month": "2026-11", "due_on": "2026-12-05" }),
            november(Some("reference_month")),
        ),
    ] {
        let mut body = json!({
            "employee_id": s.jose, "kind": "bonus", "amount": 100_000, "category_id": s.salaries
        });
        for (key, value) in case.as_object().unwrap() {
            body[key] = value.clone();
        }
        for actor in s.callers() {
            assert_eq!(
                s.refusal(&actor, "/employee-payments", body.clone()).await,
                answer,
                "{case}"
            );
        }
    }
}

#[sqlx::test(migrations = false)]
async fn a_cancel_answers_the_closed_month_with_or_without_a_settlement(pool: PgPool) {
    let s = scene(&pool).await;
    let saved = s.manual(CREATE_READ, "vacation", "2026-11").await;
    let vacation = id(&saved["data"]);
    let title = s.title_of(vacation.parse().unwrap()).await;
    let uri = format!("/employee-payments/{vacation}/cancel");
    s.close_november().await;

    for paid in [false, true] {
        if paid {
            assert_eq!(s.settle(title, 1_000).await.0, StatusCode::CREATED);
        }
        for actor in s.callers() {
            assert_eq!(
                s.refusal(&actor, &uri, Value::Null).await,
                november(None),
                "paid: {paid}"
            );
        }
    }
}
