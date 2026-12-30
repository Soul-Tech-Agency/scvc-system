use async_trait::async_trait;
use chrono::{DateTime, Utc};
use shared_kernel::{Page, PageRequest, RepositoryError};
use sqlx::PgPool;
use uuid::Uuid;

use super::corrupt;
use crate::application::repositories::traits::open_ticket_repository::{
    OpenTicketEntry, OpenTicketRepository,
};
use crate::enterprise::value_objects::direction::Direction;
use crate::enterprise::value_objects::open_ticket::{OPEN_TICKET_KEPT_FOR, OpenTicket};

macro_rules! open_tickets {
    () => {
        " FROM weighing.open_tickets o
          JOIN weighing.scales s
            ON s.id = o.scale_id AND s.company_id = o.company_id AND s.deleted_at IS NULL
          WHERE o.company_id = $1 AND ($2::uuid IS NULL OR o.scale_id = $2)
            AND o.reported_at > $3
            AND NOT EXISTS (
              SELECT 1 FROM weighing.tickets t
              WHERE t.scale_id = o.scale_id AND t.external_id = o.external_id)"
    };
}

#[derive(sqlx::FromRow)]
struct OpenTicketRow {
    scale_id: Uuid,
    scale_name: String,
    reported_at: DateTime<Utc>,
    external_id: String,
    situation: String,
    scale_code: Option<String>,
    direction: Option<String>,
    product_name: Option<String>,
    producer_name: Option<String>,
    customer_name: Option<String>,
    tractor_plate: Option<String>,
    gross_weight_kg: Option<i32>,
    tare_weight_kg: Option<i32>,
    first_weighing_at: Option<DateTime<Utc>>,
}

impl OpenTicketRow {
    fn into_entry(self) -> Result<OpenTicketEntry, RepositoryError> {
        Ok(OpenTicketEntry {
            scale_id: self.scale_id,
            scale_name: self.scale_name,
            reported_at: self.reported_at,
            ticket: OpenTicket {
                external_id: self.external_id,
                situation: self.situation.parse().map_err(corrupt)?,
                scale_code: self.scale_code,
                direction: self
                    .direction
                    .as_deref()
                    .map(str::parse::<Direction>)
                    .transpose()
                    .map_err(corrupt)?,
                product_name: self.product_name,
                producer_name: self.producer_name,
                customer_name: self.customer_name,
                tractor_plate: self.tractor_plate,
                gross_weight_kg: self.gross_weight_kg,
                tare_weight_kg: self.tare_weight_kg,
                first_weighing_at: self.first_weighing_at,
            },
        })
    }
}

fn texts<'a>(
    tickets: &'a [OpenTicket],
    text: impl Fn(&'a OpenTicket) -> Option<&'a str>,
) -> Vec<Option<&'a str>> {
    tickets.iter().map(text).collect()
}

/// Erases the lists of every company that their scales stopped reporting.
pub async fn sweep_open_tickets(pool: &PgPool) -> Result<u64, RepositoryError> {
    let swept = sqlx::query("DELETE FROM weighing.open_tickets WHERE reported_at <= $1")
        .bind(Utc::now() - OPEN_TICKET_KEPT_FOR)
        .execute(pool)
        .await?;
    Ok(swept.rows_affected())
}

pub struct PgOpenTicketRepository {
    pool: PgPool,
}

