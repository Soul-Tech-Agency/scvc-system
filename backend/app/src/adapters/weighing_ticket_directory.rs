use async_trait::async_trait;
use chrono::NaiveDate;
use shared_kernel::{RepositoryError, UseCaseError};
use sqlx::PgPool;
use uuid::Uuid;

pub struct WeighingTicketDirectory {
    pool: PgPool,
}

impl WeighingTicketDirectory {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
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
    use chrono::{DateTime, Utc};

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
                gross_weight_kg, discount_weight_kg, first_weighing_at, second_weighing_at,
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
