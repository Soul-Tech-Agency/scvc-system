use chrono::{DateTime, NaiveDate, Utc};
use rust_decimal::Decimal;
use shared_kernel::RepositoryError;
use sqlx::PgPool;
use uuid::Uuid;

use crate::application::queries::ticket::{
    InboundTotal, MAX_PRODUCER_PURCHASE_TICKETS, MAX_SERVICE_TICKET_PAGE, PurchaseTicketSummary,
    RefusedExitSummary, ServiceTicketSearch, ServiceTicketSummary, TicketSummary,
};

#[derive(sqlx::FromRow)]
struct TicketSummaryRow {
    id: Uuid,
    scale_code: String,
    direction: String,
    net_weight_kg: i32,
    carrier_id: Option<Uuid>,
    tractor_plate: Option<String>,
    trailer_plates: Vec<String>,
    second_weighing_at: DateTime<Utc>,
}

pub async fn find_tickets(
    pool: &PgPool,
    company_id: Uuid,
    ids: &[Uuid],
) -> Result<Vec<TicketSummary>, RepositoryError> {
    let rows: Vec<TicketSummaryRow> = sqlx::query_as(
        "SELECT t.id, t.scale_code, t.direction, t.net_weight_kg, a.partner_id AS carrier_id, t.tractor_plate,
                t.trailer_plates, t.second_weighing_at
         FROM weighing.tickets t
         LEFT JOIN weighing.ticket_participants p
           ON p.ticket_id = t.id AND p.partner_type = 'carrier'
         LEFT JOIN weighing.participant_aliases a ON a.id = p.alias_id
         WHERE t.company_id = $1 AND t.id = ANY($2) AND t.deleted_at IS NULL",
    )
    .bind(company_id)
    .bind(ids)
    .fetch_all(pool)
    .await?;

    Ok(rows
        .into_iter()
        .map(|row| TicketSummary {
            id: row.id,
            scale_code: row.scale_code,
            direction: row.direction,
            net_weight_kg: row.net_weight_kg,
            carrier_id: row.carrier_id,
            tractor_plate: row.tractor_plate,
            trailer_plates: row.trailer_plates,
            second_weighing_at: row.second_weighing_at,
        })
        .collect())
}

#[derive(sqlx::FromRow)]
struct InboundTotalRow {
    product_id: Uuid,
    final_kg: i64,
    final_kg_with_moisture: i64,
}

pub async fn find_inbound_totals(
    pool: &PgPool,
    company_id: Uuid,
    from: NaiveDate,
    to: NaiveDate,
) -> Result<Vec<InboundTotal>, RepositoryError> {
    let rows: Vec<InboundTotalRow> = sqlx::query_as(
        "SELECT a.product_id,
                round(sum(t.final_weight_grams) / 1000.0)::bigint AS final_kg,
                round(coalesce(sum(t.final_weight_grams) FILTER (WHERE EXISTS (
                  SELECT 1 FROM weighing.ticket_discounts d
                  JOIN weighing.discount_aliases da ON da.id = d.alias_id
                  WHERE d.ticket_id = t.id AND da.moisture AND d.weight_grams > 0
                )), 0) / 1000.0)::bigint AS final_kg_with_moisture
         FROM weighing.tickets t
         JOIN weighing.ticket_products p ON p.ticket_id = t.id
         JOIN weighing.product_aliases a ON a.id = p.alias_id
         WHERE t.company_id = $1 AND t.direction = 'inbound' AND t.deleted_at IS NULL
           AND NOT t.third_party AND t.final_weight_grams > 0 AND a.product_id IS NOT NULL
           AND t.second_weighing_at >= ($2::date::timestamp AT TIME ZONE 'America/Sao_Paulo')
           AND t.second_weighing_at < (($3::date + 1)::timestamp AT TIME ZONE 'America/Sao_Paulo')
         GROUP BY a.product_id
         ORDER BY a.product_id",
    )
    .bind(company_id)
    .bind(from)
    .bind(to)
    .fetch_all(pool)
    .await?;

    Ok(rows
        .into_iter()
        .map(|row| InboundTotal {
            product_id: row.product_id,
            final_kg: row.final_kg,
            final_kg_with_moisture: row.final_kg_with_moisture,
        })
        .collect())
}

#[derive(sqlx::FromRow)]
struct RefusedExitRow {
    id: Uuid,
    scale_code: String,
    product_id: Uuid,
    quantity_grams: i64,
    customer_id: Option<Uuid>,
    second_weighing_at: DateTime<Utc>,
}

pub async fn find_refused_own_stock_exits(
    pool: &PgPool,
    company_id: Uuid,
    product_ids: &[Uuid],
    harvest_id: Uuid,
    from: DateTime<Utc>,
    to: DateTime<Utc>,
) -> Result<Vec<RefusedExitSummary>, RepositoryError> {
    let rows: Vec<RefusedExitRow> = sqlx::query_as(
        "SELECT t.id, t.scale_code, pa.product_id, t.final_weight_grams AS quantity_grams,
                ca.partner_id AS customer_id, t.second_weighing_at
         FROM weighing.tickets t
         JOIN weighing.ticket_stock k ON k.ticket_id = t.id
         JOIN weighing.ticket_products p ON p.ticket_id = t.id
         JOIN weighing.product_aliases pa ON pa.id = p.alias_id
         JOIN weighing.ticket_participants pp
           ON pp.ticket_id = t.id AND pp.partner_type = 'producer'
         JOIN weighing.participant_aliases pra ON pra.id = pp.alias_id
         LEFT JOIN weighing.ticket_participants cp
           ON cp.ticket_id = t.id AND cp.partner_type = 'customer'
         LEFT JOIN weighing.participant_aliases ca ON ca.id = cp.alias_id
         WHERE t.company_id = $1 AND t.direction = 'outbound' AND t.deleted_at IS NULL
           AND NOT t.third_party AND pra.own_stock AND pa.product_id = ANY($2)
           AND k.stock_status = 'rejected' AND k.stock_rejection = 'insufficient_stock'
           AND (k.harvest_id = $3 OR k.harvest_id IS NULL)
           AND t.second_weighing_at BETWEEN $4 AND $5
         ORDER BY t.second_weighing_at, t.id",
    )
    .bind(company_id)
    .bind(product_ids)
    .bind(harvest_id)
    .bind(from)
    .bind(to)
    .fetch_all(pool)
    .await?;

    Ok(rows
        .into_iter()
        .map(|row| RefusedExitSummary {
            id: row.id,
            scale_code: row.scale_code,
            product_id: row.product_id,
            quantity_grams: row.quantity_grams,
            customer_id: row.customer_id,
            second_weighing_at: row.second_weighing_at,
        })
        .collect())
}

macro_rules! service_ticket_select {
    () => {
        "SELECT t.id, t.scale_code, t.direction, t.third_party, t.net_weight_kg, t.final_weight_grams,
                pra.partner_id AS owner_id, pa.product_id, k.stock_status, k.stock_movement_id,
                coalesce((
                  SELECT array_agg(d.measured_value ORDER BY d.position)
                  FROM weighing.ticket_discounts d
                  JOIN weighing.discount_aliases da ON da.id = d.alias_id AND da.company_id = $1
                  WHERE d.ticket_id = t.id AND da.moisture AND d.measured_value IS NOT NULL
                ), '{}') AS moisture_values,
                t.second_weighing_at
         FROM weighing.tickets t
         JOIN weighing.ticket_stock k ON k.ticket_id = t.id
         LEFT JOIN weighing.ticket_participants pp
           ON pp.ticket_id = t.id AND pp.partner_type = 'producer'
         LEFT JOIN weighing.participant_aliases pra ON pra.id = pp.alias_id AND pra.company_id = $1
         LEFT JOIN weighing.ticket_products p ON p.ticket_id = t.id
         LEFT JOIN weighing.product_aliases pa ON pa.id = p.alias_id AND pa.company_id = $1
         "
    };
}

#[derive(sqlx::FromRow)]
struct ServiceTicketRow {
    id: Uuid,
    scale_code: String,
    direction: String,
    third_party: bool,
    net_weight_kg: i32,
    final_weight_grams: Option<i64>,
    owner_id: Option<Uuid>,
    product_id: Option<Uuid>,
    stock_status: String,
    stock_movement_id: Option<Uuid>,
    moisture_values: Vec<Decimal>,
    second_weighing_at: DateTime<Utc>,
}

impl From<ServiceTicketRow> for ServiceTicketSummary {
    fn from(row: ServiceTicketRow) -> Self {
        Self {
            id: row.id,
            scale_code: row.scale_code,
            direction: row.direction,
            third_party: row.third_party,
            net_weight_kg: row.net_weight_kg,
            final_weight_grams: row.final_weight_grams,
            owner_id: row.owner_id,
            product_id: row.product_id,
            stock_status: row.stock_status,
            stock_movement_id: row.stock_movement_id,
            moisture_values: row.moisture_values,
            second_weighing_at: row.second_weighing_at,
        }
    }
}

pub async fn find_service_tickets(
    pool: &PgPool,
    company_id: Uuid,
    ids: &[Uuid],
) -> Result<Vec<ServiceTicketSummary>, RepositoryError> {
    let rows: Vec<ServiceTicketRow> = sqlx::query_as(concat!(
        service_ticket_select!(),
        "WHERE t.company_id = $1 AND t.id = ANY($2) AND t.deleted_at IS NULL"
    ))
    .bind(company_id)
    .bind(ids)
    .fetch_all(pool)
    .await?;

    Ok(rows.into_iter().map(ServiceTicketSummary::from).collect())
}

#[derive(sqlx::FromRow)]
struct PurchaseTicketRow {
    id: Uuid,
    scale_code: String,
    direction: String,
    third_party: bool,
    final_weight_grams: Option<i64>,
    owner_id: Option<Uuid>,
    product_id: Option<Uuid>,
    stock_status: String,
    stock_movement_id: Option<Uuid>,
    removed: bool,
    second_weighing_at: DateTime<Utc>,
}

impl From<PurchaseTicketRow> for PurchaseTicketSummary {
    fn from(row: PurchaseTicketRow) -> Self {
        Self {
            id: row.id,
            scale_code: row.scale_code,
            direction: row.direction,
            third_party: row.third_party,
            final_weight_grams: row.final_weight_grams,
            owner_id: row.owner_id,
            product_id: row.product_id,
            stock_status: row.stock_status,
            stock_movement_id: row.stock_movement_id,
            removed: row.removed,
            second_weighing_at: row.second_weighing_at,
        }
    }
}

