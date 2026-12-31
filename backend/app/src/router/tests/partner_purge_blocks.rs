use uuid::Uuid;

use super::titles_from_notes::leave_one_connection;
use super::*;

struct World {
    api: Running,
    token: String,
    company: String,
}

impl World {
    async fn new(pool: PgPool) -> Self {
        let api = Running::start(pool).await;
        let token = api.sign_up_and_log_in().await;
        let company = api.company_of(&token).await;
        Self {
            api,
            token,
            company,
        }
    }

    fn company_id(&self) -> Uuid {
        self.company.parse().unwrap()
    }

    async fn call(&self, path: &str, body: Option<Value>) -> (StatusCode, Value) {
        let (status, _, answer) = self
            .api
            .call("POST", path, Some(&self.token), Some(&self.company), body)
            .await;
        (status, answer)
    }

    async fn partner(&self) -> Uuid {
        let body = json!({ "name": "João", "person_kind": "individual", "types": ["producer"] });
        let (status, answer) = self.call("/partners", Some(body)).await;
        assert_eq!(status, StatusCode::CREATED, "{answer}");
        answer["data"]["id"].as_str().unwrap().parse().unwrap()
    }

    async fn purge(&self, partner: Uuid) -> (StatusCode, Value) {
        self.call(&format!("/partners/{partner}/purge"), None).await
    }

    async fn balance(&self, company: Uuid, partner: Uuid, quantity: i64) {
        sqlx::query(
            "INSERT INTO inventory.stock_balances
               (company_id, product_id, owner_id, harvest_id, quantity, value)
             VALUES ($1, $2, $3, NULL, $4, 0)",
        )
        .bind(company)
        .bind(Uuid::now_v7())
        .bind(partner)
        .bind(quantity)
        .execute(&self.api.pool)
        .await
        .unwrap();
    }

    async fn title(&self, company: Uuid, partner: Uuid, settled: i64) {
        let (id, category) = (Uuid::now_v7(), Uuid::now_v7());
        sqlx::query(
            "INSERT INTO finance.categories (id, company_id, name, kind, created_at)
             VALUES ($1, $2, $1::text, 'income', now())",
        )
        .bind(category)
        .bind(company)
        .execute(&self.api.pool)
        .await
        .unwrap();
        let mut tx = self.api.pool.begin().await.unwrap();
        sqlx::query(
            "INSERT INTO finance.titles
               (id, company_id, kind, partner_id, description, category_id, origin, created_at)
             VALUES ($1, $2, 'receivable', $3, 'Venda', $4, 'manual', now())",
        )
        .bind(id)
        .bind(company)
        .bind(partner)
        .bind(category)
        .execute(&mut *tx)
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO finance.installments
               (title_id, company_id, number, due_on, amount, settled)
             VALUES ($1, $2, 1, '2026-12-20', 100, $3)",
        )
        .bind(id)
        .bind(company)
        .bind(settled)
        .execute(&mut *tx)
        .await
        .unwrap();
        tx.commit().await.unwrap();
    }

    async fn contract(&self, company: Uuid, partner: Uuid, closed: bool) {
        sqlx::query(
            "INSERT INTO finance.contracts
               (id, company_id, kind, partner_id, product_id, harvest_id, quantity, pricing,
                price_per_sack, payment_modality, delivery_from, delivery_until, created_at,
                closed_at)
             VALUES ($1, $2, 'purchase', $3, $4, $5, 60000, 'fixed', 12000, 'on_delivery',
                     '2026-01-01', '2026-12-31', now(), CASE WHEN $6 THEN now() END)",
        )
        .bind(Uuid::now_v7())
        .bind(company)
        .bind(partner)
        .bind(Uuid::now_v7())
        .bind(Uuid::now_v7())
        .bind(closed)
        .execute(&self.api.pool)
        .await
        .unwrap();
    }

    async fn exists(&self, partner: Uuid) -> bool {
        sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM party.partners WHERE id = $1)")
            .bind(partner)
            .fetch_one(&self.api.pool)
            .await
            .unwrap()
    }

    async fn assert_refused(&self, partner: Uuid, answer: (StatusCode, Value), named: &str) {
        let (status, answer) = answer;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{answer}");
        assert_eq!(answer["error"]["code"], "partner_has_open_items");
        assert_eq!(
            answer["error"]["message"],
            format!(
                "Não é possível excluir este parceiro de vez: ele ainda tem {named}. Resolva antes de excluir."
            )
        );
        assert!(self.exists(partner).await);
        let purged: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM outbox.events WHERE event_type = 'PartnerPurged'",
        )
        .fetch_one(&self.api.pool)
        .await
        .unwrap();
        assert_eq!(purged, 0);
    }
}

