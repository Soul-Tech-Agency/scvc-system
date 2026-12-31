//! SOC-22: a balance between two companies is paid on both sides at once, or on neither.
use super::*;
use crate::application::usecases::fixtures::WITHOUT_PAY;

const BOTH: &str = "/intercompany-settlements/both-sides";
const DIFFERING: &str = "/intercompany-settlements/differing";

struct Accounts {
    grain: Uuid,
    farm: Uuid,
}

impl World {
    async fn accounts(&self) -> Accounts {
        Accounts {
            grain: self
                .api
                .account(self.api.grain, "Banco G", "2026-01-01")
                .await,
            farm: self
                .api
                .account(self.api.farm, "Banco F", "2026-01-01")
                .await,
        }
    }

    async fn payment_body(&self, company_id: Uuid, accounts: &Accounts, amount: i64) -> Value {
        let (own, other) = if company_id == self.api.grain {
            (accounts.grain, accounts.farm)
        } else {
            (accounts.farm, accounts.grain)
        };
        json!({
            "title_id": self.title_of(company_id),
            "version": self.title(company_id).await["version"],
            "account_id": own,
            "other_account_id": other,
            "amount": amount,
            "settled_on": today().to_string(),
        })
    }

    async fn differing(&self, actor: Actor) -> (StatusCode, Value) {
        self.get(actor, DIFFERING).await
    }

    async fn get(&self, actor: Actor, uri: &str) -> (StatusCode, Value) {
        let mut request = Request::builder().uri(uri).body(Body::empty()).unwrap();
        request.extensions_mut().insert(actor.caller().clone());
        request.extensions_mut().insert(actor);
        let response = self.pairs.clone().oneshot(request).await.unwrap();
        let status = response.status();
        let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        (status, serde_json::from_slice(&bytes).unwrap())
    }

    async fn terms(&self, actor: Actor) -> (StatusCode, Value) {
        let title_id = self.title_of(actor.company_id());
        self.get(actor, &format!("{BOTH}?title_id={title_id}"))
            .await
    }

    async fn paid(&self, accounts: &Accounts, amount: i64) -> Value {
        let body = self.payment_body(self.api.grain, accounts, amount).await;
        let (status, paid) = self
            .post(self.owner(self.api.grain), BOTH, None, &body)
            .await;
        assert_eq!(status, StatusCode::CREATED, "{paid}");
        paid["data"].clone()
    }

    async fn undo(&self, actor: Actor, pair: &Value, reason: &str) -> (StatusCode, Value) {
        let version = self.title(actor.company_id()).await["version"].clone();
        self.post(
            actor,
            &format!("{BOTH}/{}/reverse", id(&pair["id"])),
            None,
            &json!({ "reason": reason, "version": version }),
        )
        .await
    }

    async fn refused(&self, actor: Actor, body: &Value, status: StatusCode, expected: &str) {
        let before = self.api.rows().await;
        let pairs = self.pair_rows().await;
        let (answered, refused) = self.post(actor, BOTH, None, body).await;
        assert_eq!(answered, status, "{refused}");
        assert_eq!(code(&refused), expected, "{refused}");
        assert_eq!(self.api.rows().await, before, "{expected}");
        assert_eq!(self.pair_rows().await, pairs, "{expected}");
    }
}

#[sqlx::test(migrations = false)]
async fn one_confirmation_moves_the_money_and_closes_both_titles_from_either_company(pool: PgPool) {
    let world = World::new(&pool).await;
    let api = &world.api;
    let accounts = world.accounts().await;

    let body = world.payment_body(api.grain, &accounts, 400).await;
    let (status, paid) = world.post(world.owner(api.grain), BOTH, None, &body).await;
    assert_eq!(status, StatusCode::CREATED, "{paid}");
    assert_eq!(paid["data"]["other_company_name"], "Fazenda São Carlos");
    assert_eq!(world.open().await, [OWED - 400, OWED - 400]);
    assert_eq!(api.balance(accounts.grain).await, -400);
    assert_eq!(api.balance(accounts.farm).await, 400);

    let body = world.payment_body(api.farm, &accounts, OWED - 400).await;
    let (status, paid) = world.post(world.owner(api.farm), BOTH, None, &body).await;
    assert_eq!(status, StatusCode::CREATED, "{paid}");
    assert_eq!(world.open().await, [0, 0]);
    for company_id in [api.grain, api.farm] {
        assert_eq!(world.title(company_id).await["status"], "settled");
    }
    assert_eq!(api.balance(accounts.grain).await, -OWED);
    assert_eq!(api.balance(accounts.farm).await, OWED);
}

