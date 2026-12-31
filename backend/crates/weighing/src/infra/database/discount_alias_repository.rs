use async_trait::async_trait;
use chrono::{DateTime, Utc};
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Page, PageRequest, RepositoryError, outbox};
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use super::corrupt;
use crate::application::repositories::traits::discount_alias_repository::{
    DiscountAliasFilter, DiscountAliasRepository, ReceivedTickets,
};
use crate::enterprise::entities::discount_alias::{DiscountAlias, DiscountAliasRecord};

macro_rules! select_aliases {
    () => {
        "SELECT id, company_id, scale_id, external_id, name, moisture, impurity, created_at
         FROM weighing.discount_aliases"
    };
}

macro_rules! filter_aliases {
    () => {
        concat!(
            " WHERE company_id = $1
            AND scale_id IN (SELECT s.id FROM weighing.scales s
                             WHERE s.company_id = $1 AND s.kind = 'scale')
            AND ($2::uuid IS NULL OR scale_id = $2)
            AND ($4::boolean IS NULL OR moisture = $4)
            AND ($5::boolean IS NULL OR impurity = $5)
            AND ($3::text IS NULL OR normalized_name LIKE '%' || $3 || '%'
                 OR ",
            normalized_code!(),
            " LIKE '%' || $3 || '%')"
        )
    };
}

#[derive(sqlx::FromRow)]
pub(super) struct DiscountAliasRow {
    id: Uuid,
    company_id: Uuid,
    scale_id: Uuid,
    external_id: String,
    name: Option<String>,
    moisture: bool,
    impurity: bool,
    created_at: DateTime<Utc>,
}

impl DiscountAliasRow {
    pub(super) fn into_alias(self) -> Result<DiscountAlias, RepositoryError> {
        DiscountAlias::restore(DiscountAliasRecord {
            id: self.id,
            company_id: self.company_id,
            scale_id: self.scale_id,
            external_id: self.external_id,
            name: self.name,
            moisture: self.moisture,
            impurity: self.impurity,
            created_at: self.created_at,
        })
        .map_err(corrupt)
    }
}

/// A ticket changes when one of the two reads of the mark does: a marked discount above 0 kg
/// (`find_inbound_totals`) or the measured values of the marked ones (`find_service_tickets`).
async fn received_tickets(
    conn: &mut PgConnection,
    company_id: Uuid,
    id: Uuid,
    moisture: bool,
) -> Result<ReceivedTickets, RepositoryError> {
    let (tickets, with_two_moistures): (i64, i64) = sqlx::query_as(concat!(
        "SELECT count(*) FILTER (WHERE dried <> dried_after OR measures <> measures_after),
                count(*) FILTER (WHERE measures < 2 AND measures_after > 1)
         FROM (
           SELECT bool_or(marked AND weight_grams > 0) AS dried,
                  bool_or(marked_after AND weight_grams > 0) AS dried_after,
                  count(measured_value) FILTER (WHERE marked) AS measures,
                  count(measured_value) FILTER (WHERE marked_after) AS measures_after
           FROM (
             SELECT t.id, d.weight_grams, d.measured_value, arrival.marked,
                    CASE WHEN da.id = $2 THEN $3 ELSE arrival.marked END AS marked_after
             FROM weighing.tickets t
             JOIN weighing.ticket_discounts d ON d.ticket_id = t.id
             JOIN weighing.discount_aliases da ON da.id = d.alias_id
             CROSS JOIN LATERAL (SELECT ",
        moisture_on_arrival!(),
        " AS marked) arrival
             WHERE t.company_id = $1 AND t.deleted_at IS NULL AND t.direction = 'inbound'
               AND NOT t.third_party
               AND t.id IN (SELECT c.ticket_id FROM weighing.ticket_discounts c
                            WHERE c.alias_id = $2)
           ) discounts
           GROUP BY id
         ) tickets"
    ))
    .bind(company_id)
    .bind(id)
    .bind(moisture)
    .fetch_one(conn)
    .await?;
    Ok(ReceivedTickets {
        tickets,
        with_two_moistures,
    })
}

pub struct PgDiscountAliasRepository {
    pool: PgPool,
}

impl PgDiscountAliasRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl DiscountAliasRepository for PgDiscountAliasRepository {
    async fn find_scale_alias(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<DiscountAlias>, RepositoryError> {
        sqlx::query_as::<_, DiscountAliasRow>(concat!(
            select_aliases!(),
            " WHERE company_id = $1 AND id = $2
                AND scale_id IN (SELECT s.id FROM weighing.scales s
                                 WHERE s.company_id = $1 AND s.kind = 'scale')"
        ))
        .bind(company_id)
        .bind(id)
        .fetch_optional(&self.pool)
        .await?
        .map(DiscountAliasRow::into_alias)
        .transpose()
    }

    async fn find_many(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<Vec<DiscountAlias>, RepositoryError> {
        sqlx::query_as::<_, DiscountAliasRow>(concat!(
            select_aliases!(),
            " WHERE company_id = $1 AND id = ANY($2)"
        ))
        .bind(company_id)
        .bind(ids)
        .fetch_all(&self.pool)
        .await?
        .into_iter()
        .map(DiscountAliasRow::into_alias)
        .collect()
    }

    async fn list(
        &self,
        company_id: Uuid,
        filter: &DiscountAliasFilter,
        page: &PageRequest,
    ) -> Result<Page<DiscountAlias>, RepositoryError> {
        let search = filter.search.as_ref().map(|search| search.as_str());
        let items = sqlx::query_as::<_, DiscountAliasRow>(concat!(
            select_aliases!(),
            filter_aliases!(),
            " ORDER BY created_at DESC, id DESC LIMIT $6 OFFSET $7"
        ))
        .bind(company_id)
        .bind(filter.scale_id)
        .bind(search)
        .bind(filter.moisture)
        .bind(filter.impurity)
        .bind(page.limit())
        .bind(page.offset())
        .fetch_all(&self.pool)
        .await?
        .into_iter()
        .map(DiscountAliasRow::into_alias)
        .collect::<Result<_, _>>()?;
        let total: i64 = sqlx::query_scalar(concat!(
            "SELECT count(*) FROM weighing.discount_aliases",
            filter_aliases!()
        ))
        .bind(company_id)
        .bind(filter.scale_id)
        .bind(search)
        .bind(filter.moisture)
        .bind(filter.impurity)
        .fetch_one(&self.pool)
        .await?;
        Ok(Page { items, total })
    }

    async fn received_tickets(
        &self,
        company_id: Uuid,
        id: Uuid,
        moisture: bool,
    ) -> Result<ReceivedTickets, RepositoryError> {
        let mut conn = self.pool.acquire().await?;
        received_tickets(&mut conn, company_id, id, moisture).await
    }

    async fn save(
        &self,
        alias: &DiscountAlias,
        action: &ActionPerformed,
        received: Option<ReceivedTickets>,
    ) -> Result<Option<ReceivedTickets>, RepositoryError> {
        let mut tx = self.pool.begin().await?;
        sqlx::query(
            "SELECT pg_advisory_xact_lock(hashtextextended('discount-mark:' || $1::text, 0))",
        )
        .bind(alias.company_id())
        .execute(&mut *tx)
        .await?;
        let before: Option<bool> = sqlx::query_scalar(
            "SELECT moisture FROM weighing.discount_aliases
             WHERE id = $1 AND company_id = $2
             FOR UPDATE",
        )
        .bind(alias.id())
        .bind(alias.company_id())
        .fetch_optional(&mut *tx)
        .await?;
        if let Some(seen) = received {
            let now =
                received_tickets(&mut tx, alias.company_id(), alias.id(), alias.moisture()).await?;
            if now != seen {
                return Ok(Some(now));
            }
            sqlx::query("DELETE FROM weighing.discount_moisture_changes WHERE alias_id = $1")
                .bind(alias.id())
                .execute(&mut *tx)
                .await?;
        } else if before == Some(!alias.moisture()) {
            sqlx::query(
                "INSERT INTO weighing.discount_moisture_changes
                   (alias_id, changed_at, moisture_before)
                 VALUES ($1, $2, $3)",
            )
            .bind(alias.id())
            .bind(Utc::now())
            .bind(!alias.moisture())
            .execute(&mut *tx)
            .await?;
        }
        let updated = sqlx::query(
            "UPDATE weighing.discount_aliases SET moisture = $3, impurity = $4
             WHERE id = $1 AND company_id = $2",
        )
        .bind(alias.id())
        .bind(alias.company_id())
        .bind(alias.moisture())
        .bind(alias.impurity())
        .execute(&mut *tx)
        .await?;
        if updated.rows_affected() != 1 {
            return Err(RepositoryError::Conflict(
                "weighing.discount_aliases".to_string(),
            ));
        }
        outbox::enqueue(&mut tx, action, &[]).await?;
        tx.commit().await?;
        Ok(None)
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::Caller;

    use super::*;
    use crate::application::usecases::fixtures::decimal;
    use crate::application::usecases::ticket::register::ImportedDiscountRequest;
    use crate::infra::database::testing::{PgWorld, action, migrate};

    #[sqlx::test(migrations = false)]
    async fn saves_the_marks_and_filters_by_them(pool: PgPool) {
        migrate(&pool).await;
        let (company_id, scale_id) = (Uuid::now_v7(), Uuid::now_v7());
        sqlx::query(
            "INSERT INTO weighing.scales (id, company_id, name, responsible_user_id, created_at)
             VALUES ($1, $2, 'Balança 1', $3, now())",
        )
        .bind(scale_id)
        .bind(company_id)
        .bind(Uuid::now_v7())
        .execute(&pool)
        .await
        .unwrap();
        let mut ids = Vec::new();
        for (code, name) in [("01", "UMIDADE"), ("02", "IMPUREZA")] {
            let id = Uuid::now_v7();
            sqlx::query(
                "INSERT INTO weighing.discount_aliases
                   (id, company_id, scale_id, external_id, name, normalized_name, created_at)
                 VALUES ($1, $2, $3, $4, $5, '', now())",
            )
            .bind(id)
            .bind(company_id)
            .bind(scale_id)
            .bind(code)
            .bind(name)
            .execute(&pool)
            .await
            .unwrap();
            ids.push(id);
        }
        let repository = PgDiscountAliasRepository::new(pool.clone());
        let mut alias = repository
            .find_scale_alias(company_id, ids[0])
            .await
            .unwrap()
            .unwrap();
        assert!(!alias.moisture() && !alias.impurity());

        alias.mark(true, false).unwrap();
        repository
            .save(
                &alias,
                &ActionPerformed::new(&Caller::system(None), "weighing.test", "test", alias.id()),
                None,
            )
            .await
            .unwrap();

        assert!(
            repository
                .find_scale_alias(company_id, ids[0])
                .await
                .unwrap()
                .unwrap()
                .moisture()
        );
        let marked = repository
            .list(
                company_id,
                &DiscountAliasFilter {
                    moisture: Some(true),
                    ..DiscountAliasFilter::default()
                },
                &PageRequest::new(None, None).unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(marked.total, 1);
        assert_eq!(marked.items[0].external_id(), "01");
        let unmarked = repository
            .list(
                company_id,
                &DiscountAliasFilter {
                    moisture: Some(false),
                    ..DiscountAliasFilter::default()
                },
                &PageRequest::new(None, None).unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(unmarked.items[0].external_id(), "02");

        let mut dirt = unmarked.items[0].clone();
        dirt.mark(false, true).unwrap();
        repository
            .save(
                &dirt,
                &ActionPerformed::new(&Caller::system(None), "weighing.test", "test", dirt.id()),
                None,
            )
            .await
            .unwrap();
        for (impurity, code) in [(true, "02"), (false, "01")] {
            let page = repository
                .list(
                    company_id,
                    &DiscountAliasFilter {
                        impurity: Some(impurity),
                        ..DiscountAliasFilter::default()
                    },
                    &PageRequest::new(None, None).unwrap(),
                )
                .await
                .unwrap();
            assert_eq!(page.total, 1);
            assert_eq!(page.items[0].external_id(), code);
        }
        let changes: Vec<(Uuid, bool)> = sqlx::query_as(
            "SELECT alias_id, moisture_before FROM weighing.discount_moisture_changes",
        )
        .fetch_all(&pool)
        .await
        .unwrap();
        assert_eq!(changes, [(ids[0], false)]);
        assert!(
            sqlx::query("UPDATE weighing.discount_aliases SET moisture = true, impurity = true")
                .execute(&pool)
                .await
                .is_err()
        );
    }

    #[sqlx::test(migrations = false)]
    async fn counts_only_the_received_tickets_whose_moisture_would_change(pool: PgPool) {
        let world = PgWorld::new(pool.clone()).await;
        let company_id = world.company_id();
        let mut tickets = Vec::new();
        for number in 1..=6 {
            let mut request = world.request();
            request.external_id = format!("900{number}");
            request.scale_code = format!("4821{number}");
            if number != 2 {
                request.discounts.push(ImportedDiscountRequest {
                    external_id: "2".to_string(),
                    name: "Umidade extra".to_string(),
                    measured_value: (number != 3).then(|| decimal("14.5")),
                    discount_percentage: None,
                    weight_kg: decimal(if number == 3 { "0" } else { "10" }),
                });
            }
            if number == 4 {
                request.direction = "outbound".to_string();
            }
            request.third_party = number == 5;
            tickets.push(world.import(request).await);
        }
        sqlx::query("UPDATE weighing.tickets SET deleted_at = now() WHERE id = $1")
            .bind(tickets[5].id())
            .execute(&pool)
            .await
            .unwrap();
        let [moisture, extra] = [0, 1].map(|index| tickets[0].discounts()[index].alias_id());
        let repository = PgDiscountAliasRepository::new(pool.clone());

        let first = repository
            .received_tickets(company_id, moisture, true)
            .await
            .unwrap();
        assert_eq!((first.tickets, first.with_two_moistures), (3, 0));
        let mut alias = repository
            .find_scale_alias(company_id, moisture)
            .await
            .unwrap()
            .unwrap();
        alias.mark(true, false).unwrap();
        let fewer = ReceivedTickets {
            tickets: 2,
            ..first
        };
        let refused = repository
            .save(&alias, &action(moisture), Some(fewer))
            .await
            .unwrap();
        assert_eq!(refused, Some(first));
        let saved = repository
            .save(&alias, &action(moisture), Some(first))
            .await
            .unwrap();
        assert_eq!(saved, None);

        let second = repository
            .received_tickets(company_id, extra, true)
            .await
            .unwrap();
        assert_eq!((second.tickets, second.with_two_moistures), (1, 1));
        let mut other = repository
            .find_scale_alias(company_id, extra)
            .await
            .unwrap()
            .unwrap();
        other.mark(true, false).unwrap();
        let all_billed = ReceivedTickets {
            with_two_moistures: 0,
            ..second
        };
        let refused = repository
            .save(&other, &action(extra), Some(all_billed))
            .await
            .unwrap();
        assert_eq!(refused, Some(second));
        let unchanged = repository.find_scale_alias(company_id, extra).await;
        assert!(!unchanged.unwrap().unwrap().moisture());
        let another_company = repository
            .received_tickets(Uuid::now_v7(), extra, true)
            .await
            .unwrap();
        assert_eq!(another_company, ReceivedTickets::default());
    }

    #[sqlx::test(migrations = false)]
    async fn two_people_at_once_never_mark_without_the_ticket_that_is_arriving(pool: PgPool) {
        let world = PgWorld::new(pool.clone()).await;
        let received = world.import(world.request()).await;
        let code = received.discounts()[0].alias_id();
        let repository = PgDiscountAliasRepository::new(pool.clone());
        let mut alias = repository
            .find_scale_alias(world.company_id(), code)
            .await
            .unwrap()
            .unwrap();
        alias.mark(true, false).unwrap();
        let mut arriving = pool.begin().await.unwrap();
        let ticket = Uuid::now_v7();
        sqlx::query(
            "INSERT INTO weighing.tickets
               (id, company_id, scale_id, external_id, scale_code, direction, tare_weight_kg,
                gross_weight_kg, first_weighing_at, second_weighing_at, sent_fingerprint,
                created_at)
             VALUES ($1, $2, $3, '9002', '48214', 'inbound', 15000, 33000, now(), now(), 'f',
                     now())",
        )
        .bind(ticket)
        .bind(world.company_id())
        .bind(world.world.scale.id())
        .execute(&mut *arriving)
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO weighing.ticket_discounts (ticket_id, alias_id, position, weight_grams)
             VALUES ($1, $2, 0, 10000)",
        )
        .bind(ticket)
        .bind(code)
        .execute(&mut *arriving)
        .await
        .unwrap();
        let seen = |tickets| {
            Some(ReceivedTickets {
                tickets,
                with_two_moistures: 0,
            })
        };
        let written = action(code);
        let save = |tickets| repository.save(&alias, &written, seen(tickets));

        let (one, other, ()) = tokio::join!(save(1), save(1), async {
            tokio::time::sleep(std::time::Duration::from_millis(300)).await;
            arriving.commit().await.unwrap();
        });
        assert_eq!([one.unwrap(), other.unwrap()], [seen(2), seen(2)]);

        let (one, other) = tokio::join!(save(2), save(2));
        let answers = [one.unwrap(), other.unwrap()];
        assert!(
            answers.contains(&None) && answers.contains(&seen(0)),
            "{answers:?}"
        );
    }

    #[sqlx::test(migrations = false)]
    async fn two_codes_marked_at_the_same_instant_are_counted_one_after_the_other(pool: PgPool) {
        let world = PgWorld::new(pool.clone()).await;
        let mut request = world.request();
        request.discounts.push(ImportedDiscountRequest {
            external_id: "2".to_string(),
            name: "Umidade extra".to_string(),
            measured_value: Some(decimal("14.5")),
            discount_percentage: None,
            weight_kg: decimal("10"),
        });
        let received = world.import(request).await;
        let repository = PgDiscountAliasRepository::new(pool.clone());
        let one_ticket = |with_two_moistures| {
            Some(ReceivedTickets {
                tickets: 1,
                with_two_moistures,
            })
        };
        let mark = async |index: usize| {
            let code = received.discounts()[index].alias_id();
            let mut alias = repository
                .find_scale_alias(world.company_id(), code)
                .await
                .unwrap()
                .unwrap();
            alias.mark(true, false).unwrap();
            repository
                .save(&alias, &action(code), one_ticket(0))
                .await
                .unwrap()
        };
        let mut holds_the_writes = pool.begin().await.unwrap();
        sqlx::query("LOCK TABLE weighing.discount_moisture_changes IN SHARE MODE")
            .execute(&mut *holds_the_writes)
            .await
            .unwrap();

        let (one, other, ()) = tokio::join!(mark(0), mark(1), async {
            tokio::time::sleep(std::time::Duration::from_millis(300)).await;
            holds_the_writes.commit().await.unwrap();
        });

        let answers = [one, other];
        assert!(
            answers.contains(&None) && answers.contains(&one_ticket(1)),
            "{answers:?}"
        );
    }
}
