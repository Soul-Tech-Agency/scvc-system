use std::collections::HashMap;

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Page, PageRequest, RepositoryError, outbox};
use sqlx::PgPool;
use uuid::Uuid;

use super::{corrupt, foreign_key_conflict};
use crate::application::repositories::traits::scale_repository::{
    AutoReversalVolume, ScaleRepository,
};
use crate::enterprise::entities::scale::{Scale, ScaleRecord};

macro_rules! select_scales {
    () => {
        "SELECT id, company_id, name, responsible_user_id, auto_resolve_since,
                auto_resolve_enabled_by_user_id, auto_cap_notified_at,
                presence_first_accepted_at, created_at, deleted_at
         FROM weighing.scales"
    };
}

#[derive(sqlx::FromRow)]
struct ScaleRow {
    id: Uuid,
    company_id: Uuid,
    name: String,
    responsible_user_id: Uuid,
    auto_resolve_since: Option<DateTime<Utc>>,
    auto_resolve_enabled_by_user_id: Option<Uuid>,
    auto_cap_notified_at: Option<DateTime<Utc>>,
    presence_first_accepted_at: Option<DateTime<Utc>>,
    created_at: DateTime<Utc>,
    deleted_at: Option<DateTime<Utc>>,
}

impl ScaleRow {
    fn into_scale(self) -> Result<Scale, RepositoryError> {
        Scale::restore(ScaleRecord {
            id: self.id,
            company_id: self.company_id,
            name: self.name,
            responsible_user_id: self.responsible_user_id,
            auto_resolve_since: self.auto_resolve_since,
            auto_resolve_enabled_by_user_id: self.auto_resolve_enabled_by_user_id,
            auto_cap_notified_at: self.auto_cap_notified_at,
            presence_first_accepted_at: self.presence_first_accepted_at,
            created_at: self.created_at,
            deleted_at: self.deleted_at,
        })
        .map_err(corrupt)
    }
}

fn conflict() -> RepositoryError {
    RepositoryError::Conflict("weighing.scales".to_string())
}

pub struct PgScaleRepository {
    pool: PgPool,
}

impl PgScaleRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    async fn fetch(
        &self,
        query: &'static str,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<Scale>, RepositoryError> {
        sqlx::query_as::<_, ScaleRow>(query)
            .bind(company_id)
            .bind(id)
            .fetch_optional(&self.pool)
            .await?
            .map(ScaleRow::into_scale)
            .transpose()
    }
}

pub(crate) async fn ensure_manual(
    tx: &mut sqlx::PgConnection,
    company_id: Uuid,
    responsible_user_id: Uuid,
) -> Result<Scale, RepositoryError> {
    let candidate = Scale::new_manual(company_id, responsible_user_id);
    sqlx::query(
        "INSERT INTO weighing.scales (id, company_id, name, responsible_user_id, created_at, kind)
         VALUES ($1, $2, '', $3, $4, 'manual')
         ON CONFLICT DO NOTHING",
    )
    .bind(candidate.id())
    .bind(company_id)
    .bind(responsible_user_id)
    .bind(candidate.created_at())
    .execute(&mut *tx)
    .await?;
    let (id, responsible_user_id, created_at): (Uuid, Uuid, DateTime<Utc>) = sqlx::query_as(
        "SELECT id, responsible_user_id, created_at FROM weighing.scales
         WHERE company_id = $1 AND kind = 'manual'",
    )
    .bind(company_id)
    .fetch_one(&mut *tx)
    .await?;
    Ok(Scale::restore_manual(
        id,
        company_id,
        responsible_user_id,
        created_at,
    ))
}