#[sqlx::test(migrations = false)]
async fn each_company_audits_only_its_own_ids(pool: PgPool) {
    let world = World::new(&pool).await;
    let api = &world.api;
    let accounts = world.accounts().await;
    let body = world.payment_body(api.grain, &accounts, OWED).await;
    let (status, paid) = world.post(world.owner(api.grain), BOTH, None, &body).await;
    assert_eq!(status, StatusCode::CREATED, "{paid}");
    assert_absent(&paid, &[world.receivable, accounts.farm], "answer");

    let audited = api.audits("finance.settlement.register").await;
    assert_eq!(audited.len(), 2);
    for (company_id, others) in [
        (api.grain, [world.receivable, accounts.farm]),
        (api.farm, [world.payable, accounts.grain]),
    ] {
        let copy = audited
            .iter()
            .find(|copy| copy["company_id"] == json!(company_id))
            .unwrap();
        assert_absent(copy, &others, "audit");
    }
}

#[sqlx::test(migrations = false)]
async fn a_repeated_request_answers_the_first_and_pays_once(pool: PgPool) {
    let world = World::new(&pool).await;
    let api = &world.api;
    let accounts = world.accounts().await;
    let body = world.payment_body(api.grain, &accounts, 400).await;
    let key = Some(Uuid::now_v7());

    let (status, first) = world.post(world.owner(api.grain), BOTH, key, &body).await;
    assert_eq!(status, StatusCode::CREATED, "{first}");
    let (status, again) = world.post(world.owner(api.grain), BOTH, key, &body).await;

    assert_eq!(status, StatusCode::OK, "{again}");
    assert_eq!(again["data"]["id"], first["data"]["id"]);
    assert_eq!(world.open().await, [OWED - 400, OWED - 400]);
}

#[sqlx::test(migrations = false)]
async fn two_sends_at_once_with_one_key_pay_once(pool: PgPool) {
    let world = World::new(&pool).await;
    let api = &world.api;
    let accounts = world.accounts().await;
    let body = world.payment_body(api.grain, &accounts, 400).await;
    let key = Some(Uuid::now_v7());
    let send = || world.post(world.owner(api.grain), BOTH, key, &body);

    let row = held(&pool, TITLE_ROW, world.payable).await;
    let ((one, first), (other, second), ()) = tokio::join!(send(), send(), async {
        waiting(&pool, 2).await;
        row.rollback().await.unwrap();
    });

    let mut statuses = [one, other];
    statuses.sort();
    assert_eq!(
        statuses,
        [StatusCode::OK, StatusCode::CREATED],
        "{first} {second}"
    );
    assert_eq!(first["data"]["id"], second["data"]["id"]);
    assert_eq!(world.pair_rows().await, 1);
    assert_eq!(world.open().await, [OWED - 400, OWED - 400]);
    assert_eq!(api.balance(accounts.grain).await, -400);
    assert_eq!(api.balance(accounts.farm).await, 400);
}