impl PgOpenTicketRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl OpenTicketRepository for PgOpenTicketRepository {
    async fn replace(
        &self,
        company_id: Uuid,
        scale_id: Uuid,
        tickets: &[OpenTicket],
        reported_at: DateTime<Utc>,
    ) -> Result<bool, RepositoryError> {
        let mut tx = self.pool.begin().await?;
        let scale: Option<Uuid> = sqlx::query_scalar(
            "SELECT id FROM weighing.scales
             WHERE id = $1 AND company_id = $2 AND deleted_at IS NULL AND kind = 'scale'
             FOR NO KEY UPDATE",
        )
        .bind(scale_id)
        .bind(company_id)
        .fetch_optional(&mut *tx)
        .await?;
        if scale.is_none() {
            return Ok(false);
        }
        sqlx::query("UPDATE weighing.scales SET open_tickets_reported_at = $2 WHERE id = $1")
            .bind(scale_id)
            .bind(reported_at)
            .execute(&mut *tx)
            .await?;
        sqlx::query("DELETE FROM weighing.open_tickets WHERE scale_id = $1")
            .bind(scale_id)
            .execute(&mut *tx)
            .await?;
        let external_ids: Vec<&str> = tickets
            .iter()
            .map(|ticket| ticket.external_id.as_str())
            .collect();
        let situations: Vec<&str> = tickets
            .iter()
            .map(|ticket| ticket.situation.as_str())
            .collect();
        let gross: Vec<Option<i32>> = tickets.iter().map(|each| each.gross_weight_kg).collect();
        let tare: Vec<Option<i32>> = tickets.iter().map(|each| each.tare_weight_kg).collect();
        let first: Vec<Option<DateTime<Utc>>> =
            tickets.iter().map(|each| each.first_weighing_at).collect();
        sqlx::query(
            "INSERT INTO weighing.open_tickets
               (scale_id, company_id, reported_at, external_id, situation, scale_code, direction,
                product_name, producer_name, customer_name, tractor_plate, gross_weight_kg,
                tare_weight_kg, first_weighing_at)
             SELECT $1, $2, $3, o.*
             FROM unnest($4::text[], $5::text[], $6::text[], $7::text[], $8::text[], $9::text[],
                         $10::text[], $11::text[], $12::int[], $13::int[], $14::timestamptz[]) o",
        )
        .bind(scale_id)
        .bind(company_id)
        .bind(reported_at)
        .bind(&external_ids)
        .bind(&situations)
        .bind(texts(tickets, |each| each.scale_code.as_deref()))
        .bind(texts(tickets, |each| {
            each.direction.map(|direction| direction.as_str())
        }))
        .bind(texts(tickets, |each| each.product_name.as_deref()))
        .bind(texts(tickets, |each| each.producer_name.as_deref()))
        .bind(texts(tickets, |each| each.customer_name.as_deref()))
        .bind(texts(tickets, |each| each.tractor_plate.as_deref()))
        .bind(&gross)
        .bind(&tare)
        .bind(&first)
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(true)
    }

    async fn list(
        &self,
        company_id: Uuid,
        scale_id: Option<Uuid>,
        reported_after: DateTime<Utc>,
        page: &PageRequest,
    ) -> Result<Page<OpenTicketEntry>, RepositoryError> {
        let total: i64 = sqlx::query_scalar(concat!("SELECT count(*)", open_tickets!()))
            .bind(company_id)
            .bind(scale_id)
            .bind(reported_after)
            .fetch_one(&self.pool)
            .await?;
        let rows: Vec<OpenTicketRow> = sqlx::query_as(concat!(
            "SELECT o.scale_id, s.name AS scale_name, o.reported_at, o.external_id, o.situation,
                    o.scale_code, o.direction, o.product_name, o.producer_name, o.customer_name,
                    o.tractor_plate, o.gross_weight_kg, o.tare_weight_kg, o.first_weighing_at",
            open_tickets!(),
            " ORDER BY o.first_weighing_at NULLS LAST, o.scale_id, o.external_id
              LIMIT $4 OFFSET $5"
        ))
        .bind(company_id)
        .bind(scale_id)
        .bind(reported_after)
        .bind(page.limit())
        .bind(page.offset())
        .fetch_all(&self.pool)
        .await?;
        Ok(Page {
            items: rows
                .into_iter()
                .map(OpenTicketRow::into_entry)
                .collect::<Result<_, _>>()?,
            total,
        })
    }

    async fn last_reported_at(
        &self,
        company_id: Uuid,
        scale_id: Option<Uuid>,
    ) -> Result<Option<DateTime<Utc>>, RepositoryError> {
        let last = sqlx::query_scalar(
            "SELECT max(open_tickets_reported_at) FROM weighing.scales
             WHERE company_id = $1 AND deleted_at IS NULL AND ($2::uuid IS NULL OR id = $2)",
        )
        .bind(company_id)
        .bind(scale_id)
        .fetch_one(&self.pool)
        .await?;
        Ok(last)
    }
}

