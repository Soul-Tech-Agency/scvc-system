use async_trait::async_trait;
use shared_kernel::RepositoryError;
use sqlx::PgConnection;
use uuid::Uuid;

/// #150 AC-10: inventory's view of the tickets marked "Não lançar", on the
/// connection of the reversal that asks.
pub struct WeighingCoveredTickets;

#[async_trait]
impl inventory::CoveredTickets for WeighingCoveredTickets {
    async fn covered_by(
        &self,
        conn: &mut PgConnection,
        company_id: Uuid,
        exit_id: Uuid,
    ) -> Result<Option<(Uuid, String)>, RepositoryError> {
        weighing::find_ticket_covered_by_movement(conn, company_id, exit_id).await
    }
}

#[cfg(test)]
pub(super) mod tests {
    use std::collections::BTreeSet;
    use std::sync::Arc;
    use std::time::Duration;

    use axum::Router;
    use axum::body::{Body, to_bytes};
    use axum::http::{Request, StatusCode};
    use serde_json::Value;
    use shared_kernel::{Actor, Caller, CallerKind};
    use sqlx::PgPool;
    use sqlx::postgres::PgPoolOptions;
    use tower::ServiceExt;

    use super::*;
    use crate::adapters::testing::product_of;
    use crate::adapters::{
        AuditStockChanges, FinanceClosedMonths, FinanceGrainDebtDirectory,
        FinanceHarvestClosingDirectory, FinanceTicketLinkDirectory, FinanceUndoGuard,
        PartyCompanyDirectory, PartyMemberDirectory, PartyMembershipDirectory,
        PartyPartnerDirectory, WeighingTicketUndo,
    };

    fn inventory_router(pool: &PgPool) -> Router {
        let finance = Arc::new(FinanceGrainDebtDirectory::new(pool.clone()));
        inventory::router(
            pool.clone(),
            Arc::new(PartyPartnerDirectory::new(pool.clone())),
            Arc::new(PartyMembershipDirectory::new(pool.clone())),
            Arc::new(PartyCompanyDirectory::new(pool.clone())),
            Arc::new(FinanceHarvestClosingDirectory::new(pool.clone())),
            Arc::new(WeighingCoveredTickets),
            Arc::new(FinanceUndoGuard::new(pool.clone())),
            Arc::new(FinanceClosedMonths::apart(pool)),
            inventory::BatchLimits::default(),
            inventory::GrainDebtDirectories {
                shareholders: finance.clone(),
                sales: finance.clone(),
                users: Arc::new(PartyMemberDirectory::new(pool.clone())),
                board_prices: finance,
            },
            Arc::new(AuditStockChanges::new(pool.clone())),
            Arc::new(WeighingTicketUndo(weighing::LinkedUndo::new(Arc::new(
                FinanceTicketLinkDirectory::new(pool.clone()),
            )))),
        )
    }

    pub(in crate::adapters) async fn migrate(pool: &PgPool) {
        party::migrate(pool).await.unwrap();
        inventory::migrate(pool).await.unwrap();
        weighing::migrate(pool).await.unwrap();
        finance::migrate(pool).await.unwrap();
    }

