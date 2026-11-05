use std::collections::HashMap;

use async_trait::async_trait;
use chrono::{DateTime, NaiveDate, Utc};
use shared_kernel::events::ActionPerformed;
use shared_kernel::{DomainError, RepositoryError, outbox};
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use super::{conflict, corrupt};
use crate::application::repositories::traits::charge_profile_repository::{
    ChargeProfileRepository, NOT_AFTER_LATEST,
};
use crate::enterprise::entities::charge_profile::{
    ChargeProfile, ChargeRates, Stamp, ThirdPartyRate,
};
use crate::enterprise::value_objects::competence::Competence;
use crate::enterprise::value_objects::rate::{FapFactor, Rate};

pub struct PgChargeProfileRepository {
    pool: PgPool,
}

impl PgChargeProfileRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[derive(sqlx::FromRow)]
struct ProfileRow {
    id: Uuid,
    company_id: Uuid,
    valid_from: NaiveDate,
    employer_type: String,
    tax_regime: String,
    fpas: String,
    employer_inss_rate: i32,
    rat_rate: i32,
    fap_factor: i32,
    fgts_rate: i32,
    fgts_rounding: String,
    inss_substitution: Option<String>,
    confirmed_at: Option<DateTime<Utc>>,
    confirmed_by: Option<Uuid>,
    notes: Option<String>,
    created_by: Uuid,
    created_at: DateTime<Utc>,
    superseded_at: Option<DateTime<Utc>>,
    superseded_by: Option<Uuid>,
}

#[derive(sqlx::FromRow)]
struct ThirdPartyRow {
    profile_id: Uuid,
    entity: String,
    rate: i32,
}

fn stamp(at: Option<DateTime<Utc>>, by: Option<Uuid>) -> Option<Stamp> {
    at.zip(by).map(|(at, by)| Stamp { at, by })
}

impl ProfileRow {
    fn into_profile(self, thirds: Vec<ThirdPartyRow>) -> Result<ChargeProfile, DomainError> {
        let mut third_parties = Vec::with_capacity(thirds.len());
        for third in thirds {
            third_parties.push(ThirdPartyRate {
                entity: third.entity.parse()?,
                rate: Rate::new("rate", third.rate)?,
            });
        }
        third_parties.sort_by_key(|third| third.entity);
        Ok(ChargeProfile::restore(
            self.id,
            self.company_id,
            Competence::new("valid_from", self.valid_from)?,
            ChargeRates {
                employer_type: self.employer_type.parse()?,
                tax_regime: self.tax_regime.parse()?,
                fpas: self.fpas,
                employer_inss_rate: Rate::new("employer_inss_rate", self.employer_inss_rate)?,
                rat_rate: Rate::new("rat_rate", self.rat_rate)?,
                fap_factor: FapFactor::new(self.fap_factor)?,
                fgts_rate: Rate::new("fgts_rate", self.fgts_rate)?,
                fgts_rounding: self.fgts_rounding.parse()?,
                inss_substitution: self
                    .inss_substitution
                    .as_deref()
                    .map(str::parse)
                    .transpose()?,
                third_parties,
                notes: self.notes,
            },
            stamp(self.confirmed_at, self.confirmed_by),
            self.created_by,
            self.created_at,
            stamp(self.superseded_at, self.superseded_by),
        ))
    }
}

const SELECT: &str = "SELECT id, company_id, valid_from, employer_type, tax_regime, fpas,
       employer_inss_rate, rat_rate, fap_factor, fgts_rate, fgts_rounding, inss_substitution,
       confirmed_at, confirmed_by, notes, created_by, created_at, superseded_at, superseded_by
FROM payroll.charge_profiles";

async fn load(
    conn: &mut PgConnection,
    company_id: Uuid,
    id: Option<Uuid>,
) -> Result<Vec<ChargeProfile>, RepositoryError> {
    let rows: Vec<ProfileRow> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "{SELECT} WHERE company_id = $1 AND ($2::uuid IS NULL OR id = $2)
         ORDER BY valid_from, created_at, id"
    )))
    .bind(company_id)
    .bind(id)
    .fetch_all(&mut *conn)
    .await?;
    let ids: Vec<Uuid> = rows.iter().map(|row| row.id).collect();
    let thirds: Vec<ThirdPartyRow> = sqlx::query_as(
        "SELECT profile_id, entity, rate FROM payroll.charge_profile_third_parties
         WHERE company_id = $1 AND profile_id = ANY($2)",
    )
    .bind(company_id)
    .bind(&ids)
    .fetch_all(&mut *conn)
    .await?;
    let mut by_profile: HashMap<Uuid, Vec<ThirdPartyRow>> = HashMap::new();
    for third in thirds {
        by_profile.entry(third.profile_id).or_default().push(third);
    }
    rows.into_iter()
        .map(|row| {
            let thirds = by_profile.remove(&row.id).unwrap_or_default();
            row.into_profile(thirds).map_err(corrupt)
        })
        .collect()
}