#[cfg(test)]
mod tests {
    use chrono::TimeDelta;
    use shared_kernel::events::ActionPerformed;

    use super::*;
    use crate::application::repositories::traits::scale_repository::ScaleRepository;
    use crate::application::usecases::fixtures::{moment, owner};
    use crate::enterprise::value_objects::open_ticket::OpenTicketDraft;
    use crate::infra::database::scale_repository::PgScaleRepository;
    use crate::infra::database::testing::{PgWorld, outbox_types};

    fn open(external_id: &str, first_weighing_at: Option<&str>) -> OpenTicket {
        OpenTicket::new(OpenTicketDraft {
            external_id: external_id.to_string(),
            situation: "weighing".to_string(),
            first_weighing_at: first_weighing_at.map(moment),
            ..OpenTicketDraft::default()
        })
        .unwrap()
    }

    fn whole() -> OpenTicket {
        OpenTicket::new(OpenTicketDraft {
            external_id: "7".to_string(),
            situation: "awaiting_final_weight".to_string(),
            scale_code: Some("48300".to_string()),
            direction: Some("inbound".to_string()),
            product_name: Some("SOJA".to_string()),
            producer_name: Some("Produtor Um".to_string()),
            customer_name: Some("Cliente Um".to_string()),
            tractor_plate: Some("ABC1D23".to_string()),
            gross_weight_kg: Some(33_000),
            tare_weight_kg: Some(15_000),
            first_weighing_at: Some(moment("2026-10-13T14:20:00-03:00")),
        })
        .unwrap()
    }

    async fn listed(
        repository: &PgOpenTicketRepository,
        company_id: Uuid,
    ) -> Page<OpenTicketEntry> {
        repository
            .list(
                company_id,
                None,
                moment("2026-10-13T14:59:59-03:00"),
                &PageRequest::new(None, None).unwrap(),
            )
            .await
            .unwrap()
    }

    #[sqlx::test(migrations = false)]
    async fn a_report_replaces_the_scales_list_and_touches_no_ticket(pool: PgPool) {
        let pg = PgWorld::new(pool.clone()).await;
        let (company_id, scale_id) = (pg.company_id(), pg.world.scale.id());
        let registered = pg.import(pg.request()).await;
        let sent = outbox_types(&pool).await;
        let repository = PgOpenTicketRepository::new(pool.clone());
        let at = moment("2026-10-13T15:00:00-03:00");

        assert!(
            repository
                .replace(
                    company_id,
                    scale_id,
                    &[open("1", None), open("2", None)],
                    at
                )
                .await
                .unwrap()
        );
        assert!(
            repository
                .replace(
                    company_id,
                    scale_id,
                    &[
                        open("2", None),
                        whole(),
                        open(registered.external_id(), Some("2026-10-13T14:00:00-03:00")),
                    ],
                    at,
                )
                .await
                .unwrap()
        );

        let page = listed(&repository, company_id).await;
        assert_eq!(page.total, 2);
        assert_eq!(page.items[0].ticket, whole());
        assert_eq!(page.items[0].scale_name, pg.world.scale.name());
        assert_eq!(page.items[0].reported_at, at);
        assert_eq!(page.items[1].ticket, open("2", None));
        assert_eq!(outbox_types(&pool).await, sent);
        let tickets: i64 = sqlx::query_scalar("SELECT count(*) FROM weighing.tickets")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(tickets, 1);

        let later = at + TimeDelta::minutes(5);
        assert!(
            repository
                .replace(company_id, scale_id, &[], later)
                .await
                .unwrap()
        );
        assert_eq!(listed(&repository, company_id).await.total, 0);
        assert_eq!(
            repository.last_reported_at(company_id, None).await.unwrap(),
            Some(later)
        );
        assert_eq!(
            repository
                .last_reported_at(company_id, Some(Uuid::now_v7()))
                .await
                .unwrap(),
            None
        );
    }

