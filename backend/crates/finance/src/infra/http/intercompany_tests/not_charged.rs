//! #140 N2 (AC-11 to AC-15, AC-34): "Não cobrar" on a balance between two companies closes and
//! opens both sides together, only by an owner of both, and shows nothing else of the other one.
use super::*;
use crate::enterprise::value_objects::calendar::today;
use crate::infra::http::intercompany_both_sides::BothSidesSwitch;
use crate::infra::http::{
    NotChargedPreviewKey, intercompany_not_charged_router, with_owner_directory,
};
use axum::Extension;

mod both_sides;
mod one_side;

const REASON: &str = "Despesa da outra companhia que não será cobrada.";
const UNDO: &str = "Lançado na conta errada.";
const PAIRS: &str = "/intercompany-settlements";
/// The payment of 1.000 with 50 of interest and 20 of discount.
const OWED: i64 = 1_030;

struct World {
    api: Api,
    pairs: Router,
    titles: Router,
    /// What B owes A.
    payable: Uuid,
    /// The same debt in A.
    receivable: Uuid,
    payment: Value,
}

impl World {
    async fn new(pool: &PgPool) -> Self {
        let api = Api::new(pool).await;
        let (_, payment) = api.pay(1_000).await;
        let (receivable, _) = api.receivable_of(payment["id"].as_str().unwrap()).await;
        let (pairs, titles) = Self::routers(&api, pool);
        Self {
            pairs: pairs.layer(Extension(BothSidesSwitch(true))),
            titles: titles.layer(Extension(BothSidesSwitch(true))),
            payable: id(&payment["expense"]["payable_title_id"]),
            receivable,
            payment,
            api,
        }
    }

    /// The routes as the release serves them.
    fn routers(api: &Api, pool: &PgPool) -> (Router, Router) {
        (
            intercompany_not_charged_router(
                pool.clone(),
                api.owners.clone(),
                NotChargedPreviewKey::new(&[7u8; 32]).unwrap(),
            ),
            with_owner_directory(api.finance.clone(), api.owners.clone()),
        )
    }

    async fn post(
        &self,
        actor: Actor,
        uri: &str,
        key: Option<Uuid>,
        body: &Value,
    ) -> (StatusCode, Value) {
        let mut request = Request::builder()
            .method(Method::POST)
            .uri(uri)
            .header("content-type", "application/json");
        if let Some(key) = key {
            request = request.header("idempotency-key", key.to_string());
        }
        let mut request = request.body(Body::from(body.to_string())).unwrap();
        request.extensions_mut().insert(actor.caller().clone());
        request.extensions_mut().insert(actor);
        let response = self.pairs.clone().oneshot(request).await.unwrap();
        let status = response.status();
        let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        (
            status,
            serde_json::from_slice(&bytes).unwrap_or(Value::Null),
        )
    }

    fn owner(&self, company_id: Uuid) -> Actor {
        self.api.actor(company_id, Who::Owner)
    }

    fn title_of(&self, company_id: Uuid) -> Uuid {
        if company_id == self.api.grain {
            self.payable
        } else {
            self.receivable
        }
    }

