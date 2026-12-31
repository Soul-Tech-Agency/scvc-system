use serde::Deserialize;
use shared_kernel::RepositoryError;
use sqlx::types::Json;
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use crate::application::queries::ticket_link::{
    TicketCommercialLink, TicketCommercialLinkKind, TicketLinkContractKind, TicketLinkFixation,
    TicketLinkTitle, TicketLinkTitleRole,
};

#[derive(Deserialize)]
struct FixationRow {
    id: Uuid,
    kind: String,
}

#[derive(sqlx::FromRow)]
struct OperationRow {
    id: Uuid,
    status: String,
    harvest_id: Option<Uuid>,
    contract_id: Option<Uuid>,
    contract_number: Option<String>,
    allocated: bool,
    fixations: Json<Vec<FixationRow>>,
    title_id: Option<Uuid>,
    title_amount: Option<i64>,
    title_settled: Option<i64>,
    title_advance: Option<i64>,
}

impl OperationRow {
    fn ended(&self) -> bool {
        matches!(self.status.as_str(), "canceled" | "reverted" | "removed")
    }

    fn title(&self, role: TicketLinkTitleRole) -> Option<TicketLinkTitle> {
        Some(TicketLinkTitle {
            id: self.title_id?,
            role,
            amount_cents: self.title_amount.unwrap_or_default(),
            settled_cents: self.title_settled.unwrap_or_default(),
            advance_cents: self.title_advance.unwrap_or_default(),
        })
    }

    fn fixations(&self) -> Result<Vec<TicketLinkFixation>, RepositoryError> {
        self.fixations
            .0
            .iter()
            .map(|fixation| {
                let contract_kind = match fixation.kind.as_str() {
                    "purchase" => TicketLinkContractKind::Purchase,
                    "sale" => TicketLinkContractKind::Sale,
                    other => {
                        return Err(RepositoryError::Unexpected(
                            format!("finance.contracts kind {other}").into(),
                        ));
                    }
                };
                Ok(TicketLinkFixation {
                    id: fixation.id,
                    contract_kind,
                })
            })
            .collect()
    }

    fn link(
        self,
        kind: TicketCommercialLinkKind,
        role: TicketLinkTitleRole,
    ) -> Result<Option<TicketCommercialLink>, RepositoryError> {
        let title = self.title(role);
        if self.ended() {
            return Ok(title.map(|title| TicketCommercialLink {
                title: Some(title),
                ..TicketCommercialLink::new(TicketCommercialLinkKind::Title, title.id)
            }));
        }
        let fixations = self.fixations()?;
        Ok(Some(TicketCommercialLink {
            reference: self.contract_number.clone(),
            contract_id: self.contract_id,
            contract_number: self.contract_number,
            allocated: self.allocated,
            fixations,
            title,
            ..TicketCommercialLink::new(kind, self.id)
        }))
    }
}

const TITLE_OF: &str = "LEFT JOIN LATERAL (
       SELECT t.id, COALESCE(SUM(i.amount), 0)::BIGINT AS amount,
              COALESCE(SUM(i.settled), 0)::BIGINT AS settled,
              (SELECT COALESCE(SUM(s.amount), 0)::BIGINT FROM finance.settlements s
               JOIN finance.offsets d ON d.id = s.offset_id AND d.company_id = s.company_id
               WHERE s.company_id = $1 AND s.title_id = t.id AND s.deleted_at IS NULL
                 AND d.deleted_at IS NULL AND d.purpose = 'contract_advance') AS advance
       FROM (SELECT $3::text AS origin, o.id AS origin_id
             UNION ALL
             SELECT 'sale_allocation', a.id FROM finance.sale_allocations a
             WHERE $3 = 'sale' AND a.company_id = $1 AND a.sale_id = o.id) k
       JOIN finance.titles t ON t.origin = k.origin AND t.origin_id = k.origin_id
       LEFT JOIN finance.installments i ON i.title_id = t.id
       WHERE t.company_id = $1 AND t.deleted_at IS NULL AND t.reversed_by_offset_id IS NULL
       GROUP BY t.id
     ) t ON TRUE";

async fn operations(
    conn: &mut PgConnection,
    company_id: Uuid,
    ticket_id: Uuid,
    origin: &str,
    from: &str,
) -> Result<Vec<OperationRow>, RepositoryError> {
    let sql = format!(
        "SELECT o.id, o.status, o.harvest_id, o.contract_id, o.contract_number, o.fixations,
                $3 = 'sale' AND EXISTS (SELECT 1 FROM finance.sale_allocations a
                                        WHERE a.company_id = $1 AND a.sale_id = o.id
                                          AND a.ended_at IS NULL) AS allocated,
                t.id AS title_id, t.amount AS title_amount, t.settled AS title_settled,
                t.advance AS title_advance
         FROM ({from}) o
         {TITLE_OF}
         ORDER BY o.created_at, o.id"
    );
    Ok(sqlx::query_as::<_, OperationRow>(sqlx::AssertSqlSafe(sql))
        .bind(company_id)
        .bind(ticket_id)
        .bind(origin)
        .fetch_all(conn)
        .await?)
}

const SALES: &str =
    "SELECT s.id, s.status, s.harvest_id, s.contract_id, c.number AS contract_number,
           (SELECT COALESCE(jsonb_agg(jsonb_build_object('id', f.id, 'kind', fc.kind)
                                      ORDER BY f.id), '[]'::JSONB)
            FROM finance.fixations f
            JOIN finance.contracts fc ON fc.id = f.contract_id AND fc.company_id = f.company_id
            WHERE f.company_id = s.company_id
              AND f.id IN (SELECT i.fixation_id FROM finance.sale_items i
                           WHERE i.sale_id = s.id)) AS fixations,
           s.created_at
    FROM finance.sales s
    LEFT JOIN finance.contracts c ON c.id = s.contract_id AND c.company_id = s.company_id
    WHERE s.company_id = $1 AND s.ticket_id = $2";