    pub(in crate::adapters) async fn manual_exit(pool: &PgPool, company_id: Uuid) -> Uuid {
        let product_id = product_of(
            pool,
            company_id,
            "Soja",
            "grain",
            Some("soybean"),
            "kilogram",
        )
        .await;
        let id = Uuid::now_v7();
        sqlx::query(
            "INSERT INTO inventory.movements
               (id, company_id, kind, origin, occurred_at, created_at)
             VALUES ($1, $2, 'exit', 'manual', now(), now())",
        )
        .bind(id)
        .bind(company_id)
        .execute(pool)
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO inventory.movement_lines
               (movement_id, line, company_id, product_id, quantity, cost)
             VALUES ($1, 1, $2, $3, -30000000, 0)",
        )
        .bind(id)
        .bind(company_id)
        .bind(product_id)
        .execute(pool)
        .await
        .unwrap();
        id
    }

    async fn mark(conn: &mut PgConnection, company_id: Uuid, exit_id: Uuid) {
        let (scale_id, ticket_id) = (Uuid::now_v7(), Uuid::now_v7());
        sqlx::query(
            "INSERT INTO weighing.scales (id, company_id, name, responsible_user_id, created_at)
             VALUES ($1, $2, 'Balança', $3, now())",
        )
        .bind(scale_id)
        .bind(company_id)
        .bind(Uuid::now_v7())
        .execute(&mut *conn)
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO weighing.tickets
               (id, company_id, scale_id, external_id, scale_code, direction, tare_weight_kg,
                gross_weight_kg, discount_weight_grams, first_weighing_at, second_weighing_at,
                sent_fingerprint, created_at)
             VALUES ($1, $2, $3, '1', '1234', 'outbound', 15000, 45000, 0,
                     now() - interval '1 hour', now(), 'f', now())",
        )
        .bind(ticket_id)
        .bind(company_id)
        .bind(scale_id)
        .execute(&mut *conn)
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO weighing.ticket_stock
               (ticket_id, stock_status, not_posted_at, not_posted_by_user_id,
                not_posted_reason, covered_by, covered_by_id)
             VALUES ($1, 'skipped', now(), $2, 'Venda digitada', 'movement', $3)",
        )
        .bind(ticket_id)
        .bind(Uuid::now_v7())
        .bind(exit_id)
        .execute(conn)
        .await
        .unwrap();
    }

    async fn reverse(router: Router, company_id: Uuid, exit_id: Uuid) -> (StatusCode, Value) {
        let user_id = Uuid::now_v7();
        let response = router
            .oneshot(
                Request::post(format!("/movements/{exit_id}/reverse"))
                    .extension(Caller::new(None, CallerKind::User(user_id)))
                    .extension(Actor::user(
                        None,
                        user_id,
                        company_id,
                        true,
                        BTreeSet::new(),
                    ))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        let status = response.status();
        let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        (
            status,
            serde_json::from_slice(&bytes).unwrap_or(Value::Null),
        )
    }

    async fn movements(pool: &PgPool) -> i64 {
        sqlx::query_scalar("SELECT count(*) FROM inventory.movements")
            .fetch_one(pool)
            .await
            .unwrap()
    }

    #[sqlx::test]
    async fn a_reversal_waits_for_the_mark_being_saved_and_is_then_refused(pool: PgPool) {
        migrate(&pool).await;
        let company_id = Uuid::now_v7();
        let exit_id = manual_exit(&pool, company_id).await;
        let mut marking = pool.begin().await.unwrap();
        let held = inventory::hold_manual_exit(&mut marking, company_id, exit_id)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(held.quantity, 30_000_000);
        mark(&mut marking, company_id, exit_id).await;

        let mut reversing = tokio::spawn(reverse(inventory_router(&pool), company_id, exit_id));
        assert!(
            tokio::time::timeout(Duration::from_millis(500), &mut reversing)
                .await
                .is_err(),
            "the reversal waits for the lock of the exit"
        );
        marking.commit().await.unwrap();

        let (status, body) = reversing.await.unwrap();
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
        assert_eq!(body["error"]["code"], "exit_covers_ticket");
        assert_eq!(
            body["error"]["message"],
            "Esta saída cobre o ticket 1234. Desfaça o «Não lançar» do ticket antes."
        );
        assert_eq!(body["error"]["details"][0]["path"], "ticket_id");
        assert_eq!(body["error"]["details"][1]["message"], "1234");
        assert_eq!(movements(&pool).await, 1);
    }

    #[sqlx::test]
    async fn a_reversed_exit_can_no_longer_cover_a_ticket(pool: PgPool) {
        migrate(&pool).await;
        let company_id = Uuid::now_v7();
        let exit_id = manual_exit(&pool, company_id).await;
        let mut conn = pool.acquire().await.unwrap();
        assert!(
            inventory::hold_manual_exit(&mut conn, Uuid::now_v7(), exit_id)
                .await
                .unwrap()
                .is_none(),
            "the exit of another company"
        );

        let (status, body) = reverse(inventory_router(&pool), company_id, exit_id).await;

        assert_eq!(status, StatusCode::OK, "{body}");
        assert!(
            inventory::hold_manual_exit(&mut conn, company_id, exit_id)
                .await
                .unwrap()
                .is_none()
        );
    }

    #[sqlx::test]
    async fn a_reversal_checks_the_tickets_on_its_own_connection(pool: PgPool) {
        migrate(&pool).await;
        let company_id = Uuid::now_v7();
        let covering = manual_exit(&pool, company_id).await;
        let mut conn = pool.acquire().await.unwrap();
        mark(&mut conn, company_id, covering).await;
        let one = PgPoolOptions::new()
            .max_connections(1)
            .acquire_timeout(Duration::from_secs(5))
            .connect_with((*pool.connect_options()).clone())
            .await
            .unwrap();

        let (status, body) = reverse(inventory_router(&one), company_id, covering).await;

        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
        assert_eq!(body["error"]["code"], "exit_covers_ticket");
    }
}