macro_rules! purchase_ticket_select {
    () => {
        "SELECT t.id, t.scale_code, t.direction, t.third_party, t.final_weight_grams,
                pra.partner_id AS owner_id, pa.product_id, k.stock_status, k.stock_movement_id,
                t.deleted_at IS NOT NULL AS removed, t.second_weighing_at
         FROM weighing.tickets t
         JOIN weighing.ticket_stock k ON k.ticket_id = t.id
         LEFT JOIN weighing.ticket_participants pp
           ON pp.ticket_id = t.id AND pp.partner_type = 'producer'
         LEFT JOIN weighing.participant_aliases pra ON pra.id = pp.alias_id AND pra.company_id = $1
         LEFT JOIN weighing.ticket_products p ON p.ticket_id = t.id
         LEFT JOIN weighing.product_aliases pa ON pa.id = p.alias_id AND pa.company_id = $1
         "
    };
}

pub async fn find_purchase_tickets(
    pool: &PgPool,
    company_id: Uuid,
    ids: &[Uuid],
) -> Result<Vec<PurchaseTicketSummary>, RepositoryError> {
    let rows: Vec<PurchaseTicketRow> = sqlx::query_as(concat!(
        purchase_ticket_select!(),
        "WHERE t.company_id = $1 AND t.id = ANY($2)
         ORDER BY t.second_weighing_at, t.id"
    ))
    .bind(company_id)
    .bind(ids)
    .fetch_all(pool)
    .await?;

    Ok(rows.into_iter().map(PurchaseTicketSummary::from).collect())
}

pub async fn find_producer_purchase_tickets(
    pool: &PgPool,
    company_id: Uuid,
    owner_id: Uuid,
    product_id: Uuid,
    scale_code_prefix: Option<&str>,
    limit: u8,
) -> Result<Vec<PurchaseTicketSummary>, RepositoryError> {
    let limit = i64::from(limit.clamp(1, MAX_PRODUCER_PURCHASE_TICKETS));
    let rows: Vec<PurchaseTicketRow> = sqlx::query_as(concat!(
        purchase_ticket_select!(),
        "WHERE t.company_id = $1 AND t.deleted_at IS NULL AND t.direction = 'inbound'
           AND NOT t.third_party AND k.stock_status = 'posted'
           AND pra.partner_id = $2 AND pa.product_id = $3
           AND ($4::text IS NULL OR starts_with(t.scale_code, $4))
         ORDER BY t.second_weighing_at DESC, t.id DESC
         LIMIT $5"
    ))
    .bind(company_id)
    .bind(owner_id)
    .bind(product_id)
    .bind(scale_code_prefix)
    .bind(limit)
    .fetch_all(pool)
    .await?;

    Ok(rows.into_iter().map(PurchaseTicketSummary::from).collect())
}

pub async fn search_service_tickets(
    pool: &PgPool,
    company_id: Uuid,
    search: ServiceTicketSearch,
) -> Result<Vec<ServiceTicketSummary>, RepositoryError> {
    let limit = i64::from(search.limit.clamp(1, MAX_SERVICE_TICKET_PAGE));
    let rows: Vec<ServiceTicketRow> = sqlx::query_as(concat!(
        service_ticket_select!(),
        "WHERE t.company_id = $1 AND t.deleted_at IS NULL AND t.direction = 'inbound'
           AND NOT t.third_party AND k.stock_status = 'posted'
           AND pra.partner_id = $2 AND pa.product_id = $3
           AND t.second_weighing_at >= ($4::date::timestamp AT TIME ZONE 'America/Sao_Paulo')
           AND t.second_weighing_at < (($5::date + 1)::timestamp AT TIME ZONE 'America/Sao_Paulo')
           AND ($6::timestamptz IS NULL OR (t.second_weighing_at, t.id) > ($6::timestamptz, $7::uuid))
         ORDER BY t.second_weighing_at, t.id
         LIMIT $8"
    ))
    .bind(company_id)
    .bind(search.owner_id)
    .bind(search.product_id)
    .bind(search.from)
    .bind(search.until)
    .bind(search.after.map(|cursor| cursor.second_weighing_at))
    .bind(search.after.map(|cursor| cursor.id))
    .bind(limit)
    .fetch_all(pool)
    .await?;

    Ok(rows.into_iter().map(ServiceTicketSummary::from).collect())
}

#[cfg(test)]
mod tests {
    use sqlx::PgPool;
    use uuid::Uuid;

    use super::*;
    use crate::infra::database::testing::migrate;