#[async_trait]
impl ScaleRepository for PgScaleRepository {
    async fn manual(&self, company_id: Uuid) -> Result<Option<Scale>, RepositoryError> {
        let row: Option<(Uuid, Uuid, DateTime<Utc>)> = sqlx::query_as(
            "SELECT id, responsible_user_id, created_at FROM weighing.scales
             WHERE company_id = $1 AND kind = 'manual'",
        )
        .bind(company_id)
        .fetch_optional(&self.pool)
        .await?;
        Ok(row.map(|(id, responsible_user_id, created_at)| {
            Scale::restore_manual(id, company_id, responsible_user_id, created_at)
        }))
    }

    async fn find_by_id(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<Scale>, RepositoryError> {
        self.fetch(
            concat!(
                select_scales!(),
                " WHERE company_id = $1 AND id = $2 AND deleted_at IS NULL AND kind = 'scale'"
            ),
            company_id,
            id,
        )
        .await
    }

    async fn find_any(&self, company_id: Uuid, id: Uuid) -> Result<Option<Scale>, RepositoryError> {
        self.fetch(
            concat!(
                select_scales!(),
                " WHERE company_id = $1 AND id = $2 AND kind = 'scale'"
            ),
            company_id,
            id,
        )
        .await
    }

    async fn find_many(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<Vec<Scale>, RepositoryError> {
        sqlx::query_as::<_, ScaleRow>(concat!(
            select_scales!(),
            " WHERE company_id = $1 AND id = ANY($2) AND kind = 'scale'"
        ))
        .bind(company_id)
        .bind(ids)
        .fetch_all(&self.pool)
        .await?
        .into_iter()
        .map(ScaleRow::into_scale)
        .collect()
    }

    async fn list(
        &self,
        company_id: Uuid,
        page: &PageRequest,
    ) -> Result<Page<Scale>, RepositoryError> {
        let items = sqlx::query_as::<_, ScaleRow>(concat!(
            select_scales!(),
            " WHERE company_id = $1 AND deleted_at IS NULL AND kind = 'scale'
              ORDER BY name, id LIMIT $2 OFFSET $3"
        ))
        .bind(company_id)
        .bind(page.limit())
        .bind(page.offset())
        .fetch_all(&self.pool)
        .await?
        .into_iter()
        .map(ScaleRow::into_scale)
        .collect::<Result<_, _>>()?;
        let total: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM weighing.scales
             WHERE company_id = $1 AND deleted_at IS NULL AND kind = 'scale'",
        )
        .bind(company_id)
        .fetch_one(&self.pool)
        .await?;
        Ok(Page { items, total })
    }

    async fn name_taken(
        &self,
        company_id: Uuid,
        name: &str,
        except: Option<Uuid>,
    ) -> Result<bool, RepositoryError> {
        Ok(sqlx::query_scalar(
            "SELECT EXISTS (
               SELECT 1 FROM weighing.scales
               WHERE company_id = $1 AND name = $2 AND deleted_at IS NULL AND kind = 'scale'
                 AND ($3::uuid IS NULL OR id <> $3))",
        )
        .bind(company_id)
        .bind(name)
        .bind(except)
        .fetch_one(&self.pool)
        .await?)
    }

    async fn last_tickets(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<HashMap<Uuid, DateTime<Utc>>, RepositoryError> {
        let rows: Vec<(Uuid, DateTime<Utc>)> = sqlx::query_as(
            "SELECT t.scale_id, max(t.created_at) FROM weighing.tickets t
             JOIN weighing.scales s ON s.id = t.scale_id AND s.kind = 'scale'
             WHERE t.company_id = $1 AND t.scale_id = ANY($2)
             GROUP BY t.scale_id",
        )
        .bind(company_id)
        .bind(ids)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows.into_iter().collect())
    }

