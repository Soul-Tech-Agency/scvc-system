use std::collections::HashMap;

use async_trait::async_trait;
use chrono::{DateTime, NaiveDate, Utc};
use rust_decimal::Decimal;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Page, PageRequest, RepositoryError, outbox};
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use super::conflict;
use crate::application::repositories::traits::{ShiftFilter, ShiftRepository};
use crate::enterprise::entities::shift::{Reading, ReadingValues, Shift, ShiftRecord};
use crate::enterprise::value_objects::shift_period::ShiftPeriod;

macro_rules! shift_select {
    () => {
        "SELECT s.id, s.company_id, s.dryer_id, s.date, s.period, s.operator_user_id,
                s.helper_name, s.product_id, s.notes, s.version, s.created_at, s.deleted_at
         FROM drying.shifts s "
    };
}

const FILTER: &str = "s.company_id = $1 AND s.deleted_at IS NULL
   AND ($2::uuid IS NULL OR s.dryer_id = $2)
   AND ($3::date IS NULL OR s.date >= $3)
   AND ($4::date IS NULL OR s.date <= $4)
   AND ($5::text IS NULL OR s.period = $5)
   AND ($6::uuid IS NULL OR s.operator_user_id = $6)
   AND ($7::uuid IS NULL OR s.product_id = $7)";

#[derive(sqlx::FromRow)]
struct ShiftRow {
    id: Uuid,
    company_id: Uuid,
    dryer_id: Uuid,
    date: NaiveDate,
    period: String,
    operator_user_id: Uuid,
    helper_name: Option<String>,
    product_id: Option<Uuid>,
    notes: Option<String>,
    version: i64,
    created_at: DateTime<Utc>,
    deleted_at: Option<DateTime<Utc>>,
}

#[derive(sqlx::FromRow)]
struct ReadingRow {
    id: Uuid,
    shift_id: Uuid,
    read_at: DateTime<Utc>,
    moisture_in: Option<Decimal>,
    moisture_out: Option<Decimal>,
    temperature_1: Option<Decimal>,
    temperature_2: Option<Decimal>,
    temperature_3: Option<Decimal>,
    silo_id: Option<Uuid>,
}

impl ReadingRow {
    fn into_reading(self) -> Reading {
        Reading::restore(
            self.id,
            self.read_at,
            ReadingValues {
                moisture_in: self.moisture_in.map(|value| value.normalize()),
                moisture_out: self.moisture_out.map(|value| value.normalize()),
                temperatures: [self.temperature_1, self.temperature_2, self.temperature_3]
                    .map(|value| value.map(|value| value.normalize())),
                silo_id: self.silo_id,
            },
        )
    }
}

fn corrupt(error: shared_kernel::DomainError) -> RepositoryError {
    RepositoryError::Unexpected(Box::new(error))
}

pub struct PgShiftRepository {
    pool: PgPool,
}

impl PgShiftRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    async fn assemble(&self, rows: Vec<ShiftRow>) -> Result<Vec<Shift>, RepositoryError> {
        let ids: Vec<Uuid> = rows.iter().map(|row| row.id).collect();
        let readings: Vec<ReadingRow> = if ids.is_empty() {
            Vec::new()
        } else {
            sqlx::query_as(
                "SELECT id, shift_id, read_at, moisture_in, moisture_out, temperature_1,
                        temperature_2, temperature_3, silo_id
                 FROM drying.readings WHERE shift_id = ANY($1)
                 ORDER BY read_at",
            )
            .bind(&ids)
            .fetch_all(&self.pool)
            .await?
        };
        let mut by_shift: HashMap<Uuid, Vec<Reading>> = HashMap::new();
        for reading in readings {
            by_shift
                .entry(reading.shift_id)
                .or_default()
                .push(reading.into_reading());
        }
        rows.into_iter()
            .map(|row| {
                Ok(Shift::restore(ShiftRecord {
                    readings: by_shift.remove(&row.id).unwrap_or_default(),
                    period: ShiftPeriod::parse(&row.period).map_err(corrupt)?,
                    id: row.id,
                    company_id: row.company_id,
                    dryer_id: row.dryer_id,
                    date: row.date,
                    operator_user_id: row.operator_user_id,
                    helper_name: row.helper_name,
                    product_id: row.product_id,
                    notes: row.notes,
                    version: row.version,
                    created_at: row.created_at,
                    deleted_at: row.deleted_at,
                }))
            })
            .collect()
    }
}