    #[sqlx::test(migrations = false)]
    async fn another_company_and_a_removed_scale_neither_write_nor_read(pool: PgPool) {
        let pg = PgWorld::new(pool.clone()).await;
        let (company_id, scale_id) = (pg.company_id(), pg.world.scale.id());
        let repository = PgOpenTicketRepository::new(pool.clone());
        let at = moment("2026-10-13T15:00:00-03:00");
        repository
            .replace(company_id, scale_id, &[open("1", None)], at)
            .await
            .unwrap();

        let other = Uuid::now_v7();
        assert!(!repository.replace(other, scale_id, &[], at).await.unwrap());
        assert_eq!(
            repository.last_reported_at(other, None).await.unwrap(),
            None
        );
        assert_eq!(
            repository.last_reported_at(company_id, None).await.unwrap(),
            Some(at)
        );
        assert_eq!(listed(&repository, other).await.total, 0);
        assert_eq!(listed(&repository, company_id).await.total, 1);

        sqlx::query("UPDATE weighing.scales SET deleted_at = now() WHERE id = $1")
            .bind(scale_id)
            .execute(&pool)
            .await
            .unwrap();
        assert_eq!(listed(&repository, company_id).await.total, 0);
        assert_eq!(
            repository.last_reported_at(company_id, None).await.unwrap(),
            None
        );
        assert!(
            !repository
                .replace(company_id, scale_id, &[], at)
                .await
                .unwrap()
        );
    }

    async fn stored(pool: &PgPool) -> Vec<String> {
        sqlx::query_scalar("SELECT external_id FROM weighing.open_tickets ORDER BY external_id")
            .fetch_all(pool)
            .await
            .unwrap()
    }

    #[sqlx::test(migrations = false)]
    async fn removing_a_scale_erases_its_list_and_renaming_it_does_not(pool: PgPool) {
        let pg = PgWorld::new(pool.clone()).await;
        let (company_id, scale_id) = (pg.company_id(), pg.world.scale.id());
        PgOpenTicketRepository::new(pool.clone())
            .replace(company_id, scale_id, &[whole()], Utc::now())
            .await
            .unwrap();
        let scales = PgScaleRepository::new(pool.clone());
        let mut scale = scales
            .find_by_id(company_id, scale_id)
            .await
            .unwrap()
            .unwrap();
        let action = ActionPerformed::new(
            &owner(company_id),
            "weighing.scale.update",
            "scale",
            scale_id,
        );

        scales.save(&scale, &action).await.unwrap();
        assert_eq!(stored(&pool).await, ["7"]);

        scale.remove();
        scales.save(&scale, &action).await.unwrap();
        assert!(stored(&pool).await.is_empty());
    }

    #[sqlx::test(migrations = false)]
    async fn the_sweep_erases_only_a_list_not_reported_for_two_days(pool: PgPool) {
        let pg = PgWorld::new(pool.clone()).await;
        let repository = PgOpenTicketRepository::new(pool.clone());
        for (age, swept) in [(TimeDelta::hours(47), 0), (TimeDelta::hours(49), 1)] {
            repository
                .replace(
                    pg.company_id(),
                    pg.world.scale.id(),
                    &[open("1", None)],
                    Utc::now() - age,
                )
                .await
                .unwrap();

            assert_eq!(sweep_open_tickets(&pool).await.unwrap(), swept);
        }
        assert!(stored(&pool).await.is_empty());
    }

    #[sqlx::test(migrations = false)]
    async fn purging_a_scale_takes_its_open_tickets(pool: PgPool) {
        let pg = PgWorld::new(pool.clone()).await;
        PgOpenTicketRepository::new(pool.clone())
            .replace(
                pg.company_id(),
                pg.world.scale.id(),
                &[whole()],
                moment("2026-10-13T15:00:00-03:00"),
            )
            .await
            .unwrap();

        sqlx::query("DELETE FROM weighing.scales WHERE id = $1")
            .bind(pg.world.scale.id())
            .execute(&pool)
            .await
            .unwrap();

        let left: i64 = sqlx::query_scalar("SELECT count(*) FROM weighing.open_tickets")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(left, 0);
    }
}