    async fn has_tickets(&self, company_id: Uuid, id: Uuid) -> Result<bool, RepositoryError> {
        Ok(sqlx::query_scalar(
            "SELECT EXISTS (
               SELECT 1 FROM weighing.tickets t
               JOIN weighing.scales s ON s.id = t.scale_id AND s.kind = 'scale'
               WHERE t.company_id = $1 AND t.scale_id = $2)",
        )
        .bind(company_id)
        .bind(id)
        .fetch_one(&self.pool)
        .await?)
    }

    async fn auto_reversal_volumes(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
        now: DateTime<Utc>,
    ) -> Result<HashMap<Uuid, AutoReversalVolume>, RepositoryError> {
        let rows: Vec<(Uuid, i64, i64, i64)> = sqlx::query_as(
            "SELECT s.id,
                    (SELECT count(*) FROM weighing.tickets t
                     WHERE t.company_id = s.company_id AND t.scale_id = s.id
                       AND t.second_weighing_at > $3 - interval '30 days'
                       AND t.second_weighing_at <= $3),
                    (SELECT count(DISTINCT (t.second_weighing_at AT TIME ZONE 'America/Sao_Paulo')::date)
                     FROM weighing.tickets t
                     WHERE t.company_id = s.company_id AND t.scale_id = s.id
                       AND t.second_weighing_at > $3 - interval '30 days'
                       AND t.second_weighing_at <= $3),
                    (SELECT count(*) FROM weighing.ticket_scale_removal_events e
                     JOIN weighing.ticket_scale_removals r ON r.id = e.episode_id
                     JOIN weighing.tickets t ON t.id = r.ticket_id
                     WHERE t.company_id = s.company_id AND t.scale_id = s.id
                       AND e.kind = 'reversal_requested' AND e.actor_kind = 'system'
                       AND e.at > $3 - interval '24 hours')
                    + (SELECT count(*) FROM weighing.ticket_scale_changes g
                       JOIN weighing.tickets t ON t.id = g.ticket_id
                       WHERE t.company_id = s.company_id AND t.scale_id = s.id AND g.automatic
                         AND g.reversal_requested_at > $3 - interval '24 hours')
             FROM weighing.scales s
             WHERE s.company_id = $1 AND s.id = ANY($2) AND s.kind = 'scale'",
        )
        .bind(company_id)
        .bind(ids)
        .bind(now)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .map(|(id, tickets, days_with_tickets, used_last_24h)| {
                (
                    id,
                    AutoReversalVolume {
                        tickets,
                        days_with_tickets,
                        used_last_24h,
                    },
                )
            })
            .collect())
    }

    async fn set_auto_reversal(
        &self,
        scale: &Scale,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        let mut tx = self.pool.begin().await?;
        let updated = sqlx::query(
            "UPDATE weighing.scales
             SET auto_resolve_since = $3, auto_resolve_enabled_by_user_id = $4
             WHERE id = $1 AND company_id = $2 AND deleted_at IS NULL AND kind = 'scale'",
        )
        .bind(scale.id())
        .bind(scale.company_id())
        .bind(scale.auto_resolve_since())
        .bind(scale.auto_resolve_enabled_by_user_id())
        .execute(&mut *tx)
        .await?;
        if updated.rows_affected() != 1 {
            return Err(conflict());
        }
        outbox::enqueue(&mut tx, action, &[]).await?;
        tx.commit().await?;
        Ok(())
    }

    async fn register(
        &self,
        scale: &Scale,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        let mut tx = self.pool.begin().await?;
        sqlx::query(
            "INSERT INTO weighing.scales
               (id, company_id, name, responsible_user_id, created_at, deleted_at)
             VALUES ($1, $2, $3, $4, $5, $6)",
        )
        .bind(scale.id())
        .bind(scale.company_id())
        .bind(scale.name())
        .bind(scale.responsible_user_id())
        .bind(scale.created_at())
        .bind(scale.deleted_at())
        .execute(&mut *tx)
        .await?;
        outbox::enqueue(&mut tx, action, &[]).await?;
        tx.commit().await?;
        Ok(())
    }

    async fn save(&self, scale: &Scale, action: &ActionPerformed) -> Result<(), RepositoryError> {
        let mut tx = self.pool.begin().await?;
        let updated = sqlx::query(
            "UPDATE weighing.scales SET name = $3, responsible_user_id = $4, deleted_at = $5
             WHERE id = $1 AND company_id = $2 AND kind = 'scale'",
        )
        .bind(scale.id())
        .bind(scale.company_id())
        .bind(scale.name())
        .bind(scale.responsible_user_id())
        .bind(scale.deleted_at())
        .execute(&mut *tx)
        .await?;
        if updated.rows_affected() != 1 {
            return Err(conflict());
        }
        if scale.deleted_at().is_some() {
            sqlx::query("DELETE FROM weighing.open_tickets WHERE scale_id = $1")
                .bind(scale.id())
                .execute(&mut *tx)
                .await?;
        }
        outbox::enqueue(&mut tx, action, &[]).await?;
        tx.commit().await?;
        Ok(())
    }

    async fn purge(&self, scale: &Scale, action: &ActionPerformed) -> Result<(), RepositoryError> {
        let mut tx = self.pool.begin().await?;
        let deleted = sqlx::query(
            "DELETE FROM weighing.scales s
             WHERE s.id = $1 AND s.company_id = $2 AND s.kind = 'scale'
               AND NOT EXISTS (SELECT 1 FROM weighing.tickets t WHERE t.scale_id = s.id)",
        )
        .bind(scale.id())
        .bind(scale.company_id())
        .execute(&mut *tx)
        .await
        .map_err(|error| foreign_key_conflict(error.into()))?;
        if deleted.rows_affected() != 1 {
            return Err(conflict());
        }
        outbox::enqueue(&mut tx, action, &[]).await?;
        tx.commit().await?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::fixtures::scale;
    use crate::infra::database::testing::{action, migrate, outbox_types};

    #[sqlx::test(migrations = false)]
    async fn lists_by_name_and_keeps_names_unique_among_scales_not_removed(pool: PgPool) {
        migrate(&pool).await;
        let repository = PgScaleRepository::new(pool.clone());
        let company_id = Uuid::now_v7();
        let matriz = scale(company_id, "Matriz");
        let filial = scale(company_id, "Filial");
        for scale in [&matriz, &filial] {
            repository
                .register(scale, &action(scale.id()))
                .await
                .unwrap();
        }

        let page = repository
            .list(company_id, &PageRequest::new(None, None).unwrap())
            .await
            .unwrap();
        let rival = scale(company_id, "Matriz");

        assert_eq!(
            page.items.iter().map(Scale::name).collect::<Vec<_>>(),
            ["Filial", "Matriz"]
        );
        assert!(matches!(
            repository.register(&rival, &action(rival.id())).await,
            Err(RepositoryError::Conflict(constraint)) if constraint == "scales_company_name_key"
        ));
        let mut removed = matriz.clone();
        removed.remove();
        repository
            .save(&removed, &action(removed.id()))
            .await
            .unwrap();
        repository
            .register(&rival, &action(rival.id()))
            .await
            .unwrap();
        assert!(
            repository
                .find_by_id(company_id, matriz.id())
                .await
                .unwrap()
                .is_none()
        );
        assert!(
            repository
                .find_any(company_id, matriz.id())
                .await
                .unwrap()
                .unwrap()
                .is_removed()
        );
        assert_eq!(outbox_types(&pool).await.len(), 4);
    }

    #[sqlx::test(migrations = false)]
    async fn another_company_never_sees_the_scale(pool: PgPool) {
        migrate(&pool).await;
        let repository = PgScaleRepository::new(pool.clone());
        let matriz = scale(Uuid::now_v7(), "Matriz");
        repository
            .register(&matriz, &action(matriz.id()))
            .await
            .unwrap();
        let other = Uuid::now_v7();

        assert!(
            repository
                .find_any(other, matriz.id())
                .await
                .unwrap()
                .is_none()
        );
        assert!(
            repository
                .find_many(other, &[matriz.id()])
                .await
                .unwrap()
                .is_empty()
        );
        assert!(
            repository
                .save(
                    &Scale::restore(ScaleRecord {
                        id: matriz.id(),
                        company_id: other,
                        name: "Invasora".to_string(),
                        responsible_user_id: Uuid::now_v7(),
                        auto_resolve_since: None,
                        auto_resolve_enabled_by_user_id: None,
                        auto_cap_notified_at: None,
                        presence_first_accepted_at: None,
                        created_at: matriz.created_at(),
                        deleted_at: None,
                    })
                    .unwrap(),
                    &action(matriz.id())
                )
                .await
                .is_err()
        );
    }
}