    struct Seed<'a> {
        pool: &'a PgPool,
        company_id: Uuid,
        scale_id: Uuid,
    }

    impl Seed<'_> {
        async fn code<T>(&self, statement: &'static str, link: T) -> Uuid
        where
            T: for<'q> sqlx::Encode<'q, sqlx::Postgres>
                + sqlx::Type<sqlx::Postgres>
                + Send
                + 'static,
        {
            let id = Uuid::now_v7();
            sqlx::query(statement)
                .bind(id)
                .bind(self.company_id)
                .bind(self.scale_id)
                .bind(link)
                .execute(self.pool)
                .await
                .unwrap();
            id
        }

        async fn product_code(&self, product_id: Option<Uuid>) -> Uuid {
            self.code(
                "INSERT INTO weighing.product_aliases
                   (id, company_id, scale_id, external_id, normalized_name, product_id, created_at)
                 VALUES ($1, $2, $3, $1::text, '', $4, now())",
                product_id,
            )
            .await
        }

        async fn discount_code(&self, moisture: bool) -> Uuid {
            self.code(
                "INSERT INTO weighing.discount_aliases
                   (id, company_id, scale_id, external_id, normalized_name, moisture, created_at)
                 VALUES ($1, $2, $3, $1::text, '', $4, now())",
                moisture,
            )
            .await
        }

        #[allow(clippy::too_many_arguments)]
        async fn ticket(
            &self,
            direction: &str,
            net_kg: i32,
            discount_grams: i64,
            second: &str,
            product_alias: Option<Uuid>,
            discount: Option<(Uuid, i64)>,
            third_party: bool,
            removed: bool,
        ) {
            let id = Uuid::now_v7();
            sqlx::query(
                "INSERT INTO weighing.tickets
                   (id, company_id, scale_id, external_id, scale_code, direction, tare_weight_kg,
                    gross_weight_kg, discount_weight_grams, first_weighing_at, second_weighing_at,
                    third_party, sent_fingerprint, created_at, deleted_at)
                 VALUES ($1, $2, $3, $1::text, '1', $4, 1000, 1000 + $5, $6,
                         $7::timestamptz - interval '1 hour', $7::timestamptz, $8, 'f', now(),
                         CASE WHEN $9 THEN now() END)",
            )
            .bind(id)
            .bind(self.company_id)
            .bind(self.scale_id)
            .bind(direction)
            .bind(net_kg)
            .bind(discount_grams)
            .bind(second)
            .bind(third_party)
            .bind(removed)
            .execute(self.pool)
            .await
            .unwrap();
            if let Some(alias_id) = product_alias {
                sqlx::query(
                    "INSERT INTO weighing.ticket_products (ticket_id, alias_id) VALUES ($1, $2)",
                )
                .bind(id)
                .bind(alias_id)
                .execute(self.pool)
                .await
                .unwrap();
            }
            if let Some((alias_id, grams)) = discount {
                sqlx::query(
                    "INSERT INTO weighing.ticket_discounts (ticket_id, alias_id, position, weight_grams)
                     VALUES ($1, $2, 1, $3)",
                )
                .bind(id)
                .bind(alias_id)
                .bind(grams)
                .execute(self.pool)
                .await
                .unwrap();
            }
        }
    }

    async fn seed(pool: &PgPool, company_id: Uuid) -> Uuid {
        let scale_id = Uuid::now_v7();
        sqlx::query(
            "INSERT INTO weighing.scales (id, company_id, name, responsible_user_id, created_at)
             VALUES ($1, $2, 'Balança 1', $3, now())",
        )
        .bind(scale_id)
        .bind(company_id)
        .bind(Uuid::now_v7())
        .execute(pool)
        .await
        .unwrap();
        scale_id
    }

    #[sqlx::test(migrations = false)]
    async fn sums_the_final_kilograms_of_inbound_grain_by_product_with_the_moisture_part(
        pool: PgPool,
    ) {
        migrate(&pool).await;
        let company_id = Uuid::now_v7();
        let s = Seed {
            pool: &pool,
            company_id,
            scale_id: seed(&pool, company_id).await,
        };
        let (soy, corn) = (Uuid::now_v7(), Uuid::now_v7());
        let soy_code = s.product_code(Some(soy)).await;
        let corn_code = s.product_code(Some(corn)).await;
        let unlinked = s.product_code(None).await;
        let moisture = s.discount_code(true).await;
        let impurity = s.discount_code(false).await;
        let at = "2026-03-01T12:00:00-03:00";

        s.ticket(
            "inbound",
            30_000,
            1_500_400,
            at,
            Some(soy_code),
            Some((moisture, 1_500_400)),
            false,
            false,
        )
        .await;
        s.ticket(
            "inbound",
            20_000,
            0,
            at,
            Some(soy_code),
            Some((moisture, 0)),
            false,
            false,
        )
        .await;
        s.ticket(
            "inbound",
            10_000,
            100_000,
            at,
            Some(soy_code),
            Some((impurity, 100_000)),
            false,
            false,
        )
        .await;
        s.ticket(
            "inbound",
            5_000,
            0,
            "2026-02-01T00:00:00-03:00",
            Some(corn_code),
            None,
            false,
            false,
        )
        .await;
        s.ticket(
            "inbound",
            7_000,
            0,
            "2026-04-30T23:59:59-03:00",
            Some(corn_code),
            Some((moisture, 0)),
            false,
            false,
        )
        .await;
        s.ticket(
            "inbound",
            9_000,
            0,
            "2026-01-31T23:59:59-03:00",
            Some(corn_code),
            None,
            false,
            false,
        )
        .await;
        s.ticket(
            "inbound",
            9_000,
            0,
            "2026-05-01T00:00:00-03:00",
            Some(corn_code),
            None,
            false,
            false,
        )
        .await;
        s.ticket("outbound", 9_000, 0, at, Some(soy_code), None, false, false)
            .await;
        s.ticket("inbound", 9_000, 0, at, Some(soy_code), None, true, false)
            .await;
        s.ticket("inbound", 9_000, 0, at, Some(soy_code), None, false, true)
            .await;
        s.ticket("inbound", 9_000, 0, at, Some(unlinked), None, false, false)
            .await;
        s.ticket("inbound", 9_000, 0, at, None, None, false, false)
            .await;
        s.ticket(
            "inbound",
            1,
            1_000,
            at,
            Some(soy_code),
            Some((moisture, 1_000)),
            false,
            false,
        )
        .await;

        let mut totals = find_inbound_totals(
            &pool,
            company_id,
            "2026-02-01".parse().unwrap(),
            "2026-04-30".parse().unwrap(),
        )
        .await
        .unwrap();
        totals.sort_by_key(|total| total.final_kg);

        assert_eq!(
            totals,
            [
                InboundTotal {
                    product_id: corn,
                    final_kg: 12_000,
                    final_kg_with_moisture: 0,
                },
                InboundTotal {
                    product_id: soy,
                    final_kg: 58_400,
                    final_kg_with_moisture: 28_500,
                },
            ]
        );
        assert!(
            find_inbound_totals(
                &pool,
                Uuid::now_v7(),
                "2026-02-01".parse().unwrap(),
                "2026-04-30".parse().unwrap(),
            )
            .await
            .unwrap()
            .is_empty()
        );
    }

    #[sqlx::test(migrations = false)]
    async fn rounds_half_a_kilogram_up_and_never_counts_another_company_s_tickets(pool: PgPool) {
        migrate(&pool).await;
        let (company_id, other_id) = (Uuid::now_v7(), Uuid::now_v7());
        let s = Seed {
            pool: &pool,
            company_id,
            scale_id: seed(&pool, company_id).await,
        };
        let other = Seed {
            pool: &pool,
            company_id: other_id,
            scale_id: seed(&pool, other_id).await,
        };
        let soy = Uuid::now_v7();
        let code = s.product_code(Some(soy)).await;
        let moisture = s.discount_code(true).await;
        let other_code = other.product_code(Some(soy)).await;
        let other_moisture = other.discount_code(true).await;
        let at = "2026-03-01T12:00:00-03:00";

        s.ticket(
            "inbound",
            1_000,
            500,
            at,
            Some(code),
            Some((moisture, 500)),
            false,
            false,
        )
        .await;
        other
            .ticket(
                "inbound",
                50_000,
                1_000,
                at,
                Some(other_code),
                Some((other_moisture, 1_000)),
                false,
                false,
            )
            .await;

        let totals = find_inbound_totals(
            &pool,
            company_id,
            "2026-03-01".parse().unwrap(),
            "2026-03-01".parse().unwrap(),
        )
        .await
        .unwrap();

        assert_eq!(
            totals,
            [InboundTotal {
                product_id: soy,
                final_kg: 1_000,
                final_kg_with_moisture: 1_000,
            }]
        );
    }

    struct Exit {
        direction: &'static str,
        second: &'static str,
        product_alias: Uuid,
        producer_alias: Uuid,
        customer_alias: Option<Uuid>,
        third_party: bool,
        removed: bool,
        rejection: &'static str,
        harvest_id: Option<Uuid>,
    }

    struct Refusals<'a> {
        s: Seed<'a>,
        soy: Uuid,
        soy_code: Uuid,
        own_stock: Uuid,
        buyer: Uuid,
        buyer_code: Uuid,
        harvest: Uuid,
    }

    impl<'a> Refusals<'a> {
        async fn new(pool: &'a PgPool) -> Self {
            let company_id = Uuid::now_v7();
            let s = Seed {
                pool,
                company_id,
                scale_id: seed(pool, company_id).await,
            };
            let soy = Uuid::now_v7();
            let soy_code = s.product_code(Some(soy)).await;
            let own_stock = s.participant_code("producer", None, true).await;
            let buyer = Uuid::now_v7();
            let buyer_code = s.participant_code("customer", Some(buyer), false).await;
            Self {
                s,
                soy,
                soy_code,
                own_stock,
                buyer,
                buyer_code,
                harvest: Uuid::now_v7(),
            }
        }

        fn exit(&self, second: &'static str) -> Exit {
            Exit {
                direction: "outbound",
                second,
                product_alias: self.soy_code,
                producer_alias: self.own_stock,
                customer_alias: Some(self.buyer_code),
                third_party: false,
                removed: false,
                rejection: "insufficient_stock",
                harvest_id: None,
            }
        }

        async fn find(&self) -> Vec<RefusedExitSummary> {
            find_refused_own_stock_exits(
                self.s.pool,
                self.s.company_id,
                &[self.soy],
                self.harvest,
                "2026-02-01T00:00:00-03:00".parse().unwrap(),
                "2026-07-01T10:00:00-03:00".parse().unwrap(),
            )
            .await
            .unwrap()
        }
    }

    impl Seed<'_> {
        async fn participant_code(
            &self,
            partner_type: &str,
            partner_id: Option<Uuid>,
            own_stock: bool,
        ) -> Uuid {
            let id = Uuid::now_v7();
            sqlx::query(
                "INSERT INTO weighing.participant_aliases
                   (id, company_id, scale_id, partner_type, external_id, normalized_name, partner_id,
                    own_stock, created_at)
                 VALUES ($1, $2, $3, $4, $1::text, '', $5, $6, now())",
            )
            .bind(id)
            .bind(self.company_id)
            .bind(self.scale_id)
            .bind(partner_type)
            .bind(partner_id)
            .bind(own_stock)
            .execute(self.pool)
            .await
            .unwrap();
            id
        }

        async fn exit(&self, exit: Exit) -> Uuid {
            let id = Uuid::now_v7();
            sqlx::query(
                "INSERT INTO weighing.tickets
                   (id, company_id, scale_id, external_id, scale_code, direction, tare_weight_kg,
                    gross_weight_kg, first_weighing_at, second_weighing_at, third_party,
                    sent_fingerprint, created_at, deleted_at)
                 VALUES ($1, $2, $3, $1::text, '48213', $4, 15000, 33000,
                         $5::timestamptz - interval '1 hour', $5::timestamptz, $6, 'f', now(),
                         CASE WHEN $7 THEN now() END)",
            )
            .bind(id)
            .bind(self.company_id)
            .bind(self.scale_id)
            .bind(exit.direction)
            .bind(exit.second)
            .bind(exit.third_party)
            .bind(exit.removed)
            .execute(self.pool)
            .await
            .unwrap();
            sqlx::query(
                "INSERT INTO weighing.ticket_products (ticket_id, alias_id) VALUES ($1, $2)",
            )
            .bind(id)
            .bind(exit.product_alias)
            .execute(self.pool)
            .await
            .unwrap();
            let participants = std::iter::once(("producer", exit.producer_alias))
                .chain(exit.customer_alias.map(|alias| ("customer", alias)));
            for (partner_type, alias_id) in participants {
                sqlx::query(
                    "INSERT INTO weighing.ticket_participants (ticket_id, partner_type, alias_id)
                     VALUES ($1, $2, $3)",
                )
                .bind(id)
                .bind(partner_type)
                .bind(alias_id)
                .execute(self.pool)
                .await
                .unwrap();
            }
            sqlx::query(
                "INSERT INTO weighing.ticket_stock (ticket_id, stock_status, stock_rejection, harvest_id)
                 VALUES ($1, 'rejected', $2, $3)",
            )
            .bind(id)
            .bind(exit.rejection)
            .bind(exit.harvest_id)
            .execute(self.pool)
            .await
            .unwrap();
            id
        }
    }

    #[sqlx::test(migrations = false)]
    async fn finds_the_refused_own_stock_exits_of_the_harvest_in_the_period_in_order(pool: PgPool) {
        migrate(&pool).await;
        let r = Refusals::new(&pool).await;
        let last =
            r.s.exit(Exit {
                harvest_id: Some(r.harvest),
                customer_alias: None,
                ..r.exit("2026-07-01T10:00:00-03:00")
            })
            .await;
        let first = r.s.exit(r.exit("2026-02-01T00:00:00-03:00")).await;

        assert_eq!(
            r.find().await,
            [
                RefusedExitSummary {
                    id: first,
                    scale_code: "48213".to_string(),
                    product_id: r.soy,
                    quantity_grams: 18_000_000,
                    customer_id: Some(r.buyer),
                    second_weighing_at: "2026-02-01T00:00:00-03:00".parse().unwrap(),
                },
                RefusedExitSummary {
                    id: last,
                    scale_code: "48213".to_string(),
                    product_id: r.soy,
                    quantity_grams: 18_000_000,
                    customer_id: None,
                    second_weighing_at: "2026-07-01T10:00:00-03:00".parse().unwrap(),
                },
            ]
        );
    }

    type Excluded = fn(&Refusals<'_>, Uuid, Uuid) -> Exit;

    #[sqlx::test(migrations = false)]
    async fn leaves_out_every_ticket_that_is_not_a_refused_own_stock_exit_of_the_harvest(
        pool: PgPool,
    ) {
        migrate(&pool).await;
        let pool = &pool;
        let at = "2026-03-01T12:00:00-03:00";
        let cases: [(&str, Excluded); 9] = [
            ("another harvest chosen", |r, _, _| Exit {
                harvest_id: Some(Uuid::now_v7()),
                ..r.exit("2026-03-01T12:00:00-03:00")
            }),
            ("a producer's withdrawal", |r, producer, _| Exit {
                producer_alias: producer,
                ..r.exit("2026-03-01T12:00:00-03:00")
            }),
            ("a pesagem avulsa", |r, _, _| Exit {
                third_party: true,
                ..r.exit("2026-03-01T12:00:00-03:00")
            }),
            ("a removed ticket", |r, _, _| Exit {
                removed: true,
                ..r.exit("2026-03-01T12:00:00-03:00")
            }),
            ("another rejection", |r, _, _| Exit {
                rejection: "product_not_found",
                ..r.exit("2026-03-01T12:00:00-03:00")
            }),
            ("before the period", |r, _, _| {
                r.exit("2026-01-31T23:59:59-03:00")
            }),
            ("after the period", |r, _, _| {
                r.exit("2026-07-01T10:00:01-03:00")
            }),
            ("an inbound ticket", |r, _, _| Exit {
                direction: "inbound",
                ..r.exit("2026-03-01T12:00:00-03:00")
            }),
            ("another product", |r, _, corn| Exit {
                product_alias: corn,
                ..r.exit("2026-03-01T12:00:00-03:00")
            }),
        ];

        for (case, exit) in cases {
            let r = Refusals::new(pool).await;
            let producer =
                r.s.participant_code("producer", Some(Uuid::now_v7()), false)
                    .await;
            let corn = r.s.product_code(Some(Uuid::now_v7())).await;
            r.s.exit(exit(&r, producer, corn)).await;

            assert!(r.find().await.is_empty(), "{case}");
        }

        let r = Refusals::new(pool).await;
        r.s.exit(r.exit(at)).await;
        let other_company = find_refused_own_stock_exits(
            pool,
            Uuid::now_v7(),
            &[r.soy],
            r.harvest,
            "2026-02-01T00:00:00-03:00".parse().unwrap(),
            "2026-07-01T10:00:00-03:00".parse().unwrap(),
        )
        .await
        .unwrap();
        assert!(other_company.is_empty());
        assert_eq!(r.find().await.len(), 1);
    }
}