async fn lock_silos(
    conn: &mut PgConnection,
    company_id: Uuid,
    silo_ids: &[Uuid],
) -> Result<(), RepositoryError> {
    let mut ids = silo_ids.to_vec();
    ids.sort_unstable();
    ids.dedup();
    if ids.is_empty() {
        return Ok(());
    }
    let locked: Vec<Uuid> = sqlx::query_scalar(
        "SELECT id FROM drying.silos
         WHERE id = ANY($1) AND company_id = $2 AND deleted_at IS NULL FOR SHARE",
    )
    .bind(&ids)
    .bind(company_id)
    .fetch_all(&mut *conn)
    .await?;
    if locked.len() != ids.len() {
        return Err(conflict("silo"));
    }
    Ok(())
}

async fn write_readings(conn: &mut PgConnection, shift: &Shift) -> Result<(), RepositoryError> {
    sqlx::query("DELETE FROM drying.readings WHERE shift_id = $1")
        .bind(shift.id())
        .execute(&mut *conn)
        .await?;
    if shift.readings().is_empty() {
        return Ok(());
    }
    let readings = shift.readings();
    let column = |pick: fn(&ReadingValues) -> Option<Decimal>| -> Vec<Option<Decimal>> {
        readings
            .iter()
            .map(|reading| pick(reading.values()))
            .collect()
    };
    sqlx::query(
        "INSERT INTO drying.readings (id, shift_id, read_at, moisture_in, moisture_out,
           temperature_1, temperature_2, temperature_3, silo_id)
         SELECT r.id, $1, r.read_at, r.moisture_in, r.moisture_out, r.t1, r.t2, r.t3, r.silo_id
         FROM UNNEST($2::uuid[], $3::timestamptz[], $4::numeric[], $5::numeric[], $6::numeric[],
                     $7::numeric[], $8::numeric[], $9::uuid[])
           AS r (id, read_at, moisture_in, moisture_out, t1, t2, t3, silo_id)",
    )
    .bind(shift.id())
    .bind(readings.iter().map(Reading::id).collect::<Vec<_>>())
    .bind(readings.iter().map(Reading::read_at).collect::<Vec<_>>())
    .bind(column(|values| values.moisture_in))
    .bind(column(|values| values.moisture_out))
    .bind(column(|values| values.temperatures[0]))
    .bind(column(|values| values.temperatures[1]))
    .bind(column(|values| values.temperatures[2]))
    .bind(
        readings
            .iter()
            .map(|reading| reading.values().silo_id)
            .collect::<Vec<_>>(),
    )
    .execute(&mut *conn)
    .await?;
    Ok(())
}

#[async_trait]
impl ShiftRepository for PgShiftRepository {
    async fn find(&self, company_id: Uuid, id: Uuid) -> Result<Option<Shift>, RepositoryError> {
        let rows: Vec<ShiftRow> = sqlx::query_as(concat!(
            shift_select!(),
            "WHERE s.company_id = $1 AND s.id = $2"
        ))
        .bind(company_id)
        .bind(id)
        .fetch_all(&self.pool)
        .await?;
        Ok(self.assemble(rows).await?.pop())
    }