#[cfg(test)]
mod purge_tests {
    use super::*;
    use crate::infra::database::testing::{PgWorld, action};

    #[sqlx::test(migrations = false)]
    async fn a_scale_purged_while_a_ticket_arrives_is_a_conflict(pool: PgPool) {
        let pg = PgWorld::new(pool.clone()).await;
        let mut arriving = pool.begin().await.unwrap();
        sqlx::query(
            "INSERT INTO weighing.tickets
               (id, company_id, scale_id, external_id, scale_code, direction, tare_weight_kg,
                gross_weight_kg, first_weighing_at, second_weighing_at, sent_fingerprint,
                created_at)
             VALUES ($1, $2, $3, '9001', '48213', 'inbound', 15000, 33000, now(), now(), 'f',
                     now())",
        )
        .bind(Uuid::now_v7())
        .bind(pg.company_id())
        .bind(pg.world.scale.id())
        .execute(&mut *arriving)
        .await
        .unwrap();
        let purge = tokio::spawn({
            let (pool, scale) = (pool.clone(), pg.world.scale.clone());
            async move {
                PgScaleRepository::new(pool)
                    .purge(&scale, &action(scale.id()))
                    .await
            }
        });
        let mut waiting = 0;
        for _ in 0..500 {
            waiting = sqlx::query_scalar::<_, i64>(
                "SELECT count(*) FROM pg_stat_activity
                 WHERE datname = current_database() AND wait_event_type = 'Lock'
                   AND query LIKE 'DELETE FROM weighing.scales%'",
            )
            .fetch_one(&pool)
            .await
            .unwrap();
            if waiting == 1 {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
        assert_eq!(waiting, 1, "the purge never waited for the arriving ticket");

        arriving.commit().await.unwrap();

        assert!(matches!(
            purge.await.unwrap(),
            Err(RepositoryError::Conflict(constraint)) if constraint == "tickets_scale_id_fkey"
        ));
        assert!(
            PgScaleRepository::new(pool)
                .find_any(pg.company_id(), pg.world.scale.id())
                .await
                .unwrap()
                .is_some()
        );
    }

    #[sqlx::test(migrations = false)]
    async fn purging_a_scale_without_tickets_deletes_its_aliases(pool: PgPool) {
        let pg = PgWorld::new(pool.clone()).await;
        let ticket = pg.import(pg.request()).await;
        let repository = PgScaleRepository::new(pool.clone());

        assert!(matches!(
            repository
                .purge(&pg.world.scale, &action(pg.world.scale.id()))
                .await,
            Err(RepositoryError::Conflict(_))
        ));
        sqlx::query("DELETE FROM weighing.tickets WHERE id = $1")
            .bind(ticket.id())
            .execute(&pool)
            .await
            .unwrap();
        repository
            .purge(&pg.world.scale, &action(pg.world.scale.id()))
            .await
            .unwrap();

        let aliases: i64 = sqlx::query_scalar(
            "SELECT (SELECT count(*) FROM weighing.participant_aliases)
                  + (SELECT count(*) FROM weighing.product_aliases)
                  + (SELECT count(*) FROM weighing.discount_aliases)",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(aliases, 0);
    }
}