#[cfg(test)]
mod service_ticket_tests {
    use rust_decimal::Decimal;
    use sqlx::PgPool;
    use uuid::Uuid;

    use super::*;
    use crate::application::queries::ticket::ServiceTicketCursor;
    use crate::infra::database::testing::migrate;

    struct Company<'a> {
        pool: &'a PgPool,
        id: Uuid,
        scale_id: Uuid,
    }

    struct Weighing {
        direction: &'static str,
        second: &'static str,
        producer_alias: Option<Uuid>,
        product_alias: Option<Uuid>,
        discounts: Vec<(Uuid, Option<&'static str>)>,
        stock_status: &'static str,
        third_party: bool,
        removed: bool,
    }

    fn posted(second: &'static str, producer_alias: Uuid, product_alias: Uuid) -> Weighing {
        Weighing {
            direction: "inbound",
            second,
            producer_alias: Some(producer_alias),
            product_alias: Some(product_alias),
            discounts: Vec::new(),
            stock_status: "posted",
            third_party: false,
            removed: false,
        }
    }

    impl<'a> Company<'a> {
        async fn new(pool: &'a PgPool) -> Self {
            let id = Uuid::now_v7();
            let scale_id = Uuid::now_v7();
            sqlx::query(
                "INSERT INTO weighing.scales (id, company_id, name, responsible_user_id, created_at)
                 VALUES ($1, $2, 'Balança 1', $3, now())",
            )
            .bind(scale_id)
            .bind(id)
            .bind(Uuid::now_v7())
            .execute(pool)
            .await
            .unwrap();
            Self { pool, id, scale_id }
        }

        async fn producer(&self, partner_id: Option<Uuid>, own_stock: bool) -> Uuid {
            let id = Uuid::now_v7();
            sqlx::query(
                "INSERT INTO weighing.participant_aliases
                   (id, company_id, scale_id, partner_type, external_id, normalized_name, partner_id,
                    own_stock, created_at)
                 VALUES ($1, $2, $3, 'producer', $1::text, '', $4, $5, now())",
            )
            .bind(id)
            .bind(self.id)
            .bind(self.scale_id)
            .bind(partner_id)
            .bind(own_stock)
            .execute(self.pool)
            .await
            .unwrap();
            id
        }

        async fn product(&self, product_id: Option<Uuid>) -> Uuid {
            let id = Uuid::now_v7();
            sqlx::query(
                "INSERT INTO weighing.product_aliases
                   (id, company_id, scale_id, external_id, normalized_name, product_id, created_at)
                 VALUES ($1, $2, $3, $1::text, '', $4, now())",
            )
            .bind(id)
            .bind(self.id)
            .bind(self.scale_id)
            .bind(product_id)
            .execute(self.pool)
            .await
            .unwrap();
            id
        }

        async fn discount(&self, moisture: bool) -> Uuid {
            let id = Uuid::now_v7();
            sqlx::query(
                "INSERT INTO weighing.discount_aliases
                   (id, company_id, scale_id, external_id, normalized_name, moisture, created_at)
                 VALUES ($1, $2, $3, $1::text, '', $4, now())",
            )
            .bind(id)
            .bind(self.id)
            .bind(self.scale_id)
            .bind(moisture)
            .execute(self.pool)
            .await
            .unwrap();
            id
        }

        async fn ticket(&self, weighing: Weighing) -> Uuid {
            let id = Uuid::now_v7();
            sqlx::query(
                "INSERT INTO weighing.tickets
                   (id, company_id, scale_id, external_id, scale_code, direction, tare_weight_kg,
                    gross_weight_kg, discount_weight_grams, first_weighing_at, second_weighing_at,
                    third_party, sent_fingerprint, created_at, deleted_at)
                 VALUES ($1, $2, $3, $1::text, '48213', $4, 15000, 45000, 600500,
                         $5::timestamptz - interval '1 hour', $5::timestamptz, $6, 'f', now(),
                         CASE WHEN $7 THEN now() END)",
            )
            .bind(id)
            .bind(self.id)
            .bind(self.scale_id)
            .bind(weighing.direction)
            .bind(weighing.second)
            .bind(weighing.third_party)
            .bind(weighing.removed)
            .execute(self.pool)
            .await
            .unwrap();
            if let Some(alias_id) = weighing.producer_alias {
                sqlx::query(
                    "INSERT INTO weighing.ticket_participants (ticket_id, partner_type, alias_id)
                     VALUES ($1, 'producer', $2)",
                )
                .bind(id)
                .bind(alias_id)
                .execute(self.pool)
                .await
                .unwrap();
            }
            if let Some(alias_id) = weighing.product_alias {
                sqlx::query(
                    "INSERT INTO weighing.ticket_products (ticket_id, alias_id) VALUES ($1, $2)",
                )
                .bind(id)
                .bind(alias_id)
                .execute(self.pool)
                .await
                .unwrap();
            }
            for (position, (alias_id, measured)) in weighing.discounts.into_iter().enumerate() {
                sqlx::query(
                    "INSERT INTO weighing.ticket_discounts
                       (ticket_id, alias_id, position, measured_value, weight_grams)
                     VALUES ($1, $2, $3, $4::numeric, 0)",
                )
                .bind(id)
                .bind(alias_id)
                .bind(i16::try_from(position).unwrap())
                .bind(measured)
                .execute(self.pool)
                .await
                .unwrap();
            }
            sqlx::query(
                "INSERT INTO weighing.ticket_stock
                   (ticket_id, stock_status, stock_movement_id, stock_rejection)
                 VALUES ($1, $2,
                         CASE WHEN $2 IN ('posted', 'reversal_requested') THEN $3 END,
                         CASE WHEN $2 = 'rejected' THEN 'insufficient_stock' END)",
            )
            .bind(id)
            .bind(weighing.stock_status)
            .bind(Uuid::now_v7())
            .execute(self.pool)
            .await
            .unwrap();
            id
        }
    }

    impl Company<'_> {
        async fn movement(&self, ticket_id: Uuid) -> Uuid {
            sqlx::query_scalar(
                "SELECT stock_movement_id FROM weighing.ticket_stock WHERE ticket_id = $1",
            )
            .bind(ticket_id)
            .fetch_one(self.pool)
            .await
            .unwrap()
        }
    }

    fn decimal(value: &str) -> Decimal {
        value.parse().unwrap()
    }

    #[sqlx::test(migrations = false)]
    async fn finds_the_service_summary_with_owner_product_stock_and_measured_moisture(
        pool: PgPool,
    ) {
        migrate(&pool).await;
        let c = Company::new(&pool).await;
        let (partner, soy) = (Uuid::now_v7(), Uuid::now_v7());
        let producer = c.producer(Some(partner), false).await;
        let product = c.product(Some(soy)).await;
        let moisture = c.discount(true).await;
        let blank_moisture = c.discount(true).await;
        let impurity = c.discount(false).await;
        let id = c
            .ticket(Weighing {
                discounts: vec![
                    (impurity, Some("2.500")),
                    (blank_moisture, None),
                    (moisture, Some("14.200")),
                ],
                ..posted("2026-03-01T12:00:00-03:00", producer, product)
            })
            .await;

        let found = find_service_tickets(&pool, c.id, &[id]).await.unwrap();

        assert_eq!(
            found,
            [ServiceTicketSummary {
                id,
                scale_code: "48213".to_string(),
                direction: "inbound".to_string(),
                third_party: false,
                net_weight_kg: 30_000,
                final_weight_grams: Some(29_399_500),
                owner_id: Some(partner),
                product_id: Some(soy),
                stock_status: "posted".to_string(),
                stock_movement_id: Some(c.movement(id).await),
                moisture_values: vec![decimal("14.200")],
                second_weighing_at: "2026-03-01T12:00:00-03:00".parse().unwrap(),
            }]
        );
    }

    #[sqlx::test(migrations = false)]
    async fn returns_the_stock_movement_only_while_the_ticket_holds_one(pool: PgPool) {
        migrate(&pool).await;
        let c = Company::new(&pool).await;
        let producer = c.producer(Some(Uuid::now_v7()), false).await;
        let product = c.product(Some(Uuid::now_v7())).await;
        let at = "2026-03-01T12:00:00-03:00";
        let with_status = |stock_status| Weighing {
            stock_status,
            ..posted(at, producer, product)
        };
        let posted_id = c.ticket(with_status("posted")).await;
        let reversing = c.ticket(with_status("reversal_requested")).await;
        let requested = c.ticket(with_status("requested")).await;
        let reverted = c.ticket(with_status("reverted")).await;
        let skipped = c.ticket(with_status("skipped")).await;

        let found = find_service_tickets(
            &pool,
            c.id,
            &[posted_id, reversing, requested, reverted, skipped],
        )
        .await
        .unwrap();
        let movement = |id: Uuid| {
            found
                .iter()
                .find(|ticket| ticket.id == id)
                .unwrap()
                .stock_movement_id
        };

        assert_eq!(movement(posted_id), Some(c.movement(posted_id).await));
        assert_eq!(movement(reversing), Some(c.movement(reversing).await));
        assert_ne!(movement(posted_id), movement(reversing));
        assert_eq!(movement(requested), None);
        assert_eq!(movement(reverted), None);
        assert_eq!(movement(skipped), None);
    }

    #[sqlx::test(migrations = false)]
    async fn returns_every_measured_moisture_value_including_several_and_above_100(pool: PgPool) {
        migrate(&pool).await;
        let c = Company::new(&pool).await;
        let producer = c.producer(Some(Uuid::now_v7()), false).await;
        let product = c.product(Some(Uuid::now_v7())).await;
        let first = c.discount(true).await;
        let second = c.discount(true).await;
        let several = c
            .ticket(Weighing {
                discounts: vec![(first, Some("13.000")), (second, Some("15.500"))],
                ..posted("2026-03-01T12:00:00-03:00", producer, product)
            })
            .await;
        let above = c
            .ticket(Weighing {
                discounts: vec![(first, Some("150.000"))],
                ..posted("2026-03-01T12:00:00-03:00", producer, product)
            })
            .await;
        let none = c
            .ticket(posted("2026-03-01T12:00:00-03:00", producer, product))
            .await;

        let found = find_service_tickets(&pool, c.id, &[several, above, none])
            .await
            .unwrap();
        let values = |id: Uuid| {
            found
                .iter()
                .find(|ticket| ticket.id == id)
                .unwrap()
                .moisture_values
                .clone()
        };

        assert_eq!(values(several), [decimal("13.000"), decimal("15.500")]);
        assert_eq!(values(above), [decimal("150.000")]);
        assert!(values(none).is_empty());
    }

    #[sqlx::test(migrations = false)]
    async fn leaves_owner_and_product_empty_when_own_stock_unlinked_or_missing(pool: PgPool) {
        migrate(&pool).await;
        let c = Company::new(&pool).await;
        let own_stock = c.producer(None, true).await;
        let unlinked_producer = c.producer(None, false).await;
        let unlinked_product = c.product(None).await;
        let product = c.product(Some(Uuid::now_v7())).await;
        let own = c
            .ticket(posted("2026-03-01T12:00:00-03:00", own_stock, product))
            .await;
        let unlinked = c
            .ticket(posted(
                "2026-03-01T12:00:00-03:00",
                unlinked_producer,
                unlinked_product,
            ))
            .await;
        let missing = c
            .ticket(Weighing {
                producer_alias: None,
                product_alias: None,
                stock_status: "skipped",
                third_party: true,
                ..posted("2026-03-01T12:00:00-03:00", own_stock, product)
            })
            .await;

        let found = find_service_tickets(&pool, c.id, &[own, unlinked, missing])
            .await
            .unwrap();

        assert_eq!(found.len(), 3);
        let get = |id: Uuid| found.iter().find(|ticket| ticket.id == id).unwrap();
        assert_eq!(get(own).owner_id, None);
        assert!(get(own).product_id.is_some());
        assert_eq!(
            (get(unlinked).owner_id, get(unlinked).product_id),
            (None, None)
        );
        assert_eq!(
            (get(missing).owner_id, get(missing).product_id),
            (None, None)
        );
        assert!(get(missing).third_party);
        assert_eq!(get(missing).stock_status, "skipped");
    }

    #[sqlx::test(migrations = false)]
    async fn finds_no_ticket_of_another_company_removed_or_nonexistent(pool: PgPool) {
        migrate(&pool).await;
        let c = Company::new(&pool).await;
        let other = Company::new(&pool).await;
        let producer = c.producer(Some(Uuid::now_v7()), false).await;
        let product = c.product(Some(Uuid::now_v7())).await;
        let other_producer = other.producer(Some(Uuid::now_v7()), false).await;
        let other_product = other.product(Some(Uuid::now_v7())).await;
        let own = c
            .ticket(posted("2026-03-01T12:00:00-03:00", producer, product))
            .await;
        let removed = c
            .ticket(Weighing {
                removed: true,
                ..posted("2026-03-01T12:00:00-03:00", producer, product)
            })
            .await;
        let foreign = other
            .ticket(posted(
                "2026-03-01T12:00:00-03:00",
                other_producer,
                other_product,
            ))
            .await;

        let found = find_service_tickets(&pool, c.id, &[own, removed, foreign, Uuid::now_v7()])
            .await
            .unwrap();

        assert_eq!(
            found.iter().map(|ticket| ticket.id).collect::<Vec<_>>(),
            [own]
        );
    }

    #[sqlx::test(migrations = false)]
    async fn never_reads_another_company_s_aliases_through_a_ticket(pool: PgPool) {
        migrate(&pool).await;
        let c = Company::new(&pool).await;
        let other = Company::new(&pool).await;
        let other_producer = other.producer(Some(Uuid::now_v7()), false).await;
        let other_product = other.product(Some(Uuid::now_v7())).await;
        let other_moisture = other.discount(true).await;
        let id = c
            .ticket(Weighing {
                discounts: vec![(other_moisture, Some("14.000"))],
                ..posted("2026-03-01T12:00:00-03:00", other_producer, other_product)
            })
            .await;

        let found = find_service_tickets(&pool, c.id, &[id]).await.unwrap();

        assert_eq!(found.len(), 1);
        assert_eq!((found[0].owner_id, found[0].product_id), (None, None));
        assert!(found[0].moisture_values.is_empty());
    }

    struct Search<'a> {
        c: Company<'a>,
        partner: Uuid,
        soy: Uuid,
        producer: Uuid,
        product: Uuid,
    }

    impl<'a> Search<'a> {
        async fn new(pool: &'a PgPool) -> Self {
            let c = Company::new(pool).await;
            let (partner, soy) = (Uuid::now_v7(), Uuid::now_v7());
            let producer = c.producer(Some(partner), false).await;
            let product = c.product(Some(soy)).await;
            Self {
                c,
                partner,
                soy,
                producer,
                product,
            }
        }

        fn posted(&self, second: &'static str) -> Weighing {
            posted(second, self.producer, self.product)
        }

        fn search(&self, after: Option<ServiceTicketCursor>, limit: u8) -> ServiceTicketSearch {
            ServiceTicketSearch {
                owner_id: self.partner,
                product_id: self.soy,
                from: "2026-02-01".parse().unwrap(),
                until: "2026-04-30".parse().unwrap(),
                after,
                limit,
            }
        }

        async fn ids(&self, after: Option<ServiceTicketCursor>, limit: u8) -> Vec<Uuid> {
            search_service_tickets(self.c.pool, self.c.id, self.search(after, limit))
                .await
                .unwrap()
                .into_iter()
                .map(|ticket| ticket.id)
                .collect()
        }
    }

    #[sqlx::test(migrations = false)]
    async fn searches_posted_inbound_tickets_of_the_owner_and_product_in_the_brasilia_period_in_order(
        pool: PgPool,
    ) {
        migrate(&pool).await;
        let s = Search::new(&pool).await;
        let last = s.c.ticket(s.posted("2026-04-30T23:59:59-03:00")).await;
        let first = s.c.ticket(s.posted("2026-02-01T00:00:00-03:00")).await;
        let middle = s.c.ticket(s.posted("2026-03-01T12:00:00-03:00")).await;

        assert_eq!(s.ids(None, 200).await, [first, middle, last]);
    }

    #[sqlx::test(migrations = false)]
    async fn search_returns_the_stock_movement_of_each_posted_ticket(pool: PgPool) {
        migrate(&pool).await;
        let s = Search::new(&pool).await;
        let id = s.c.ticket(s.posted("2026-03-01T12:00:00-03:00")).await;

        let found = search_service_tickets(s.c.pool, s.c.id, s.search(None, 200))
            .await
            .unwrap();

        assert_eq!(found.len(), 1);
        assert_eq!(found[0].stock_movement_id, Some(s.c.movement(id).await));
    }

    type Excluded = fn(&Search<'_>, Uuid, Uuid) -> Weighing;

    #[sqlx::test(migrations = false)]
    async fn search_leaves_out_every_ticket_that_cannot_be_suggested(pool: PgPool) {
        migrate(&pool).await;
        let pool = &pool;
        let at = "2026-03-01T12:00:00-03:00";
        let cases: [(&str, Excluded); 11] = [
            ("an outbound ticket", |s, _, _| Weighing {
                direction: "outbound",
                ..s.posted("2026-03-01T12:00:00-03:00")
            }),
            ("a pesagem avulsa", |s, _, _| Weighing {
                third_party: true,
                ..s.posted("2026-03-01T12:00:00-03:00")
            }),
            ("a removed ticket", |s, _, _| Weighing {
                removed: true,
                ..s.posted("2026-03-01T12:00:00-03:00")
            }),
            ("a ticket awaiting the stock", |s, _, _| Weighing {
                stock_status: "requested",
                ..s.posted("2026-03-01T12:00:00-03:00")
            }),
            ("a refused ticket", |s, _, _| Weighing {
                stock_status: "rejected",
                ..s.posted("2026-03-01T12:00:00-03:00")
            }),
            ("a reverted ticket", |s, _, _| Weighing {
                stock_status: "reverted",
                ..s.posted("2026-03-01T12:00:00-03:00")
            }),
            ("another owner", |s, producer, _| Weighing {
                producer_alias: Some(producer),
                ..s.posted("2026-03-01T12:00:00-03:00")
            }),
            ("another product", |s, _, corn| Weighing {
                product_alias: Some(corn),
                ..s.posted("2026-03-01T12:00:00-03:00")
            }),
            ("no producer", |s, _, _| Weighing {
                producer_alias: None,
                ..s.posted("2026-03-01T12:00:00-03:00")
            }),
            ("before the period", |s, _, _| {
                s.posted("2026-01-31T23:59:59-03:00")
            }),
            ("after the period", |s, _, _| {
                s.posted("2026-05-01T00:00:00-03:00")
            }),
        ];

        for (case, weighing) in cases {
            let s = Search::new(pool).await;
            let producer = s.c.producer(Some(Uuid::now_v7()), false).await;
            let corn = s.c.product(Some(Uuid::now_v7())).await;
            s.c.ticket(weighing(&s, producer, corn)).await;

            assert!(s.ids(None, 200).await.is_empty(), "{case}");
        }

        let s = Search::new(pool).await;
        let id = s.c.ticket(s.posted(at)).await;
        let elsewhere = search_service_tickets(pool, Uuid::now_v7(), s.search(None, 200))
            .await
            .unwrap();
        assert!(elsewhere.is_empty());
        assert_eq!(s.ids(None, 200).await, [id]);
    }

    #[sqlx::test(migrations = false)]
    async fn search_pages_by_weighing_time_and_id_after_the_last_row_seen(pool: PgPool) {
        migrate(&pool).await;
        let s = Search::new(&pool).await;
        let at = "2026-03-01T12:00:00-03:00";
        let mut same = [
            s.c.ticket(s.posted(at)).await,
            s.c.ticket(s.posted(at)).await,
            s.c.ticket(s.posted(at)).await,
        ];
        same.sort();
        let [a, b, c] = same;
        let d = s.c.ticket(s.posted("2026-03-02T08:00:00-03:00")).await;
        let cursor = |id| ServiceTicketCursor {
            second_weighing_at: at.parse().unwrap(),
            id,
        };

        assert_eq!(s.ids(None, 2).await, [a, b]);
        assert_eq!(s.ids(Some(cursor(b)), 2).await, [c, d]);
        assert!(
            s.ids(
                Some(ServiceTicketCursor {
                    second_weighing_at: "2026-03-02T08:00:00-03:00".parse().unwrap(),
                    id: d,
                }),
                2
            )
            .await
            .is_empty()
        );
    }

    #[sqlx::test(migrations = false)]
    async fn search_reads_at_least_one_and_at_most_200_tickets(pool: PgPool) {
        migrate(&pool).await;
        let s = Search::new(&pool).await;
        sqlx::query(
            "WITH new AS (
               INSERT INTO weighing.tickets
                 (id, company_id, scale_id, external_id, scale_code, direction, tare_weight_kg,
                  gross_weight_kg, first_weighing_at, second_weighing_at, sent_fingerprint,
                  created_at)
               SELECT gen_random_uuid(), $1, $2, n::text, n::text, 'inbound', 15000, 45000,
                      '2026-03-01T11:00:00-03:00', '2026-03-01T12:00:00-03:00', 'f', now()
               FROM generate_series(1, 201) n
               RETURNING id
             ), producers AS (
               INSERT INTO weighing.ticket_participants (ticket_id, partner_type, alias_id)
               SELECT id, 'producer', $3 FROM new
             ), products AS (
               INSERT INTO weighing.ticket_products (ticket_id, alias_id) SELECT id, $4 FROM new
             )
             INSERT INTO weighing.ticket_stock (ticket_id, stock_status, stock_movement_id)
             SELECT id, 'posted', gen_random_uuid() FROM new",
        )
        .bind(s.c.id)
        .bind(s.c.scale_id)
        .bind(s.producer)
        .bind(s.product)
        .execute(&pool)
        .await
        .unwrap();

        assert_eq!(s.ids(None, 0).await.len(), 1);
        assert_eq!(s.ids(None, 255).await.len(), 200);
    }
    #[sqlx::test(migrations = false)]
    async fn search_ignores_aliases_of_another_company_linked_to_the_same_partner(pool: PgPool) {
        migrate(&pool).await;
        let s = Search::new(&pool).await;
        let other = Company::new(&pool).await;
        let foreign_producer = other.producer(Some(s.partner), false).await;
        let foreign_product = other.product(Some(s.soy)).await;
        s.c.ticket(posted(
            "2026-03-01T12:00:00-03:00",
            foreign_producer,
            foreign_product,
        ))
        .await;
        let mixed =
            s.c.ticket(posted(
                "2026-03-01T13:00:00-03:00",
                foreign_producer,
                s.product,
            ))
            .await;
        let own = s.c.ticket(s.posted("2026-03-01T14:00:00-03:00")).await;

        assert_eq!(s.ids(None, 200).await, [own]);
        assert!(!s.ids(None, 200).await.contains(&mixed));
    }

    #[sqlx::test(migrations = false)]
    async fn search_includes_the_whole_brasilia_day_when_from_equals_until(pool: PgPool) {
        migrate(&pool).await;
        let s = Search::new(&pool).await;
        let start = s.c.ticket(s.posted("2026-03-10T00:00:00-03:00")).await;
        let end = s.c.ticket(s.posted("2026-03-10T23:59:59-03:00")).await;
        s.c.ticket(s.posted("2026-03-09T23:59:59-03:00")).await;
        s.c.ticket(s.posted("2026-03-11T00:00:00-03:00")).await;
        let mut search = s.search(None, 200);
        search.from = "2026-03-10".parse().unwrap();
        search.until = "2026-03-10".parse().unwrap();

        let found = search_service_tickets(s.c.pool, s.c.id, search)
            .await
            .unwrap();

        assert_eq!(
            found.iter().map(|ticket| ticket.id).collect::<Vec<_>>(),
            [start, end]
        );
    }

    #[sqlx::test(migrations = false)]
    async fn search_reads_the_period_in_brasilia_time_not_utc(pool: PgPool) {
        migrate(&pool).await;
        let s = Search::new(&pool).await;
        let late_evening = s.c.ticket(s.posted("2026-03-10T22:30:00-03:00")).await;
        let next_day_utc_only = s.c.ticket(s.posted("2026-03-11T01:30:00-03:00")).await;
        let mut search = s.search(None, 200);
        search.from = "2026-03-10".parse().unwrap();
        search.until = "2026-03-10".parse().unwrap();

        let found = search_service_tickets(s.c.pool, s.c.id, search)
            .await
            .unwrap();

        assert_eq!(
            found.iter().map(|ticket| ticket.id).collect::<Vec<_>>(),
            [late_evening]
        );
        assert_ne!(late_evening, next_day_utc_only);
    }

    #[sqlx::test(migrations = false)]
    async fn search_returns_nothing_when_from_is_after_until(pool: PgPool) {
        migrate(&pool).await;
        let s = Search::new(&pool).await;
        s.c.ticket(s.posted("2026-03-10T12:00:00-03:00")).await;
        let mut search = s.search(None, 200);
        search.from = "2026-03-11".parse().unwrap();
        search.until = "2026-03-10".parse().unwrap();

        let found = search_service_tickets(s.c.pool, s.c.id, search)
            .await
            .unwrap();

        assert!(found.is_empty());
    }

    #[sqlx::test(migrations = false)]
    async fn search_returns_the_summary_with_measured_moisture(pool: PgPool) {
        migrate(&pool).await;
        let s = Search::new(&pool).await;
        let moisture = s.c.discount(true).await;
        let id =
            s.c.ticket(Weighing {
                discounts: vec![(moisture, Some("14.200"))],
                ..s.posted("2026-03-10T12:00:00-03:00")
            })
            .await;

        let found = search_service_tickets(s.c.pool, s.c.id, s.search(None, 10))
            .await
            .unwrap();

        assert_eq!(found.len(), 1);
        assert_eq!(found[0].id, id);
        assert_eq!(found[0].owner_id, Some(s.partner));
        assert_eq!(found[0].product_id, Some(s.soy));
        assert_eq!(found[0].stock_status, "posted");
        assert_eq!(found[0].moisture_values, [decimal("14.200")]);
    }

    #[sqlx::test(migrations = false)]
    async fn find_returns_nothing_for_an_empty_id_list(pool: PgPool) {
        migrate(&pool).await;
        let c = Company::new(&pool).await;

        assert!(
            find_service_tickets(&pool, c.id, &[])
                .await
                .unwrap()
                .is_empty()
        );
    }

    async fn set_scale_code(pool: &PgPool, ticket_id: Uuid, scale_code: &str) {
        sqlx::query("UPDATE weighing.tickets SET scale_code = $2 WHERE id = $1")
            .bind(ticket_id)
            .bind(scale_code)
            .execute(pool)
            .await
            .unwrap();
    }

    #[sqlx::test(migrations = false)]
    async fn producer_tickets_lists_posted_inbound_tickets_of_owner_and_product_newest_first(
        pool: PgPool,
    ) {
        migrate(&pool).await;
        let c = Company::new(&pool).await;
        let (partner, soy) = (Uuid::now_v7(), Uuid::now_v7());
        let producer = c.producer(Some(partner), false).await;
        let product = c.product(Some(soy)).await;
        let old = c
            .ticket(posted("2026-03-01T12:00:00-03:00", producer, product))
            .await;
        let first_tie = c
            .ticket(posted("2026-03-02T12:00:00-03:00", producer, product))
            .await;
        let second_tie = c
            .ticket(posted("2026-03-02T12:00:00-03:00", producer, product))
            .await;

        let found = find_producer_purchase_tickets(&pool, c.id, partner, soy, None, 100)
            .await
            .unwrap();

        assert_eq!(
            found.iter().map(|ticket| ticket.id).collect::<Vec<_>>(),
            [second_tie, first_tie, old]
        );
        assert_eq!(
            found[2],
            PurchaseTicketSummary {
                id: old,
                scale_code: "48213".to_string(),
                direction: "inbound".to_string(),
                third_party: false,
                final_weight_grams: Some(29_399_500),
                owner_id: Some(partner),
                product_id: Some(soy),
                stock_status: "posted".to_string(),
                stock_movement_id: Some(c.movement(old).await),
                removed: false,
                second_weighing_at: "2026-03-01T12:00:00-03:00".parse().unwrap(),
            }
        );
    }

    #[sqlx::test(migrations = false)]
    async fn producer_tickets_leave_out_every_ticket_that_cannot_take_a_purchase(pool: PgPool) {
        migrate(&pool).await;
        let c = Company::new(&pool).await;
        let other = Company::new(&pool).await;
        let (partner, soy) = (Uuid::now_v7(), Uuid::now_v7());
        let producer = c.producer(Some(partner), false).await;
        let product = c.product(Some(soy)).await;
        let other_producer = c.producer(Some(Uuid::now_v7()), false).await;
        let other_product = c.product(Some(Uuid::now_v7())).await;
        let foreign_producer = other.producer(Some(partner), false).await;
        let foreign_product = other.product(Some(soy)).await;
        let at = "2026-03-01T12:00:00-03:00";
        let listed = c.ticket(posted(at, producer, product)).await;
        c.ticket(Weighing {
            direction: "outbound",
            ..posted(at, producer, product)
        })
        .await;
        c.ticket(Weighing {
            third_party: true,
            ..posted(at, producer, product)
        })
        .await;
        c.ticket(Weighing {
            removed: true,
            ..posted(at, producer, product)
        })
        .await;
        for stock_status in ["requested", "reversal_requested", "reverted", "rejected"] {
            c.ticket(Weighing {
                stock_status,
                ..posted(at, producer, product)
            })
            .await;
        }
        c.ticket(posted(at, other_producer, product)).await;
        c.ticket(posted(at, producer, other_product)).await;
        c.ticket(posted(at, foreign_producer, foreign_product))
            .await;
        other
            .ticket(posted(at, foreign_producer, foreign_product))
            .await;

        let found = find_producer_purchase_tickets(&pool, c.id, partner, soy, None, 100)
            .await
            .unwrap();

        assert_eq!(
            found.iter().map(|ticket| ticket.id).collect::<Vec<_>>(),
            [listed]
        );
    }

    #[sqlx::test(migrations = false)]
    async fn producer_tickets_keep_only_scale_codes_starting_with_the_prefix(pool: PgPool) {
        migrate(&pool).await;
        let c = Company::new(&pool).await;
        let (partner, soy) = (Uuid::now_v7(), Uuid::now_v7());
        let producer = c.producer(Some(partner), false).await;
        let product = c.product(Some(soy)).await;
        let at = "2026-03-01T12:00:00-03:00";
        let starts = c.ticket(posted(at, producer, product)).await;
        let contains = c.ticket(posted(at, producer, product)).await;
        let wildcard = c.ticket(posted(at, producer, product)).await;
        set_scale_code(&pool, starts, "4821").await;
        set_scale_code(&pool, contains, "1482").await;
        set_scale_code(&pool, wildcard, "4%_9").await;

        let by_prefix = find_producer_purchase_tickets(&pool, c.id, partner, soy, Some("48"), 100)
            .await
            .unwrap();
        let by_wildcard =
            find_producer_purchase_tickets(&pool, c.id, partner, soy, Some("4%"), 100)
                .await
                .unwrap();

        assert_eq!(
            by_prefix.iter().map(|ticket| ticket.id).collect::<Vec<_>>(),
            [starts]
        );
        assert_eq!(
            by_wildcard
                .iter()
                .map(|ticket| ticket.id)
                .collect::<Vec<_>>(),
            [wildcard]
        );
    }

    #[sqlx::test(migrations = false)]
    async fn producer_tickets_read_at_least_one_and_at_most_100(pool: PgPool) {
        migrate(&pool).await;
        let c = Company::new(&pool).await;
        let (partner, soy) = (Uuid::now_v7(), Uuid::now_v7());
        let producer = c.producer(Some(partner), false).await;
        let product = c.product(Some(soy)).await;
        for _ in 0..101 {
            c.ticket(posted("2026-03-01T12:00:00-03:00", producer, product))
                .await;
        }

        let none_asked = find_producer_purchase_tickets(&pool, c.id, partner, soy, None, 0)
            .await
            .unwrap();
        let too_many = find_producer_purchase_tickets(&pool, c.id, partner, soy, None, 200)
            .await
            .unwrap();

        assert_eq!(none_asked.len(), 1);
        assert_eq!(too_many.len(), 100);
    }

    #[sqlx::test(migrations = false)]
    async fn finds_the_purchase_summary_with_owner_product_weight_and_stock(pool: PgPool) {
        migrate(&pool).await;
        let c = Company::new(&pool).await;
        let (partner, soy) = (Uuid::now_v7(), Uuid::now_v7());
        let producer = c.producer(Some(partner), false).await;
        let product = c.product(Some(soy)).await;
        let id = c
            .ticket(posted("2026-03-01T12:00:00-03:00", producer, product))
            .await;

        let found = find_purchase_tickets(&pool, c.id, &[id]).await.unwrap();

        assert_eq!(
            found,
            [PurchaseTicketSummary {
                id,
                scale_code: "48213".to_string(),
                direction: "inbound".to_string(),
                third_party: false,
                final_weight_grams: Some(29_399_500),
                owner_id: Some(partner),
                product_id: Some(soy),
                stock_status: "posted".to_string(),
                stock_movement_id: Some(c.movement(id).await),
                removed: false,
                second_weighing_at: "2026-03-01T12:00:00-03:00".parse().unwrap(),
            }]
        );
    }

    #[sqlx::test(migrations = false)]
    async fn purchase_find_includes_removed_tickets_marked_removed(pool: PgPool) {
        migrate(&pool).await;
        let c = Company::new(&pool).await;
        let partner = Uuid::now_v7();
        let producer = c.producer(Some(partner), false).await;
        let product = c.product(Some(Uuid::now_v7())).await;
        let removed = c
            .ticket(Weighing {
                removed: true,
                stock_status: "reverted",
                ..posted("2026-03-01T12:00:00-03:00", producer, product)
            })
            .await;

        let found = find_purchase_tickets(&pool, c.id, &[removed])
            .await
            .unwrap();

        assert_eq!(found.len(), 1);
        assert!(found[0].removed);
        assert_eq!(found[0].stock_status, "reverted");
        assert_eq!(found[0].owner_id, Some(partner));
    }

    #[sqlx::test(migrations = false)]
    async fn purchase_find_leaves_out_tickets_of_another_company_and_nonexistent_ids(pool: PgPool) {
        migrate(&pool).await;
        let c = Company::new(&pool).await;
        let other = Company::new(&pool).await;
        let producer = c.producer(Some(Uuid::now_v7()), false).await;
        let product = c.product(Some(Uuid::now_v7())).await;
        let other_producer = other.producer(Some(Uuid::now_v7()), false).await;
        let other_product = other.product(Some(Uuid::now_v7())).await;
        let own = c
            .ticket(posted("2026-03-01T12:00:00-03:00", producer, product))
            .await;
        let foreign = other
            .ticket(posted(
                "2026-03-01T12:00:00-03:00",
                other_producer,
                other_product,
            ))
            .await;
        let foreign_removed = other
            .ticket(Weighing {
                removed: true,
                ..posted("2026-03-01T12:00:00-03:00", other_producer, other_product)
            })
            .await;

        let found = find_purchase_tickets(
            &pool,
            c.id,
            &[own, foreign, foreign_removed, Uuid::now_v7()],
        )
        .await
        .unwrap();

        assert_eq!(
            found.iter().map(|ticket| ticket.id).collect::<Vec<_>>(),
            [own]
        );
    }

    #[sqlx::test(migrations = false)]
    async fn purchase_find_never_reads_another_company_s_aliases_through_a_ticket(pool: PgPool) {
        migrate(&pool).await;
        let c = Company::new(&pool).await;
        let other = Company::new(&pool).await;
        let other_producer = other.producer(Some(Uuid::now_v7()), false).await;
        let other_product = other.product(Some(Uuid::now_v7())).await;
        let id = c
            .ticket(posted(
                "2026-03-01T12:00:00-03:00",
                other_producer,
                other_product,
            ))
            .await;

        let found = find_purchase_tickets(&pool, c.id, &[id]).await.unwrap();

        assert_eq!(found.len(), 1);
        assert_eq!(found[0].owner_id, None);
        assert_eq!(found[0].product_id, None);
    }

    #[sqlx::test(migrations = false)]
    async fn purchase_find_orders_by_weighing_time_then_id(pool: PgPool) {
        migrate(&pool).await;
        let c = Company::new(&pool).await;
        let producer = c.producer(Some(Uuid::now_v7()), false).await;
        let product = c.product(Some(Uuid::now_v7())).await;
        let late = c
            .ticket(posted("2026-03-02T12:00:00-03:00", producer, product))
            .await;
        let first_tie = c
            .ticket(posted("2026-03-01T12:00:00-03:00", producer, product))
            .await;
        let second_tie = c
            .ticket(Weighing {
                removed: true,
                ..posted("2026-03-01T12:00:00-03:00", producer, product)
            })
            .await;

        let found = find_purchase_tickets(&pool, c.id, &[late, second_tie, first_tie])
            .await
            .unwrap();

        assert_eq!(
            found.iter().map(|ticket| ticket.id).collect::<Vec<_>>(),
            [first_tie, second_tie, late]
        );
    }

    #[sqlx::test(migrations = false)]
    async fn purchase_find_returns_nothing_for_an_empty_id_list(pool: PgPool) {
        migrate(&pool).await;
        let c = Company::new(&pool).await;

        assert!(
            find_purchase_tickets(&pool, c.id, &[])
                .await
                .unwrap()
                .is_empty()
        );
    }

    #[sqlx::test(migrations = false)]
    async fn purchase_find_keeps_third_party_outbound_tickets_without_links_or_movement(
        pool: PgPool,
    ) {
        migrate(&pool).await;
        let c = Company::new(&pool).await;
        let own_stock = c.producer(None, true).await;
        let product = c.product(None).await;
        let id = c
            .ticket(Weighing {
                direction: "outbound",
                third_party: true,
                stock_status: "awaiting_links",
                ..posted("2026-03-01T12:00:00-03:00", own_stock, product)
            })
            .await;

        let found = find_purchase_tickets(&pool, c.id, &[id]).await.unwrap();

        assert_eq!(found.len(), 1);
        assert_eq!(found[0].direction, "outbound");
        assert!(found[0].third_party);
        assert_eq!(found[0].owner_id, None);
        assert_eq!(found[0].product_id, None);
        assert_eq!(found[0].stock_status, "awaiting_links");
        assert_eq!(found[0].stock_movement_id, None);
        assert!(!found[0].removed);
    }

    #[sqlx::test(migrations = false)]
    async fn purchase_find_keeps_tickets_without_producer_or_product_participant(pool: PgPool) {
        migrate(&pool).await;
        let c = Company::new(&pool).await;
        let id = c
            .ticket(Weighing {
                producer_alias: None,
                product_alias: None,
                stock_status: "skipped",
                ..posted("2026-03-01T12:00:00-03:00", Uuid::nil(), Uuid::nil())
            })
            .await;

        let found = find_purchase_tickets(&pool, c.id, &[id]).await.unwrap();

        assert_eq!(found.len(), 1);
        assert_eq!(found[0].owner_id, None);
        assert_eq!(found[0].product_id, None);
        assert_eq!(found[0].stock_movement_id, None);
    }

    #[sqlx::test(migrations = false)]
    async fn purchase_find_reports_movement_only_while_posted_or_reversal_requested(pool: PgPool) {
        migrate(&pool).await;
        let c = Company::new(&pool).await;
        let producer = c.producer(Some(Uuid::now_v7()), false).await;
        let product = c.product(Some(Uuid::now_v7())).await;
        let mut expected = Vec::new();
        for (status, has_movement) in [
            ("skipped", false),
            ("awaiting_links", false),
            ("requested", false),
            ("posted", true),
            ("rejected", false),
            ("reversal_requested", true),
            ("reverted", false),
        ] {
            let id = c
                .ticket(Weighing {
                    stock_status: status,
                    ..posted("2026-03-01T12:00:00-03:00", producer, product)
                })
                .await;
            expected.push((id, status, has_movement));
        }
        let ids: Vec<Uuid> = expected.iter().map(|(id, _, _)| *id).collect();

        let found = find_purchase_tickets(&pool, c.id, &ids).await.unwrap();

        assert_eq!(found.len(), 7);
        for (id, status, has_movement) in expected {
            let ticket = found.iter().find(|ticket| ticket.id == id).unwrap();
            assert_eq!(ticket.stock_status, status);
            assert_eq!(ticket.stock_movement_id.is_some(), has_movement);
        }
    }

    #[sqlx::test(migrations = false)]
    async fn purchase_find_marks_a_reverted_ticket_that_is_not_removed_as_not_removed(
        pool: PgPool,
    ) {
        migrate(&pool).await;
        let c = Company::new(&pool).await;
        let producer = c.producer(Some(Uuid::now_v7()), false).await;
        let product = c.product(Some(Uuid::now_v7())).await;
        let reverted = c
            .ticket(Weighing {
                stock_status: "reverted",
                ..posted("2026-03-01T12:00:00-03:00", producer, product)
            })
            .await;
        let removed_posted = c
            .ticket(Weighing {
                removed: true,
                ..posted("2026-03-02T12:00:00-03:00", producer, product)
            })
            .await;

        let found = find_purchase_tickets(&pool, c.id, &[reverted, removed_posted])
            .await
            .unwrap();

        assert_eq!(found.len(), 2);
        assert!(!found[0].removed);
        assert_eq!(found[0].stock_status, "reverted");
        assert!(found[1].removed);
        assert_eq!(found[1].stock_status, "posted");
    }

    #[sqlx::test(migrations = false)]
    async fn purchase_find_returns_each_ticket_once_for_duplicate_ids(pool: PgPool) {
        migrate(&pool).await;
        let c = Company::new(&pool).await;
        let producer = c.producer(Some(Uuid::now_v7()), false).await;
        let product = c.product(Some(Uuid::now_v7())).await;
        let id = c
            .ticket(posted("2026-03-01T12:00:00-03:00", producer, product))
            .await;

        let found = find_purchase_tickets(&pool, c.id, &[id, id, id])
            .await
            .unwrap();

        assert_eq!(found.len(), 1);
    }

    #[sqlx::test(migrations = false)]
    async fn purchase_find_handles_a_large_id_list(pool: PgPool) {
        migrate(&pool).await;
        let c = Company::new(&pool).await;
        let producer = c.producer(Some(Uuid::now_v7()), false).await;
        let product = c.product(Some(Uuid::now_v7())).await;
        let id = c
            .ticket(posted("2026-03-01T12:00:00-03:00", producer, product))
            .await;
        let mut ids: Vec<Uuid> = (0..70_000).map(|_| Uuid::now_v7()).collect();
        ids.push(id);

        let found = find_purchase_tickets(&pool, c.id, &ids).await.unwrap();

        assert_eq!(found.len(), 1);
        assert_eq!(found[0].id, id);
    }

    #[sqlx::test(migrations = false)]
    async fn purchase_find_does_not_change_any_row(pool: PgPool) {
        migrate(&pool).await;
        let c = Company::new(&pool).await;
        let producer = c.producer(Some(Uuid::now_v7()), false).await;
        let product = c.product(Some(Uuid::now_v7())).await;
        let id = c
            .ticket(posted("2026-03-01T12:00:00-03:00", producer, product))
            .await;
        let snapshot = "SELECT (SELECT count(*) FROM weighing.tickets)::text
                        || (SELECT count(*) FROM weighing.ticket_stock)::text
                        || (SELECT stock_status FROM weighing.ticket_stock LIMIT 1)";
        let before: String = sqlx::query_scalar(snapshot).fetch_one(&pool).await.unwrap();

        find_purchase_tickets(&pool, c.id, &[id]).await.unwrap();

        let after: String = sqlx::query_scalar(snapshot).fetch_one(&pool).await.unwrap();
        assert_eq!(before, after);
    }

    #[sqlx::test(migrations = false)]
    async fn producer_tickets_never_match_through_another_company_s_aliases(pool: PgPool) {
        migrate(&pool).await;
        let c = Company::new(&pool).await;
        let other = Company::new(&pool).await;
        let (partner, soy) = (Uuid::now_v7(), Uuid::now_v7());
        let foreign_producer = other.producer(Some(partner), false).await;
        let foreign_product = other.product(Some(soy)).await;
        c.ticket(posted(
            "2026-03-01T12:00:00-03:00",
            foreign_producer,
            foreign_product,
        ))
        .await;

        let found = find_producer_purchase_tickets(&pool, c.id, partner, soy, None, 100)
            .await
            .unwrap();

        assert!(found.is_empty());
    }

    #[sqlx::test(migrations = false)]
    async fn producer_tickets_leave_out_own_stock_and_unlinked_producers(pool: PgPool) {
        migrate(&pool).await;
        let c = Company::new(&pool).await;
        let (partner, soy) = (Uuid::now_v7(), Uuid::now_v7());
        let own_stock = c.producer(None, true).await;
        let unlinked = c.producer(None, false).await;
        let product = c.product(Some(soy)).await;
        let at = "2026-03-01T12:00:00-03:00";
        c.ticket(posted(at, own_stock, product)).await;
        c.ticket(posted(at, unlinked, product)).await;

        let found = find_producer_purchase_tickets(&pool, c.id, partner, soy, None, 100)
            .await
            .unwrap();

        assert!(found.is_empty());
    }

    #[sqlx::test(migrations = false)]
    async fn producer_tickets_match_backslash_and_case_literally_and_empty_prefix_lists_all(
        pool: PgPool,
    ) {
        migrate(&pool).await;
        let c = Company::new(&pool).await;
        let (partner, soy) = (Uuid::now_v7(), Uuid::now_v7());
        let producer = c.producer(Some(partner), false).await;
        let product = c.product(Some(soy)).await;
        let at = "2026-03-01T12:00:00-03:00";
        let backslash = c.ticket(posted(at, producer, product)).await;
        let upper = c.ticket(posted(at, producer, product)).await;
        set_scale_code(&pool, backslash, "a\\b").await;
        set_scale_code(&pool, upper, "AB1").await;

        let by_backslash =
            find_producer_purchase_tickets(&pool, c.id, partner, soy, Some("a\\"), 100)
                .await
                .unwrap();
        let by_lower = find_producer_purchase_tickets(&pool, c.id, partner, soy, Some("ab"), 100)
            .await
            .unwrap();
        let by_empty = find_producer_purchase_tickets(&pool, c.id, partner, soy, Some(""), 100)
            .await
            .unwrap();

        assert_eq!(
            by_backslash.iter().map(|t| t.id).collect::<Vec<_>>(),
            [backslash]
        );
        assert!(by_lower.is_empty());
        assert_eq!(by_empty.len(), 2);
    }

    #[sqlx::test(migrations = false)]
    async fn producer_tickets_limit_one_returns_the_newest(pool: PgPool) {
        migrate(&pool).await;
        let c = Company::new(&pool).await;
        let (partner, soy) = (Uuid::now_v7(), Uuid::now_v7());
        let producer = c.producer(Some(partner), false).await;
        let product = c.product(Some(soy)).await;
        c.ticket(posted("2026-03-01T12:00:00-03:00", producer, product))
            .await;
        let newest = c
            .ticket(posted("2026-03-05T12:00:00-03:00", producer, product))
            .await;

        let found = find_producer_purchase_tickets(&pool, c.id, partner, soy, None, 1)
            .await
            .unwrap();

        assert_eq!(found.iter().map(|t| t.id).collect::<Vec<_>>(), [newest]);
    }

    #[sqlx::test(migrations = false)]
    async fn producer_tickets_take_a_backslash_and_an_underscore_in_the_prefix_literally(
        pool: PgPool,
    ) {
        migrate(&pool).await;
        let c = Company::new(&pool).await;
        let (partner, soy) = (Uuid::now_v7(), Uuid::now_v7());
        let producer = c.producer(Some(partner), false).await;
        let product = c.product(Some(soy)).await;
        let at = "2026-03-01T12:00:00-03:00";
        let backslash = c.ticket(posted(at, producer, product)).await;
        let plain = c.ticket(posted(at, producer, product)).await;
        let underscore = c.ticket(posted(at, producer, product)).await;
        set_scale_code(&pool, backslash, "A\\B1").await;
        set_scale_code(&pool, plain, "AXB1").await;
        set_scale_code(&pool, underscore, "A_B2").await;

        let by_backslash =
            find_producer_purchase_tickets(&pool, c.id, partner, soy, Some("A\\"), 100)
                .await
                .unwrap();
        let by_underscore =
            find_producer_purchase_tickets(&pool, c.id, partner, soy, Some("A_"), 100)
                .await
                .unwrap();
        let lower = find_producer_purchase_tickets(&pool, c.id, partner, soy, Some("a_"), 100)
            .await
            .unwrap();

        assert_eq!(
            by_backslash.iter().map(|t| t.id).collect::<Vec<_>>(),
            [backslash]
        );
        assert_eq!(
            by_underscore.iter().map(|t| t.id).collect::<Vec<_>>(),
            [underscore]
        );
        assert!(lower.is_empty());
    }

    #[sqlx::test(migrations = false)]
    async fn producer_tickets_apply_the_limit_after_the_prefix_keeping_the_newest(pool: PgPool) {
        migrate(&pool).await;
        let c = Company::new(&pool).await;
        let (partner, soy) = (Uuid::now_v7(), Uuid::now_v7());
        let producer = c.producer(Some(partner), false).await;
        let product = c.product(Some(soy)).await;
        let oldest = c
            .ticket(posted("2026-03-01T12:00:00-03:00", producer, product))
            .await;
        let middle = c
            .ticket(posted("2026-03-02T12:00:00-03:00", producer, product))
            .await;
        let newest_other_code = c
            .ticket(posted("2026-03-03T12:00:00-03:00", producer, product))
            .await;
        set_scale_code(&pool, oldest, "77-1").await;
        set_scale_code(&pool, middle, "77-2").await;
        set_scale_code(&pool, newest_other_code, "99-3").await;

        let found = find_producer_purchase_tickets(&pool, c.id, partner, soy, Some("77"), 1)
            .await
            .unwrap();

        assert_eq!(found.iter().map(|t| t.id).collect::<Vec<_>>(), [middle]);
    }

    #[sqlx::test(migrations = false)]
    async fn producer_tickets_do_not_change_any_row(pool: PgPool) {
        migrate(&pool).await;
        let c = Company::new(&pool).await;
        let (partner, soy) = (Uuid::now_v7(), Uuid::now_v7());
        let producer = c.producer(Some(partner), false).await;
        let product = c.product(Some(soy)).await;
        c.ticket(posted("2026-03-01T12:00:00-03:00", producer, product))
            .await;
        let snapshot = "SELECT (SELECT count(*) FROM weighing.tickets)::text
                        || (SELECT count(*) FROM weighing.ticket_stock)::text
                        || (SELECT stock_status FROM weighing.ticket_stock LIMIT 1)
                        || (SELECT count(*) FROM weighing.product_aliases)::text";
        let before: String = sqlx::query_scalar(snapshot).fetch_one(&pool).await.unwrap();

        let found = find_producer_purchase_tickets(&pool, c.id, partner, soy, None, 100)
            .await
            .unwrap();

        let after: String = sqlx::query_scalar(snapshot).fetch_one(&pool).await.unwrap();
        assert_eq!(found.len(), 1);
        assert_eq!(before, after);
    }
}