/// The payment of both sides and an ordinary "Dar baixa" of the payable reach its row together,
/// the winner first.
async fn one_wins(pool: PgPool, both_sides_first: bool) {
    let world = World::new(&pool).await;
    let api = &world.api;
    let accounts = world.accounts().await;
    let body = world.payment_body(api.grain, &accounts, 400).await;
    let ordinary = json!({
        "title_id": world.payable,
        "installment_number": 1,
        "account_id": accounts.grain,
        "amount": 400,
        "settled_on": today().to_string(),
    });

    let row = held(&pool, TITLE_ROW, world.payable).await;
    let ((both, paid), (one, settled), ()) = tokio::join!(
        async {
            if !both_sides_first {
                waiting(&pool, 1).await;
            }
            world.post(world.owner(api.grain), BOTH, None, &body).await
        },
        async {
            if both_sides_first {
                waiting(&pool, 1).await;
            }
            api.finance(api.grain, Method::POST, "/settlements", Some(ordinary))
                .await
        },
        async {
            waiting(&pool, 2).await;
            row.rollback().await.unwrap();
        }
    );

    let (won, lost, farm) = if both_sides_first {
        (both, one, 400)
    } else {
        (one, both, 0)
    };
    assert_eq!(won, StatusCode::CREATED, "{paid} {settled}");
    assert_eq!(lost, StatusCode::CONFLICT, "{paid} {settled}");
    assert_eq!(world.open().await, [OWED - 400, OWED - farm]);
    assert_eq!(world.pair_rows().await, i64::from(both_sides_first));
    assert_eq!(api.balance(accounts.grain).await, -400);
    assert_eq!(api.balance(accounts.farm).await, farm);
}

#[sqlx::test(migrations = false)]
async fn a_payment_of_both_sides_wins_over_an_ordinary_one_at_the_same_time(pool: PgPool) {
    one_wins(pool, true).await;
}

#[sqlx::test(migrations = false)]
async fn an_ordinary_payment_wins_over_one_of_both_sides_at_the_same_time(pool: PgPool) {
    one_wins(pool, false).await;
}

#[sqlx::test(migrations = false)]
async fn companies_that_already_differ_are_refused_and_listed(pool: PgPool) {
    let world = World::new(&pool).await;
    let api = &world.api;
    let accounts = world.accounts().await;
    let (_, equal) = world.differing(world.owner(api.grain)).await;
    assert_eq!(equal["data"], json!([]));

    world.settle(api.grain, 30).await;

    for company_id in [api.grain, api.farm] {
        let body = world.payment_body(company_id, &accounts, 100).await;
        world
            .refused(
                world.owner(company_id),
                &body,
                StatusCode::UNPROCESSABLE_ENTITY,
                "intercompany_sides_differ",
            )
            .await;
    }
    let (status, listed) = world.differing(world.owner(api.farm)).await;
    assert_eq!(status, StatusCode::OK, "{listed}");
    assert_eq!(
        listed["data"],
        json!([{
            "title_id": world.receivable,
            "open_amount": OWED,
            "other_company_name": "Cerealista Pioneiro",
            "other_open_amount": OWED - 30,
        }])
    );
    let (_, hidden) = world
        .differing(api.actor(api.farm, Who::Member(&["title:read"])))
        .await;
    assert_eq!(hidden["data"], json!([]));
}

#[sqlx::test(migrations = false)]
async fn it_takes_the_permission_in_both_companies(pool: PgPool) {
    let world = World::new(&pool).await;
    let api = &world.api;
    let accounts = world.accounts().await;
    let body = world.payment_body(api.grain, &accounts, 100).await;
    let user_id = Uuid::now_v7();
    let holding = |permissions: &[&str]| {
        let permissions = permissions.iter().map(|name| name.to_string()).collect();
        Actor::user(None, user_id, api.grain, false, permissions)
    };
    let member = holding(&["settlement:create", "account:read"]);

    for actor in [member.clone(), api.actor(api.grain, Who::Key)] {
        world
            .refused(actor, &body, StatusCode::FORBIDDEN, "forbidden")
            .await;
    }
    api.owners.grant(api.farm, user_id, "settlement:create");
    world
        .refused(member.clone(), &body, StatusCode::FORBIDDEN, "forbidden")
        .await;
    api.owners.grant(api.farm, user_id, "account:read");
    for permission in ["settlement:create", "account:read"] {
        world
            .refused(
                holding(&[permission]),
                &body,
                StatusCode::FORBIDDEN,
                "forbidden",
            )
            .await;
    }
    let (status, paid) = world.post(member, BOTH, None, &body).await;
    assert_eq!(status, StatusCode::CREATED, "{paid}");
}

