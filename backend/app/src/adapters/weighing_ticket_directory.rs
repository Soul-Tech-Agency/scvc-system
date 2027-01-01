use std::collections::HashMap;

use async_trait::async_trait;
use chrono::{DateTime, NaiveDate, Utc};
use shared_kernel::{RepositoryError, UseCaseError};
use sqlx::PgPool;
use uuid::Uuid;

pub struct WeighingTicketDirectory {
    pool: PgPool,
    lock_pool: PgPool,
}

impl WeighingTicketDirectory {
    pub fn new(pool: PgPool) -> Self {
        Self {
            lock_pool: pool.clone(),
            pool,
        }
    }

    /// What `fiscal` asks while a write holds the ticket's lock goes to `lock_pool`; the other
    /// questions leave its few connections to the writes that wait for them.
    pub fn asking_under_lock_on(self, lock_pool: PgPool) -> Self {
        Self { lock_pool, ..self }
    }
}

fn direction(text: &str) -> Result<finance::TicketDirection, UseCaseError> {
    finance::TicketDirection::from_text(text).ok_or_else(|| {
        UseCaseError::Repository(RepositoryError::Unexpected(
            "weighing answered a ticket direction finance does not know".into(),
        ))
    })
}

#[async_trait]
impl finance::TicketDirectory for WeighingTicketDirectory {
    async fn find(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<Vec<finance::TicketInfo>, UseCaseError> {
        weighing::find_tickets(&self.pool, company_id, ids)
            .await?
            .into_iter()
            .map(|ticket| {
                Ok(finance::TicketInfo {
                    id: ticket.id,
                    direction: direction(&ticket.direction)?,
                    scale_code: ticket.scale_code,
                    net_weight_kg: i64::from(ticket.net_weight_kg),
                    carrier_id: ticket.carrier_id,
                    second_weighing_at: ticket.second_weighing_at,
                })
            })
            .collect()
    }

    async fn refused_own_stock_exits(
        &self,
        company_id: Uuid,
        product_ids: &[Uuid],
        harvest_id: Uuid,
        from: DateTime<Utc>,
        to: DateTime<Utc>,
    ) -> Result<Vec<finance::RefusedExit>, UseCaseError> {
        Ok(weighing::find_refused_own_stock_exits(
            &self.pool,
            company_id,
            product_ids,
            harvest_id,
            from,
            to,
        )
        .await?
        .into_iter()
        .map(|exit| finance::RefusedExit {
            id: exit.id,
            scale_code: exit.scale_code,
            product_id: exit.product_id,
            quantity_grams: exit.quantity_grams,
            customer_id: exit.customer_id,
            second_weighing_at: exit.second_weighing_at,
            old_one_in_review: exit.old_one_in_review,
        })
        .collect())
    }

    async fn manual_tickets_awaiting_approval(
        &self,
        company_id: Uuid,
        product_ids: &[Uuid],
        harvest_id: Uuid,
        from: DateTime<Utc>,
        to: DateTime<Utc>,
    ) -> Result<i64, UseCaseError> {
        Ok(weighing::count_manual_tickets_awaiting_approval(
            &self.pool,
            company_id,
            product_ids,
            harvest_id,
            from,
            to,
        )
        .await?)
    }

    async fn service_tickets(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<Vec<finance::ServiceTicketInfo>, UseCaseError> {
        weighing::find_service_tickets(&self.pool, company_id, ids)
            .await?
            .into_iter()
            .map(service_ticket)
            .collect()
    }

    async fn search_service_tickets(
        &self,
        company_id: Uuid,
        search: finance::ServiceTicketSearch,
    ) -> Result<Vec<finance::ServiceTicketInfo>, UseCaseError> {
        let search = weighing::ServiceTicketSearch {
            owner_id: search.owner_id,
            product_id: search.product_id,
            from: search.from,
            until: search.until,
            after: search.after.map(|cursor| weighing::ServiceTicketCursor {
                second_weighing_at: cursor.second_weighing_at,
                id: cursor.id,
            }),
            limit: search.limit,
        };
        weighing::search_service_tickets(&self.pool, company_id, search)
            .await?
            .into_iter()
            .map(service_ticket)
            .collect()
    }
}

fn stock_status(text: &str) -> finance::TicketStockStatus {
    match text {
        "posted" => finance::TicketStockStatus::Posted,
        _ => finance::TicketStockStatus::Other,
    }
}

fn service_ticket(
    ticket: weighing::ServiceTicketSummary,
) -> Result<finance::ServiceTicketInfo, UseCaseError> {
    Ok(finance::ServiceTicketInfo {
        id: ticket.id,
        direction: direction(&ticket.direction)?,
        stock_status: stock_status(&ticket.stock_status),
        stock_movement_id: ticket.stock_movement_id,
        scale_code: ticket.scale_code,
        third_party: ticket.third_party,
        net_weight_kg: ticket.net_weight_kg,
        final_weight_grams: ticket.final_weight_grams,
        owner_id: ticket.owner_id,
        product_id: ticket.product_id,
        moisture_values: ticket.moisture_values,
        second_weighing_at: ticket.second_weighing_at,
    })
}

#[async_trait]
impl inventory::TicketCodes for WeighingTicketDirectory {
    async fn codes(
        &self,
        company_id: Uuid,
        ticket_ids: &[Uuid],
    ) -> Result<HashMap<Uuid, String>, UseCaseError> {
        Ok(weighing::find_tickets(&self.pool, company_id, ticket_ids)
            .await?
            .into_iter()
            .map(|ticket| (ticket.id, ticket.scale_code))
            .collect())
    }
}

#[async_trait]
impl inventory::ExitTicketDirectory for WeighingTicketDirectory {
    async fn exit_tickets(
        &self,
        company_id: Uuid,
        ticket_ids: &[Uuid],
    ) -> Result<HashMap<Uuid, inventory::ExitTicket>, UseCaseError> {
        Ok(
            weighing::find_exit_tickets(&self.pool, company_id, ticket_ids)
                .await?
                .into_iter()
                .map(|ticket| {
                    (
                        ticket.id,
                        inventory::ExitTicket {
                            code: ticket.scale_code,
                            harvest_chosen: ticket.harvest_chosen,
                            redone_by_scale: ticket.redone_by_scale,
                            stock_working: !ticket.posted,
                        },
                    )
                })
                .collect(),
        )
    }
}

#[async_trait]
impl fiscal::TicketDirectory for WeighingTicketDirectory {
    async fn find(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<Vec<fiscal::TicketInfo>, UseCaseError> {
        Ok(weighing::find_tickets(&self.pool, company_id, ids)
            .await?
            .into_iter()
            .map(|ticket| fiscal::TicketInfo {
                id: ticket.id,
                plates: ticket
                    .tractor_plate
                    .into_iter()
                    .chain(ticket.trailer_plates)
                    .collect(),
            })
            .collect())
    }

    async fn weighed(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<fiscal::WeighedTicket>, UseCaseError> {
        Ok(
            weighing::find_service_tickets(&self.pool, company_id, &[id])
                .await?
                .into_iter()
                .next()
                .map(|ticket| fiscal::WeighedTicket {
                    id: ticket.id,
                    inbound: ticket.direction == "inbound",
                    code: ticket.scale_code,
                    weighed_at: ticket.second_weighing_at,
                    final_weight_grams: ticket.final_weight_grams,
                }),
        )
    }

    async fn puts_in_stock(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<bool>, UseCaseError> {
        let found = weighing::find_service_tickets(&self.lock_pool, company_id, &[id]).await?;
        Ok(found.first().map(|ticket| {
            ticket.direction != "outbound"
                && !matches!(ticket.stock_status.as_str(), "skipped" | "reverted")
        }))
    }
}

#[async_trait]
impl drying::TicketDirectory for WeighingTicketDirectory {
    async fn inbound_totals(
        &self,
        company_id: Uuid,
        from: NaiveDate,
        to: NaiveDate,
    ) -> Result<Vec<drying::InboundTotal>, UseCaseError> {
        Ok(
            weighing::find_inbound_totals(&self.pool, company_id, from, to)
                .await?
                .into_iter()
                .map(|total| drying::InboundTotal {
                    product_id: total.product_id,
                    final_kg: total.final_kg,
                    final_kg_with_moisture: total.final_kg_with_moisture,
                })
                .collect(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Ticket {
        id: Uuid,
        second_weighing_at: DateTime<Utc>,
    }

    async fn ticket(
        pool: &PgPool,
        company_id: Uuid,
        direction: &str,
        tractor_plate: Option<&str>,
        trailer_plates: &[&str],
    ) -> Ticket {
        let scale_id = Uuid::now_v7();
        sqlx::query(
            "INSERT INTO weighing.scales (id, company_id, name, responsible_user_id, created_at)
             VALUES ($1, $2, $3, $4, now())",
        )
        .bind(scale_id)
        .bind(company_id)
        .bind(format!("Balança {scale_id}"))
        .bind(Uuid::now_v7())
        .execute(pool)
        .await
        .unwrap();
        let id = Uuid::now_v7();
        let second_weighing_at: DateTime<Utc> = "2026-10-13T17:55:00Z".parse().unwrap();
        sqlx::query(
            "INSERT INTO weighing.tickets
               (id, company_id, scale_id, external_id, scale_code, direction, tare_weight_kg,
                gross_weight_kg, discount_weight_grams, first_weighing_at, second_weighing_at,
                tractor_plate, trailer_plates, sent_fingerprint, created_at)
             VALUES ($1, $2, $3, '1', 'T-1', $4, 15000, 48000, 0, $5 - interval '35 minutes', $5,
                     $6, $7, 'f', now())",
        )
        .bind(id)
        .bind(company_id)
        .bind(scale_id)
        .bind(direction)
        .bind(second_weighing_at)
        .bind(tractor_plate)
        .bind(trailer_plates)
        .execute(pool)
        .await
        .unwrap();
        Ticket {
            id,
            second_weighing_at,
        }
    }

    #[sqlx::test]
    async fn finance_gets_the_tickets_of_the_company_with_its_own_direction(pool: PgPool) {
        weighing::migrate(&pool).await.unwrap();
        let company_id = Uuid::now_v7();
        let inbound = ticket(&pool, company_id, "inbound", Some("ABC1D23"), &[]).await;
        let other = ticket(&pool, Uuid::now_v7(), "outbound", None, &[]).await;
        let directory = WeighingTicketDirectory::new(pool);

        let tickets =
            finance::TicketDirectory::find(&directory, company_id, &[inbound.id, other.id])
                .await
                .unwrap();

        assert_eq!(
            tickets,
            [finance::TicketInfo {
                id: inbound.id,
                scale_code: "T-1".to_string(),
                direction: finance::TicketDirection::Inbound,
                net_weight_kg: 33000,
                carrier_id: None,
                second_weighing_at: inbound.second_weighing_at,
            }]
        );
    }

    #[sqlx::test]
    async fn inventory_gets_the_code_of_the_company_s_tickets_still_there(pool: PgPool) {
        weighing::migrate(&pool).await.unwrap();
        let company_id = Uuid::now_v7();
        let kept = ticket(&pool, company_id, "outbound", None, &[]).await;
        let removed = ticket(&pool, company_id, "outbound", None, &[]).await;
        let other = ticket(&pool, Uuid::now_v7(), "outbound", None, &[]).await;
        sqlx::query("UPDATE weighing.tickets SET deleted_at = now() WHERE id = $1")
            .bind(removed.id)
            .execute(&pool)
            .await
            .unwrap();
        let directory = WeighingTicketDirectory::new(pool);

        let codes =
            inventory::TicketCodes::codes(&directory, company_id, &[kept.id, removed.id, other.id])
                .await
                .unwrap();

        assert_eq!(codes, HashMap::from([(kept.id, "T-1".to_string())]));
    }

    #[sqlx::test]
    async fn inventory_gets_what_its_list_of_old_exits_needs_of_each_ticket(pool: PgPool) {
        weighing::migrate(&pool).await.unwrap();
        let company_id = Uuid::now_v7();
        let harvest_id = Some(Uuid::now_v7());
        let mut ids = Vec::new();
        for (company, status, harvest_id) in [
            (company_id, "posted", None),
            (company_id, "posted", harvest_id),
            (company_id, "reversal_requested", None),
            (company_id, "posted", harvest_id),
            (company_id, "posted", harvest_id),
            (company_id, "posted", None),
            (Uuid::now_v7(), "posted", None),
        ] {
            let ticket = ticket(&pool, company, "outbound", None, &[]).await;
            sqlx::query(
                "INSERT INTO weighing.ticket_stock
                   (ticket_id, stock_status, stock_movement_id, harvest_id)
                 VALUES ($1, $2, gen_random_uuid(), $3)",
            )
            .bind(ticket.id)
            .bind(status)
            .bind(harvest_id)
            .execute(&pool)
            .await
            .unwrap();
            ids.push(ticket.id);
        }
        for (id, status) in [(ids[3], "applied"), (ids[4], "superseded")] {
            sqlx::query(
                "INSERT INTO weighing.ticket_scale_changes
                   (id, ticket_id, fingerprint, changes, detected_at, status, applied_at, created_at)
                 VALUES (gen_random_uuid(), $1, 'v1:1', '[{}]', now(), $2,
                         CASE WHEN $2 = 'applied' THEN now() END, now())",
            )
            .bind(id)
            .bind(status)
            .execute(&pool)
            .await
            .unwrap();
        }
        sqlx::query("UPDATE weighing.tickets SET deleted_at = now() WHERE id = $1")
            .bind(ids[5])
            .execute(&pool)
            .await
            .unwrap();
        let directory = WeighingTicketDirectory::new(pool);

        let tickets = inventory::ExitTicketDirectory::exit_tickets(&directory, company_id, &ids)
            .await
            .unwrap();

        let ticket = |harvest_chosen, redone_by_scale, stock_working| inventory::ExitTicket {
            code: "T-1".to_string(),
            harvest_chosen,
            redone_by_scale,
            stock_working,
        };
        assert_eq!(
            tickets,
            HashMap::from([
                (ids[0], ticket(false, false, false)),
                (ids[1], ticket(true, false, false)),
                (ids[2], ticket(false, false, true)),
                (ids[3], ticket(true, true, false)),
                (ids[4], ticket(true, false, false)),
            ])
        );
    }

    #[sqlx::test]
    async fn fiscal_gets_the_tractor_plate_then_the_trailer_plates(pool: PgPool) {
        weighing::migrate(&pool).await.unwrap();
        let company_id = Uuid::now_v7();
        let outbound = ticket(
            &pool,
            company_id,
            "outbound",
            Some("ABC1D23"),
            &["XYZ9A87", "QWE4R56"],
        )
        .await;
        let without_plates = ticket(&pool, company_id, "inbound", None, &[]).await;
        let directory = WeighingTicketDirectory::new(pool);

        let mut tickets = fiscal::TicketDirectory::find(
            &directory,
            company_id,
            &[outbound.id, without_plates.id],
        )
        .await
        .unwrap();
        tickets.sort_by_key(|ticket| ticket.id);

        assert_eq!(
            tickets,
            [
                fiscal::TicketInfo {
                    id: outbound.id,
                    plates: vec![
                        "ABC1D23".to_string(),
                        "XYZ9A87".to_string(),
                        "QWE4R56".to_string()
                    ],
                },
                fiscal::TicketInfo {
                    id: without_plates.id,
                    plates: Vec::new(),
                },
            ]
        );
    }

    async fn inbound_soy(pool: &PgPool, company_id: Uuid, product_id: Uuid) {
        let scale_id = Uuid::now_v7();
        sqlx::query(
            "INSERT INTO weighing.scales (id, company_id, name, responsible_user_id, created_at)
             VALUES ($1, $2, $3, $4, now())",
        )
        .bind(scale_id)
        .bind(company_id)
        .bind(format!("Balança {scale_id}"))
        .bind(Uuid::now_v7())
        .execute(pool)
        .await
        .unwrap();
        let alias_id = Uuid::now_v7();
        sqlx::query(
            "INSERT INTO weighing.product_aliases
               (id, company_id, scale_id, external_id, normalized_name, product_id, created_at)
             VALUES ($1, $2, $3, $1::text, '', $4, now())",
        )
        .bind(alias_id)
        .bind(company_id)
        .bind(scale_id)
        .bind(product_id)
        .execute(pool)
        .await
        .unwrap();
        let ticket_id = Uuid::now_v7();
        sqlx::query(
            "INSERT INTO weighing.tickets
               (id, company_id, scale_id, external_id, scale_code, direction, tare_weight_kg,
                gross_weight_kg, discount_weight_grams, first_weighing_at, second_weighing_at,
                sent_fingerprint, created_at)
             VALUES ($1, $2, $3, $1::text, '1', 'inbound', 1000, 31000, 0,
                     '2026-03-01T11:00:00-03:00', '2026-03-01T12:00:00-03:00', 'f', now())",
        )
        .bind(ticket_id)
        .bind(company_id)
        .bind(scale_id)
        .execute(pool)
        .await
        .unwrap();
        sqlx::query("INSERT INTO weighing.ticket_products (ticket_id, alias_id) VALUES ($1, $2)")
            .bind(ticket_id)
            .bind(alias_id)
            .execute(pool)
            .await
            .unwrap();
    }

    #[sqlx::test]
    async fn drying_gets_the_inbound_totals_of_the_company_only(pool: PgPool) {
        weighing::migrate(&pool).await.unwrap();
        let company_id = Uuid::now_v7();
        let soy = Uuid::now_v7();
        inbound_soy(&pool, company_id, soy).await;
        inbound_soy(&pool, Uuid::now_v7(), Uuid::now_v7()).await;
        let directory = WeighingTicketDirectory::new(pool);
        let march = (
            NaiveDate::from_ymd_opt(2026, 3, 1).unwrap(),
            NaiveDate::from_ymd_opt(2026, 3, 31).unwrap(),
        );

        let totals =
            drying::TicketDirectory::inbound_totals(&directory, company_id, march.0, march.1)
                .await
                .unwrap();

        assert_eq!(
            totals,
            [drying::InboundTotal {
                product_id: soy,
                final_kg: 30000,
                final_kg_with_moisture: 0,
            }]
        );
    }

    async fn refused_own_stock_exit(pool: &PgPool, company_id: Uuid, product_id: Uuid) -> Uuid {
        let scale_id = Uuid::now_v7();
        sqlx::query(
            "INSERT INTO weighing.scales (id, company_id, name, responsible_user_id, created_at)
             VALUES ($1, $2, $3, $4, now())",
        )
        .bind(scale_id)
        .bind(company_id)
        .bind(format!("Balança {scale_id}"))
        .bind(Uuid::now_v7())
        .execute(pool)
        .await
        .unwrap();
        let product_alias = Uuid::now_v7();
        sqlx::query(
            "INSERT INTO weighing.product_aliases
               (id, company_id, scale_id, external_id, normalized_name, product_id, created_at)
             VALUES ($1, $2, $3, $1::text, '', $4, now())",
        )
        .bind(product_alias)
        .bind(company_id)
        .bind(scale_id)
        .bind(product_id)
        .execute(pool)
        .await
        .unwrap();
        let producer_alias = Uuid::now_v7();
        sqlx::query(
            "INSERT INTO weighing.participant_aliases
               (id, company_id, scale_id, partner_type, external_id, normalized_name, own_stock,
                created_at)
             VALUES ($1, $2, $3, 'producer', $1::text, '', true, now())",
        )
        .bind(producer_alias)
        .bind(company_id)
        .bind(scale_id)
        .execute(pool)
        .await
        .unwrap();
        let ticket_id = Uuid::now_v7();
        sqlx::query(
            "INSERT INTO weighing.tickets
               (id, company_id, scale_id, external_id, scale_code, direction, tare_weight_kg,
                gross_weight_kg, first_weighing_at, second_weighing_at, sent_fingerprint,
                created_at)
             VALUES ($1, $2, $3, $1::text, '48213', 'outbound', 15000, 33000,
                     '2026-03-01T11:00:00-03:00', '2026-03-01T12:00:00-03:00', 'f', now())",
        )
        .bind(ticket_id)
        .bind(company_id)
        .bind(scale_id)
        .execute(pool)
        .await
        .unwrap();
        sqlx::query("INSERT INTO weighing.ticket_products (ticket_id, alias_id) VALUES ($1, $2)")
            .bind(ticket_id)
            .bind(product_alias)
            .execute(pool)
            .await
            .unwrap();
        sqlx::query(
            "INSERT INTO weighing.ticket_participants (ticket_id, partner_type, alias_id)
             VALUES ($1, 'producer', $2)",
        )
        .bind(ticket_id)
        .bind(producer_alias)
        .execute(pool)
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO weighing.ticket_stock (ticket_id, stock_status, stock_rejection)
             VALUES ($1, 'rejected', 'insufficient_stock')",
        )
        .bind(ticket_id)
        .execute(pool)
        .await
        .unwrap();
        ticket_id
    }

    #[sqlx::test]
    async fn finance_gets_the_refused_own_stock_exits_of_the_company_only(pool: PgPool) {
        weighing::migrate(&pool).await.unwrap();
        let company_id = Uuid::now_v7();
        let soy = Uuid::now_v7();
        let ours = refused_own_stock_exit(&pool, company_id, soy).await;
        refused_own_stock_exit(&pool, Uuid::now_v7(), soy).await;
        let directory = WeighingTicketDirectory::new(pool);

        let exits = finance::TicketDirectory::refused_own_stock_exits(
            &directory,
            company_id,
            &[soy],
            Uuid::now_v7(),
            "2026-03-01T00:00:00-03:00".parse().unwrap(),
            "2026-03-31T23:59:59-03:00".parse().unwrap(),
        )
        .await
        .unwrap();

        assert_eq!(
            exits,
            [finance::RefusedExit {
                id: ours,
                scale_code: "48213".to_string(),
                product_id: soy,
                quantity_grams: 18_000_000,
                customer_id: None,
                second_weighing_at: "2026-03-01T12:00:00-03:00".parse().unwrap(),
                old_one_in_review: false,
            }]
        );
    }

    #[sqlx::test]
    async fn a_refused_load_deleted_at_the_scale_is_not_offered_to_the_closing(pool: PgPool) {
        weighing::migrate(&pool).await.unwrap();
        let company_id = Uuid::now_v7();
        let soy = Uuid::now_v7();
        let deleted = refused_own_stock_exit(&pool, company_id, soy).await;
        sqlx::query(
            "INSERT INTO weighing.ticket_scale_removals
               (id, ticket_id, status, outcome, detected_at, created_at)
             VALUES ($1, $2, 'in_review', 'pending', now(), now())",
        )
        .bind(Uuid::now_v7())
        .bind(deleted)
        .execute(&pool)
        .await
        .unwrap();
        let directory = WeighingTicketDirectory::new(pool);

        let exits = finance::TicketDirectory::refused_own_stock_exits(
            &directory,
            company_id,
            &[soy],
            Uuid::now_v7(),
            "2026-03-01T00:00:00-03:00".parse().unwrap(),
            "2026-03-31T23:59:59-03:00".parse().unwrap(),
        )
        .await
        .unwrap();

        assert!(exits.is_empty());
    }

    #[sqlx::test]
    async fn finance_counts_the_manual_tickets_awaiting_approval_of_the_company_only(pool: PgPool) {
        weighing::migrate(&pool).await.unwrap();
        let company_id = Uuid::now_v7();
        let another = Uuid::now_v7();
        let soy = Uuid::now_v7();
        refused_own_stock_exit(&pool, company_id, soy).await;
        for company in [company_id, another] {
            let waiting = refused_own_stock_exit(&pool, company, soy).await;
            sqlx::query(
                "WITH manual AS (
                   INSERT INTO weighing.manual_tickets
                     (ticket_id, company_id, number, reason, created_by_user_id, approval_required)
                   VALUES ($1, $2, 1, 'paper_ticket', $3, true))
                 UPDATE weighing.ticket_stock SET stock_rejection = 'awaiting_approval'
                 WHERE ticket_id = $1",
            )
            .bind(waiting)
            .bind(company)
            .bind(Uuid::now_v7())
            .execute(&pool)
            .await
            .unwrap();
        }
        let directory = WeighingTicketDirectory::new(pool);

        for (company, count) in [(company_id, 1), (another, 1), (Uuid::now_v7(), 0)] {
            assert_eq!(
                finance::TicketDirectory::manual_tickets_awaiting_approval(
                    &directory,
                    company,
                    &[soy],
                    Uuid::now_v7(),
                    "2026-03-01T00:00:00-03:00".parse().unwrap(),
                    "2026-03-31T23:59:59-03:00".parse().unwrap(),
                )
                .await
                .unwrap(),
                count
            );
        }
    }

    struct ServiceSeed {
        ticket_id: Uuid,
        partner_id: Uuid,
        product_id: Uuid,
        movement_id: Option<Uuid>,
    }

    async fn posted_service_ticket(
        pool: &PgPool,
        company_id: Uuid,
        stock_status: &str,
    ) -> ServiceSeed {
        let scale_id = Uuid::now_v7();
        sqlx::query(
            "INSERT INTO weighing.scales (id, company_id, name, responsible_user_id, created_at)
             VALUES ($1, $2, $3, $4, now())",
        )
        .bind(scale_id)
        .bind(company_id)
        .bind(format!("Balança {scale_id}"))
        .bind(Uuid::now_v7())
        .execute(pool)
        .await
        .unwrap();
        let product_id = Uuid::now_v7();
        let product_alias = Uuid::now_v7();
        sqlx::query(
            "INSERT INTO weighing.product_aliases
               (id, company_id, scale_id, external_id, normalized_name, product_id, created_at)
             VALUES ($1, $2, $3, $1::text, '', $4, now())",
        )
        .bind(product_alias)
        .bind(company_id)
        .bind(scale_id)
        .bind(product_id)
        .execute(pool)
        .await
        .unwrap();
        let partner_id = Uuid::now_v7();
        let producer_alias = Uuid::now_v7();
        sqlx::query(
            "INSERT INTO weighing.participant_aliases
               (id, company_id, scale_id, partner_type, external_id, normalized_name, partner_id,
                created_at)
             VALUES ($1, $2, $3, 'producer', $1::text, '', $4, now())",
        )
        .bind(producer_alias)
        .bind(company_id)
        .bind(scale_id)
        .bind(partner_id)
        .execute(pool)
        .await
        .unwrap();
        let moisture_alias = Uuid::now_v7();
        sqlx::query(
            "INSERT INTO weighing.discount_aliases
               (id, company_id, scale_id, external_id, normalized_name, moisture, created_at)
             VALUES ($1, $2, $3, $1::text, 'umidade', true, now())",
        )
        .bind(moisture_alias)
        .bind(company_id)
        .bind(scale_id)
        .execute(pool)
        .await
        .unwrap();
        let ticket_id = Uuid::now_v7();
        sqlx::query(
            "INSERT INTO weighing.tickets
               (id, company_id, scale_id, external_id, scale_code, direction, tare_weight_kg,
                gross_weight_kg, discount_weight_grams, first_weighing_at, second_weighing_at,
                sent_fingerprint, created_at)
             VALUES ($1, $2, $3, $1::text, '7001', 'inbound', 15000, 45000, 600000,
                     '2026-03-02T09:00:00-03:00', '2026-03-02T10:00:00-03:00', 'f', now())",
        )
        .bind(ticket_id)
        .bind(company_id)
        .bind(scale_id)
        .execute(pool)
        .await
        .unwrap();
        sqlx::query("INSERT INTO weighing.ticket_products (ticket_id, alias_id) VALUES ($1, $2)")
            .bind(ticket_id)
            .bind(product_alias)
            .execute(pool)
            .await
            .unwrap();
        sqlx::query(
            "INSERT INTO weighing.ticket_participants (ticket_id, partner_type, alias_id)
             VALUES ($1, 'producer', $2)",
        )
        .bind(ticket_id)
        .bind(producer_alias)
        .execute(pool)
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO weighing.ticket_discounts
               (ticket_id, alias_id, position, measured_value, weight_grams)
             VALUES ($1, $2, 0, 14.5, 600000)",
        )
        .bind(ticket_id)
        .bind(moisture_alias)
        .execute(pool)
        .await
        .unwrap();
        let movement_id = (stock_status == "posted").then(Uuid::now_v7);
        sqlx::query(
            "INSERT INTO weighing.ticket_stock (ticket_id, stock_status, stock_movement_id)
             VALUES ($1, $2, $3)",
        )
        .bind(ticket_id)
        .bind(stock_status)
        .bind(movement_id)
        .execute(pool)
        .await
        .unwrap();
        ServiceSeed {
            ticket_id,
            partner_id,
            product_id,
            movement_id,
        }
    }

    #[sqlx::test]
    async fn finance_gets_the_service_tickets_of_the_company_with_its_own_stock_status(
        pool: PgPool,
    ) {
        weighing::migrate(&pool).await.unwrap();
        let company_id = Uuid::now_v7();
        let posted = posted_service_ticket(&pool, company_id, "posted").await;
        let skipped = posted_service_ticket(&pool, company_id, "skipped").await;
        let other = posted_service_ticket(&pool, Uuid::now_v7(), "posted").await;
        let directory = WeighingTicketDirectory::new(pool);

        let mut tickets = finance::TicketDirectory::service_tickets(
            &directory,
            company_id,
            &[posted.ticket_id, skipped.ticket_id, other.ticket_id],
        )
        .await
        .unwrap();
        tickets.sort_by_key(|ticket| ticket.id);

        assert_eq!(tickets.len(), 2);
        let first = &tickets[0];
        assert_eq!(first.id, posted.ticket_id);
        assert_eq!(first.scale_code, "7001");
        assert_eq!(first.direction, finance::TicketDirection::Inbound);
        assert!(!first.third_party);
        assert_eq!(first.net_weight_kg, 30000);
        assert_eq!(first.final_weight_grams, Some(29_400_000));
        assert_eq!(first.owner_id, Some(posted.partner_id));
        assert_eq!(first.product_id, Some(posted.product_id));
        assert_eq!(first.stock_status, finance::TicketStockStatus::Posted);
        assert!(posted.movement_id.is_some());
        assert_eq!(first.stock_movement_id, posted.movement_id);
        assert_eq!(
            first
                .moisture_values
                .iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>(),
            ["14.500"]
        );
        assert_eq!(
            first.second_weighing_at,
            "2026-03-02T10:00:00-03:00"
                .parse::<DateTime<Utc>>()
                .unwrap()
        );
        assert_eq!(tickets[1].id, skipped.ticket_id);
        assert_eq!(tickets[1].stock_status, finance::TicketStockStatus::Other);
        assert_eq!(tickets[1].stock_movement_id, None);
    }

    #[sqlx::test]
    async fn fiscal_gets_the_companys_ticket_as_it_is_now_until_it_is_removed(pool: PgPool) {
        weighing::migrate(&pool).await.unwrap();
        let company_id = Uuid::now_v7();
        let id = posted_service_ticket(&pool, company_id, "posted")
            .await
            .ticket_id;
        let directory = WeighingTicketDirectory::new(pool.clone());
        let weighed = |company_id| fiscal::TicketDirectory::weighed(&directory, company_id, id);

        let ours = weighed(company_id).await.unwrap();
        let theirs = weighed(Uuid::now_v7()).await.unwrap();
        sqlx::query("UPDATE weighing.tickets SET deleted_at = now() WHERE id = $1")
            .bind(id)
            .execute(&pool)
            .await
            .unwrap();
        let removed = weighed(company_id).await.unwrap();

        assert_eq!(
            ours,
            Some(fiscal::WeighedTicket {
                id,
                code: "7001".to_string(),
                inbound: true,
                weighed_at: "2026-03-02T10:00:00-03:00".parse().unwrap(),
                final_weight_grams: Some(29_400_000),
            })
        );
        assert_eq!(theirs, None);
        assert_eq!(removed, None);
    }

    #[sqlx::test]
    async fn only_a_ticket_known_to_stay_out_of_the_stock_puts_nothing_in_it_for_fiscal(
        pool: PgPool,
    ) {
        weighing::migrate(&pool).await.unwrap();
        let company_id = Uuid::now_v7();
        let directory = WeighingTicketDirectory::new(pool.clone());
        let asked =
            |company_id, id| fiscal::TicketDirectory::puts_in_stock(&directory, company_id, id);

        for (status, expected) in [
            ("posted", true),
            ("requested", true),
            ("awaiting_links", true),
            ("skipped", false),
            ("reverted", false),
        ] {
            let id = posted_service_ticket(&pool, company_id, status)
                .await
                .ticket_id;
            let answer = asked(company_id, id).await.unwrap();
            assert_eq!(answer, Some(expected), "{status}");
            assert_eq!(asked(Uuid::now_v7(), id).await.unwrap(), None, "{status}");

            for (change, expected) in [
                ("direction = 'outbound'", Some(false)),
                ("deleted_at = now()", None),
            ] {
                sqlx::query(sqlx::AssertSqlSafe(format!(
                    "UPDATE weighing.tickets SET {change} WHERE id = $1"
                )))
                .bind(id)
                .execute(&pool)
                .await
                .unwrap();
                assert_eq!(asked(company_id, id).await.unwrap(), expected, "{change}");
            }
        }

        assert_eq!(asked(company_id, Uuid::now_v7()).await.unwrap(), None);
        pool.close().await;
        assert!(asked(company_id, Uuid::now_v7()).await.is_err());
    }

    #[sqlx::test]
    async fn finance_searches_the_service_tickets_of_the_company_after_its_cursor(pool: PgPool) {
        weighing::migrate(&pool).await.unwrap();
        let company_id = Uuid::now_v7();
        let ours = posted_service_ticket(&pool, company_id, "posted").await;
        let directory = WeighingTicketDirectory::new(pool);
        let search = |after| finance::ServiceTicketSearch {
            owner_id: ours.partner_id,
            product_id: ours.product_id,
            from: NaiveDate::from_ymd_opt(2026, 3, 1).unwrap(),
            until: NaiveDate::from_ymd_opt(2026, 3, 31).unwrap(),
            after,
            limit: 10,
        };

        let found =
            finance::TicketDirectory::search_service_tickets(&directory, company_id, search(None))
                .await
                .unwrap();
        let of_another_company = finance::TicketDirectory::search_service_tickets(
            &directory,
            Uuid::now_v7(),
            search(None),
        )
        .await
        .unwrap();
        let after_it = finance::TicketDirectory::search_service_tickets(
            &directory,
            company_id,
            search(Some(finance::ServiceTicketCursor {
                second_weighing_at: found[0].second_weighing_at,
                id: found[0].id,
            })),
        )
        .await
        .unwrap();

        assert_eq!(
            found.iter().map(|ticket| ticket.id).collect::<Vec<_>>(),
            [ours.ticket_id]
        );
        assert_eq!(found[0].stock_status, finance::TicketStockStatus::Posted);
        assert!(of_another_company.is_empty());
        assert!(after_it.is_empty());
    }

    #[test]
    fn a_stock_status_other_than_posted_is_other_for_finance() {
        assert_eq!(stock_status("posted"), finance::TicketStockStatus::Posted);
        for text in [
            "skipped",
            "awaiting_links",
            "requested",
            "rejected",
            "reversal_requested",
            "reverted",
        ] {
            assert_eq!(
                stock_status(text),
                finance::TicketStockStatus::Other,
                "{text}"
            );
        }
    }

    #[test]
    fn a_direction_finance_does_not_know_is_an_unexpected_error() {
        assert_eq!(
            direction("outbound").unwrap(),
            finance::TicketDirection::Outbound
        );
        assert!(matches!(
            direction("sideways"),
            Err(UseCaseError::Repository(RepositoryError::Unexpected(_)))
        ));
    }
}