    async fn title(&self, company_id: Uuid) -> Value {
        let uri = format!("/titles/{}", self.title_of(company_id));
        let (status, body) = self
            .api
            .send(
                &self.titles,
                company_id,
                Who::Owner,
                Method::GET,
                &uri,
                None,
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{body}");
        body["data"].clone()
    }

    async fn body(&self, company_id: Uuid, amount: i64) -> Value {
        json!({
            "kind": "not_charged",
            "title_id": self.title_of(company_id),
            "amount": amount,
            "settled_on": today().to_string(),
            "reason": REASON,
            "version": self.title(company_id).await["version"],
        })
    }

    async fn preview(&self, company_id: Uuid, body: &Value) -> (StatusCode, Value) {
        self.post(
            self.owner(company_id),
            &format!("{PAIRS}/preview"),
            None,
            body,
        )
        .await
    }

    async fn previewed(&self, company_id: Uuid, amount: i64) -> Value {
        let mut body = self.body(company_id, amount).await;
        let (status, preview) = self.preview(company_id, &body).await;
        assert_eq!(status, StatusCode::OK, "{preview}");
        body["preview_token"] = preview["data"]["preview_token"].clone();
        body
    }

    async fn register(&self, company_id: Uuid, amount: i64) -> Value {
        let body = self.previewed(company_id, amount).await;
        let (status, pair) = self.post(self.owner(company_id), PAIRS, None, &body).await;
        assert_eq!(status, StatusCode::CREATED, "{pair}");
        pair["data"].clone()
    }

    async fn reverse(&self, company_id: Uuid, pair: &Value) -> (StatusCode, Value) {
        let version = self.title(company_id).await["version"].clone();
        self.post(
            self.owner(company_id),
            &format!("{PAIRS}/{}/reverse", id(&pair["id"])),
            None,
            &json!({ "reason": UNDO, "version": version }),
        )
        .await
    }

    async fn open(&self) -> [i64; 2] {
        [
            self.title(self.api.grain).await["open_amount"]
                .as_i64()
                .unwrap(),
            self.title(self.api.farm).await["open_amount"]
                .as_i64()
                .unwrap(),
        ]
    }

    async fn pair_rows(&self) -> i64 {
        self.api
            .scalar("SELECT count(*) FROM finance.intercompany_settlements")
            .await
    }

    /// An ordinary settlement of the company's side alone.
    async fn settle(&self, company_id: Uuid, amount: i64) {
        let account = self.api.account(company_id, "Banco", "2026-01-01").await;
        let (status, body) = self
            .api
            .finance(
                company_id,
                Method::POST,
                "/settlements",
                Some(json!({
                    "title_id": self.title_of(company_id),
                    "installment_number": 1,
                    "account_id": account,
                    "amount": amount,
                    "settled_on": today().to_string(),
                })),
            )
            .await;
        assert_eq!(status, StatusCode::CREATED, "{body}");
    }

    async fn close_month(&self, company_id: Uuid) {
        sqlx::query(
            "INSERT INTO finance.month_closes
               (id, company_id, month, closed_by, closed_at, close_cause)
             VALUES (gen_random_uuid(), $1, date_trunc('month', $2::date)::date,
                     gen_random_uuid(), now(), 'manual')",
        )
        .bind(company_id)
        .bind(today())
        .execute(&self.api.pool)
        .await
        .unwrap();
    }

    async fn reopen_months(&self) {
        sqlx::query(
            "UPDATE finance.month_closes
             SET reopened_by = gen_random_uuid(), reopened_at = now(),
                 reopen_reason = 'Lançamento atrasado.', reopen_cause = 'month_reopen'
             WHERE reopened_at IS NULL",
        )
        .execute(&self.api.pool)
        .await
        .unwrap();
    }
}

#[sqlx::test(migrations = false)]
async fn ac11_from_either_company_both_titles_close_together_and_no_account_moves(pool: PgPool) {
    let world = World::new(&pool).await;
    let api = &world.api;
    let balance = api.balance(api.card).await;
    let transactions = api.rows().await.transactions;

    for company_id in [api.farm, api.grain] {
        let pair = world.register(company_id, OWED).await;

        assert_eq!(world.open().await, [0, 0]);
        for side in [api.grain, api.farm] {
            let title = world.title(side).await;
            assert_eq!(title["status"], "not_charged", "{title}");
            assert_eq!(title["not_charged_amount"], OWED);
            let listed = title["not_charged"].as_array().unwrap().last().unwrap();
            assert_eq!(listed["purpose"], "intercompany_not_charged");
            assert_eq!(listed["intercompany_settlement_id"], pair["id"]);
            assert_eq!(listed["reason"], REASON);
        }
        let (status, body) = world.reverse(company_id, &pair).await;
        assert_eq!(status, StatusCode::OK, "{body}");
        assert_eq!(world.open().await, [OWED, OWED]);
    }
    assert_eq!(api.balance(api.card).await, balance);
    assert_eq!(api.rows().await.transactions, transactions);
}

#[sqlx::test(migrations = false)]
async fn the_preview_writes_nothing_and_shows_of_the_other_company_only_its_name(pool: PgPool) {
    let world = World::new(&pool).await;
    let api = &world.api;
    world.settle(api.grain, 30).await;
    let before = api.rows().await;

    let body = world.body(api.farm, 400).await;
    let (status, preview) = world.preview(api.farm, &body).await;

    assert_eq!(status, StatusCode::OK, "{preview}");
    let data = &preview["data"];
    assert_eq!(
        data["other_company"],
        json!({ "company_name": "Cerealista Pioneiro", "title_kind": "payable", "fits": true })
    );
    assert_eq!(data["this_company"]["company_name"], "Fazenda São Carlos");
    assert_eq!(data["this_company"]["open_amount"], OWED);
    assert_eq!(data["this_company"]["open_after"], OWED - 400);
    assert_absent(&preview, &[world.payable, api.grain], "preview");
    assert_eq!(api.rows().await, before);
    assert_eq!(world.pair_rows().await, 0);
}

#[sqlx::test(migrations = false)]
async fn ac12_a_partly_paid_title_takes_only_what_is_open_in_both(pool: PgPool) {
    let world = World::new(&pool).await;
    let api = &world.api;
    world.settle(api.grain, 700).await;
    let before = api.rows().await;

    for (company_id, amount, text) in [
        (
            api.grain,
            331,
            "O valor passa do que está em aberto nesta companhia.",
        ),
        (
            api.farm,
            331,
            "O valor passa do que está em aberto na outra companhia.",
        ),
    ] {
        let body = world.body(company_id, amount).await;
        let (status, refused) = world.preview(company_id, &body).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{refused}");
        assert_eq!(code(&refused), "settlement_exceeds_installment");
        assert_eq!(refused["error"]["message"], text);
    }
    assert_eq!(api.rows().await, before);

    world.register(api.farm, 330).await;
    assert_eq!(world.open().await, [0, OWED - 330]);
    assert_eq!(world.title(api.grain).await["status"], "settled");
}

#[sqlx::test(migrations = false)]
async fn only_an_owner_of_both_companies_on_the_screen_does_it(pool: PgPool) {
    let world = World::new(&pool).await;
    let api = &world.api;
    let pair = world.register(api.farm, 100).await;
    let body = world.previewed(api.farm, 100).await;
    let undo = json!({ "reason": UNDO, "version": body["version"] });
    let reversal = format!("{PAIRS}/{}/reverse", id(&pair["id"]));
    let before = api.rows().await;

    let half_owner = Actor::user(None, Uuid::now_v7(), api.farm, true, BTreeSet::new());
    let refused_as = async |actor: Actor| {
        let mut answers = Vec::new();
        for (uri, body) in [
            (format!("{PAIRS}/preview"), {
                let mut body = body.clone();
                body.as_object_mut().unwrap().remove("preview_token");
                body
            }),
            (PAIRS.to_string(), body.clone()),
            (reversal.clone(), undo.clone()),
        ] {
            let (status, answer) = world.post(actor.clone(), &uri, None, &body).await;
            assert_eq!(status, StatusCode::FORBIDDEN, "{uri}: {answer}");
            answers.push(answer);
        }
        answers
    };
    let half = refused_as(half_owner).await;
    let member = refused_as(api.actor(
        api.farm,
        Who::Member(&["title:read", "settlement:create", "settlement:delete"]),
    ))
    .await;
    assert_eq!(
        half, member,
        "one answer, so nothing says who owns the other"
    );
    refused_as(api.actor(api.farm, Who::Key)).await;
    let assistant = world
        .owner(api.farm)
        .with_assistant_connection(Uuid::now_v7());
    refused_as(assistant.clone()).await;

    let (status, _) = world.post(assistant, PAIRS, None, &json!([])).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "before the body is read");
    assert_eq!(api.rows().await, before);
    assert_eq!(world.pair_rows().await, 1);
}