#[sqlx::test(migrations = false)]
async fn a_closed_month_in_either_company_or_a_wrong_account_leaves_both_as_they_were(
    pool: PgPool,
) {
    let world = World::new(&pool).await;
    let api = &world.api;
    let accounts = world.accounts().await;
    let body = world.payment_body(api.grain, &accounts, 100).await;

    for company_id in [api.grain, api.farm] {
        world.close_month(company_id).await;
        world
            .refused(
                world.owner(api.grain),
                &body,
                StatusCode::UNPROCESSABLE_ENTITY,
                "period_closed",
            )
            .await;
        world.reopen_months().await;
    }
    for (field, value, status, expected) in [
        (
            "other_account_id",
            json!(accounts.grain),
            StatusCode::NOT_FOUND,
            "not_found",
        ),
        (
            "amount",
            json!(OWED + 1),
            StatusCode::UNPROCESSABLE_ENTITY,
            "settlement_exceeds_installment",
        ),
        (
            "amount",
            json!(0),
            StatusCode::UNPROCESSABLE_ENTITY,
            "invalid",
        ),
        ("version", json!(99), StatusCode::CONFLICT, "conflict"),
    ] {
        let mut body = body.clone();
        body[field] = value;
        world
            .refused(world.owner(api.grain), &body, status, expected)
            .await;
    }
}

#[sqlx::test(migrations = false)]
async fn neither_company_undoes_its_side_alone(pool: PgPool) {
    let world = World::new(&pool).await;
    let api = &world.api;
    let accounts = world.accounts().await;
    let body = world.payment_body(api.grain, &accounts, 400).await;
    let (status, paid) = world.post(world.owner(api.grain), BOTH, None, &body).await;
    assert_eq!(status, StatusCode::CREATED, "{paid}");

    for company_id in [api.grain, api.farm] {
        let settlement: Uuid = sqlx::query_scalar(
            "SELECT id FROM finance.settlements WHERE company_id = $1 AND title_id = $2",
        )
        .bind(company_id)
        .bind(world.title_of(company_id))
        .fetch_one(&api.pool)
        .await
        .unwrap();
        let (status, refused) = api
            .finance(
                company_id,
                Method::DELETE,
                &format!("/settlements/{settlement}"),
                Some(json!({ "reason": UNDO })),
            )
            .await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{refused}");
        assert_eq!(code(&refused), "settlement_on_both_sides");
    }
    assert_eq!(world.open().await, [OWED - 400, OWED - 400]);

    let (_, refused) = world.reverse(api.grain, &paid["data"]).await;
    assert_eq!(code(&refused), "not_found", "it isn't a Não cobrado");
}

#[sqlx::test(migrations = false)]
async fn undoing_opens_both_titles_and_takes_back_both_transactions_from_either_company(
    pool: PgPool,
) {
    let world = World::new(&pool).await;
    let api = &world.api;

    let accounts = world.accounts().await;
    let before = api.rows().await.live_transactions;
    for (company_id, payroll) in [(api.grain, false), (api.farm, true)] {
        sqlx::query("UPDATE finance.intercompany_payments SET payroll = $1")
            .bind(payroll)
            .execute(&api.pool)
            .await
            .unwrap();
        let pair = world.paid(&accounts, 400).await;
        let title = world.title(company_id).await;
        assert!(
            title["settlements"]
                .as_array()
                .unwrap()
                .iter()
                .any(|settlement| settlement["both_sides"]["id"] == pair["id"]),
            "{title}"
        );

        let (status, undone) = world.undo(world.owner(company_id), &pair, UNDO).await;

        assert_eq!(status, StatusCode::OK, "{undone}");
        assert_eq!(world.open().await, [OWED, OWED]);
        assert_eq!(api.rows().await.live_transactions, before);
        assert_eq!(api.balance(accounts.grain).await, 0);
        assert_eq!(api.balance(accounts.farm).await, 0);
        let (status, again) = world.undo(world.owner(company_id), &pair, UNDO).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{again}");
    }

    let audited = api.audits("finance.settlement.remove").await;
    let readers: Vec<&Value> = audited
        .iter()
        .map(|copy| &copy["read_permission"])
        .collect();
    assert_eq!(
        readers,
        ["title:read", "title:read", "payroll:read", "payroll:read"]
    );
    for copy in &audited {
        let others = if copy["company_id"] == json!(api.grain) {
            world.receivable
        } else {
            world.payable
        };
        assert_absent(copy, &[others], "audit");
    }
}