const WITHDRAWALS: &str = "SELECT w.id, w.status, w.harvest_id, NULL::UUID AS contract_id,
           NULL::TEXT AS contract_number, '[]'::JSONB AS fixations, w.created_at
    FROM finance.withdrawals w
    WHERE w.company_id = $1 AND w.ticket_id = $2";

const FREIGHTS: &str = "SELECT f.id,
           CASE WHEN f.deleted_at IS NULL THEN 'active' ELSE 'removed' END AS status,
           NULL::UUID AS harvest_id, NULL::UUID AS contract_id, NULL::TEXT AS contract_number,
           '[]'::JSONB AS fixations, f.created_at
    FROM finance.freights f
    WHERE f.company_id = $1 AND f.ticket_id = $2";

pub async fn ticket_commercial_links(
    pool: &PgPool,
    company_id: Uuid,
    ticket_id: Uuid,
) -> Result<Vec<TicketCommercialLink>, RepositoryError> {
    let mut tx = pool.begin().await?;
    sqlx::query("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ, READ ONLY")
        .execute(&mut *tx)
        .await?;
    let conn: &mut PgConnection = &mut tx;
    let sales = operations(&mut *conn, company_id, ticket_id, "sale", SALES).await?;
    let withdrawals =
        operations(&mut *conn, company_id, ticket_id, "withdrawal", WITHDRAWALS).await?;
    let freights = operations(&mut *conn, company_id, ticket_id, "freight", FREIGHTS).await?;

    let harvest_ids: Vec<Uuid> = sales
        .iter()
        .chain(&withdrawals)
        .filter(|row| !row.ended())
        .filter_map(|row| row.harvest_id)
        .collect();

    let service_contracts: Vec<(Uuid, String)> = sqlx::query_as(
        "SELECT sc.id, sc.number
         FROM finance.service_contracts sc
         WHERE sc.company_id = $1 AND sc.deleted_at IS NULL
           AND (EXISTS (SELECT 1 FROM finance.service_ticket_links l
                        WHERE l.company_id = $1 AND l.ticket_id = $2
                          AND l.service_contract_id = sc.id)
                OR EXISTS (SELECT 1 FROM finance.service_statement_items it
                           JOIN finance.service_statements st
                             ON st.id = it.statement_id AND st.company_id = it.company_id
                           WHERE it.company_id = $1 AND it.ticket_id = $2
                             AND st.service_contract_id = sc.id AND st.status = 'confirmed'))
         ORDER BY sc.created_at, sc.id",
    )
    .bind(company_id)
    .bind(ticket_id)
    .fetch_all(&mut *conn)
    .await?;

    let closings: Vec<(Uuid, Uuid)> = sqlx::query_as(
        "SELECT h.id, h.harvest_id
         FROM finance.harvest_closings h
         WHERE h.company_id = $1
           AND EXISTS (SELECT 1 FROM finance.harvest_closing_tickets ct
                       WHERE ct.closing_id = h.id AND ct.ticket_id = $2)
         ORDER BY h.closed_at, h.id",
    )
    .bind(company_id)
    .bind(ticket_id)
    .fetch_all(&mut *conn)
    .await?;

    let closed_harvests: Vec<(Uuid, Uuid)> = if harvest_ids.is_empty() {
        Vec::new()
    } else {
        sqlx::query_as(
            "SELECT h.id, h.harvest_id
             FROM finance.harvest_closings h
             WHERE h.company_id = $1 AND h.harvest_id = ANY($2) AND h.reopened_at IS NULL
             ORDER BY h.closed_at, h.id",
        )
        .bind(company_id)
        .bind(&harvest_ids)
        .fetch_all(&mut *conn)
        .await?
    };

    let mut links: Vec<TicketCommercialLink> = Vec::new();
    for (rows, kind, role) in [
        (
            sales,
            TicketCommercialLinkKind::Sale,
            TicketLinkTitleRole::SaleReceivable,
        ),
        (
            withdrawals,
            TicketCommercialLinkKind::Withdrawal,
            TicketLinkTitleRole::WithdrawalFee,
        ),
        (
            freights,
            TicketCommercialLinkKind::Freight,
            TicketLinkTitleRole::FreightPayable,
        ),
    ] {
        for row in rows {
            links.extend(row.link(kind, role)?);
        }
    }
    links.extend(
        service_contracts
            .into_iter()
            .map(|(id, number)| TicketCommercialLink {
                reference: Some(number),
                ..TicketCommercialLink::new(TicketCommercialLinkKind::ServiceContract, id)
            }),
    );
    for (kind, rows) in [
        (TicketCommercialLinkKind::HarvestClosing, closings),
        (TicketCommercialLinkKind::ClosedHarvest, closed_harvests),
    ] {
        links.extend(
            rows.into_iter()
                .map(|(id, harvest_id)| TicketCommercialLink {
                    harvest_id: Some(harvest_id),
                    ..TicketCommercialLink::new(kind, id)
                }),
        );
    }
    tx.commit().await?;
    Ok(links)
}

/// The harvests with a closing in force whose closings count the ticket's load: the one in force
/// lists it, or a reopened one does and its surplus of the ticket's product stands in the stock,
/// since reopening undoes no surplus.
pub async fn find_harvests_counting_ticket(
    pool: &PgPool,
    company_id: Uuid,
    ticket_id: Uuid,
) -> Result<Vec<Uuid>, RepositoryError> {
    Ok(sqlx::query_scalar(
        "SELECT DISTINCT h.harvest_id
         FROM finance.harvest_closing_tickets ct
         JOIN finance.harvest_closings h ON h.id = ct.closing_id
         WHERE ct.ticket_id = $2 AND h.company_id = $1
           AND (h.reopened_at IS NULL
                OR (EXISTS (SELECT 1 FROM finance.harvest_closing_products p
                            WHERE p.closing_id = h.id AND p.product_id = ct.product_id
                              AND p.surplus_status IN ('requested', 'recorded'))
                    AND EXISTS (SELECT 1 FROM finance.harvest_closings f
                                WHERE f.company_id = h.company_id
                                  AND f.harvest_id = h.harvest_id AND f.reopened_at IS NULL)))",
    )
    .bind(company_id)
    .bind(ticket_id)
    .fetch_all(pool)
    .await?)
}

