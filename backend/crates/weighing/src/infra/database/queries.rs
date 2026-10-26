use chrono::{DateTime, NaiveDate, Utc};
use shared_kernel::RepositoryError;
use sqlx::PgPool;
use uuid::Uuid;

use crate::application::queries::ticket::{InboundTotal, RefusedExitSummary, TicketSummary};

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