#[sqlx::test(migrations = false)]
async fn each_company_exports_its_side_of_every_pair_and_the_other_by_name(pool: PgPool) {
    let world = World::new(&pool).await;
    let api = &world.api;
    let accounts = world.accounts().await;
    let undone = world.paid(&accounts, 400).await;
    let (status, answer) = world.undo(world.owner(api.grain), &undone, UNDO).await;
    assert_eq!(status, StatusCode::OK, "{answer}");
    let live = world.paid(&accounts, 300).await;
    let waived = world.register(api.grain, 100).await;

    for (company_id, other_name, other_ids) in [
        (
            api.grain,
            "Fazenda São Carlos",
            [api.farm, accounts.farm, world.receivable],
        ),
        (
            api.farm,
            "Cerealista Pioneiro",
            [api.grain, accounts.grain, world.payable],
        ),
    ] {
        let path = "financeiro/acertos_entre_companhias.csv";
        let exported = super::super::export::rows(&pool, company_id, path).await;
        assert_eq!(exported.len(), 3);
        for (pair, kind, amount, reversal) in [
            (&undone, "Pagamento", "4,00", UNDO),
            (&live, "Pagamento", "3,00", ""),
            (&waived, "Não cobrado", "1,00", ""),
        ] {
            let row = super::super::export::row(&exported, id(&pair["id"]));
            assert_eq!(row["Tipo"], kind);
            assert_eq!(row["Outra companhia"], other_name);
            assert_eq!(row["Valor"], amount);
            assert_eq!(row["Motivo do estorno"], reversal);
            assert_eq!(row["Estornado em"].is_empty(), reversal.is_empty());
            let (table, column) = if kind == "Pagamento" {
                ("settlements", "Id da baixa")
            } else {
                ("offsets", "Id da compensação")
            };
            let owned = format!(
                "SELECT count(*) FROM finance.{table}
                 WHERE id = '{}' AND company_id = '{company_id}'",
                row[column]
            );
            assert_eq!(api.scalar(&owned).await, 1, "{column}");
        }
        let whole = super::super::export::whole(&pool, company_id).await;
        for other_id in other_ids {
            assert!(!whole.contains(&other_id.to_string()), "{other_name}");
        }
    }
}

#[sqlx::test(migrations = false)]
async fn a_refused_undo_leaves_both_sides_paid(pool: PgPool) {
    let world = World::new(&pool).await;
    let api = &world.api;
    let pair = world.paid(&world.accounts().await, 400).await;
    let user_id = Uuid::now_v7();
    let member = Actor::user(
        None,
        user_id,
        api.grain,
        false,
        ["settlement:delete".to_string()].into(),
    );

    for (actor, reason, status) in [
        (member.clone(), UNDO, StatusCode::FORBIDDEN),
        (
            world.owner(api.grain),
            "  ",
            StatusCode::UNPROCESSABLE_ENTITY,
        ),
    ] {
        let (answered, refused) = world.undo(actor, &pair, reason).await;
        assert_eq!(answered, status, "{refused}");
    }
    for company_id in [api.grain, api.farm] {
        world.close_month(company_id).await;
        let (_, refused) = world.undo(world.owner(api.grain), &pair, UNDO).await;
        assert_eq!(code(&refused), "period_closed", "{refused}");
        world.reopen_months().await;
    }
    assert_eq!(world.open().await, [OWED - 400, OWED - 400]);

    api.owners.grant(api.farm, user_id, "settlement:delete");
    let (status, undone) = world.undo(member, &pair, UNDO).await;
    assert_eq!(status, StatusCode::OK, "{undone}");
    assert_eq!(world.open().await, [OWED, OWED]);
}