pub(super) async fn insert(
    conn: &mut PgConnection,
    profile: &ChargeProfile,
) -> Result<bool, RepositoryError> {
    let rates = profile.rates();
    let inserted = sqlx::query(
        "INSERT INTO payroll.charge_profiles
           (id, company_id, valid_from, employer_type, tax_regime, fpas, employer_inss_rate, rat_rate,
            fap_factor, fgts_rate, fgts_rounding, inss_substitution, pending_confirmation,
            confirmed_at, confirmed_by, notes, created_by, created_at)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16, $17, $18)
         ON CONFLICT (company_id, valid_from) WHERE superseded_at IS NULL DO NOTHING",
    )
    .bind(profile.id())
    .bind(profile.company_id())
    .bind(profile.valid_from().first_day())
    .bind(rates.employer_type.as_str())
    .bind(rates.tax_regime.as_str())
    .bind(&rates.fpas)
    .bind(rates.employer_inss_rate.value())
    .bind(rates.rat_rate.value())
    .bind(rates.fap_factor.value())
    .bind(rates.fgts_rate.value())
    .bind(rates.fgts_rounding.as_str())
    .bind(rates.inss_substitution.map(|value| value.as_str()))
    .bind(profile.pending_confirmation())
    .bind(profile.confirmed().map(|stamp| stamp.at))
    .bind(profile.confirmed().map(|stamp| stamp.by))
    .bind(&rates.notes)
    .bind(profile.created_by())
    .bind(profile.created_at())
    .execute(&mut *conn)
    .await?;
    if inserted.rows_affected() == 0 {
        return Ok(false);
    }
    let entities: Vec<&str> = rates
        .third_parties
        .iter()
        .map(|third| third.entity.as_str())
        .collect();
    let values: Vec<i32> = rates
        .third_parties
        .iter()
        .map(|third| third.rate.value())
        .collect();
    sqlx::query(
        "INSERT INTO payroll.charge_profile_third_parties (company_id, profile_id, entity, rate)
         SELECT $1, $2, entity, rate FROM unnest($3::text[], $4::int[]) AS thirds (entity, rate)",
    )
    .bind(profile.company_id())
    .bind(profile.id())
    .bind(&entities)
    .bind(&values)
    .execute(&mut *conn)
    .await?;
    Ok(true)
}

#[async_trait]
impl ChargeProfileRepository for PgChargeProfileRepository {
    async fn list(&self, company_id: Uuid) -> Result<Vec<ChargeProfile>, RepositoryError> {
        let mut conn = self.pool.acquire().await?;
        load(&mut conn, company_id, None).await
    }