#[sqlx::test(migrations = false)]
async fn the_title_says_who_may_not_charge_it_in_both_companies(pool: PgPool) {
    let world = World::new(&pool).await;
    let api = &world.api;
    let title = world.title(api.grain).await;
    assert_eq!(title["can_not_charge_pair"], true, "{title}");
    assert_eq!(title["can_not_charge"], false);
    let own = api.payable(500).await;
    let (_, own) = api
        .send(
            &world.titles,
            api.grain,
            Who::Owner,
            Method::GET,
            &format!("/titles/{own}"),
            None,
        )
        .await;
    assert_eq!(own["data"]["can_not_charge_pair"], false, "{own}");

    api.owners.disown(api.farm, api.owner);
    assert_eq!(world.title(api.grain).await["can_not_charge_pair"], false);
    api.owners.own(api.farm, api.owner);
    world.register(api.farm, OWED).await;
    assert_eq!(world.title(api.grain).await["can_not_charge_pair"], false);
}

#[sqlx::test(migrations = false)]
async fn a_title_that_is_not_between_companies_or_of_another_company_is_refused(pool: PgPool) {
    let world = World::new(&pool).await;
    let api = &world.api;
    let mut body = world.body(api.farm, 100).await;

    body["title_id"] = json!(world.payable);
    let (status, refused) = world.preview(api.farm, &body).await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{refused}");

    body["title_id"] = json!(api.title(api.farm, TitleKind::Receivable, 500).await);
    let (status, refused) = world.preview(api.farm, &body).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{refused}");
    assert_eq!(code(&refused), "intercompany_settlement_titles");

    body["kind"] = json!("offset");
    let (status, refused) = world.preview(api.farm, &body).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{refused}");
    assert_eq!(world.pair_rows().await, 0);
}