#[sqlx::test(migrations = false)]
async fn the_screen_reads_the_other_company_s_accounts_only_with_the_permissions_there(
    pool: PgPool,
) {
    let world = World::new(&pool).await;
    let api = &world.api;
    let accounts = world.accounts().await;
    assert_eq!(world.title(api.grain).await["can_settle_both_sides"], true);

    let (status, terms) = world.terms(world.owner(api.grain)).await;
    assert_eq!(status, StatusCode::OK, "{terms}");
    let data = &terms["data"];
    assert_eq!(data["other_company_name"], "Fazenda São Carlos");
    assert_eq!(data["open_amount"], OWED);
    assert_eq!(data["differs"], false);
    let listed = data["other_accounts"].as_array().unwrap();
    assert!(listed.contains(&json!({ "id": accounts.farm, "name": "Banco F" })));
    assert_absent(data, &[accounts.grain, world.receivable], "terms");

    let user_id = Uuid::now_v7();
    let member = Actor::user(
        None,
        user_id,
        api.grain,
        false,
        ["settlement:create".to_string(), "account:read".to_string()].into(),
    );
    api.owners.grant(api.farm, user_id, "settlement:create");
    let (status, refused) = world.terms(member.clone()).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{refused}");
    api.owners.grant(api.farm, user_id, "account:read");
    let (status, terms) = world.terms(member).await;
    assert_eq!(status, StatusCode::OK, "{terms}");
}

#[sqlx::test(migrations = false)]
async fn who_may_not_see_the_pay_finds_no_payroll_balance_and_no_payment_of_one(pool: PgPool) {
    let world = World::new(&pool).await;
    let api = &world.api;
    let accounts = world.accounts().await;
    let pair = world.paid(&accounts, 400).await;
    let user_id = Uuid::now_v7();
    let holding = |company_id: Uuid, permissions: &[&str]| {
        let permissions = permissions.iter().map(|name| name.to_string()).collect();
        Actor::user(None, user_id, company_id, false, permissions)
    };
    api.owners.grant(api.farm, user_id, "settlement:delete");
    api.owners.grant(api.grain, user_id, "title:read");
    let mark = async |payroll: bool| {
        sqlx::query("UPDATE finance.intercompany_payments SET payroll = $1")
            .bind(payroll)
            .execute(&pool)
            .await
            .unwrap();
    };
    mark(true).await;

    let clerk = holding(api.grain, &["title:read", "settlement:delete", WITHOUT_PAY]);
    let before = api.rows().await;
    let hidden = world.undo(clerk.clone(), &pair, UNDO).await;
    let unknown = world
        .undo(clerk, &json!({ "id": Uuid::now_v7() }), UNDO)
        .await;
    assert_eq!(hidden.0, StatusCode::NOT_FOUND, "{}", hidden.1);
    assert_eq!(hidden, unknown);
    assert_eq!(api.rows().await, before);

    world.settle(api.grain, 30).await;
    for (payroll, granted, pay_there, listed) in [
        (true, vec!["title:read", WITHOUT_PAY], false, 0),
        (false, vec!["title:read", WITHOUT_PAY], false, 1),
        (true, vec!["title:read"], false, 0),
        (true, vec!["title:read"], true, 1),
        (true, vec!["title:read", WITHOUT_PAY], true, 0),
    ] {
        if pay_there {
            api.owners.grant(api.grain, user_id, "salary:read");
        }
        mark(payroll).await;
        let (status, body) = world.differing(holding(api.farm, &granted)).await;
        assert_eq!(status, StatusCode::OK, "{body}");
        assert_eq!(
            body["data"].as_array().unwrap().len(),
            listed,
            "{granted:?}"
        );
    }
}