    async fn list(
        &self,
        company_id: Uuid,
        filter: &ShiftFilter,
        page: &PageRequest,
    ) -> Result<Page<Shift>, RepositoryError> {
        let period = filter.period.map(ShiftPeriod::as_str);
        let total: i64 = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
            "SELECT count(*) FROM drying.shifts s WHERE {FILTER}"
        )))
        .bind(company_id)
        .bind(filter.dryer_id)
        .bind(filter.from)
        .bind(filter.to)
        .bind(period)
        .bind(filter.operator_user_id)
        .bind(filter.product_id)
        .fetch_one(&self.pool)
        .await?;
        let rows: Vec<ShiftRow> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
            "{} JOIN drying.dryers d ON d.id = s.dryer_id
             WHERE {FILTER}
             ORDER BY s.date DESC, s.period = 'day', lower(d.name), s.id
             LIMIT $8 OFFSET $9",
            shift_select!()
        )))
        .bind(company_id)
        .bind(filter.dryer_id)
        .bind(filter.from)
        .bind(filter.to)
        .bind(period)
        .bind(filter.operator_user_id)
        .bind(filter.product_id)
        .bind(page.limit())
        .bind(page.offset())
        .fetch_all(&self.pool)
        .await?;
        Ok(Page {
            items: self.assemble(rows).await?,
            total,
        })
    }

    async fn exists(
        &self,
        company_id: Uuid,
        dryer_id: Uuid,
        date: NaiveDate,
        period: ShiftPeriod,
    ) -> Result<bool, RepositoryError> {
        let exists = sqlx::query_scalar(
            "SELECT EXISTS (
               SELECT 1 FROM drying.shifts
               WHERE company_id = $1 AND dryer_id = $2 AND date = $3 AND period = $4
                 AND deleted_at IS NULL
             )",
        )
        .bind(company_id)
        .bind(dryer_id)
        .bind(date)
        .bind(period.as_str())
        .fetch_one(&self.pool)
        .await?;
        Ok(exists)
    }

    async fn register(
        &self,
        shift: &Shift,
        silo_ids: &[Uuid],
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        let mut tx = self.pool.begin().await?;
        let dryer: Option<Uuid> = sqlx::query_scalar(
            "SELECT id FROM drying.dryers
             WHERE company_id = $1 AND id = $2 AND deleted_at IS NULL
             FOR SHARE",
        )
        .bind(shift.company_id())
        .bind(shift.dryer_id())
        .fetch_optional(&mut *tx)
        .await?;
        if dryer.is_none() {
            return Err(conflict("dryer"));
        }
        lock_silos(&mut tx, shift.company_id(), silo_ids).await?;
        sqlx::query(
            "INSERT INTO drying.shifts (id, company_id, dryer_id, date, period, operator_user_id,
               helper_name, product_id, notes, version, created_at, deleted_at)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12)",
        )
        .bind(shift.id())
        .bind(shift.company_id())
        .bind(shift.dryer_id())
        .bind(shift.date())
        .bind(shift.period().as_str())
        .bind(shift.operator_user_id())
        .bind(shift.helper_name())
        .bind(shift.product_id())
        .bind(shift.notes())
        .bind(shift.version())
        .bind(shift.created_at())
        .bind(shift.deleted_at())
        .execute(&mut *tx)
        .await?;
        write_readings(&mut tx, shift).await?;
        outbox::enqueue(&mut tx, action, &[]).await?;
        tx.commit().await?;
        Ok(())
    }

    async fn save(
        &self,
        shift: &Shift,
        new_silo_ids: &[Uuid],
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        let mut tx = self.pool.begin().await?;
        let updated = sqlx::query(
            "UPDATE drying.shifts SET operator_user_id = $4, helper_name = $5, product_id = $6,
               notes = $7, deleted_at = $8, version = version + 1
             WHERE company_id = $1 AND id = $2 AND version = $3 AND deleted_at IS NULL",
        )
        .bind(shift.company_id())
        .bind(shift.id())
        .bind(shift.version())
        .bind(shift.operator_user_id())
        .bind(shift.helper_name())
        .bind(shift.product_id())
        .bind(shift.notes())
        .bind(shift.deleted_at())
        .execute(&mut *tx)
        .await?;
        if updated.rows_affected() == 0 {
            return Err(conflict("shift"));
        }
        lock_silos(&mut tx, shift.company_id(), new_silo_ids).await?;
        write_readings(&mut tx, shift).await?;
        outbox::enqueue(&mut tx, action, &[]).await?;
        tx.commit().await?;
        Ok(())
    }

    async fn purge(&self, shift: &Shift, action: &ActionPerformed) -> Result<(), RepositoryError> {
        let mut tx = self.pool.begin().await?;
        let deleted = sqlx::query("DELETE FROM drying.shifts WHERE company_id = $1 AND id = $2")
            .bind(shift.company_id())
            .bind(shift.id())
            .execute(&mut *tx)
            .await?;
        if deleted.rows_affected() == 0 {
            return Err(conflict("shift"));
        }
        outbox::enqueue(&mut tx, action, &[]).await?;
        tx.commit().await?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::Caller;

    use super::*;
    use crate::application::repositories::traits::{DryerRepository, SiloRepository};
    use crate::enterprise::entities::dryer::Dryer;
    use crate::enterprise::entities::shift::OpenShift;
    use crate::enterprise::entities::silo::Silo;
    use crate::infra::database::dryer_repository::PgDryerRepository;
    use crate::infra::database::silo_repository::PgSiloRepository;
    use crate::infra::database::testing::{actions, migrate};

    fn action(id: Uuid) -> ActionPerformed {
        ActionPerformed::new(&Caller::system(None), "drying.test", "shift", id)
    }

    fn at(text: &str) -> DateTime<Utc> {
        text.parse().unwrap()
    }

    fn decimal(text: &str) -> Decimal {
        text.parse().unwrap()
    }

    struct Setup {
        repository: PgShiftRepository,
        dryers: PgDryerRepository,
        silos: PgSiloRepository,
        company: Uuid,
        dryer: Dryer,
        silo: Silo,
    }

    async fn setup(pool: &PgPool) -> Setup {
        migrate(pool).await;
        let company = Uuid::now_v7();
        let dryers = PgDryerRepository::new(pool.clone());
        let silos = PgSiloRepository::new(pool.clone());
        let dryer = Dryer::new(company, "Secador 1", None).unwrap();
        dryers.register(&dryer, &action(dryer.id())).await.unwrap();
        let silo = Silo::new(company, "Silo 3").unwrap();
        silos.register(&silo, &action(silo.id())).await.unwrap();
        Setup {
            repository: PgShiftRepository::new(pool.clone()),
            dryers,
            silos,
            company,
            dryer,
            silo,
        }
    }

    fn shift(setup: &Setup, period: ShiftPeriod) -> Shift {
        Shift::open(
            setup.company,
            OpenShift {
                dryer_id: setup.dryer.id(),
                date: "2026-03-15".parse().unwrap(),
                period,
                operator_user_id: Uuid::now_v7(),
                helper_name: Some("João"),
                product_id: None,
                notes: None,
            },
            "2026-03-15".parse().unwrap(),
        )
        .unwrap()
    }

    fn with_reading(mut shift: Shift, time: &str, silo_id: Option<Uuid>) -> Shift {
        let reading = shift
            .reading(
                Uuid::now_v7(),
                at(time),
                &ReadingValues {
                    moisture_in: Some(decimal("18.5")),
                    moisture_out: Some(decimal("13.0")),
                    temperatures: [Some(decimal("85.0")), None, Some(decimal("-2.5"))],
                    silo_id,
                },
                at("2026-04-01T00:00:00Z"),
            )
            .unwrap();
        shift.put_reading(reading);
        shift
    }

    #[sqlx::test(migrations = false)]
    async fn keeps_a_shift_with_its_readings_and_their_decimals(pool: PgPool) {
        let setup = setup(&pool).await;
        let shift = with_reading(
            with_reading(
                shift(&setup, ShiftPeriod::Night),
                "2026-03-16T07:00:00-03:00",
                None,
            ),
            "2026-03-15T19:00:00-03:00",
            Some(setup.silo.id()),
        );

        setup
            .repository
            .register(&shift, &[setup.silo.id()], &action(shift.id()))
            .await
            .unwrap();

        let found = setup
            .repository
            .find(setup.company, shift.id())
            .await
            .unwrap()
            .unwrap();
        assert_eq!(found, shift);
        assert_eq!(
            found.readings()[0]
                .values()
                .moisture_out
                .unwrap()
                .to_string(),
            "13"
        );
        assert_eq!(
            found.readings()[0].values().temperatures[2]
                .unwrap()
                .to_string(),
            "-2.5"
        );
        assert!(
            setup
                .repository
                .find(Uuid::now_v7(), shift.id())
                .await
                .unwrap()
                .is_none()
        );
        assert_eq!(actions(&pool, "drying.test").await.len(), 3);
    }

    #[sqlx::test(migrations = false)]
    async fn saves_only_with_the_version_it_read(pool: PgPool) {
        let setup = setup(&pool).await;
        let opened = shift(&setup, ShiftPeriod::Day);
        setup
            .repository
            .register(&opened, &[], &action(opened.id()))
            .await
            .unwrap();

        let changed = with_reading(opened.clone(), "2026-03-15T07:00:00-03:00", None);
        setup
            .repository
            .save(&changed, &[], &action(opened.id()))
            .await
            .unwrap();
        let stale = with_reading(opened.clone(), "2026-03-15T08:00:00-03:00", None);

        assert!(matches!(
            setup
                .repository
                .save(&stale, &[], &action(opened.id()))
                .await,
            Err(RepositoryError::Conflict(_))
        ));
        let found = setup
            .repository
            .find(setup.company, opened.id())
            .await
            .unwrap()
            .unwrap();
        assert_eq!(found.version(), 2);
        assert_eq!(
            found.readings()[0].read_at(),
            at("2026-03-15T07:00:00-03:00")
        );
    }

    #[sqlx::test(migrations = false)]
    async fn one_open_shift_per_dryer_date_and_period_and_removal_frees_it(pool: PgPool) {
        let setup = setup(&pool).await;
        let first = shift(&setup, ShiftPeriod::Day);
        setup
            .repository
            .register(&first, &[], &action(first.id()))
            .await
            .unwrap();
        let date = first.date();

        assert!(
            setup
                .repository
                .exists(setup.company, setup.dryer.id(), date, ShiftPeriod::Day)
                .await
                .unwrap()
        );
        assert!(
            !setup
                .repository
                .exists(setup.company, setup.dryer.id(), date, ShiftPeriod::Night)
                .await
                .unwrap()
        );
        let twin = shift(&setup, ShiftPeriod::Day);
        assert!(matches!(
            setup
                .repository
                .register(&twin, &[], &action(twin.id()))
                .await,
            Err(RepositoryError::Conflict(_))
        ));

        let mut removed = first.clone();
        removed.remove(Utc::now());
        setup
            .repository
            .save(&removed, &[], &action(first.id()))
            .await
            .unwrap();
        setup
            .repository
            .register(&twin, &[], &action(twin.id()))
            .await
            .unwrap();
    }

    #[sqlx::test(migrations = false)]
    async fn another_companys_silo_is_a_conflict(pool: PgPool) {
        let setup = setup(&pool).await;
        let foreign = Silo::new(Uuid::now_v7(), "Silo 9").unwrap();
        setup
            .silos
            .register(&foreign, &action(foreign.id()))
            .await
            .unwrap();
        let opened = shift(&setup, ShiftPeriod::Day);
        assert!(matches!(
            setup
                .repository
                .register(&opened, &[foreign.id()], &action(opened.id()))
                .await,
            Err(RepositoryError::Conflict(_))
        ));
    }

    #[sqlx::test(migrations = false)]
    async fn a_removed_dryer_or_silo_takes_nothing_new_and_one_in_use_is_not_purged(pool: PgPool) {
        let setup = setup(&pool).await;
        let opened = with_reading(
            shift(&setup, ShiftPeriod::Day),
            "2026-03-15T07:00:00-03:00",
            Some(setup.silo.id()),
        );
        setup
            .repository
            .register(&opened, &[setup.silo.id()], &action(opened.id()))
            .await
            .unwrap();

        assert!(
            !setup
                .dryers
                .purge(&setup.dryer, &action(setup.dryer.id()))
                .await
                .unwrap()
        );
        assert!(
            !setup
                .silos
                .purge(&setup.silo, &action(setup.silo.id()))
                .await
                .unwrap()
        );

        let mut silo = setup.silo.clone();
        silo.remove(Utc::now());
        setup.silos.save(&silo, &action(silo.id())).await.unwrap();
        let more = with_reading(opened.clone(), "2026-03-15T07:30:00-03:00", Some(silo.id()));
        assert!(matches!(
            setup
                .repository
                .save(&more, &[silo.id()], &action(opened.id()))
                .await,
            Err(RepositoryError::Conflict(_))
        ));

        let mut dryer = setup.dryer.clone();
        dryer.remove(Utc::now());
        setup
            .dryers
            .save(&dryer, &action(dryer.id()))
            .await
            .unwrap();
        let night = shift(&setup, ShiftPeriod::Night);
        assert!(matches!(
            setup
                .repository
                .register(&night, &[], &action(night.id()))
                .await,
            Err(RepositoryError::Conflict(_))
        ));

        let found = setup
            .repository
            .find(setup.company, opened.id())
            .await
            .unwrap()
            .unwrap();
        assert_eq!(found.readings().len(), 1);
        let free = Silo::new(setup.company, "Silo 4").unwrap();
        setup
            .silos
            .register(&free, &action(free.id()))
            .await
            .unwrap();
        assert!(setup.silos.purge(&free, &action(free.id())).await.unwrap());
        assert!(
            setup
                .silos
                .find(setup.company, free.id())
                .await
                .unwrap()
                .is_none()
        );
    }

    #[sqlx::test(migrations = false)]
    async fn lists_by_date_descending_night_before_day_then_dryer_name_with_filters(pool: PgPool) {
        let setup = setup(&pool).await;
        let second = Dryer::new(setup.company, "A secador", None).unwrap();
        setup
            .dryers
            .register(&second, &action(second.id()))
            .await
            .unwrap();
        let day = shift(&setup, ShiftPeriod::Day);
        let night = shift(&setup, ShiftPeriod::Night);
        let mut other_dryer = shift(&setup, ShiftPeriod::Day);
        other_dryer = Shift::restore(ShiftRecord {
            id: Uuid::now_v7(),
            company_id: other_dryer.company_id(),
            dryer_id: second.id(),
            date: other_dryer.date(),
            period: ShiftPeriod::Day,
            operator_user_id: other_dryer.operator_user_id(),
            helper_name: None,
            product_id: None,
            notes: None,
            readings: Vec::new(),
            version: 1,
            created_at: Utc::now(),
            deleted_at: None,
        });
        for shift in [&day, &night, &other_dryer] {
            setup
                .repository
                .register(shift, &[], &action(shift.id()))
                .await
                .unwrap();
        }
        let page = PageRequest::new(None, None).unwrap();

        let all = setup
            .repository
            .list(setup.company, &ShiftFilter::default(), &page)
            .await
            .unwrap();
        let ids: Vec<Uuid> = all.items.iter().map(Shift::id).collect();
        assert_eq!(ids, [night.id(), other_dryer.id(), day.id()]);
        assert_eq!(all.total, 3);

        let filtered = setup
            .repository
            .list(
                setup.company,
                &ShiftFilter {
                    dryer_id: Some(setup.dryer.id()),
                    period: Some(ShiftPeriod::Day),
                    from: Some(day.date()),
                    to: Some(day.date()),
                    operator_user_id: Some(day.operator_user_id()),
                    product_id: None,
                },
                &page,
            )
            .await
            .unwrap();
        assert_eq!(
            filtered.items.iter().map(Shift::id).collect::<Vec<_>>(),
            [day.id()]
        );
        assert_eq!(
            setup
                .repository
                .list(Uuid::now_v7(), &ShiftFilter::default(), &page)
                .await
                .unwrap()
                .total,
            0
        );
    }

    #[sqlx::test(migrations = false)]
    async fn purges_a_shift_with_its_readings(pool: PgPool) {
        let setup = setup(&pool).await;
        let opened = with_reading(
            shift(&setup, ShiftPeriod::Day),
            "2026-03-15T07:00:00-03:00",
            None,
        );
        setup
            .repository
            .register(&opened, &[], &action(opened.id()))
            .await
            .unwrap();

        setup
            .repository
            .purge(&opened, &action(opened.id()))
            .await
            .unwrap();

        let readings: i64 = sqlx::query_scalar("SELECT count(*) FROM drying.readings")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(readings, 0);
        assert!(
            setup
                .dryers
                .purge(&setup.dryer, &action(setup.dryer.id()))
                .await
                .unwrap()
        );
    }
}
