use async_trait::async_trait;
use chrono::{DateTime, Utc};
use shared_kernel::events::ActionPerformed;
use shared_kernel::idempotency::{self, Attempt, Stored};
use shared_kernel::{Page, PageRequest, RepositoryError, outbox};
use sqlx::{PgConnection, PgExecutor, PgPool};
use uuid::Uuid;

use super::write_idempotency::{self, WRITE_IDEMPOTENCY};
use super::{check_closed_months, conflict, corrupt, lock_employee};
use crate::application::repositories::traits::time_punch_repository::{
    OWN_CHANGES_MAX, OwnAdjustment, PUNCHES_CHANGED, PunchFilter, TimePunchRepository, ValidSpan,
};
use crate::enterprise::entities::time_punch::{RoleCheck, RoleChoice, TimePunch, TimePunchRecord};
use crate::enterprise::entities::time_punch_adjustment::{
    TimePunchAdjustment, TimePunchAdjustmentRecord,
};
use crate::enterprise::value_objects::adjustment_kind::AdjustmentKind;
use crate::enterprise::value_objects::month::Month;
use crate::enterprise::value_objects::pairing::PunchRole;
use crate::enterprise::value_objects::punch_origin::PunchOrigin;

macro_rules! punch_columns {
    () => {
        "p.id, p.company_id, p.employee_id, p.punched_at, p.origin, p.disregarded, p.version,
         p.created_at, p.chosen_role, p.role_accepted, p.role_checked_by, p.role_checked_at,
         p.role_reason"
    };
}

macro_rules! list_filter {
    () => {
        " WHERE p.company_id = $1
            AND ($2::uuid IS NULL OR p.employee_id = $2)
            AND ($3::timestamptz IS NULL OR p.punched_at >= $3)
            AND ($4::timestamptz IS NULL OR p.punched_at < $4)
            AND ($5::boolean IS NULL OR EXISTS (
                  SELECT 1 FROM staff.time_punch_adjustments a
                  WHERE a.punch_id = p.id AND a.kind IN ('add', 'change')) = $5)"
    };
}

#[derive(sqlx::FromRow)]
struct PunchRow {
    id: Uuid,
    company_id: Uuid,
    employee_id: Uuid,
    punched_at: DateTime<Utc>,
    origin: String,
    disregarded: bool,
    version: i64,
    created_at: DateTime<Utc>,
    chosen_role: Option<String>,
    role_accepted: Option<bool>,
    role_checked_by: Option<Uuid>,
    role_checked_at: Option<DateTime<Utc>>,
    role_reason: Option<String>,
}

impl PunchRow {
    fn into_punch(self) -> Result<TimePunch, RepositoryError> {
        let check = self
            .role_accepted
            .zip(self.role_checked_by)
            .zip(self.role_checked_at)
            .map(|((accepted, by), at)| RoleCheck {
                accepted,
                by,
                at,
                reason: self.role_reason,
            });
        let choice = self
            .chosen_role
            .as_deref()
            .map(PunchRole::parse)
            .transpose()
            .map_err(corrupt)?
            .map(|role| RoleChoice { role, check });
        TimePunch::restore(TimePunchRecord {
            id: self.id,
            company_id: self.company_id,
            employee_id: self.employee_id,
            punched_at: self.punched_at,
            origin: PunchOrigin::parse(&self.origin).map_err(corrupt)?,
            disregarded: self.disregarded,
            choice,
            version: self.version,
            created_at: self.created_at,
        })
        .map_err(corrupt)
    }
}

#[derive(sqlx::FromRow)]
struct AdjustmentRow {
    id: Uuid,
    company_id: Uuid,
    punch_id: Uuid,
    kind: String,
    before: Option<DateTime<Utc>>,
    after: Option<DateTime<Utc>>,
    reason: String,
    adjusted_by: Uuid,
    created_at: DateTime<Utc>,
}

impl AdjustmentRow {
    fn into_adjustment(self) -> Result<TimePunchAdjustment, RepositoryError> {
        TimePunchAdjustment::restore(TimePunchAdjustmentRecord {
            id: self.id,
            company_id: self.company_id,
            punch_id: self.punch_id,
            kind: AdjustmentKind::parse(&self.kind).map_err(corrupt)?,
            before: self.before,
            after: self.after,
            reason: self.reason,
            adjusted_by: self.adjusted_by,
            created_at: self.created_at,
        })
        .map_err(corrupt)
    }
}

fn punches(rows: Vec<PunchRow>) -> Result<Vec<TimePunch>, RepositoryError> {
    rows.into_iter().map(PunchRow::into_punch).collect()
}

async fn last_valid_punch(
    executor: impl PgExecutor<'_>,
    company_id: Uuid,
    employee_id: Uuid,
) -> Result<Option<Uuid>, RepositoryError> {
    Ok(sqlx::query_scalar(
        "SELECT id FROM staff.time_punches
         WHERE company_id = $1 AND employee_id = $2 AND NOT disregarded
         ORDER BY punched_at DESC, id DESC
         LIMIT 1",
    )
    .bind(company_id)
    .bind(employee_id)
    .fetch_optional(executor)
    .await?)
}

/// The lock of the punch's employee. One that counts after his last day is a conflict: he was
/// dismissed, or moved to another record, since the punch was decided.
async fn lock_employee_of(
    conn: &mut PgConnection,
    punch: &TimePunch,
) -> Result<(), RepositoryError> {
    let (last_day, _) = lock_employee(conn, punch.company_id(), punch.employee_id()).await?;
    if punch.counts_after(last_day) {
        return Err(conflict("staff.employees"));
    }
    Ok(())
}