#[sqlx::test]
async fn each_open_item_alone_refuses_the_purge_and_all_of_them_are_named(pool: PgPool) {
    let world = World::new(pool).await;
    let company = world.company_id();
    let [credit, debt, owing, contracted, everything] = [
        world.partner().await,
        world.partner().await,
        world.partner().await,
        world.partner().await,
        world.partner().await,
    ];
    world.balance(company, credit, 1_000).await;
    world.balance(company, debt, -1_000).await;
    world.title(company, owing, 40).await;
    world.contract(company, contracted, false).await;
    world.balance(company, everything, 1_000).await;
    world.title(company, everything, 0).await;
    world.contract(company, everything, false).await;

    for (partner, named) in [
        (credit, "saldo de grãos"),
        (debt, "saldo de grãos"),
        (owing, "conta em aberto"),
        (contracted, "contrato em aberto"),
        (
            everything,
            "saldo de grãos, conta em aberto e contrato em aberto",
        ),
    ] {
        let answer = world.purge(partner).await;
        world.assert_refused(partner, answer, named).await;
    }
}

#[sqlx::test]
async fn closed_items_and_the_items_of_another_company_let_the_purge_through(pool: PgPool) {
    let world = World::new(pool).await;
    let company = world.company_id();
    let settled = world.partner().await;
    world.balance(company, settled, 0).await;
    world.title(company, settled, 100).await;
    world.contract(company, settled, true).await;
    let open_elsewhere = world.partner().await;
    let other_company = Uuid::now_v7();
    world.balance(other_company, open_elsewhere, 1_000).await;
    world.title(other_company, open_elsewhere, 0).await;
    world.contract(other_company, open_elsewhere, false).await;

    for partner in [settled, open_elsewhere] {
        let (status, answer) = world.purge(partner).await;
        assert_eq!(status, StatusCode::OK, "{answer}");
        assert!(!world.exists(partner).await);
    }
}

#[sqlx::test]
async fn a_partner_is_purged_with_a_single_free_connection(pool: PgPool) {
    let world = World::new(pool).await;
    let partner = world.partner().await;
    let _taken = leave_one_connection(&world.api.pool).await;

    let (status, answer) = world.purge(partner).await;

    assert_eq!(status, StatusCode::OK, "{answer}");
    assert!(!world.exists(partner).await);
}

#[sqlx::test]
async fn a_sale_saved_between_the_first_check_and_the_deletion_refuses_the_purge(pool: PgPool) {
    let world = World::new(pool.clone()).await;
    let partner = world.partner().await;
    let mut holding = pool.begin().await.unwrap();
    sqlx::query("SELECT 1 FROM party.partners WHERE id = $1 FOR UPDATE")
        .bind(partner)
        .execute(&mut *holding)
        .await
        .unwrap();

    let (answer, ()) = tokio::join!(world.purge(partner), async {
        tokio::time::timeout(std::time::Duration::from_secs(30), async {
            while !sqlx::query_scalar::<_, bool>(
                "SELECT EXISTS (SELECT 1 FROM pg_stat_activity
                                WHERE datname = current_database() AND wait_event_type = 'Lock')",
            )
            .fetch_one(&pool)
            .await
            .unwrap()
            {
                tokio::time::sleep(std::time::Duration::from_millis(20)).await;
            }
        })
        .await
        .unwrap();
        world.title(world.company_id(), partner, 0).await;
        holding.commit().await.unwrap();
    });

    world
        .assert_refused(partner, answer, "conta em aberto")
        .await;
}