#[cfg(test)]
mod tests {
    use chrono::Utc;

    use super::*;
    use crate::infra::database::testing::migrate;

    struct Seed<'a> {
        pool: &'a PgPool,
        company_id: Uuid,
        category_id: Uuid,
    }

    impl<'a> Seed<'a> {
        async fn new(pool: &'a PgPool, company_id: Uuid) -> Self {
            let category_id = Uuid::now_v7();
            sqlx::query(
                "INSERT INTO finance.categories (id, company_id, name, kind, created_at)
                 VALUES ($1, $2, 'Vendas', 'income', $3)",
            )
            .bind(category_id)
            .bind(company_id)
            .bind(Utc::now())
            .execute(pool)
            .await
            .unwrap();
            Self {
                pool,
                company_id,
                category_id,
            }
        }

        async fn run(&self, sql: &str, ids: &[Uuid]) {
            let mut query = sqlx::query(sqlx::AssertSqlSafe(sql.to_string())).bind(self.company_id);
            for id in ids {
                query = query.bind(*id);
            }
            query.execute(self.pool).await.unwrap();
        }

        async fn contract(&self, kind: &str, number: &str) -> Uuid {
            let id = Uuid::now_v7();
            sqlx::query(
                "INSERT INTO finance.contracts
                   (id, company_id, kind, partner_id, product_id, harvest_id, quantity, pricing,
                    premium, payment_modality, delivery_from, delivery_until, created_at, number)
                 VALUES ($1, $2, $3, $4, $4, $4, 60000, 'to_be_fixed',
                         CASE WHEN $3 = 'purchase' THEN 0 END, 'on_delivery',
                         '2026-01-01', '2026-12-31', $5, $6)",
            )
            .bind(id)
            .bind(self.company_id)
            .bind(kind)
            .bind(Uuid::now_v7())
            .bind(Utc::now())
            .bind(number)
            .execute(self.pool)
            .await
            .unwrap();
            id
        }

        async fn fixation(&self, contract_id: Uuid) -> Uuid {
            let id = Uuid::now_v7();
            self.run(
                "INSERT INTO finance.fixations
                   (id, company_id, contract_id, quantity, price_per_sack, fixed_on, created_at)
                 VALUES ($2, $1, $3, 60000, 10000, '2026-03-01', now())",
                &[id, contract_id],
            )
            .await;
            id
        }

        async fn sale(
            &self,
            ticket_id: Uuid,
            status: &str,
            contract_id: Option<Uuid>,
            harvest_id: Option<Uuid>,
        ) -> Uuid {
            let id = Uuid::now_v7();
            sqlx::query(
                "INSERT INTO finance.sales
                   (id, company_id, movement_id, movement_kind, ticket_id, product_id, quantity,
                    sold_on, occurred_at, harvest_id, contract_id, status, created_at)
                 VALUES ($1, $2, $3, 'exit', $4, $3, 60000, '2026-03-04', now(), $5, $6, $7,
                         now())",
            )
            .bind(id)
            .bind(self.company_id)
            .bind(Uuid::now_v7())
            .bind(ticket_id)
            .bind(harvest_id)
            .bind(contract_id)
            .bind(status)
            .execute(self.pool)
            .await
            .unwrap();
            id
        }

        async fn allocation(
            &self,
            sale_id: Uuid,
            contract_id: Uuid,
            quantity: i64,
            position: i16,
        ) -> Uuid {
            let id = Uuid::now_v7();
            sqlx::query(
                "INSERT INTO finance.sale_allocations
                   (id, company_id, sale_id, contract_id, quantity, position, created_at)
                 VALUES ($1, $2, $3, $4, $5, $6, now())",
            )
            .bind(id)
            .bind(self.company_id)
            .bind(sale_id)
            .bind(contract_id)
            .bind(quantity)
            .bind(position)
            .execute(self.pool)
            .await
            .unwrap();
            id
        }

        async fn sale_item(&self, sale_id: Uuid, fixation_id: Option<Uuid>) {
            sqlx::query(
                "INSERT INTO finance.sale_items
                   (sale_id, line, quantity, fixation_id, price_per_sack, value)
                 VALUES ($1, 1, 60000, $2, CASE WHEN $2 IS NOT NULL THEN 10000 END,
                         CASE WHEN $2 IS NOT NULL THEN 10000 END)",
            )
            .bind(sale_id)
            .bind(fixation_id)
            .execute(self.pool)
            .await
            .unwrap();
        }

        async fn withdrawal(&self, ticket_id: Uuid, status: &str) -> Uuid {
            let id = Uuid::now_v7();
            sqlx::query(
                "INSERT INTO finance.withdrawals
                   (id, company_id, movement_id, ticket_id, producer_id, product_id, quantity,
                    withdrawn_on, status, created_at)
                 VALUES ($1, $2, $3, $4, $3, $3, 60000, '2026-03-05', $5, now())",
            )
            .bind(id)
            .bind(self.company_id)
            .bind(Uuid::now_v7())
            .bind(ticket_id)
            .bind(status)
            .execute(self.pool)
            .await
            .unwrap();
            id
        }

        async fn freight(&self, ticket_id: Uuid, removed: bool) -> Uuid {
            let id = Uuid::now_v7();
            sqlx::query(
                "INSERT INTO finance.freights
                   (id, company_id, ticket_id, carrier_id, terms, company_pays, created_at,
                    deleted_at)
                 VALUES ($1, $2, $3, $1, 'cif', true, now(), $4)",
            )
            .bind(id)
            .bind(self.company_id)
            .bind(ticket_id)
            .bind(removed.then(Utc::now))
            .execute(self.pool)
            .await
            .unwrap();
            id
        }

        async fn title(&self, kind: &str, origin: &str, origin_id: Uuid, settled: i64) -> Uuid {
            let id = Uuid::now_v7();
            sqlx::query(
                "INSERT INTO finance.titles
                   (id, company_id, kind, partner_id, description, category_id, origin, origin_id,
                    created_at)
                 VALUES ($1, $2, $3, $4, 'Título', $5, $6, $7, now())",
            )
            .bind(id)
            .bind(self.company_id)
            .bind(kind)
            .bind(Uuid::now_v7())
            .bind(self.category_id)
            .bind(origin)
            .bind(origin_id)
            .execute(self.pool)
            .await
            .unwrap();
            sqlx::query(
                "INSERT INTO finance.installments
                   (title_id, company_id, number, due_on, amount, settled)
                 VALUES ($1, $2, 1, '2026-04-01', 150000, $3)",
            )
            .bind(id)
            .bind(self.company_id)
            .bind(settled)
            .execute(self.pool)
            .await
            .unwrap();
            id
        }

        async fn service_contract(&self, number: &str) -> Uuid {
            let id = Uuid::now_v7();
            sqlx::query(
                "INSERT INTO finance.service_contracts
                   (id, company_id, number, partner_id, product_id, harvest_id, billing_basis,
                    payment_modality, delivery_from, delivery_until, created_at)
                 VALUES ($1, $2, $3, $1, $1, $1, 'net_before_discounts', 'on_delivery',
                         '2026-01-01', '2026-12-31', now())",
            )
            .bind(id)
            .bind(self.company_id)
            .bind(number)
            .execute(self.pool)
            .await
            .unwrap();
            id
        }

        async fn service_link(&self, contract_id: Uuid, ticket_id: Uuid) {
            self.run(
                "INSERT INTO finance.service_ticket_links
                   (id, company_id, service_contract_id, ticket_id, created_at, measured_grams)
                 VALUES ($2, $1, $3, $4, now(), 60000)",
                &[Uuid::now_v7(), contract_id, ticket_id],
            )
            .await;
        }

        async fn statement_item(&self, contract_id: Uuid, ticket_id: Uuid, status: &str) {
            let statement_id = Uuid::now_v7();
            sqlx::query(
                "INSERT INTO finance.service_statements
                   (id, company_id, service_contract_id, issued_on, category_id, total, status,
                    reversed_at, created_at)
                 VALUES ($1, $2, $3, '2026-03-10', $4, 100, $5,
                         CASE WHEN $5 = 'reversed' THEN now() END, now())",
            )
            .bind(statement_id)
            .bind(self.company_id)
            .bind(contract_id)
            .bind(self.category_id)
            .bind(status)
            .execute(self.pool)
            .await
            .unwrap();
            self.run(
                "INSERT INTO finance.service_statement_items
                   (statement_id, company_id, ticket_id, service_type, pricing, price,
                    basis_weight_grams, value, scale_code, second_weighing_at)
                 VALUES ($2, $1, $3, 'cleaning', 'per_sack', 100, 60000, 100, '1', now())",
                &[statement_id, ticket_id],
            )
            .await;
        }

        async fn closing(&self, harvest_id: Uuid, reopened: bool) -> Uuid {
            let id = Uuid::now_v7();
            sqlx::query(
                "INSERT INTO finance.harvest_closings
                   (id, company_id, harvest_id, closed_at, closed_by, partial, reopened_at,
                    reopened_by, reopen_reason)
                 VALUES ($1, $2, $3, now(), $1, false, $4, $5, $6)",
            )
            .bind(id)
            .bind(self.company_id)
            .bind(harvest_id)
            .bind(reopened.then(Utc::now))
            .bind(reopened.then_some(id))
            .bind(reopened.then_some("Correção"))
            .execute(self.pool)
            .await
            .unwrap();
            id
        }

        async fn closing_ticket(&self, closing_id: Uuid, ticket_id: Uuid) {
            sqlx::query(
                "INSERT INTO finance.harvest_closing_tickets
                   (closing_id, ticket_id, product_id, quantity, second_weighing_at)
                 VALUES ($1, $2, $2, 60000, now())",
            )
            .bind(closing_id)
            .bind(ticket_id)
            .execute(self.pool)
            .await
            .unwrap();
        }

        /// The surplus of `closing_ticket`'s product.
        async fn closing_surplus(&self, closing_id: Uuid, product_id: Uuid, status: Option<&str>) {
            sqlx::query(
                "INSERT INTO finance.harvest_closing_products
                   (closing_id, product_id, bought, bought_unpriced, sold, sold_unpriced,
                    to_deliver, to_receive, company_stock, uncovered, carried_surplus_quantity,
                    carried_surplus_value, surplus_quantity, surplus_price_per_sack,
                    surplus_value, surplus_status)
                 VALUES ($1, $2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                         CASE WHEN $3::text IS NULL THEN 0 ELSE 60000 END,
                         CASE WHEN $3::text IS NULL THEN NULL ELSE 10000 END, 0, $3)",
            )
            .bind(closing_id)
            .bind(product_id)
            .bind(status)
            .execute(self.pool)
            .await
            .unwrap();
        }

        async fn links(&self, ticket_id: Uuid) -> Vec<TicketCommercialLink> {
            ticket_commercial_links(self.pool, self.company_id, ticket_id)
                .await
                .unwrap()
        }
    }

    #[sqlx::test(migrations = false)]
    async fn a_reopened_closing_counts_a_ticket_only_while_its_surplus_stands(pool: PgPool) {
        migrate(&pool).await;
        let seed = Seed {
            pool: &pool,
            company_id: Uuid::now_v7(),
            category_id: Uuid::now_v7(),
        };
        let counting = |company_id: Uuid, ticket_id: Uuid| {
            let pool = pool.clone();
            async move {
                find_harvests_counting_ticket(&pool, company_id, ticket_id)
                    .await
                    .unwrap()
            }
        };
        for (status, stands) in [
            (None, false),
            (Some("rejected"), false),
            (Some("requested"), true),
            (Some("recorded"), true),
        ] {
            let (harvest_id, ticket_id) = (Uuid::now_v7(), Uuid::now_v7());
            let reopened = seed.closing(harvest_id, true).await;
            seed.closing_ticket(reopened, ticket_id).await;
            seed.closing_surplus(reopened, ticket_id, status).await;
            assert!(counting(seed.company_id, ticket_id).await.is_empty());

            let in_force = seed.closing(harvest_id, false).await;
            let expected = if stands { vec![harvest_id] } else { Vec::new() };
            assert_eq!(
                counting(seed.company_id, ticket_id).await,
                expected,
                "{status:?}"
            );

            seed.closing_ticket(in_force, ticket_id).await;
            assert_eq!(counting(seed.company_id, ticket_id).await, [harvest_id]);
            assert!(counting(Uuid::now_v7(), ticket_id).await.is_empty());
        }
    }

    fn kinds(links: &[TicketCommercialLink]) -> Vec<TicketCommercialLinkKind> {
        links.iter().map(|link| link.kind).collect()
    }

    #[sqlx::test(migrations = false)]
    async fn a_sale_carries_its_contract_fixations_and_receivable(pool: PgPool) {
        migrate(&pool).await;
        let seed = Seed::new(&pool, Uuid::now_v7()).await;
        let ticket_id = Uuid::now_v7();
        let contract_id = seed.contract("sale", "CT-7").await;
        let fixation_id = seed.fixation(contract_id).await;
        let sale_id = seed
            .sale(ticket_id, "priced", Some(contract_id), None)
            .await;
        seed.sale_item(sale_id, Some(fixation_id)).await;
        let title_id = seed.title("receivable", "sale", sale_id, 40000).await;

        let links = seed.links(ticket_id).await;

        assert_eq!(
            links,
            vec![TicketCommercialLink {
                reference: Some("CT-7".to_string()),
                contract_id: Some(contract_id),
                contract_number: Some("CT-7".to_string()),
                fixations: vec![TicketLinkFixation {
                    id: fixation_id,
                    contract_kind: TicketLinkContractKind::Sale,
                }],
                title: Some(TicketLinkTitle {
                    id: title_id,
                    role: TicketLinkTitleRole::SaleReceivable,
                    amount_cents: 150000,
                    settled_cents: 40000,
                    advance_cents: 0,
                }),
                ..TicketCommercialLink::new(TicketCommercialLinkKind::Sale, sale_id)
            }]
        );
    }

    #[sqlx::test(migrations = false)]
    async fn a_sale_carries_the_receivable_of_its_share_of_the_contract(pool: PgPool) {
        migrate(&pool).await;
        let seed = Seed::new(&pool, Uuid::now_v7()).await;
        let ticket_id = Uuid::now_v7();
        let contract_id = seed.contract("sale", "CT-7").await;
        let sale_id = seed
            .sale(ticket_id, "priced", Some(contract_id), None)
            .await;
        let allocation_id = seed.allocation(sale_id, contract_id, 60000, 1).await;
        let title_id = seed
            .title("receivable", "sale_allocation", allocation_id, 0)
            .await;

        let links = seed.links(ticket_id).await;

        assert_eq!(links.len(), 1);
        assert_eq!(links[0].record_id, sale_id);
        assert_eq!(
            links[0].title.as_ref().map(|title| title.id),
            Some(title_id)
        );
    }

    #[sqlx::test(migrations = false)]
    async fn a_sale_split_or_partly_in_a_contract_is_allocated_until_the_allocation_ends(
        pool: PgPool,
    ) {
        migrate(&pool).await;
        let seed = Seed::new(&pool, Uuid::now_v7()).await;
        let first = seed.contract("sale", "CT-7").await;
        let second = seed.contract("sale", "CT-8").await;
        for shares in [&[(first, 40000), (second, 20000)][..], &[(first, 25000)]] {
            let ticket_id = Uuid::now_v7();
            let sale_id = seed.sale(ticket_id, "pending", None, None).await;
            for (position, (contract_id, quantity)) in (1..).zip(shares) {
                seed.allocation(sale_id, *contract_id, *quantity, position)
                    .await;
            }
            let sale = TicketCommercialLink::new(TicketCommercialLinkKind::Sale, sale_id);

            let allocated = seed.links(ticket_id).await;
            seed.run(
                "UPDATE finance.sale_allocations SET ended_at = now(), end_reason = 'replaced'
                 WHERE company_id = $1 AND sale_id = $2",
                &[sale_id],
            )
            .await;
            let ended = seed.links(ticket_id).await;

            assert_eq!(
                allocated,
                [TicketCommercialLink {
                    allocated: true,
                    ..sale.clone()
                }]
            );
            assert_eq!(ended, [sale]);
        }
    }

    #[sqlx::test(migrations = false)]
    async fn a_priceless_sale_is_returned_without_detail(pool: PgPool) {
        migrate(&pool).await;
        let seed = Seed::new(&pool, Uuid::now_v7()).await;
        let ticket_id = Uuid::now_v7();
        let sale_id = seed.sale(ticket_id, "pending", None, None).await;
        seed.sale_item(sale_id, None).await;

        let links = seed.links(ticket_id).await;

        assert_eq!(
            links,
            vec![TicketCommercialLink::new(
                TicketCommercialLinkKind::Sale,
                sale_id
            )]
        );
    }

    #[sqlx::test(migrations = false)]
    async fn a_withdrawal_carries_its_fee_title(pool: PgPool) {
        migrate(&pool).await;
        let seed = Seed::new(&pool, Uuid::now_v7()).await;
        let ticket_id = Uuid::now_v7();
        let charged = seed.withdrawal(ticket_id, "priced").await;
        let title_id = seed.title("receivable", "withdrawal", charged, 0).await;
        let pending = seed.withdrawal(ticket_id, "pending").await;

        let links = seed.links(ticket_id).await;

        assert_eq!(
            links,
            vec![
                TicketCommercialLink {
                    title: Some(TicketLinkTitle {
                        id: title_id,
                        role: TicketLinkTitleRole::WithdrawalFee,
                        amount_cents: 150000,
                        settled_cents: 0,
                        advance_cents: 0,
                    }),
                    ..TicketCommercialLink::new(TicketCommercialLinkKind::Withdrawal, charged)
                },
                TicketCommercialLink::new(TicketCommercialLinkKind::Withdrawal, pending),
            ]
        );
    }

    #[sqlx::test(migrations = false)]
    async fn a_freight_of_the_ticket_is_a_link(pool: PgPool) {
        migrate(&pool).await;
        let seed = Seed::new(&pool, Uuid::now_v7()).await;
        let ticket_id = Uuid::now_v7();
        let freight_id = seed.freight(ticket_id, false).await;
        seed.freight(ticket_id, true).await;

        let links = seed.links(ticket_id).await;

        assert_eq!(
            links,
            vec![TicketCommercialLink::new(
                TicketCommercialLinkKind::Freight,
                freight_id
            )]
        );
    }

    #[sqlx::test(migrations = false)]
    async fn an_ended_operation_with_a_live_title_is_a_title_link(pool: PgPool) {
        migrate(&pool).await;
        let seed = Seed::new(&pool, Uuid::now_v7()).await;
        let ticket_id = Uuid::now_v7();
        let sale_id = seed.sale(ticket_id, "reverted", None, None).await;
        let title_id = seed.title("receivable", "sale", sale_id, 150000).await;
        seed.withdrawal(ticket_id, "canceled").await;
        let freight_id = seed.freight(ticket_id, true).await;
        let freight_title = seed.title("payable", "freight", freight_id, 0).await;

        let links = seed.links(ticket_id).await;

        assert_eq!(
            links
                .iter()
                .map(|link| (
                    link.kind,
                    link.record_id,
                    link.title.map(|title| title.role)
                ))
                .collect::<Vec<_>>(),
            vec![
                (
                    TicketCommercialLinkKind::Title,
                    title_id,
                    Some(TicketLinkTitleRole::SaleReceivable)
                ),
                (
                    TicketCommercialLinkKind::Title,
                    freight_title,
                    Some(TicketLinkTitleRole::FreightPayable)
                ),
            ]
        );
    }

    #[sqlx::test(migrations = false)]
    async fn a_service_contract_link_or_confirmed_statement_item_is_a_link(pool: PgPool) {
        migrate(&pool).await;
        let seed = Seed::new(&pool, Uuid::now_v7()).await;
        let (linked, measured, reversed) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
        let contract_id = seed.service_contract("SC-3").await;
        seed.service_link(contract_id, linked).await;
        seed.statement_item(contract_id, measured, "confirmed")
            .await;
        seed.statement_item(contract_id, reversed, "reversed").await;

        for ticket_id in [linked, measured] {
            assert_eq!(
                seed.links(ticket_id).await,
                vec![TicketCommercialLink {
                    reference: Some("SC-3".to_string()),
                    ..TicketCommercialLink::new(
                        TicketCommercialLinkKind::ServiceContract,
                        contract_id
                    )
                }]
            );
        }
        assert!(seed.links(reversed).await.is_empty());
    }

    #[sqlx::test(migrations = false)]
    async fn a_harvest_closing_that_took_the_ticket_is_a_link(pool: PgPool) {
        migrate(&pool).await;
        let seed = Seed::new(&pool, Uuid::now_v7()).await;
        let ticket_id = Uuid::now_v7();
        let harvest_id = Uuid::now_v7();
        let closing_id = seed.closing(harvest_id, false).await;
        seed.closing_ticket(closing_id, ticket_id).await;

        let links = seed.links(ticket_id).await;

        assert_eq!(
            links,
            vec![TicketCommercialLink {
                harvest_id: Some(harvest_id),
                ..TicketCommercialLink::new(TicketCommercialLinkKind::HarvestClosing, closing_id)
            }]
        );
    }

    #[sqlx::test(migrations = false)]
    async fn a_ticket_in_a_closed_harvest_is_a_link(pool: PgPool) {
        migrate(&pool).await;
        let seed = Seed::new(&pool, Uuid::now_v7()).await;
        let ticket_id = Uuid::now_v7();
        let harvest_id = Uuid::now_v7();
        let closing_id = seed.closing(harvest_id, false).await;
        seed.sale(ticket_id, "pending", None, Some(harvest_id))
            .await;

        let links = seed.links(ticket_id).await;

        assert_eq!(
            kinds(&links),
            vec![
                TicketCommercialLinkKind::Sale,
                TicketCommercialLinkKind::ClosedHarvest
            ]
        );
        assert_eq!(links[1].record_id, closing_id);
        assert_eq!(links[1].harvest_id, Some(harvest_id));
    }

    #[sqlx::test(migrations = false)]
    async fn a_reopened_harvest_is_not_closed(pool: PgPool) {
        migrate(&pool).await;
        let seed = Seed::new(&pool, Uuid::now_v7()).await;
        let ticket_id = Uuid::now_v7();
        let harvest_id = Uuid::now_v7();
        seed.closing(harvest_id, true).await;
        seed.withdrawal(ticket_id, "pending").await;
        sqlx::query("UPDATE finance.withdrawals SET harvest_id = $1 WHERE ticket_id = $2")
            .bind(harvest_id)
            .bind(ticket_id)
            .execute(&pool)
            .await
            .unwrap();

        let links = seed.links(ticket_id).await;

        assert_eq!(kinds(&links), vec![TicketCommercialLinkKind::Withdrawal]);
    }

    #[sqlx::test(migrations = false)]
    async fn a_purchase_its_payable_and_its_fixations_are_never_tied_to_a_ticket(pool: PgPool) {
        migrate(&pool).await;
        let seed = Seed::new(&pool, Uuid::now_v7()).await;
        let ticket_id = Uuid::now_v7();
        let contract_id = seed.contract("purchase", "CC-1").await;
        seed.fixation(contract_id).await;
        let purchase_id = Uuid::now_v7();
        sqlx::query(
            "INSERT INTO finance.purchases
               (id, company_id, producer_id, product_id, quantity, purchased_on, contract_id,
                status, stock_movement_id, created_at)
             VALUES ($1, $2, $1, $1, 60000, '2026-03-03', $3, 'priced', $4, now())",
        )
        .bind(purchase_id)
        .bind(seed.company_id)
        .bind(contract_id)
        .bind(ticket_id)
        .execute(&pool)
        .await
        .unwrap();
        seed.title("payable", "purchase", purchase_id, 150000).await;
        let service_id = seed.service_contract("SC-1").await;
        seed.service_link(service_id, ticket_id).await;

        let links = seed.links(ticket_id).await;

        assert_eq!(
            kinds(&links),
            vec![TicketCommercialLinkKind::ServiceContract]
        );
    }

    #[sqlx::test(migrations = false)]
    async fn never_returns_another_companys_links(pool: PgPool) {
        migrate(&pool).await;
        let other = Seed::new(&pool, Uuid::now_v7()).await;
        let ticket_id = Uuid::now_v7();
        let harvest_id = Uuid::now_v7();
        let sale_id = other
            .sale(ticket_id, "priced", None, Some(harvest_id))
            .await;
        other.title("receivable", "sale", sale_id, 0).await;
        other.withdrawal(ticket_id, "priced").await;
        other.freight(ticket_id, false).await;
        let service_id = other.service_contract("SC-9").await;
        other.service_link(service_id, ticket_id).await;
        let closing_id = other.closing(harvest_id, false).await;
        other.closing_ticket(closing_id, ticket_id).await;
        assert_eq!(other.links(ticket_id).await.len(), 6);

        let links = ticket_commercial_links(&pool, Uuid::now_v7(), ticket_id)
            .await
            .unwrap();

        assert!(links.is_empty());
    }

    #[sqlx::test(migrations = false)]
    async fn a_title_sums_its_installments_with_partial_settlements(pool: PgPool) {
        migrate(&pool).await;
        let seed = Seed::new(&pool, Uuid::now_v7()).await;
        let ticket_id = Uuid::now_v7();
        let sale_id = seed.sale(ticket_id, "priced", None, None).await;
        let title_id = seed.title("receivable", "sale", sale_id, 150000).await;
        sqlx::query(
            "INSERT INTO finance.installments (title_id, company_id, number, due_on, amount, settled)
             VALUES ($1, $2, 2, '2026-05-01', 70000, 20000)",
        )
        .bind(title_id)
        .bind(seed.company_id)
        .execute(&pool)
        .await
        .unwrap();

        let links = seed.links(ticket_id).await;

        let title = links[0].title.unwrap();
        assert_eq!(title.amount_cents, 220000);
        assert_eq!(title.settled_cents, 170000);
    }

    #[sqlx::test(migrations = false)]
    async fn a_title_tells_the_part_deducted_from_an_advance(pool: PgPool) {
        migrate(&pool).await;
        let seed = Seed::new(&pool, Uuid::now_v7()).await;
        let ticket_id = Uuid::now_v7();
        let sale_id = seed.sale(ticket_id, "priced", None, None).await;
        let title_id = seed.title("receivable", "sale", sale_id, 90000).await;
        for (purpose, amount, removed) in [
            ("contract_advance", 40000, false),
            ("contract_advance", 7000, true),
            ("encontro", 50000, false),
        ] {
            sqlx::query(
                "WITH deduction AS (
                   INSERT INTO finance.offsets
                     (id, company_id, amount, settled_on, created_at, purpose, reason, created_by,
                      deleted_at, reversed_by, reversal_reason)
                   VALUES (gen_random_uuid(), $1, $3, '2026-03-20', now(), $4, 'Combinado', $2,
                           CASE WHEN $5 THEN now() END, CASE WHEN $5 THEN $2 END,
                           CASE WHEN $5 THEN 'Desfeito' END)
                   RETURNING id, deleted_at)
                 INSERT INTO finance.settlements
                   (id, company_id, title_id, installment_number, amount, interest, discount,
                    settled_on, created_at, kind, offset_id, deleted_at)
                 SELECT gen_random_uuid(), $1, $2, 1, $3, 0, 0, '2026-03-20', now(), 'offset', id,
                        deleted_at
                 FROM deduction",
            )
            .bind(seed.company_id)
            .bind(title_id)
            .bind(amount)
            .bind(purpose)
            .bind(removed)
            .execute(&pool)
            .await
            .unwrap();
        }

        let title = seed.links(ticket_id).await[0].title.unwrap();

        assert_eq!((title.settled_cents, title.advance_cents), (90000, 40000));
    }

    #[sqlx::test(migrations = false)]
    async fn a_removed_title_is_not_attached_to_a_live_sale(pool: PgPool) {
        migrate(&pool).await;
        let seed = Seed::new(&pool, Uuid::now_v7()).await;
        let ticket_id = Uuid::now_v7();
        let sale_id = seed.sale(ticket_id, "pending", None, None).await;
        let title_id = seed.title("receivable", "sale", sale_id, 0).await;
        sqlx::query("UPDATE finance.titles SET deleted_at = now() WHERE id = $1")
            .bind(title_id)
            .execute(&pool)
            .await
            .unwrap();

        let links = seed.links(ticket_id).await;

        assert_eq!(links.len(), 1);
        assert_eq!(links[0].title, None);
    }

    #[sqlx::test(migrations = false)]
    async fn an_ended_sale_whose_title_was_removed_is_no_link(pool: PgPool) {
        migrate(&pool).await;
        let seed = Seed::new(&pool, Uuid::now_v7()).await;
        let ticket_id = Uuid::now_v7();
        let sale_id = seed.sale(ticket_id, "canceled", None, None).await;
        let title_id = seed.title("receivable", "sale", sale_id, 0).await;
        sqlx::query("UPDATE finance.titles SET deleted_at = now() WHERE id = $1")
            .bind(title_id)
            .execute(&pool)
            .await
            .unwrap();

        assert!(seed.links(ticket_id).await.is_empty());
    }

    #[sqlx::test(migrations = false)]
    async fn a_title_of_another_company_with_the_same_origin_is_ignored(pool: PgPool) {
        migrate(&pool).await;
        let seed = Seed::new(&pool, Uuid::now_v7()).await;
        let other = Seed::new(&pool, Uuid::now_v7()).await;
        let ticket_id = Uuid::now_v7();
        let sale_id = seed.sale(ticket_id, "priced", None, None).await;
        other.title("receivable", "sale", sale_id, 0).await;

        let links = seed.links(ticket_id).await;

        assert_eq!(links.len(), 1);
        assert_eq!(links[0].title, None);
    }

    #[sqlx::test(migrations = false)]
    async fn a_purchase_contract_fixation_carries_the_purchase_kind(pool: PgPool) {
        migrate(&pool).await;
        let seed = Seed::new(&pool, Uuid::now_v7()).await;
        let ticket_id = Uuid::now_v7();
        let contract_id = seed.contract("purchase", "CC-2").await;
        let fixation_id = seed.fixation(contract_id).await;
        let sale_id = seed.sale(ticket_id, "priced", None, None).await;
        seed.sale_item(sale_id, Some(fixation_id)).await;

        let links = seed.links(ticket_id).await;

        assert_eq!(
            links[0].fixations,
            vec![TicketLinkFixation {
                id: fixation_id,
                contract_kind: TicketLinkContractKind::Purchase,
            }]
        );
    }

    #[sqlx::test(migrations = false)]
    async fn a_closed_harvest_of_another_company_is_not_a_link(pool: PgPool) {
        migrate(&pool).await;
        let seed = Seed::new(&pool, Uuid::now_v7()).await;
        let other = Seed::new(&pool, Uuid::now_v7()).await;
        let ticket_id = Uuid::now_v7();
        let harvest_id = Uuid::now_v7();
        other.closing(harvest_id, false).await;
        seed.sale(ticket_id, "pending", None, Some(harvest_id))
            .await;

        let links = seed.links(ticket_id).await;

        assert_eq!(kinds(&links), vec![TicketCommercialLinkKind::Sale]);
    }

    #[sqlx::test(migrations = false)]
    async fn a_reopened_closing_that_took_the_ticket_is_still_a_closing_link(pool: PgPool) {
        migrate(&pool).await;
        let seed = Seed::new(&pool, Uuid::now_v7()).await;
        let ticket_id = Uuid::now_v7();
        let closing_id = seed.closing(Uuid::now_v7(), true).await;
        seed.closing_ticket(closing_id, ticket_id).await;

        let links = seed.links(ticket_id).await;

        assert_eq!(
            kinds(&links),
            vec![TicketCommercialLinkKind::HarvestClosing]
        );
    }

    #[sqlx::test(migrations = false)]
    async fn a_reverted_sale_does_not_tie_the_ticket_to_a_closed_harvest(pool: PgPool) {
        migrate(&pool).await;
        let seed = Seed::new(&pool, Uuid::now_v7()).await;
        let ticket_id = Uuid::now_v7();
        let harvest_id = Uuid::now_v7();
        seed.closing(harvest_id, false).await;
        seed.sale(ticket_id, "reverted", None, Some(harvest_id))
            .await;

        assert!(seed.links(ticket_id).await.is_empty());
    }

    #[sqlx::test(migrations = false)]
    async fn a_canceled_sale_does_not_tie_the_ticket_to_a_closed_harvest(pool: PgPool) {
        migrate(&pool).await;
        let seed = Seed::new(&pool, Uuid::now_v7()).await;
        let ticket_id = Uuid::now_v7();
        let harvest_id = Uuid::now_v7();
        seed.closing(harvest_id, false).await;
        seed.sale(ticket_id, "canceled", None, Some(harvest_id))
            .await;

        assert!(seed.links(ticket_id).await.is_empty());
    }

    #[sqlx::test(migrations = false)]
    async fn another_tickets_records_are_not_returned(pool: PgPool) {
        migrate(&pool).await;
        let seed = Seed::new(&pool, Uuid::now_v7()).await;
        seed.sale(Uuid::now_v7(), "priced", None, None).await;
        seed.withdrawal(Uuid::now_v7(), "priced").await;
        seed.freight(Uuid::now_v7(), false).await;

        assert!(seed.links(Uuid::now_v7()).await.is_empty());
    }

    #[sqlx::test(migrations = false)]
    async fn answers_an_error_when_the_database_fails(pool: PgPool) {
        let result = ticket_commercial_links(&pool, Uuid::now_v7(), Uuid::now_v7()).await;

        assert!(result.is_err());
    }

    #[sqlx::test(migrations = false)]
    async fn a_removed_service_contract_is_not_a_link(pool: PgPool) {
        migrate(&pool).await;
        let seed = Seed::new(&pool, Uuid::now_v7()).await;
        let ticket_id = Uuid::now_v7();
        let contract_id = seed.service_contract("SC-4").await;
        seed.service_link(contract_id, ticket_id).await;
        sqlx::query("UPDATE finance.service_contracts SET deleted_at = now() WHERE id = $1")
            .bind(contract_id)
            .execute(&pool)
            .await
            .unwrap();

        assert!(seed.links(ticket_id).await.is_empty());
    }

    #[sqlx::test(migrations = false)]
    async fn a_title_without_installments_is_still_returned(pool: PgPool) {
        migrate(&pool).await;
        let seed = Seed::new(&pool, Uuid::now_v7()).await;
        let ticket_id = Uuid::now_v7();
        let withdrawal_id = seed.withdrawal(ticket_id, "priced").await;
        let title_id = Uuid::now_v7();
        sqlx::query(
            "INSERT INTO finance.titles
               (id, company_id, kind, partner_id, description, category_id, origin, origin_id,
                created_at)
             VALUES ($1, $2, 'receivable', $1, 'Taxa', $3, 'withdrawal', $4, now())",
        )
        .bind(title_id)
        .bind(seed.company_id)
        .bind(seed.category_id)
        .bind(withdrawal_id)
        .execute(&pool)
        .await
        .unwrap();

        let links = seed.links(ticket_id).await;

        assert_eq!(
            links,
            vec![TicketCommercialLink {
                title: Some(TicketLinkTitle {
                    id: title_id,
                    role: TicketLinkTitleRole::WithdrawalFee,
                    amount_cents: 0,
                    settled_cents: 0,
                    advance_cents: 0,
                }),
                ..TicketCommercialLink::new(TicketCommercialLinkKind::Withdrawal, withdrawal_id)
            }]
        );
    }
}