async fn insert_adjustment(
    conn: &mut PgConnection,
    adjustment: &TimePunchAdjustment,
) -> Result<(), RepositoryError> {
    sqlx::query(
        "INSERT INTO staff.time_punch_adjustments
           (id, company_id, punch_id, kind, before, after, reason, adjusted_by, created_at)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)",
    )
    .bind(adjustment.id())
    .bind(adjustment.company_id())
    .bind(adjustment.punch_id())
    .bind(adjustment.kind().as_str())
    .bind(adjustment.before())
    .bind(adjustment.after())
    .bind(adjustment.reason())
    .bind(adjustment.adjusted_by())
    .bind(adjustment.created_at())
    .execute(&mut *conn)
    .await?;
    Ok(())
}

#[derive(sqlx::FromRow)]
struct OwnAdjustmentRow {
    #[sqlx(flatten)]
    adjustment: AdjustmentRow,
    punched_at: DateTime<Utc>,
}

pub struct PgTimePunchRepository {
    pool: PgPool,
}

impl PgTimePunchRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    async fn insert(
        &self,
        punch: &TimePunch,
        adjustment: Option<&TimePunchAdjustment>,
        closed_months: Option<&[Month]>,
        last_punch: Option<Option<Uuid>>,
        action: &ActionPerformed,
        attempt: Option<&Attempt>,
    ) -> Result<(), RepositoryError> {
        let mut tx = self.pool.begin().await?;
        if let Some(attempt) = attempt {
            idempotency::claim(&mut tx, WRITE_IDEMPOTENCY, attempt, punch.id()).await?;
        }
        lock_employee_of(&mut tx, punch).await?;
        if let Some(months) = closed_months {
            check_closed_months(&mut tx, punch.company_id(), punch.employee_id(), months).await?;
        }
        if let Some(expected) = last_punch
            && last_valid_punch(&mut *tx, punch.company_id(), punch.employee_id()).await?
                != expected
        {
            return Err(conflict(PUNCHES_CHANGED));
        }
        sqlx::query(
            "INSERT INTO staff.time_punches
               (id, company_id, employee_id, punched_at, origin, disregarded, version, created_at,
                chosen_role)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)",
        )
        .bind(punch.id())
        .bind(punch.company_id())
        .bind(punch.employee_id())
        .bind(punch.punched_at())
        .bind(punch.origin().as_str())
        .bind(punch.disregarded())
        .bind(punch.version())
        .bind(punch.created_at())
        .bind(punch.choice().map(|choice| choice.role.as_str()))
        .execute(&mut *tx)
        .await?;
        if let Some(adjustment) = adjustment {
            insert_adjustment(&mut tx, adjustment).await?;
        }
        outbox::enqueue(&mut tx, action, &[]).await?;
        tx.commit().await?;
        Ok(())
    }
}

#[async_trait]
impl TimePunchRepository for PgTimePunchRepository {
    async fn find_by_id(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<TimePunch>, RepositoryError> {
        sqlx::query_as::<_, PunchRow>(concat!(
            "SELECT ",
            punch_columns!(),
            " FROM staff.time_punches p WHERE p.company_id = $1 AND p.id = $2"
        ))
        .bind(company_id)
        .bind(id)
        .fetch_optional(&self.pool)
        .await?
        .map(PunchRow::into_punch)
        .transpose()
    }

    async fn has_punches(
        &self,
        company_id: Uuid,
        employee_id: Uuid,
    ) -> Result<bool, RepositoryError> {
        Ok(sqlx::query_scalar(
            "SELECT EXISTS (
               SELECT 1 FROM staff.time_punches WHERE company_id = $1 AND employee_id = $2)",
        )
        .bind(company_id)
        .bind(employee_id)
        .fetch_one(&self.pool)
        .await?)
    }

    async fn valid_span(
        &self,
        company_id: Uuid,
        employee_id: Uuid,
    ) -> Result<Option<ValidSpan>, RepositoryError> {
        let (first, last): (Option<DateTime<Utc>>, Option<DateTime<Utc>>) = sqlx::query_as(
            "SELECT min(punched_at), max(punched_at) FROM staff.time_punches
             WHERE company_id = $1 AND employee_id = $2 AND NOT disregarded",
        )
        .bind(company_id)
        .bind(employee_id)
        .fetch_one(&self.pool)
        .await?;
        Ok(first
            .zip(last)
            .map(|(first, last)| ValidSpan { first, last }))
    }

    async fn last_valid(
        &self,
        company_id: Uuid,
        employee_id: Uuid,
    ) -> Result<Option<Uuid>, RepositoryError> {
        last_valid_punch(&self.pool, company_id, employee_id).await
    }

    async fn oldest_role_to_check(
        &self,
        company_id: Uuid,
    ) -> Result<Option<DateTime<Utc>>, RepositoryError> {
        Ok(sqlx::query_scalar(
            "SELECT min(p.punched_at)
             FROM staff.time_punches p
             JOIN staff.employees e ON e.id = p.employee_id AND e.company_id = p.company_id
             WHERE p.company_id = $1 AND NOT p.disregarded
               AND p.chosen_role IS NOT NULL AND p.role_accepted IS NULL
               AND e.deleted_at IS NULL",
        )
        .bind(company_id)
        .fetch_one(&self.pool)
        .await?)
    }