#[sqlx::test(migrations = false)]
async fn the_reason_and_the_date_are_checked(pool: PgPool) {
    let world = World::new(&pool).await;
    let api = &world.api;
    let body = world.body(api.farm, 100).await;
    for (field, value) in [
        ("reason", json!("curto")),
        (
            "settled_on",
            json!((today() + chrono::TimeDelta::days(1)).to_string()),
        ),
        (
            "settled_on",
            json!((today() - chrono::TimeDelta::days(1)).to_string()),
        ),
        ("amount", json!(0)),
    ] {
        let mut body = body.clone();
        body[field] = value;
        let (status, refused) = world.preview(api.farm, &body).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{refused}");
        assert_eq!(refused["error"]["field"], field, "{refused}");
    }
}

#[sqlx::test(migrations = false)]
async fn a_closed_month_in_either_company_refuses_it_and_its_reversal(pool: PgPool) {
    let world = World::new(&pool).await;
    let api = &world.api;
    let pair = world.register(api.farm, 100).await;
    let ready = world.previewed(api.farm, 200).await;
    let open = world.open().await;

    for (closed, name) in [
        (api.grain, "Cerealista Pioneiro"),
        (api.farm, "Fazenda São Carlos"),
    ] {
        world.close_month(closed).await;
        let registered = world.post(world.owner(api.farm), PAIRS, None, &ready).await;
        let reversed = world.reverse(api.farm, &pair).await;
        for (status, refused) in [registered, reversed] {
            assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{refused}");
            assert_eq!(code(&refused), "period_closed");
            let message = refused["error"]["message"].as_str().unwrap();
            assert!(message.contains(name), "{message}");
        }
        assert_eq!(world.open().await, open);
        world.reopen_months().await;
    }
    let (status, saved) = world.post(world.owner(api.farm), PAIRS, None, &ready).await;
    assert_eq!(status, StatusCode::CREATED, "{saved}");
}

#[sqlx::test(migrations = false)]
async fn ac13_the_other_company_reverses_it_once_and_every_row_stays(pool: PgPool) {
    let world = World::new(&pool).await;
    let api = &world.api;
    let pair = world.register(api.farm, OWED).await;
    let rows = api.rows().await;

    let (status, stale) = world
        .post(
            world.owner(api.grain),
            &format!("{PAIRS}/{}/reverse", id(&pair["id"])),
            None,
            &json!({ "reason": UNDO, "version": 0 }),
        )
        .await;
    assert_eq!(status, StatusCode::CONFLICT, "{stale}");

    let (status, reversed) = world.reverse(api.grain, &pair).await;
    assert_eq!(status, StatusCode::OK, "{reversed}");
    assert_eq!(reversed["data"]["reversed"]["reason"], UNDO);
    assert_eq!(world.open().await, [OWED, OWED]);
    let after = api.rows().await;
    assert_eq!(after.settlements, rows.settlements);
    assert_eq!(after.live_settlements, rows.live_settlements - 2);
    let marked = "SELECT count(*) FROM finance.offsets o
                  JOIN finance.intercompany_settlements p ON p.id = o.intercompany_settlement_id
                  WHERE o.reversed_by = p.deleted_by AND o.reversal_reason = p.reversal_reason";
    assert_eq!(api.scalar(marked).await, 2);

    let (status, again) = world.reverse(api.farm, &pair).await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{again}");
}