    async fn find(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<ChargeProfile>, RepositoryError> {
        let mut conn = self.pool.acquire().await?;
        Ok(load(&mut conn, company_id, Some(id)).await?.pop())
    }

    async fn add(
        &self,
        profile: &ChargeProfile,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        let mut tx = self.pool.begin().await?;
        sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1, 0))")
            .bind(format!("payroll.charge_profiles/{}", profile.company_id()))
            .execute(&mut *tx)
            .await?;
        let latest: Option<NaiveDate> = sqlx::query_scalar(
            "SELECT max(valid_from) FROM payroll.charge_profiles
             WHERE company_id = $1 AND superseded_at IS NULL",
        )
        .bind(profile.company_id())
        .fetch_one(&mut *tx)
        .await?;
        if latest.is_some_and(|latest| latest >= profile.valid_from().first_day()) {
            return Err(conflict(NOT_AFTER_LATEST));
        }
        if !insert(&mut tx, profile).await? {
            return Err(conflict("charge_profiles_month_key"));
        }
        outbox::enqueue(&mut tx, action, &[]).await?;
        tx.commit().await?;
        Ok(())
    }

    async fn supersede(
        &self,
        old: &ChargeProfile,
        replacement: &ChargeProfile,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        let mut tx = self.pool.begin().await?;
        let superseded = sqlx::query(
            "UPDATE payroll.charge_profiles SET superseded_at = $3, superseded_by = $4
             WHERE company_id = $1 AND id = $2 AND superseded_at IS NULL AND confirmed_at IS NULL",
        )
        .bind(old.company_id())
        .bind(old.id())
        .bind(replacement.created_at())
        .bind(replacement.id())
        .execute(&mut *tx)
        .await?;
        if superseded.rows_affected() == 0 {
            return Err(conflict("payroll.charge_profiles"));
        }
        if !insert(&mut tx, replacement).await? {
            return Err(conflict("charge_profiles_month_key"));
        }
        outbox::enqueue(&mut tx, action, &[]).await?;
        tx.commit().await?;
        Ok(())
    }

    async fn confirm(
        &self,
        profile: &ChargeProfile,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        let Some(confirmed) = profile.confirmed() else {
            return Err(conflict("payroll.charge_profiles"));
        };
        let mut tx = self.pool.begin().await?;
        let updated = sqlx::query(
            "UPDATE payroll.charge_profiles
             SET pending_confirmation = false, confirmed_at = $3, confirmed_by = $4
             WHERE company_id = $1 AND id = $2 AND superseded_at IS NULL AND confirmed_at IS NULL",
        )
        .bind(profile.company_id())
        .bind(profile.id())
        .bind(confirmed.at)
        .bind(confirmed.by)
        .execute(&mut *tx)
        .await?;
        if updated.rows_affected() == 0 {
            return Err(conflict("payroll.charge_profiles"));
        }
        outbox::enqueue(&mut tx, action, &[]).await?;
        tx.commit().await?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::now;
    use shared_kernel::value_objects::CompanyKind;

    use super::*;
    use crate::infra::database::testing::{action, migrate};

    fn month(year: i32, month: u32) -> Competence {
        Competence::of(year, month).unwrap()
    }

    #[sqlx::test(migrations = false)]
    async fn round_trips_a_profile_with_its_terceiros(pool: PgPool) {
        migrate(&pool).await;
        let repository = PgChargeProfileRepository::new(pool.clone());
        let company = Uuid::now_v7();
        let profile = ChargeProfile::seed(company, CompanyKind::GrainMerchant, now());

        repository
            .add(&profile, &action(profile.id()))
            .await
            .unwrap();

        assert_eq!(
            repository.find(company, profile.id()).await.unwrap(),
            Some(profile.clone())
        );
        assert_eq!(repository.list(Uuid::now_v7()).await.unwrap(), []);
        assert_eq!(
            repository.find(Uuid::now_v7(), profile.id()).await.unwrap(),
            None
        );
    }

    #[sqlx::test(migrations = false)]
    async fn a_new_vigencia_must_start_after_the_latest(pool: PgPool) {
        migrate(&pool).await;
        let repository = PgChargeProfileRepository::new(pool.clone());
        let company = Uuid::now_v7();
        let first = ChargeProfile::seed(company, CompanyKind::Farm, now());
        repository.add(&first, &action(first.id())).await.unwrap();
        let earlier = ChargeProfile::new(
            company,
            month(2026, 1),
            ChargeRates::farm_default(),
            Uuid::nil(),
            now(),
        )
        .unwrap();

        assert!(matches!(
            repository.add(&earlier, &action(earlier.id())).await,
            Err(RepositoryError::Conflict(constraint)) if constraint == NOT_AFTER_LATEST
        ));
        let later = ChargeProfile::new(
            company,
            month(2026, 11),
            ChargeRates::farm_default(),
            Uuid::nil(),
            now(),
        )
        .unwrap();
        repository.add(&later, &action(later.id())).await.unwrap();
        assert_eq!(repository.list(company).await.unwrap().len(), 2);
    }

    #[sqlx::test(migrations = false)]
    async fn supersession_and_confirmation_happen_once(pool: PgPool) {
        migrate(&pool).await;
        let repository = PgChargeProfileRepository::new(pool.clone());
        let company = Uuid::now_v7();
        let mut old = ChargeProfile::seed(company, CompanyKind::Farm, now());
        repository.add(&old, &action(old.id())).await.unwrap();
        let mut stale = old.clone();
        let replacement = old
            .supersede(ChargeRates::farm_default(), Uuid::now_v7(), now())
            .unwrap();

        repository
            .supersede(&old, &replacement, &action(replacement.id()))
            .await
            .unwrap();
        let second = stale
            .supersede(ChargeRates::farm_default(), Uuid::now_v7(), now())
            .unwrap();
        assert!(
            repository
                .supersede(&stale, &second, &action(second.id()))
                .await
                .is_err()
        );

        let mut confirmed = replacement.clone();
        confirmed.confirm(Uuid::now_v7(), now()).unwrap();
        repository
            .confirm(&confirmed, &action(confirmed.id()))
            .await
            .unwrap();
        assert!(
            repository
                .confirm(&confirmed, &action(confirmed.id()))
                .await
                .is_err()
        );
        let stored = repository.list(company).await.unwrap();
        assert_eq!(stored.len(), 2);
        assert_eq!(stored[0].superseded().unwrap().by, replacement.id());
        assert!(!stored[1].pending_confirmation());
    }
}