    async fn for_pairing(
        &self,
        company_id: Uuid,
        employee_ids: &[Uuid],
        from: DateTime<Utc>,
        to: Option<DateTime<Utc>>,
    ) -> Result<Vec<TimePunch>, RepositoryError> {
        punches(
            sqlx::query_as::<_, PunchRow>(concat!(
                "WITH starts AS (
                   SELECT e.employee_id, chain.start
                   FROM (SELECT DISTINCT unnest($2::uuid[]) AS employee_id) e
                   CROSS JOIN LATERAL (
                     SELECT a.punched_at AS start
                     FROM staff.time_punches a
                     LEFT JOIN LATERAL (
                       SELECT b.punched_at
                       FROM staff.time_punches b
                       WHERE b.company_id = $1 AND b.employee_id = e.employee_id
                         AND NOT b.disregarded AND b.punched_at <= a.punched_at
                         AND (b.punched_at, b.id) < (a.punched_at, a.id)
                       ORDER BY b.punched_at DESC, b.id DESC
                       LIMIT 1
                     ) previous ON true
                     WHERE a.company_id = $1 AND a.employee_id = e.employee_id
                       AND NOT a.disregarded AND a.punched_at < $3
                       AND (previous.punched_at IS NULL
                            OR a.punched_at - previous.punched_at > interval '24 hours')
                     ORDER BY a.punched_at DESC
                     LIMIT 1
                   ) chain
                 )
                 SELECT ",
                punch_columns!(),
                " FROM staff.time_punches p
                  LEFT JOIN starts s ON s.employee_id = p.employee_id
                  WHERE p.company_id = $1 AND p.employee_id = ANY($2)
                    AND p.punched_at >= COALESCE(s.start, $3)
                    AND ($4::timestamptz IS NULL OR p.punched_at < $4)
                  ORDER BY p.employee_id, p.punched_at, p.id"
            ))
            .bind(company_id)
            .bind(employee_ids)
            .bind(from)
            .bind(to)
            .fetch_all(&self.pool)
            .await?,
        )
    }

    async fn list(
        &self,
        company_id: Uuid,
        filter: &PunchFilter,
        page: &PageRequest,
    ) -> Result<Page<TimePunch>, RepositoryError> {
        let rows = sqlx::query_as::<_, PunchRow>(concat!(
            "SELECT ",
            punch_columns!(),
            " FROM staff.time_punches p",
            list_filter!(),
            " ORDER BY p.punched_at, p.id LIMIT $6 OFFSET $7"
        ))
        .bind(company_id)
        .bind(filter.employee_id)
        .bind(filter.from)
        .bind(filter.to)
        .bind(filter.adjusted)
        .bind(page.limit())
        .bind(page.offset())
        .fetch_all(&self.pool)
        .await?;
        let total: i64 = sqlx::query_scalar(concat!(
            "SELECT count(*) FROM staff.time_punches p",
            list_filter!()
        ))
        .bind(company_id)
        .bind(filter.employee_id)
        .bind(filter.from)
        .bind(filter.to)
        .bind(filter.adjusted)
        .fetch_one(&self.pool)
        .await?;
        Ok(Page {
            items: punches(rows)?,
            total,
        })
    }

    async fn adjustments(
        &self,
        company_id: Uuid,
        punch_ids: &[Uuid],
    ) -> Result<Vec<TimePunchAdjustment>, RepositoryError> {
        sqlx::query_as::<_, AdjustmentRow>(
            "SELECT id, company_id, punch_id, kind, before, after, reason, adjusted_by, created_at
             FROM staff.time_punch_adjustments
             WHERE company_id = $1 AND punch_id = ANY($2)
             ORDER BY created_at, id",
        )
        .bind(company_id)
        .bind(punch_ids)
        .fetch_all(&self.pool)
        .await?
        .into_iter()
        .map(AdjustmentRow::into_adjustment)
        .collect()
    }

    async fn own_adjustments(
        &self,
        company_id: Uuid,
        since: DateTime<Utc>,
    ) -> Result<Vec<OwnAdjustment>, RepositoryError> {
        sqlx::query_as::<_, OwnAdjustmentRow>(
            "SELECT a.id, a.company_id, a.punch_id, a.kind, a.before, a.after, a.reason,
                    a.adjusted_by, a.created_at, p.punched_at
             FROM staff.time_punch_adjustments a
             JOIN staff.time_punches p ON p.id = a.punch_id AND p.company_id = a.company_id
             JOIN staff.employees e ON e.id = p.employee_id AND e.company_id = a.company_id
             WHERE a.company_id = $1 AND a.created_at >= $2 AND e.user_id = a.adjusted_by
             ORDER BY a.created_at DESC, a.id DESC
             LIMIT $3",
        )
        .bind(company_id)
        .bind(since)
        .bind(OWN_CHANGES_MAX as i64)
        .fetch_all(&self.pool)
        .await?
        .into_iter()
        .map(|row| {
            Ok(OwnAdjustment {
                adjustment: row.adjustment.into_adjustment()?,
                punched_at: row.punched_at,
            })
        })
        .collect()
    }

    async fn register(
        &self,
        punch: &TimePunch,
        adjustment: Option<&TimePunchAdjustment>,
        closed_months: Option<&[Month]>,
        last_punch: Option<Option<Uuid>>,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        self.insert(punch, adjustment, closed_months, last_punch, action, None)
            .await
    }

    async fn register_attempt(
        &self,
        punch: &TimePunch,
        adjustment: Option<&TimePunchAdjustment>,
        closed_months: Option<&[Month]>,
        last_punch: Option<Option<Uuid>>,
        action: &ActionPerformed,
        attempt: &Attempt,
    ) -> Result<(), RepositoryError> {
        self.insert(
            punch,
            adjustment,
            closed_months,
            last_punch,
            action,
            Some(attempt),
        )
        .await
    }

    async fn find_attempt(&self, attempt: &Attempt) -> Result<Option<Stored>, RepositoryError> {
        write_idempotency::find(&self.pool, attempt).await
    }

    async fn save(
        &self,
        punch: &TimePunch,
        adjustment: Option<&TimePunchAdjustment>,
        closed_months: &[Month],
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        let mut tx = self.pool.begin().await?;
        lock_employee_of(&mut tx, punch).await?;
        check_closed_months(
            &mut tx,
            punch.company_id(),
            punch.employee_id(),
            closed_months,
        )
        .await?;
        let check = punch.choice().and_then(|choice| choice.check.as_ref());
        let updated = sqlx::query(
            "UPDATE staff.time_punches
             SET punched_at = $3, disregarded = $4, version = version + 1, role_accepted = $6,
                 role_checked_by = $7, role_checked_at = $8, role_reason = $9
             WHERE id = $1 AND company_id = $2 AND version = $5",
        )
        .bind(punch.id())
        .bind(punch.company_id())
        .bind(punch.punched_at())
        .bind(punch.disregarded())
        .bind(punch.version())
        .bind(check.map(|check| check.accepted))
        .bind(check.map(|check| check.by))
        .bind(check.map(|check| check.at))
        .bind(check.and_then(|check| check.reason.as_deref()))
        .execute(&mut *tx)
        .await?;
        if updated.rows_affected() != 1 {
            return Err(conflict("staff.time_punches"));
        }
        if let Some(adjustment) = adjustment {
            insert_adjustment(&mut tx, adjustment).await?;
        }
        outbox::enqueue(&mut tx, action, &[]).await?;
        tx.commit().await?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use chrono::Duration;
    use sqlx::PgPool;

    use super::*;
    use crate::application::repositories::traits::employee_repository::EmployeeRepository;
    use std::sync::Arc;

    use crate::application::usecases::fixtures::{World, at, date};
    use crate::application::usecases::time_punch::register_own::{
        RegisterOwnPunchRequest, RegisterOwnPunchUseCase,
    };
    use crate::enterprise::entities::time_punch_adjustment::Adjustment;
    use crate::enterprise::value_objects::pairing::{PunchRole, pairs};
    use crate::infra::database::employee_repository::PgEmployeeRepository;
    use crate::infra::database::testing::{action, migrate};

    struct Pg {
        punches: PgTimePunchRepository,
        world: World,
    }

    async fn stored(pool: &PgPool) -> Pg {
        migrate(pool).await;
        let world = World::new();
        let employees = PgEmployeeRepository::new(pool.clone());
        for employee in [&world.jose, &world.maria, &world.antonio] {
            employees
                .register(employee, &action(employee.id()))
                .await
                .unwrap();
        }
        Pg {
            punches: PgTimePunchRepository::new(pool.clone()),
            world,
        }
    }

    impl Pg {
        async fn punch(&self, moment: DateTime<Utc>) -> TimePunch {
            self.punch_of(self.world.jose.id(), moment).await
        }

        async fn punch_of(&self, employee_id: Uuid, moment: DateTime<Utc>) -> TimePunch {
            let punch = TimePunch::restore(TimePunchRecord {
                id: Uuid::now_v7(),
                company_id: self.world.company_id,
                employee_id,
                punched_at: moment,
                origin: PunchOrigin::Employee,
                disregarded: false,
                choice: None,
                version: 1,
                created_at: moment,
            })
            .unwrap();
            self.punches
                .register(&punch, None, None, None, &action(punch.id()))
                .await
                .unwrap();
            punch
        }
    }

    fn ids(punches: &[TimePunch]) -> Vec<Uuid> {
        punches.iter().map(TimePunch::id).collect()
    }

    #[sqlx::test(migrations = false)]
    async fn pairing_starts_at_the_last_gap_of_more_than_a_day_before_the_window(pool: PgPool) {
        let pg = stored(&pool).await;
        let old = pg.punch(at(date("2026-10-01"), "07:00")).await;
        let chain_start = pg.punch(at(date("2026-10-05"), "07:00")).await;
        let saida = pg.punch(at(date("2026-10-05"), "17:00")).await;
        let night = pg.punch(at(date("2026-10-06"), "07:00")).await;
        let window = pg.punch(at(date("2026-10-07"), "06:00")).await;
        let after = pg.punch(at(date("2026-10-09"), "07:00")).await;

        let loaded = pg
            .punches
            .for_pairing(
                pg.world.company_id,
                &[pg.world.jose.id()],
                at(date("2026-10-07"), "00:00"),
                Some(at(date("2026-10-08"), "00:00")),
            )
            .await
            .unwrap();
        let fresh = pg
            .punches
            .for_pairing(
                pg.world.company_id,
                &[pg.world.maria.id()],
                at(date("2026-10-07"), "00:00"),
                None,
            )
            .await
            .unwrap();

        assert_eq!(
            ids(&loaded),
            [chain_start.id(), saida.id(), night.id(), window.id()]
        );
        assert!(!ids(&loaded).contains(&old.id()));
        assert!(!ids(&loaded).contains(&after.id()));
        assert!(fresh.is_empty());
    }

    #[sqlx::test(migrations = false)]
    async fn a_punch_and_a_dismissal_at_the_same_instant_never_both_stay(pool: PgPool) {
        let pg = stored(&pool).await;
        let employees = PgEmployeeRepository::new(pool.clone());
        let company_id = pg.world.company_id;
        let late = at(date("2026-10-17"), "07:58");
        let ended = |mut employee: crate::enterprise::entities::employee::Employee| {
            employee.terminate(Some(date("2026-10-16")), None).unwrap();
            employee
        };
        let jose = ended(pg.world.jose.clone());
        let maria = ended(pg.world.maria.clone());

        pg.punch_of(maria.id(), late).await;
        let dismissal = employees
            .save(&maria, &action(maria.id()))
            .await
            .unwrap_err();
        employees.save(&jose, &action(jose.id())).await.unwrap();
        let punch = TimePunch::restore(TimePunchRecord {
            id: Uuid::now_v7(),
            company_id,
            employee_id: jose.id(),
            punched_at: late,
            origin: PunchOrigin::Employee,
            disregarded: false,
            choice: None,
            version: 1,
            created_at: late,
        })
        .unwrap();
        let refused = pg
            .punches
            .register(&punch, None, None, None, &action(punch.id()))
            .await;

        assert!(format!("{dismissal:?}").contains("Há marcação de ponto em 17/10/2026"));
        assert!(matches!(refused, Err(RepositoryError::Conflict(_))));
        assert!(!pg.punches.has_punches(company_id, jose.id()).await.unwrap());
        let last_day = at(date("2026-10-16"), "07:58");
        pg.punch_of(jose.id(), last_day).await;
    }

    #[sqlx::test(migrations = false)]
    async fn the_oldest_role_to_check_ignores_a_removed_employee(pool: PgPool) {
        let pg = stored(&pool).await;
        let employees = PgEmployeeRepository::new(pool.clone());
        let company_id = pg.world.company_id;
        let choosing = async |employee_id: Uuid, moment: DateTime<Utc>| {
            let mut punch = TimePunch::restore(TimePunchRecord {
                id: Uuid::now_v7(),
                company_id,
                employee_id,
                punched_at: moment,
                origin: PunchOrigin::Employee,
                disregarded: false,
                choice: None,
                version: 1,
                created_at: moment,
            })
            .unwrap();
            punch.choose_role(PunchRole::Entrada);
            pg.punches
                .register(&punch, None, None, None, &action(punch.id()))
                .await
                .unwrap();
        };
        let (old, recent) = (
            at(date("2026-08-03"), "07:58"),
            at(date("2026-10-16"), "07:58"),
        );
        choosing(pg.world.maria.id(), old).await;
        choosing(pg.world.jose.id(), recent).await;
        let oldest = async || pg.punches.oldest_role_to_check(company_id).await.unwrap();
        assert_eq!(oldest().await, Some(old));

        let mut maria = pg.world.maria.clone();
        maria.remove();
        employees.save(&maria, &action(maria.id())).await.unwrap();

        assert_eq!(oldest().await, Some(recent));
    }

    #[sqlx::test(migrations = false)]
    async fn lists_filters_and_reads_adjustments_back(pool: PgPool) {
        let pg = stored(&pool).await;
        let first = pg.punch(at(date("2026-10-16"), "07:58")).await;
        let mut changed = pg.punch(at(date("2026-10-16"), "11:30")).await;
        let other_day = pg.punch(at(date("2026-10-17"), "07:58")).await;
        let before = changed.punched_at();
        changed
            .change(
                &pg.world.jose,
                Some(at(date("2026-10-16"), "11:35")),
                at(date("2026-10-18"), "00:00"),
            )
            .unwrap();
        let adjustment = TimePunchAdjustment::new(
            &changed,
            Adjustment::Change { before },
            Some("Ajuste"),
            pg.world.manager_user,
        )
        .unwrap();
        pg.punches
            .save(&changed, Some(&adjustment), &[], &action(changed.id()))
            .await
            .unwrap();
        let page = PageRequest::new(None, None).unwrap();

        let day = pg
            .punches
            .list(
                pg.world.company_id,
                &PunchFilter {
                    employee_id: Some(pg.world.jose.id()),
                    from: Some(at(date("2026-10-16"), "00:00")),
                    to: Some(at(date("2026-10-17"), "00:00")),
                    adjusted: None,
                },
                &page,
            )
            .await
            .unwrap();
        let adjusted = pg
            .punches
            .list(
                pg.world.company_id,
                &PunchFilter {
                    adjusted: Some(true),
                    ..PunchFilter::default()
                },
                &page,
            )
            .await
            .unwrap();
        let not_adjusted = pg
            .punches
            .list(
                pg.world.company_id,
                &PunchFilter {
                    adjusted: Some(false),
                    ..PunchFilter::default()
                },
                &page,
            )
            .await
            .unwrap();
        let read_back = pg
            .punches
            .adjustments(pg.world.company_id, &[changed.id()])
            .await
            .unwrap();
        let stored = pg
            .punches
            .find_by_id(pg.world.company_id, changed.id())
            .await
            .unwrap()
            .unwrap();

        assert_eq!(ids(&day.items), [first.id(), changed.id()]);
        assert_eq!(ids(&adjusted.items), [changed.id()]);
        assert_eq!(ids(&not_adjusted.items), [first.id(), other_day.id()]);
        assert_eq!(read_back.len(), 1);
        assert_eq!(read_back[0].id(), adjustment.id());
        assert_eq!(read_back[0].kind(), AdjustmentKind::Change);
        assert_eq!(read_back[0].before(), Some(before));
        assert_eq!(read_back[0].after(), Some(at(date("2026-10-16"), "11:35")));
        assert_eq!(read_back[0].reason(), "Ajuste");
        assert_eq!(stored.version(), 2);
        assert_eq!(stored.punched_at(), at(date("2026-10-16"), "11:35"));
    }

    #[sqlx::test(migrations = false)]
    async fn own_adjustments_are_only_those_the_employees_own_user_made(pool: PgPool) {
        let pg = stored(&pool).await;
        let mut made = Vec::new();
        for (time, by) in [
            ("07:58", pg.world.jose_user),
            ("11:30", pg.world.manager_user),
        ] {
            let mut punch = pg.punch(at(date("2026-10-16"), time)).await;
            punch.disregard().unwrap();
            let adjustment =
                TimePunchAdjustment::new(&punch, Adjustment::Disregard, Some("Duplicada"), by)
                    .unwrap();
            pg.punches
                .save(&punch, Some(&adjustment), &[], &action(punch.id()))
                .await
                .unwrap();
            made.push(adjustment);
        }
        let since = made[0].created_at() - chrono::Duration::minutes(1);

        let own = pg
            .punches
            .own_adjustments(pg.world.company_id, since)
            .await
            .unwrap();
        let later = pg
            .punches
            .own_adjustments(pg.world.company_id, since + chrono::Duration::hours(1))
            .await
            .unwrap();
        let elsewhere = pg
            .punches
            .own_adjustments(Uuid::now_v7(), since)
            .await
            .unwrap();

        assert_eq!(own.len(), 1);
        assert_eq!(own[0].adjustment.id(), made[0].id());
        assert_eq!(own[0].punched_at, at(date("2026-10-16"), "07:58"));
        assert!(later.is_empty());
        assert!(elsewhere.is_empty());
    }

    #[sqlx::test(migrations = false)]
    async fn a_stale_version_or_a_closing_seen_differently_writes_nothing(pool: PgPool) {
        let pg = stored(&pool).await;
        let mut punch = pg.punch(at(date("2026-10-16"), "07:58")).await;
        punch.disregard().unwrap();
        let adjustment = TimePunchAdjustment::new(
            &punch,
            Adjustment::Disregard,
            Some("Duplicada"),
            pg.world.manager_user,
        )
        .unwrap();
        let september = Month::parse("2026-09").unwrap();

        let unseen = pg
            .punches
            .save(&punch, Some(&adjustment), &[september], &action(punch.id()))
            .await;
        pg.punches
            .save(&punch, Some(&adjustment), &[], &action(punch.id()))
            .await
            .unwrap();
        let stale = pg
            .punches
            .save(&punch, Some(&adjustment), &[], &action(punch.id()))
            .await;

        assert!(matches!(unseen, Err(RepositoryError::Conflict(_))));
        assert!(matches!(stale, Err(RepositoryError::Conflict(_))));
        let span = pg
            .punches
            .valid_span(pg.world.company_id, pg.world.jose.id())
            .await
            .unwrap();
        assert_eq!(span, None);
        assert!(
            pg.punches
                .has_punches(pg.world.company_id, pg.world.jose.id())
                .await
                .unwrap()
        );
    }

    #[sqlx::test(migrations = false)]
    async fn a_chosen_role_and_its_check_are_kept(pool: PgPool) {
        let pg = stored(&pool).await;
        let at_noon = at(date("2026-10-16"), "12:00");
        let mut punch =
            TimePunch::new(&pg.world.jose, PunchOrigin::Employee, None, at_noon).unwrap();
        punch.choose_role(PunchRole::Saida);
        pg.punches
            .register(&punch, None, None, None, &action(punch.id()))
            .await
            .unwrap();
        let find = || pg.punches.find_by_id(pg.world.company_id, punch.id());
        let picked = find().await.unwrap().unwrap();

        let mut checked = picked.clone();
        checked
            .check_role(false, Some("Era o almoço"), pg.world.manager_user, at_noon)
            .unwrap();
        pg.punches
            .save(&checked, None, &[], &action(punch.id()))
            .await
            .unwrap();
        checked.mark_saved();

        assert_eq!(picked, punch);
        assert_eq!(find().await.unwrap().unwrap(), checked);
    }

    #[sqlx::test(migrations = false)]
    async fn the_down_of_the_chosen_role_refuses_while_one_exists(pool: PgPool) {
        const DOWN: &str =
            include_str!("../../../migrations/20270206110000_add_time_punch_chosen_role.down.sql");
        let pg = stored(&pool).await;
        let punch = pg.punch(at(date("2026-10-16"), "12:00")).await;
        let choose = |role: Option<&'static str>| {
            sqlx::query("UPDATE staff.time_punches SET chosen_role = $2 WHERE id = $1")
                .bind(punch.id())
                .bind(role)
        };
        let down = || async {
            let mut tx = pool.begin().await?;
            sqlx::raw_sql(DOWN).execute(&mut *tx).await?;
            tx.commit().await
        };

        choose(Some("saida")).execute(&pool).await.unwrap();
        let refused = down().await.unwrap_err();
        choose(None).execute(&pool).await.unwrap();

        assert!(refused.to_string().contains("has chosen roles"));
        down().await.unwrap();
    }

    #[sqlx::test(migrations = false)]
    async fn a_removed_employee_takes_no_punch(pool: PgPool) {
        let pg = stored(&pool).await;
        let employees = PgEmployeeRepository::new(pool.clone());
        let mut maria = pg.world.maria.clone();
        maria.remove();
        employees.save(&maria, &action(maria.id())).await.unwrap();
        let punch = TimePunch::restore(TimePunchRecord {
            id: Uuid::now_v7(),
            company_id: pg.world.company_id,
            employee_id: maria.id(),
            punched_at: Utc::now() - Duration::hours(1),
            origin: PunchOrigin::Manager,
            disregarded: false,
            choice: None,
            version: 1,
            created_at: Utc::now(),
        })
        .unwrap();

        assert!(matches!(
            pg.punches
                .register(&punch, None, None, None, &action(punch.id()))
                .await,
            Err(RepositoryError::Conflict(_))
        ));
    }

    #[sqlx::test(migrations = false)]
    async fn each_employee_has_his_own_chain_start(pool: PgPool) {
        let pg = stored(&pool).await;
        let jose = pg.world.jose.id();
        let antonio = pg.world.antonio.id();
        let old = pg.punch_of(jose, at(date("2026-10-01"), "07:00")).await;
        let chain = pg.punch_of(jose, at(date("2026-10-05"), "07:00")).await;
        let chain_end = pg.punch_of(jose, at(date("2026-10-05"), "17:00")).await;
        let own_start = pg.punch_of(antonio, at(date("2026-10-06"), "07:00")).await;
        let own_end = pg.punch_of(antonio, at(date("2026-10-06"), "16:00")).await;

        let loaded = pg
            .punches
            .for_pairing(
                pg.world.company_id,
                &[jose, antonio],
                at(date("2026-10-07"), "00:00"),
                None,
            )
            .await
            .unwrap();

        let of = |employee_id: Uuid| -> Vec<Uuid> {
            loaded
                .iter()
                .filter(|punch| punch.employee_id() == employee_id)
                .map(TimePunch::id)
                .collect()
        };
        assert_eq!(of(jose), [chain.id(), chain_end.id()]);
        assert_eq!(of(antonio), [own_start.id(), own_end.id()]);
        assert!(!ids(&loaded).contains(&old.id()));
    }

    #[sqlx::test(migrations = false)]
    async fn a_disregarded_punch_does_not_hold_a_chain_together(pool: PgPool) {
        let pg = stored(&pool).await;
        let first = pg.punch(at(date("2026-10-01"), "07:00")).await;
        let mut bridge = pg.punch(at(date("2026-10-02"), "06:00")).await;
        let last = pg.punch(at(date("2026-10-02"), "20:00")).await;
        let from = at(date("2026-10-03"), "00:00");
        let employee = [pg.world.jose.id()];
        let load = || {
            pg.punches
                .for_pairing(pg.world.company_id, &employee, from, None)
        };

        let held = load().await.unwrap();
        bridge.disregard().unwrap();
        let adjustment = TimePunchAdjustment::new(
            &bridge,
            Adjustment::Disregard,
            Some("Duplicada"),
            pg.world.manager_user,
        )
        .unwrap();
        pg.punches
            .save(&bridge, Some(&adjustment), &[], &action(bridge.id()))
            .await
            .unwrap();
        let split = load().await.unwrap();

        assert_eq!(ids(&held), [first.id(), bridge.id(), last.id()]);
        assert_eq!(ids(&split), [last.id()]);
    }

    #[sqlx::test(migrations = false)]
    async fn a_gap_of_exactly_one_day_keeps_the_chain_and_one_minute_more_breaks_it(pool: PgPool) {
        let pg = stored(&pool).await;
        let entrada = pg.punch(at(date("2026-10-01"), "07:00")).await;
        let saida = pg.punch(at(date("2026-10-02"), "07:00")).await;
        let beyond = pg.punch(at(date("2026-10-03"), "07:01")).await;

        let loaded = pg
            .punches
            .for_pairing(
                pg.world.company_id,
                &[pg.world.jose.id()],
                at(date("2026-10-04"), "00:00"),
                None,
            )
            .await
            .unwrap();

        assert_eq!(ids(&loaded), [beyond.id()]);
        let all = pg
            .punches
            .for_pairing(
                pg.world.company_id,
                &[pg.world.jose.id()],
                at(date("2026-10-02"), "12:00"),
                None,
            )
            .await
            .unwrap();
        assert_eq!(ids(&all), [entrada.id(), saida.id(), beyond.id()]);
    }

    #[sqlx::test(migrations = false)]
    async fn two_punches_at_the_start_of_a_chain_are_both_read_once(pool: PgPool) {
        let pg = stored(&pool).await;
        pg.punch(at(date("2026-10-01"), "07:00")).await;
        let mut start = [
            pg.punch(at(date("2026-10-05"), "07:00")).await.id(),
            pg.punch(at(date("2026-10-05"), "07:00")).await.id(),
        ];
        start.sort();
        let last = pg.punch(at(date("2026-10-06"), "07:00")).await;
        let jose = pg.world.jose.id();

        let loaded = pg
            .punches
            .for_pairing(
                pg.world.company_id,
                &[jose, jose],
                at(date("2026-10-07"), "00:00"),
                None,
            )
            .await
            .unwrap();

        assert_eq!(ids(&loaded), [start[0], start[1], last.id()]);
    }

    #[sqlx::test(migrations = false)]
    async fn another_companys_punches_are_never_read(pool: PgPool) {
        let pg = stored(&pool).await;
        let punch = pg.punch(at(date("2026-10-16"), "07:58")).await;
        let elsewhere = Uuid::now_v7();

        let list = pg
            .punches
            .list(
                elsewhere,
                &PunchFilter::default(),
                &PageRequest::new(None, None).unwrap(),
            )
            .await
            .unwrap();
        let found = pg.punches.find_by_id(elsewhere, punch.id()).await.unwrap();
        let loaded = pg
            .punches
            .for_pairing(
                elsewhere,
                &[pg.world.jose.id()],
                at(date("2026-10-01"), "00:00"),
                None,
            )
            .await
            .unwrap();
        let adjustments = pg
            .punches
            .adjustments(elsewhere, &[punch.id()])
            .await
            .unwrap();

        assert_eq!(list.total, 0);
        assert!(found.is_none());
        assert!(loaded.is_empty());
        assert!(adjustments.is_empty());
        assert!(
            !pg.punches
                .has_punches(elsewhere, pg.world.jose.id())
                .await
                .unwrap()
        );
    }

    #[sqlx::test(migrations = false)]
    async fn the_list_is_ordered_by_time_then_id_across_pages(pool: PgPool) {
        let pg = stored(&pool).await;
        let moment = at(date("2026-10-16"), "07:58");
        let mut expected = Vec::new();
        for _ in 0..5 {
            expected.push(pg.punch(moment).await.id());
        }
        expected.sort();
        let mut seen = Vec::new();

        for page in 1..=3 {
            let found = pg
                .punches
                .list(
                    pg.world.company_id,
                    &PunchFilter::default(),
                    &PageRequest::new(Some(page), Some(2)).unwrap(),
                )
                .await
                .unwrap();
            assert_eq!(found.total, 5);
            seen.extend(ids(&found.items));
        }

        assert_eq!(seen, expected);
    }

    #[sqlx::test(migrations = false)]
    async fn two_taps_at_once_are_both_written_and_form_one_pair(pool: PgPool) {
        let pg = stored(&pool).await;
        let usecase = RegisterOwnPunchUseCase::new(
            Arc::new(PgEmployeeRepository::new(pool.clone())),
            Arc::new(PgTimePunchRepository::new(pool.clone())),
            Arc::new(
                crate::infra::database::time_sheet_closing_repository::PgTimeSheetClosingRepository::new(
                    pool.clone(),
                ),
            ),
            Arc::new(crate::infra::clock::SystemClock),
        );
        let actor = pg.world.jose_actor();

        let (first, second) = tokio::join!(
            usecase.handle(&actor, RegisterOwnPunchRequest::default()),
            usecase.handle(&actor, RegisterOwnPunchRequest::default())
        );

        let (first, second) = (first.unwrap(), second.unwrap());
        assert_ne!(first.data.id(), second.data.id());
        let stored = pg
            .punches
            .list(
                pg.world.company_id,
                &PunchFilter::default(),
                &PageRequest::new(None, None).unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(stored.total, 2);
        let pairs = pairs(&stored.items, Utc::now());
        assert_eq!(pairs.len(), 1);
        assert!(pairs[0].saida().is_some());
        assert!(matches!(first.role, PunchRole::Entrada | PunchRole::Saida));
    }

    #[sqlx::test(migrations = false)]
    async fn an_own_punch_written_while_a_month_closed_unseen_is_refused(pool: PgPool) {
        use crate::application::repositories::traits::time_sheet_closing_repository::TimeSheetClosingRepository;
        use crate::enterprise::entities::time_sheet_closing::{NewClosing, TimeSheetClosing};
        use crate::enterprise::value_objects::month::Month;
        use crate::infra::database::time_sheet_closing_repository::PgTimeSheetClosingRepository;

        let pg = stored(&pool).await;
        let closing = TimeSheetClosing::new(
            NewClosing {
                company_id: pg.world.company_id,
                employee_id: pg.world.jose.id(),
                month: Month::parse("2026-09").unwrap(),
                signed_on: Some(date("2026-10-03")),
                closed_by: pg.world.manager_user,
            },
            date("2026-10-03"),
        )
        .unwrap();
        let closings = PgTimeSheetClosingRepository::new(pool.clone());
        let read = closings
            .sheet_read(pg.world.company_id, pg.world.jose.id())
            .await
            .unwrap();
        closings
            .register(&closing, read, &action(closing.id()))
            .await
            .unwrap();
        let punch = TimePunch::new(
            &pg.world.jose,
            PunchOrigin::Employee,
            None,
            at(date("2026-10-16"), "07:58"),
        )
        .unwrap();

        let unseen = pg
            .punches
            .register(&punch, None, Some(&[]), None, &action(punch.id()))
            .await;
        let seen = pg
            .punches
            .register(
                &punch,
                None,
                Some(&[Month::parse("2026-09").unwrap()]),
                None,
                &action(punch.id()),
            )
            .await;

        assert!(matches!(unseen, Err(RepositoryError::Conflict(_))));
        assert!(seen.is_ok());
    }

    #[sqlx::test(migrations = false)]
    async fn a_punch_after_the_closing_of_its_entradas_month_starts_a_new_pair_in_the_database(
        pool: PgPool,
    ) {
        use crate::application::ports::fakes::clock::FixedClock;
        use crate::application::repositories::traits::time_sheet_closing_repository::TimeSheetClosingRepository;
        use crate::application::usecases::time_sheet::SheetSources;
        use crate::application::usecases::time_sheet::get::{
            GetTimeSheetRequest, GetTimeSheetUseCase,
        };
        use crate::enterprise::entities::time_sheet_closing::{
            TimeSheetClosing, TimeSheetClosingRecord,
        };
        use crate::infra::database::absence_repository::PgAbsenceRepository;
        use crate::infra::database::time_sheet_closing_repository::PgTimeSheetClosingRepository;
        use crate::infra::database::work_schedule_repository::PgWorkScheduleRepository;

        let pg = stored(&pool).await;
        let closings = Arc::new(PgTimeSheetClosingRepository::new(pool.clone()));
        let employees = Arc::new(PgEmployeeRepository::new(pool.clone()));
        let repository = Arc::new(PgTimePunchRepository::new(pool.clone()));
        pg.punch(at(date("2025-10-31"), "22:00")).await;
        let closing = TimeSheetClosing::restore(TimeSheetClosingRecord {
            id: Uuid::now_v7(),
            company_id: pg.world.company_id,
            employee_id: pg.world.jose.id(),
            month: date("2025-10-01"),
            signed_on: date("2025-11-01"),
            closed_by: pg.world.manager_user,
            created_at: at(date("2025-11-01"), "01:00"),
            reopened_at: None,
            reopened_by: None,
            reopen_reason: None,
        })
        .unwrap();
        let read = closings
            .sheet_read(pg.world.company_id, pg.world.jose.id())
            .await
            .unwrap();
        closings
            .register(&closing, read, &action(closing.id()))
            .await
            .unwrap();
        let own = RegisterOwnPunchUseCase::new(
            employees.clone(),
            repository.clone(),
            closings.clone(),
            Arc::new(FixedClock(at(date("2025-11-01"), "06:00"))),
        )
        .handle(&pg.world.jose_actor(), RegisterOwnPunchRequest::default())
        .await
        .unwrap();
        let sheet = |month: &str| {
            let usecase = GetTimeSheetUseCase::new(
                employees.clone(),
                SheetSources {
                    punches: repository.clone(),
                    closings: closings.clone(),
                    schedules: Arc::new(PgWorkScheduleRepository::new(pool.clone())),
                    absences: Arc::new(PgAbsenceRepository::new(pool.clone())),
                    partners: Arc::new(pg.world.partners()),
                    memberships: Arc::new(pg.world.memberships()),
                    companies: Arc::new(pg.world.companies()),
                },
            );
            let request = GetTimeSheetRequest {
                employee_id: pg.world.jose.id(),
                month: month.to_string(),
            };
            let actor = crate::application::usecases::fixtures::owner(pg.world.company_id);
            async move { usecase.handle(&actor, request).await.unwrap().data }
        };

        let october = sheet("2025-10").await;
        let november = sheet("2025-11").await;

        assert_eq!(own.role, PunchRole::Entrada);
        assert_eq!(october.sheet.total_minutes(), 0);
        assert!(october.sheet.days()[30].incomplete());
        assert_eq!(november.sheet.days()[0].pairs().len(), 1);
        assert_eq!(
            november.sheet.days()[0].pairs()[0].entrada().punch_id,
            own.data.id()
        );
    }
}