#[sqlx::test(migrations = false)]
async fn ac14_once_the_companies_share_no_owner_nobody_reverses_it(pool: PgPool) {
    let world = World::new(&pool).await;
    let api = &world.api;
    let pair = world.register(api.farm, OWED).await;

    api.owners.disown(api.grain, api.owner);
    let (status, refused) = world.reverse(api.farm, &pair).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{refused}");
    assert_eq!(world.open().await, [0, 0]);
}

#[sqlx::test(migrations = false)]
async fn ac15_each_company_alone_can_t_undo_it(pool: PgPool) {
    let world = World::new(&pool).await;
    let api = &world.api;
    world.register(api.farm, 100).await;
    let before = api.rows().await;

    for company_id in [api.grain, api.farm] {
        let title = world.title(company_id).await;
        let settlement = id(&title["settlements"][0]["id"]);
        let uri = format!("/settlements/{settlement}");
        for (method, body) in [
            (Method::DELETE, reversal()),
            (Method::PATCH, Some(json!({ "amount": 50 }))),
        ] {
            let (status, refused) = api.finance(company_id, method, &uri, body).await;
            assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{refused}");
            assert_eq!(code(&refused), "offset_is_intercompany");
        }
    }
    let (status, refused) = api
        .reverse(api.farm, Who::Owner, &world.payment["id"])
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{refused}");
    assert_eq!(code(&refused), "intercompany_title_has_settlements");
    assert_eq!(api.rows().await, before);
}

#[sqlx::test(migrations = false)]
async fn a_register_sent_again_saves_nothing_and_a_reversed_one_says_so(pool: PgPool) {
    let world = World::new(&pool).await;
    let api = &world.api;
    let key = Some(Uuid::now_v7());
    let owner = world.owner(api.farm);
    let body = world.previewed(api.farm, 400).await;

    let (status, first) = world.post(owner.clone(), PAIRS, key, &body).await;
    assert_eq!(status, StatusCode::CREATED, "{first}");
    let (status, again) = world.post(owner.clone(), PAIRS, key, &body).await;
    assert_eq!(status, StatusCode::OK, "{again}");
    assert_eq!(again["data"]["id"], first["data"]["id"]);
    assert_eq!(world.open().await, [OWED - 400, OWED - 400]);
    assert_eq!(world.pair_rows().await, 1);

    let mut other = body.clone();
    other["amount"] = json!(300);
    let (_, reused) = world.post(owner.clone(), PAIRS, key, &other).await;
    assert_eq!(code(&reused), "idempotency_key_reused", "{reused}");

    let (status, body_reversed) = world.reverse(api.grain, &first["data"]).await;
    assert_eq!(status, StatusCode::OK, "{body_reversed}");
    let (_, removed) = world.post(owner, PAIRS, key, &body).await;
    assert_eq!(code(&removed), "idempotency_record_removed", "{removed}");
    assert_eq!(world.open().await, [OWED, OWED]);
}

#[sqlx::test(migrations = false)]
async fn a_preview_of_either_title_as_it_was_is_stale(pool: PgPool) {
    let world = World::new(&pool).await;
    let api = &world.api;
    let body = world.previewed(api.farm, 400).await;
    world.settle(api.grain, 100).await;

    let (status, refused) = world.post(world.owner(api.farm), PAIRS, None, &body).await;

    assert_eq!(status, StatusCode::CONFLICT, "{refused}");
    assert_eq!(code(&refused), "preview_stale");
    assert_eq!(world.open().await, [OWED - 100, OWED]);
}

#[sqlx::test(migrations = false)]
async fn two_at_once_from_both_companies_save_one(pool: PgPool) {
    let world = World::new(&pool).await;
    let api = &world.api;
    let here = world.previewed(api.farm, OWED).await;
    let there = world.previewed(api.grain, OWED).await;

    let (one, other) = tokio::join!(
        world.post(world.owner(api.farm), PAIRS, None, &here),
        world.post(world.owner(api.grain), PAIRS, None, &there),
    );

    let saved = [&one, &other]
        .into_iter()
        .filter(|(status, _)| *status == StatusCode::CREATED)
        .count();
    assert_eq!(saved, 1, "{one:?} {other:?}");
    assert_eq!(world.pair_rows().await, 1);
    assert_eq!(world.open().await, [0, 0]);
}

#[sqlx::test(migrations = false)]
async fn ac34_each_company_audits_its_own_side_and_only_the_other_s_name(pool: PgPool) {
    let world = World::new(&pool).await;
    let api = &world.api;
    let pair = world.register(api.farm, OWED).await;
    let (status, body) = world.reverse(api.grain, &pair).await;
    assert_eq!(status, StatusCode::OK, "{body}");

    for (action, first, second) in [
        (
            "finance.intercompany_settlement.create",
            api.farm,
            api.grain,
        ),
        (
            "finance.intercompany_settlement.reverse",
            api.grain,
            api.farm,
        ),
    ] {
        let copies = api.audits(action).await;
        assert_eq!(copies.len(), 2, "{action}");
        for (copy, company_id) in copies.iter().zip([first, second]) {
            let (other, name) = if company_id == api.farm {
                (api.grain, "Cerealista Pioneiro")
            } else {
                (api.farm, "Fazenda São Carlos")
            };
            assert_eq!(copy["company_id"], json!(company_id));
            assert_eq!(copy["after"]["other_company_name"], name);
            assert_eq!(copy["after"]["reason"], REASON);
            assert_eq!(
                copy["after"]["title"]["id"],
                json!(world.title_of(company_id))
            );
            assert_eq!(
                copy["personal_fields"],
                json!(["/reason", "/reversal_reason", "/title/description"])
            );
            assert_absent(copy, &[other, world.title_of(other)], action);
        }
    }
    let export = super::export::whole(&pool, api.farm).await;
    assert!(export.contains("Não cobrado entre companhias"), "{export}");
    assert!(!export.contains(&world.payable.to_string()));
}

#[sqlx::test(migrations = false)]
async fn the_history_of_a_payroll_payment_s_pair_is_read_only_by_who_sees_the_payroll(
    pool: PgPool,
) {
    let world = World::new(&pool).await;
    let api = &world.api;
    for (mark, readers) in [
        (Some(false), "title:read"),
        (Some(true), "payroll:read"),
        (None, "payroll:read"),
    ] {
        sqlx::query("UPDATE finance.intercompany_payments SET payroll = $1")
            .bind(mark)
            .execute(&pool)
            .await
            .unwrap();
        let pair = world.register(api.farm, 100).await;
        let (status, body) = world.reverse(api.grain, &pair).await;
        assert_eq!(status, StatusCode::OK, "{body}");

        for action in ["create", "reverse"] {
            let action = format!("finance.intercompany_settlement.{action}");
            let copies = api.audits(&action).await;
            for copy in &copies[copies.len() - 2..] {
                assert_eq!(copy["read_permission"], readers, "{action} {mark:?}");
            }
        }
    }
}

#[sqlx::test(migrations = false)]
async fn a_removed_company_refuses_it_as_a_non_owner(pool: PgPool) {
    let world = World::new(&pool).await;
    let api = &world.api;
    let pair = world.register(api.farm, 100).await;
    let body = world.body(api.farm, 100).await;

    api.owners.remove_company(api.grain);

    let (status, refused) = world.preview(api.farm, &body).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{refused}");
    let (status, refused) = world.reverse(api.farm, &pair).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{refused}");
}

#[sqlx::test(migrations = false)]
async fn a_purge_keeps_the_other_company_s_side_and_refuses_what_needs_both(pool: PgPool) {
    let world = World::new(&pool).await;
    let api = &world.api;
    let pair = world.register(api.farm, 100).await;

    api.purge(api.grain).await;

    let title = world.title(api.farm).await;
    assert_eq!(title["open_amount"], OWED - 100);
    assert_eq!(title["can_not_charge_pair"], false);
    assert_eq!(
        title["not_charged"][0]["intercompany_settlement_id"],
        pair["id"]
    );
    let (status, refused) = world.reverse(api.farm, &pair).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{refused}");
    assert_eq!(code(&refused), "intercompany_settlement_side_purged");
    let body = world.body(api.farm, 100).await;
    let (_, refused) = world.preview(api.farm, &body).await;
    assert_eq!(code(&refused), "intercompany_payment_side_purged");
    let gone = format!(
        "SELECT count(*) FROM finance.intercompany_settlements p WHERE p::text LIKE '%{}%'",
        api.grain
    );
    assert_eq!(api.scalar(&gone).await, 0);

    api.purge(api.farm).await;
    assert_eq!(world.pair_rows().await, 0);
}
