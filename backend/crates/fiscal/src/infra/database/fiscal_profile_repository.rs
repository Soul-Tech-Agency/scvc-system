use async_trait::async_trait;
use chrono::{DateTime, Utc};
use shared_kernel::events::{ActionPerformed, EventEnvelope};
use shared_kernel::value_objects::{Address, AddressFields};
use shared_kernel::{RepositoryError, outbox};
use sqlx::PgPool;
use uuid::Uuid;

use super::corrupt;
use super::numbering::{HIGHEST_ISSUED_NUMBER, NEXT_FREE_NUMBER};
use crate::application::repositories::traits::fiscal_profile_repository::{
    COUNTER_LOCKED_CONFLICT, CertificateExpiry, CounterChanges, CounterLocks,
    FiscalProfileRepository, NUMBER_BELOW_HIGHEST_CONFLICT, VOIDING_PENDING_CONFLICT,
};
use crate::enterprise::entities::certificate::{Certificate, CertificateRecord};
use crate::enterprise::entities::fiscal_profile::{
    FiscalProfile, FiscalProfileRecord, ProfileData, company_name,
};
use crate::enterprise::value_objects::nfe_environment::NfeEnvironment;
use crate::enterprise::value_objects::payment_means::PaymentMeans;
use crate::enterprise::value_objects::sealed_secret::SealedSecret;
use crate::enterprise::value_objects::tax_regime::TaxRegime;

macro_rules! select_profiles {
    ($join:literal) => {
        concat!(
            "SELECT p.company_id, p.legal_name, p.trade_name, p.state_registration, p.tax_regime,
                    p.street, p.number, p.complement, p.district, p.city, p.city_code, p.state,
                    p.zip, p.environment, p.series, ",
            next_free_number!("p.next_number", "'homologation'"),
            " AS next_number, ",
            next_free_number!("p.next_production_number", "'production'"),
            " AS next_production_number, p.payment_means, p.updated_at,
                    c.pfx, c.password, c.owner, c.expires_at, c.last_warned_days
             FROM fiscal.profiles p ",
            $join,
            " fiscal.certificates c ON c.company_id = p.company_id"
        )
    };
}

#[derive(sqlx::FromRow)]
struct ProfileRow {
    company_id: Uuid,
    legal_name: String,
    trade_name: Option<String>,
    state_registration: String,
    tax_regime: String,
    street: String,
    number: String,
    complement: Option<String>,
    district: String,
    city: String,
    city_code: String,
    state: String,
    zip: String,
    environment: String,
    series: Option<i32>,
    next_number: Option<i64>,
    next_production_number: Option<i64>,
    payment_means: Option<String>,
    updated_at: DateTime<Utc>,
    pfx: Option<Vec<u8>>,
    password: Option<Vec<u8>>,
    owner: Option<String>,
    expires_at: Option<DateTime<Utc>>,
    last_warned_days: Option<i16>,
}

#[derive(sqlx::FromRow)]
struct ExpiryRow {
    company_id: Uuid,
    legal_name: String,
    trade_name: Option<String>,
    expires_at: DateTime<Utc>,
    last_warned_days: Option<i16>,
}

impl ProfileRow {
    fn into_profile(self) -> Result<FiscalProfile, RepositoryError> {
        let certificate = match (self.pfx, self.password, self.owner, self.expires_at) {
            (Some(pfx), Some(password), Some(owner), Some(expires_at)) => {
                Some(Certificate::restore(CertificateRecord {
                    pfx: SealedSecret::new(pfx),
                    password: SealedSecret::new(password),
                    owner,
                    expires_at,
                    last_warned_days: self.last_warned_days,
                }))
            }
            _ => None,
        };
        FiscalProfile::restore(FiscalProfileRecord {
            company_id: self.company_id,
            data: ProfileData {
                legal_name: self.legal_name,
                trade_name: self.trade_name,
                state_registration: self.state_registration,
                tax_regime: self.tax_regime.parse::<TaxRegime>().map_err(corrupt)?,
                address: Address::new(AddressFields {
                    street: self.street,
                    number: self.number,
                    complement: self.complement,
                    district: self.district,
                    city: self.city,
                    city_code: self.city_code,
                    state: self.state,
                    zip: self.zip,
                })
                .map_err(corrupt)?,
                series: self.series,
                next_number: self.next_number,
                next_production_number: self.next_production_number,
                payment_means: self
                    .payment_means
                    .map(|means| means.parse::<PaymentMeans>())
                    .transpose()
                    .map_err(corrupt)?,
            },
            environment: self
                .environment
                .parse::<NfeEnvironment>()
                .map_err(corrupt)?,
            certificate,
            updated_at: self.updated_at,
        })
        .map_err(corrupt)
    }
}

pub struct PgFiscalProfileRepository {
    pool: PgPool,
}

impl PgFiscalProfileRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

impl PgFiscalProfileRepository {
    async fn write(
        &self,
        profile: &FiscalProfile,
        changes: CounterChanges,
        numbering: bool,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        let address = profile.address();
        let mut tx = self.pool.begin().await?;
        let stored: Option<(Option<i32>, Option<i64>, Option<i64>)> = sqlx::query_as(
            "SELECT series, next_number, next_production_number FROM fiscal.profiles
             WHERE company_id = $1 FOR UPDATE",
        )
        .bind(profile.company_id())
        .fetch_optional(&mut *tx)
        .await?;
        let voiding_pending: bool = sqlx::query_scalar(
            "SELECT EXISTS (
               SELECT 1 FROM fiscal.profiles p
               JOIN fiscal.number_voidings v ON v.company_id = p.company_id
               WHERE p.company_id = $1 AND p.state <> $2 AND v.status = 'sending')",
        )
        .bind(profile.company_id())
        .bind(address.state())
        .fetch_one(&mut *tx)
        .await?;
        if voiding_pending {
            return Err(RepositoryError::Conflict(
                VOIDING_PENDING_CONFLICT.to_string(),
            ));
        }
        if let Some((Some(series), next_number, next_production_number)) = stored
            && profile.series() == Some(series)
        {
            for (changed, environment, counter) in [
                (
                    changes.homologation,
                    NfeEnvironment::Homologation,
                    next_number,
                ),
                (
                    changes.production,
                    NfeEnvironment::Production,
                    next_production_number,
                ),
            ] {
                if !changed || counter.is_none() {
                    continue;
                }
                let locked: bool = sqlx::query_scalar(
                    "SELECT EXISTS (
                       SELECT 1 FROM fiscal.invoices i
                       JOIN fiscal.issued_invoices s ON s.invoice_id = i.id
                       WHERE i.company_id = $1 AND s.environment = $2 AND i.series = $3::text)",
                )
                .bind(profile.company_id())
                .bind(environment.as_str())
                .bind(series)
                .fetch_one(&mut *tx)
                .await?;
                if locked {
                    return Err(RepositoryError::Conflict(
                        COUNTER_LOCKED_CONFLICT.to_string(),
                    ));
                }
            }
        }
        let series_moved =
            numbering && stored.is_some_and(|(series, ..)| series != profile.series());
        if let Some(series) = profile.series() {
            for (changed, environment) in [
                (changes.homologation, NfeEnvironment::Homologation),
                (changes.production, NfeEnvironment::Production),
            ] {
                let Some(next) = profile
                    .next_number_for(environment)
                    .filter(|_| changed || series_moved)
                else {
                    continue;
                };
                let highest: Option<i64> = sqlx::query_scalar(HIGHEST_ISSUED_NUMBER)
                    .bind(profile.company_id())
                    .bind(environment.as_str())
                    .bind(series)
                    .fetch_one(&mut *tx)
                    .await?;
                let free: i64 = sqlx::query_scalar(NEXT_FREE_NUMBER)
                    .bind(profile.company_id())
                    .bind(environment.as_str())
                    .bind(series)
                    .bind(next)
                    .fetch_one(&mut *tx)
                    .await?;
                if highest.is_some_and(|highest| next <= highest) || free != next {
                    return Err(RepositoryError::Conflict(
                        NUMBER_BELOW_HIGHEST_CONFLICT.to_string(),
                    ));
                }
            }
        }
        sqlx::query(
            "INSERT INTO fiscal.profiles
               (company_id, legal_name, trade_name, state_registration, tax_regime, street, number,
                complement, district, city, city_code, state, zip, environment, series, next_number,
                updated_at, next_production_number, payment_means)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16, $17,
                     $18, $20)
             ON CONFLICT (company_id) DO UPDATE SET
               legal_name = EXCLUDED.legal_name,
               trade_name = EXCLUDED.trade_name,
               state_registration = EXCLUDED.state_registration,
               tax_regime = EXCLUDED.tax_regime,
               street = EXCLUDED.street,
               number = EXCLUDED.number,
               complement = EXCLUDED.complement,
               district = EXCLUDED.district,
               city = EXCLUDED.city,
               city_code = EXCLUDED.city_code,
               state = EXCLUDED.state,
               zip = EXCLUDED.zip,
               environment = EXCLUDED.environment,
               series = CASE WHEN $19 THEN EXCLUDED.series ELSE fiscal.profiles.series END,
               next_number = CASE
                 WHEN NOT $19 THEN fiscal.profiles.next_number
                 WHEN fiscal.profiles.series IS NOT DISTINCT FROM EXCLUDED.series
                  AND fiscal.profiles.next_number IS NOT NULL
                  AND EXISTS (
                   SELECT 1 FROM fiscal.invoices i
                   JOIN fiscal.issued_invoices s ON s.invoice_id = i.id
                   WHERE i.company_id = EXCLUDED.company_id AND s.environment = 'homologation'
                     AND i.series = fiscal.profiles.series::text)
                 THEN fiscal.profiles.next_number
                 ELSE EXCLUDED.next_number
               END,
               next_production_number = CASE
                 WHEN NOT $19 THEN fiscal.profiles.next_production_number
                 WHEN fiscal.profiles.series IS NOT DISTINCT FROM EXCLUDED.series
                  AND fiscal.profiles.next_production_number IS NOT NULL
                  AND EXISTS (
                   SELECT 1 FROM fiscal.invoices i
                   JOIN fiscal.issued_invoices s ON s.invoice_id = i.id
                   WHERE i.company_id = EXCLUDED.company_id AND s.environment = 'production'
                     AND i.series = fiscal.profiles.series::text)
                 THEN fiscal.profiles.next_production_number
                 ELSE EXCLUDED.next_production_number
               END,
               payment_means = CASE
                 WHEN $19 THEN EXCLUDED.payment_means
                 ELSE fiscal.profiles.payment_means
               END,
               updated_at = EXCLUDED.updated_at",
        )
        .bind(profile.company_id())
        .bind(profile.legal_name())
        .bind(profile.trade_name())
        .bind(profile.state_registration())
        .bind(profile.tax_regime().as_str())
        .bind(address.street())
        .bind(address.number())
        .bind(address.complement())
        .bind(address.district())
        .bind(address.city())
        .bind(address.city_code())
        .bind(address.state())
        .bind(address.zip())
        .bind(profile.environment().as_str())
        .bind(profile.series())
        .bind(profile.next_number())
        .bind(profile.updated_at())
        .bind(profile.next_production_number())
        .bind(numbering)
        .bind(profile.payment_means().map(|means| means.as_str()))
        .execute(&mut *tx)
        .await?;
        if let Some(certificate) = profile.certificate() {
            sqlx::query(
                "INSERT INTO fiscal.certificates
                   (company_id, pfx, password, owner, expires_at, last_warned_days)
                 VALUES ($1, $2, $3, $4, $5, $6)
                 ON CONFLICT (company_id) DO UPDATE SET
                   pfx = EXCLUDED.pfx,
                   password = EXCLUDED.password,
                   owner = EXCLUDED.owner,
                   expires_at = EXCLUDED.expires_at,
                   last_warned_days = EXCLUDED.last_warned_days
                 WHERE fiscal.certificates.pfx <> EXCLUDED.pfx
                    OR fiscal.certificates.password <> EXCLUDED.password",
            )
            .bind(profile.company_id())
            .bind(certificate.pfx().as_bytes())
            .bind(certificate.password().as_bytes())
            .bind(certificate.owner())
            .bind(certificate.expires_at())
            .bind(certificate.last_warned_days())
            .execute(&mut *tx)
            .await?;
        }
        outbox::enqueue(&mut tx, action, &[]).await?;
        tx.commit().await?;
        Ok(())
    }
}

#[async_trait]
impl FiscalProfileRepository for PgFiscalProfileRepository {
    async fn counter_locks(&self, company_id: Uuid) -> Result<CounterLocks, RepositoryError> {
        let (homologation, production): (bool, bool) = sqlx::query_as(
            "SELECT
               p.next_number IS NOT NULL AND EXISTS (
                 SELECT 1 FROM fiscal.invoices i
                 JOIN fiscal.issued_invoices s ON s.invoice_id = i.id
                 WHERE i.company_id = p.company_id AND s.environment = 'homologation'
                   AND i.series = p.series::text),
               p.next_production_number IS NOT NULL AND EXISTS (
                 SELECT 1 FROM fiscal.invoices i
                 JOIN fiscal.issued_invoices s ON s.invoice_id = i.id
                 WHERE i.company_id = p.company_id AND s.environment = 'production'
                   AND i.series = p.series::text)
             FROM fiscal.profiles p
             WHERE p.company_id = $1",
        )
        .bind(company_id)
        .fetch_optional(&self.pool)
        .await?
        .unwrap_or_default();
        Ok(CounterLocks {
            homologation,
            production,
        })
    }

    async fn find(&self, company_id: Uuid) -> Result<Option<FiscalProfile>, RepositoryError> {
        sqlx::query_as::<_, ProfileRow>(concat!(
            select_profiles!("LEFT JOIN"),
            " WHERE p.company_id = $1"
        ))
        .bind(company_id)
        .fetch_optional(&self.pool)
        .await?
        .map(ProfileRow::into_profile)
        .transpose()
    }

    async fn certificate_expiries(&self) -> Result<Vec<CertificateExpiry>, RepositoryError> {
        Ok(sqlx::query_as::<_, ExpiryRow>(
            "SELECT c.company_id, p.legal_name, p.trade_name, c.expires_at, c.last_warned_days
             FROM fiscal.certificates c
             JOIN fiscal.profiles p ON p.company_id = c.company_id
             ORDER BY c.company_id",
        )
        .fetch_all(&self.pool)
        .await?
        .into_iter()
        .map(|row| CertificateExpiry {
            company_id: row.company_id,
            company_name: company_name(&row.legal_name, row.trade_name.as_deref()).to_string(),
            expires_at: row.expires_at,
            last_warned_days: row.last_warned_days,
        })
        .collect())
    }

    async fn save(
        &self,
        profile: &FiscalProfile,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        self.write(profile, CounterChanges::default(), false, action)
            .await
    }

    async fn save_update(
        &self,
        profile: &FiscalProfile,
        changes: CounterChanges,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        self.write(profile, changes, true, action).await
    }

    async fn warn(
        &self,
        warned: &CertificateExpiry,
        previous: Option<i16>,
        event: &EventEnvelope,
        action: &ActionPerformed,
    ) -> Result<bool, RepositoryError> {
        let mut tx = self.pool.begin().await?;
        let updated = sqlx::query(
            "UPDATE fiscal.certificates SET last_warned_days = $3
             WHERE company_id = $1 AND expires_at = $2
               AND last_warned_days IS NOT DISTINCT FROM $4",
        )
        .bind(warned.company_id)
        .bind(warned.expires_at)
        .bind(warned.last_warned_days)
        .bind(previous)
        .execute(&mut *tx)
        .await?;
        if updated.rows_affected() != 1 {
            return Ok(false);
        }
        outbox::enqueue(&mut tx, action, std::slice::from_ref(event)).await?;
        tx.commit().await?;
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::Caller;
    use shared_kernel::events::CertificateExpiryDetected;

    use super::*;
    use crate::application::usecases::fixtures::{
        address, certificate, profile, profile_data, sealed,
    };
    use crate::infra::database::testing::{action, migrate, outbox_types};

    fn expiry(profile: &FiscalProfile, last_warned_days: Option<i16>) -> CertificateExpiry {
        CertificateExpiry {
            company_id: profile.company_id(),
            company_name: profile.company_name().to_string(),
            expires_at: profile.certificate().unwrap().expires_at(),
            last_warned_days,
        }
    }

    #[sqlx::test(migrations = false)]
    async fn saves_and_reads_back_a_profile_with_its_certificate(pool: PgPool) {
        migrate(&pool).await;
        let repository = PgFiscalProfileRepository::new(pool.clone());
        let company_id = Uuid::now_v7();
        let mut stored = profile(company_id);
        repository.save(&stored, &action(company_id)).await.unwrap();
        assert_eq!(
            repository
                .find(company_id)
                .await
                .unwrap()
                .unwrap()
                .certificate(),
            None
        );

        stored.set_certificate(certificate(90));
        repository.save(&stored, &action(company_id)).await.unwrap();

        let found = repository.find(company_id).await.unwrap().unwrap();
        assert_eq!(found.data(), profile_data());
        assert_eq!(
            found.certificate().unwrap().pfx(),
            stored.certificate().unwrap().pfx()
        );
        assert_eq!(
            repository.certificate_expiries().await.unwrap(),
            [expiry(&stored, None)]
        );
        assert!(repository.find(Uuid::now_v7()).await.unwrap().is_none());
    }

    #[sqlx::test(migrations = false)]
    async fn an_update_changes_the_payment_means_and_the_other_saves_keep_the_stored_one(
        pool: PgPool,
    ) {
        migrate(&pool).await;
        let repository = PgFiscalProfileRepository::new(pool.clone());
        let company_id = Uuid::now_v7();
        let stale = profile(company_id);
        repository.save(&stale, &action(company_id)).await.unwrap();
        let mut changed = stale.clone();
        changed
            .change(ProfileData {
                payment_means: Some(PaymentMeans::StaticPix),
                ..changed.data()
            })
            .unwrap();
        repository
            .save_update(&changed, CounterChanges::default(), &action(company_id))
            .await
            .unwrap();

        repository.save(&stale, &action(company_id)).await.unwrap();

        let found = repository.find(company_id).await.unwrap().unwrap();
        assert_eq!(found.payment_means(), Some(PaymentMeans::StaticPix));
    }

    const PAYMENT_MEANS_VERSION: i64 = 20_270_104_120_000;
    const PAYMENT_MEANS_DOWN: &str =
        include_str!("../../../migrations/20270104120000_add_payment_means.down.sql");

    #[sqlx::test(migrations = false)]
    async fn the_payment_means_column_starts_empty_on_the_stored_profiles_and_is_not_dropped_filled(
        pool: PgPool,
    ) {
        migrate(&pool).await;
        sqlx::raw_sql(PAYMENT_MEANS_DOWN)
            .execute(&pool)
            .await
            .unwrap();
        sqlx::query("DELETE FROM fiscal._sqlx_migrations WHERE version = $1")
            .bind(PAYMENT_MEANS_VERSION)
            .execute(&pool)
            .await
            .unwrap();
        let company_id = Uuid::now_v7();
        sqlx::query(
            "INSERT INTO fiscal.profiles
               (company_id, legal_name, state_registration, tax_regime, street, number, district,
                city, city_code, state, zip, environment, series, next_number, updated_at)
             VALUES ($1, 'Cerealista Boa Safra Ltda', '9012345678', 'normal', 'Rua das Flores',
                     '100', 'Centro', 'Curitiba', '4106902', 'PR', '80010000', 'homologation', 1,
                     43, now())",
        )
        .bind(company_id)
        .execute(&pool)
        .await
        .unwrap();

        crate::migrate(&pool).await.unwrap();

        let repository = PgFiscalProfileRepository::new(pool.clone());
        let found = repository.find(company_id).await.unwrap().unwrap();
        assert_eq!(found.payment_means(), None);
        assert_eq!((found.series(), found.next_number()), (Some(1), Some(43)));

        sqlx::query("UPDATE fiscal.profiles SET payment_means = '15'")
            .execute(&pool)
            .await
            .unwrap();
        assert!(
            sqlx::raw_sql(PAYMENT_MEANS_DOWN)
                .execute(&pool)
                .await
                .is_err()
        );
    }

    #[sqlx::test(migrations = false)]
    async fn a_save_waiting_for_an_issue_sees_the_note_it_committed(pool: PgPool) {
        migrate(&pool).await;
        let repository = PgFiscalProfileRepository::new(pool.clone());
        let company_id = Uuid::now_v7();
        let mut stored = profile(company_id);
        repository.save(&stored, &action(company_id)).await.unwrap();
        let (note, tax_profile, rule) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
        sqlx::raw_sql(sqlx::AssertSqlSafe(format!(
            "INSERT INTO fiscal.customer_tax_profiles (id, company_id, name, created_at)
             VALUES ('{tax_profile}', '{company_id}', 'Produtor', now());
             INSERT INTO fiscal.tax_rules
               (id, company_id, name, operation, profile_id, destination, nature, cfop, taxes,
                created_at)
             VALUES ('{rule}', '{company_id}', 'Venda', 'sale', '{tax_profile}', 'in_state',
                     'Venda', '5101', '{{}}', now());
             INSERT INTO fiscal.tax_rule_versions
               (id, company_id, rule_id, nature, cfop, taxes, created_at)
             VALUES ('{rule}', '{company_id}', '{rule}', 'Venda', '5101', '{{}}', now());"
        )))
        .execute(&pool)
        .await
        .unwrap();

        let mut issuing = pool.begin().await.unwrap();
        sqlx::query(
            "UPDATE fiscal.profiles SET next_number = next_number + 1 WHERE company_id = $1",
        )
        .bind(company_id)
        .execute(&mut *issuing)
        .await
        .unwrap();
        sqlx::raw_sql(sqlx::AssertSqlSafe(format!(
            "INSERT INTO fiscal.invoices
               (id, company_id, direction, kind, number, series, issuer_document, issuer_name,
                issued_on, total, created_at, environment)
             VALUES ('{note}', '{company_id}', 'issued', 'nfe', '1', '1', '11222333000181', 'X',
                     CURRENT_DATE, 0, now(), 'homologation');
             INSERT INTO fiscal.issued_invoices
               (invoice_id, sale_id, status, environment, tax_rule_id, processing_since,
                tax_rule_version_id)
             VALUES ('{note}', '{}', 'processing', 'homologation', '{rule}', now(), '{rule}');",
            Uuid::now_v7()
        )))
        .execute(&mut *issuing)
        .await
        .unwrap();

        stored
            .change(ProfileData {
                next_number: Some(900),
                ..profile_data()
            })
            .unwrap();
        let saving = {
            let repository = PgFiscalProfileRepository::new(pool.clone());
            let stored = stored.clone();
            tokio::spawn(async move { repository.save(&stored, &action(company_id)).await })
        };
        tokio::time::sleep(std::time::Duration::from_millis(300)).await;
        assert!(!saving.is_finished(), "the save must wait for the issue");
        issuing.commit().await.unwrap();
        saving.await.unwrap().unwrap();

        assert_eq!(
            repository
                .find(company_id)
                .await
                .unwrap()
                .unwrap()
                .next_number(),
            Some(2)
        );
    }

    #[sqlx::test(migrations = false)]
    async fn the_next_number_stays_once_a_note_was_issued(pool: PgPool) {
        migrate(&pool).await;
        let repository = PgFiscalProfileRepository::new(pool.clone());
        let company_id = Uuid::now_v7();
        let mut stored = profile(company_id);
        repository.save(&stored, &action(company_id)).await.unwrap();
        let note = Uuid::now_v7();
        let tax_profile = Uuid::now_v7();
        let rule = Uuid::now_v7();
        sqlx::raw_sql(sqlx::AssertSqlSafe(format!(
            "INSERT INTO fiscal.customer_tax_profiles (id, company_id, name, created_at)
             VALUES ('{tax_profile}', '{company_id}', 'Produtor', now());
             INSERT INTO fiscal.tax_rules
               (id, company_id, name, operation, profile_id, destination, nature, cfop, taxes,
                created_at)
             VALUES ('{rule}', '{company_id}', 'Venda', 'sale', '{tax_profile}', 'in_state',
                     'Venda', '5101', '{{}}', now());
             INSERT INTO fiscal.tax_rule_versions
               (id, company_id, rule_id, nature, cfop, taxes, created_at)
             VALUES ('{rule}', '{company_id}', '{rule}', 'Venda', '5101', '{{}}', now());
             INSERT INTO fiscal.invoices
               (id, company_id, direction, kind, number, series, issuer_document, issuer_name,
                issued_on, total, created_at, environment)
             VALUES ('{note}', '{company_id}', 'issued', 'nfe', '1', '1', '11222333000181', 'X',
                     CURRENT_DATE, 0, now(), 'homologation');
             INSERT INTO fiscal.issued_invoices
               (invoice_id, sale_id, status, environment, tax_rule_id, processing_since,
                tax_rule_version_id)
             VALUES ('{note}', '{}', 'authorized', 'homologation', '{rule}', now(), '{rule}');",
            Uuid::now_v7()
        )))
        .execute(&pool)
        .await
        .unwrap();

        stored
            .change(ProfileData {
                next_number: Some(900),
                ..profile_data()
            })
            .unwrap();
        repository.save(&stored, &action(company_id)).await.unwrap();

        assert_eq!(
            repository
                .find(company_id)
                .await
                .unwrap()
                .unwrap()
                .next_number(),
            Some(1)
        );
    }

    async fn insert_note(pool: &PgPool, company_id: Uuid, series: i32, environment: &str) {
        let (note, tax_profile, rule) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
        sqlx::raw_sql(sqlx::AssertSqlSafe(format!(
            "INSERT INTO fiscal.customer_tax_profiles (id, company_id, name, created_at)
             VALUES ('{tax_profile}', '{company_id}', 'Produtor {tax_profile}', now());
             INSERT INTO fiscal.tax_rules
               (id, company_id, name, operation, profile_id, destination, nature, cfop, taxes,
                created_at)
             VALUES ('{rule}', '{company_id}', 'Venda {rule}', 'sale', '{tax_profile}', 'in_state',
                     'Venda', '5101', '{{}}', now());
             INSERT INTO fiscal.tax_rule_versions
               (id, company_id, rule_id, nature, cfop, taxes, created_at)
             VALUES ('{rule}', '{company_id}', '{rule}', 'Venda', '5101', '{{}}', now());
             INSERT INTO fiscal.invoices
               (id, company_id, direction, kind, number, series, issuer_document, issuer_name,
                issued_on, total, created_at, environment)
             VALUES ('{note}', '{company_id}', 'issued', 'nfe', '1', '{series}', '11222333000181',
                     'X', CURRENT_DATE, 0, now(), '{environment}');
             INSERT INTO fiscal.issued_invoices
               (invoice_id, sale_id, status, environment, tax_rule_id, processing_since,
                tax_rule_version_id)
             VALUES ('{note}', '{}', 'authorized', '{environment}', '{rule}', now(), '{rule}');",
            Uuid::now_v7()
        )))
        .execute(pool)
        .await
        .unwrap();
    }

    fn numbering(series: i32, next: Option<i64>, production: Option<i64>) -> ProfileData {
        ProfileData {
            series: Some(series),
            next_number: next,
            next_production_number: production,
            ..profile_data()
        }
    }

    #[sqlx::test(migrations = false)]
    async fn a_series_change_clears_locked_counters_and_unlocks_them(pool: PgPool) {
        migrate(&pool).await;
        let repository = PgFiscalProfileRepository::new(pool.clone());
        let company_id = Uuid::now_v7();
        let mut stored = profile(company_id);
        repository.save(&stored, &action(company_id)).await.unwrap();
        insert_note(&pool, company_id, 1, "homologation").await;
        insert_note(&pool, company_id, 1, "production").await;
        assert_eq!(
            repository.counter_locks(company_id).await.unwrap(),
            CounterLocks {
                homologation: true,
                production: true
            }
        );

        stored.change(numbering(2, None, Some(51))).unwrap();
        repository
            .save_update(
                &stored,
                CounterChanges {
                    homologation: true,
                    production: true,
                },
                &action(company_id),
            )
            .await
            .unwrap();

        let found = repository.find(company_id).await.unwrap().unwrap();
        assert_eq!(
            (
                found.series(),
                found.next_number(),
                found.next_production_number()
            ),
            (Some(2), None, Some(51))
        );
        assert_eq!(
            repository.counter_locks(company_id).await.unwrap(),
            CounterLocks::default()
        );
    }

    #[sqlx::test(migrations = false)]
    async fn a_save_waiting_for_another_write_compares_with_the_note_it_committed(pool: PgPool) {
        migrate(&pool).await;
        let repository = PgFiscalProfileRepository::new(pool.clone());
        let company_id = Uuid::now_v7();
        let mut stored = profile(company_id);
        stored.change(numbering(2, None, None)).unwrap();
        repository.save(&stored, &action(company_id)).await.unwrap();
        insert_note(&pool, company_id, 1, "production").await;
        let both = CounterChanges {
            homologation: true,
            production: true,
        };

        let mut writing = pool.begin().await.unwrap();
        sqlx::query("SELECT 1 FROM fiscal.profiles WHERE company_id = $1 FOR UPDATE")
            .bind(company_id)
            .execute(&mut *writing)
            .await
            .unwrap();
        stored.change(numbering(1, Some(1), Some(2))).unwrap();
        let saving = {
            let repository = PgFiscalProfileRepository::new(pool.clone());
            let stored = stored.clone();
            tokio::spawn(async move {
                repository
                    .save_update(&stored, both, &action(company_id))
                    .await
            })
        };
        tokio::time::sleep(std::time::Duration::from_millis(300)).await;
        assert!(
            !saving.is_finished(),
            "the save must wait for the other write"
        );
        insert_note(&pool, company_id, 1, "homologation").await;
        writing.commit().await.unwrap();

        assert!(matches!(
            saving.await.unwrap(),
            Err(RepositoryError::Conflict(name)) if name == NUMBER_BELOW_HIGHEST_CONFLICT
        ));
        let kept = repository.find(company_id).await.unwrap().unwrap();
        assert_eq!((kept.series(), kept.next_number()), (Some(2), None));

        stored.change(numbering(1, Some(2), Some(2))).unwrap();
        repository
            .save_update(&stored, both, &action(company_id))
            .await
            .unwrap();
        let saved = repository.find(company_id).await.unwrap().unwrap();
        assert_eq!((saved.series(), saved.next_number()), (Some(1), Some(2)));
    }

    #[sqlx::test(migrations = false)]
    async fn a_save_that_writes_another_series_than_the_stored_one_compares_its_counters(
        pool: PgPool,
    ) {
        migrate(&pool).await;
        let repository = PgFiscalProfileRepository::new(pool.clone());
        let company_id = Uuid::now_v7();
        let read = profile(company_id);
        repository.save(&read, &action(company_id)).await.unwrap();
        insert_note(&pool, company_id, 1, "homologation").await;
        let mut moved = read.clone();
        moved.change(numbering(2, None, None)).unwrap();
        repository
            .save_update(&moved, CounterChanges::default(), &action(company_id))
            .await
            .unwrap();

        assert!(matches!(
            repository
                .save_update(&read, CounterChanges::default(), &action(company_id))
                .await,
            Err(RepositoryError::Conflict(name)) if name == NUMBER_BELOW_HIGHEST_CONFLICT
        ));
        let kept = repository.find(company_id).await.unwrap().unwrap();
        assert_eq!((kept.series(), kept.next_number()), (Some(2), None));

        repository.save(&read, &action(company_id)).await.unwrap();
        let kept = repository.find(company_id).await.unwrap().unwrap();
        assert_eq!((kept.series(), kept.next_number()), (Some(2), None));
    }

    #[sqlx::test(migrations = false)]
    async fn no_save_changes_the_state_while_a_voiding_is_sending(pool: PgPool) {
        migrate(&pool).await;
        let repository = PgFiscalProfileRepository::new(pool.clone());
        let company_id = Uuid::now_v7();
        let stored = profile(company_id);
        repository.save(&stored, &action(company_id)).await.unwrap();
        sqlx::query(
            "INSERT INTO fiscal.number_voidings
               (id, company_id, environment, series, first_number, last_number, year, reason,
                status, sent_at)
             VALUES (gen_random_uuid(), $1, 'homologation', 1, 1, 1, 2026,
                     'Números pulados no sistema', 'sending', now())",
        )
        .bind(company_id)
        .execute(&pool)
        .await
        .unwrap();
        let mut moved = stored.clone();
        moved
            .change(ProfileData {
                address: address("SP"),
                ..profile_data()
            })
            .unwrap();

        for refused in [
            repository
                .save_update(&moved, CounterChanges::default(), &action(company_id))
                .await,
            repository.save(&moved, &action(company_id)).await,
        ] {
            assert!(matches!(
                refused,
                Err(RepositoryError::Conflict(name)) if name == VOIDING_PENDING_CONFLICT
            ));
        }
        repository.save(&stored, &action(company_id)).await.unwrap();
        sqlx::query(
            "UPDATE fiscal.number_voidings SET status = 'rejected', code = '241',
               message = 'Recusada' WHERE company_id = $1",
        )
        .bind(company_id)
        .execute(&pool)
        .await
        .unwrap();
        repository.save(&moved, &action(company_id)).await.unwrap();

        let kept = repository.find(company_id).await.unwrap().unwrap();
        assert_eq!(kept.address().state(), "SP");
    }

    #[sqlx::test(migrations = false)]
    async fn the_counters_of_a_new_series_change_until_its_first_note(pool: PgPool) {
        migrate(&pool).await;
        let repository = PgFiscalProfileRepository::new(pool.clone());
        let company_id = Uuid::now_v7();
        let mut stored = profile(company_id);
        stored.change(numbering(2, Some(11), Some(21))).unwrap();
        repository.save(&stored, &action(company_id)).await.unwrap();
        insert_note(&pool, company_id, 1, "homologation").await;
        insert_note(&pool, company_id, 1, "production").await;
        let homologation_only = CounterChanges {
            homologation: true,
            production: false,
        };

        stored.change(numbering(2, Some(31), Some(21))).unwrap();
        repository
            .save_update(&stored, homologation_only, &action(company_id))
            .await
            .unwrap();
        insert_note(&pool, company_id, 2, "homologation").await;
        stored.change(numbering(2, Some(41), Some(21))).unwrap();

        assert!(matches!(
            repository
                .save_update(&stored, homologation_only, &action(company_id))
                .await,
            Err(RepositoryError::Conflict(name)) if name == COUNTER_LOCKED_CONFLICT
        ));
        assert_eq!(
            repository.counter_locks(company_id).await.unwrap(),
            CounterLocks {
                homologation: true,
                production: false
            }
        );
        repository.save(&stored, &action(company_id)).await.unwrap();
        assert_eq!(
            repository
                .find(company_id)
                .await
                .unwrap()
                .unwrap()
                .next_number(),
            Some(31)
        );
    }

    #[sqlx::test(migrations = false)]
    async fn a_stale_save_after_a_series_change_keeps_the_new_series_and_counters(pool: PgPool) {
        migrate(&pool).await;
        let repository = PgFiscalProfileRepository::new(pool.clone());
        let company_id = Uuid::now_v7();
        let stale = profile(company_id);
        repository.save(&stale, &action(company_id)).await.unwrap();
        let mut changed = stale.clone();
        changed.change(numbering(2, None, Some(51))).unwrap();
        repository
            .save_update(
                &changed,
                CounterChanges {
                    homologation: true,
                    production: true,
                },
                &action(company_id),
            )
            .await
            .unwrap();

        let mut with_certificate = stale;
        with_certificate.set_certificate(certificate(90));
        repository
            .save(&with_certificate, &action(company_id))
            .await
            .unwrap();

        let found = repository.find(company_id).await.unwrap().unwrap();
        assert_eq!(
            (
                found.series(),
                found.next_number(),
                found.next_production_number()
            ),
            (Some(2), None, Some(51))
        );
        assert!(found.certificate().is_some());
    }

    #[sqlx::test(migrations = false)]
    async fn an_empty_counter_is_never_locked(pool: PgPool) {
        migrate(&pool).await;
        let repository = PgFiscalProfileRepository::new(pool.clone());
        let company_id = Uuid::now_v7();
        let mut stored = profile(company_id);
        stored.change(numbering(1, None, Some(5))).unwrap();
        repository.save(&stored, &action(company_id)).await.unwrap();
        insert_note(&pool, company_id, 1, "homologation").await;
        assert_eq!(
            repository.counter_locks(company_id).await.unwrap(),
            CounterLocks::default()
        );

        stored.change(numbering(1, Some(8), Some(5))).unwrap();
        repository
            .save_update(
                &stored,
                CounterChanges {
                    homologation: true,
                    production: false,
                },
                &action(company_id),
            )
            .await
            .unwrap();

        assert_eq!(
            repository
                .find(company_id)
                .await
                .unwrap()
                .unwrap()
                .next_number(),
            Some(8)
        );
    }

    #[sqlx::test(migrations = false)]
    async fn another_companys_notes_on_the_series_lock_no_counter(pool: PgPool) {
        migrate(&pool).await;
        let repository = PgFiscalProfileRepository::new(pool.clone());
        let company_id = Uuid::now_v7();
        let other = Uuid::now_v7();
        repository
            .save(&profile(company_id), &action(company_id))
            .await
            .unwrap();
        repository
            .save(&profile(other), &action(other))
            .await
            .unwrap();
        insert_note(&pool, other, 1, "homologation").await;

        assert_eq!(
            repository.counter_locks(company_id).await.unwrap(),
            CounterLocks::default()
        );
        assert!(repository.counter_locks(Uuid::now_v7()).await.unwrap() == CounterLocks::default());
    }

    #[sqlx::test(migrations = false)]
    async fn a_new_certificate_starts_its_warnings_over_and_the_old_expiry_is_never_warned_again(
        pool: PgPool,
    ) {
        migrate(&pool).await;
        let repository = PgFiscalProfileRepository::new(pool.clone());
        let company_id = Uuid::now_v7();
        let mut stored = profile(company_id);
        stored.set_certificate(certificate(20));
        repository.save(&stored, &action(company_id)).await.unwrap();
        let old_expiry = stored.certificate().unwrap().expires_at();
        let warned = expiry(&stored, Some(30));
        let event = EventEnvelope::new(
            &Caller::system(None),
            &CertificateExpiryDetected {
                company_id,
                company_name: "Boa Safra".to_string(),
                expires_at: old_expiry,
                days_left: 20,
            },
        );
        assert!(
            repository
                .warn(&warned, None, &event, &action(company_id))
                .await
                .unwrap()
        );

        let mut renewed = repository.find(company_id).await.unwrap().unwrap();
        renewed.set_certificate(Certificate::restore(CertificateRecord {
            pfx: sealed(b"another-pfx"),
            password: sealed(b"another-password"),
            owner: "CEREALISTA BOA SAFRA LTDA".to_string(),
            expires_at: shared_kernel::now() + chrono::TimeDelta::days(365),
            last_warned_days: None,
        }));
        repository
            .save(&renewed, &action(company_id))
            .await
            .unwrap();

        let found = repository.find(company_id).await.unwrap().unwrap();
        assert_eq!(found.certificate().unwrap().last_warned_days(), None);
        assert!(found.certificate().unwrap().expires_at() > old_expiry);
        let late = expiry(&stored, Some(15));
        assert!(
            !repository
                .warn(&late, Some(30), &event, &action(company_id))
                .await
                .unwrap()
        );
        assert!(
            !repository
                .warn(&warned, None, &event, &action(company_id))
                .await
                .unwrap()
        );
        assert_eq!(
            outbox_types(&pool)
                .await
                .iter()
                .filter(|kind| *kind == "CertificateExpiryDetected")
                .count(),
            1
        );
    }

    #[sqlx::test(migrations = false)]
    async fn the_database_refuses_a_warning_threshold_the_module_does_not_use(pool: PgPool) {
        migrate(&pool).await;
        let company_id = Uuid::now_v7();
        let repository = PgFiscalProfileRepository::new(pool.clone());
        let mut stored = profile(company_id);
        stored.set_certificate(certificate(20));
        repository.save(&stored, &action(company_id)).await.unwrap();

        let refused = sqlx::query(
            "UPDATE fiscal.certificates SET last_warned_days = 5 WHERE company_id = $1",
        )
        .bind(company_id)
        .execute(&pool)
        .await;

        assert!(refused.is_err());
    }

    #[sqlx::test(migrations = false)]
    async fn a_profile_update_never_rewrites_the_warnings_of_the_same_certificate(pool: PgPool) {
        migrate(&pool).await;
        let repository = PgFiscalProfileRepository::new(pool.clone());
        let company_id = Uuid::now_v7();
        let mut stored = profile(company_id);
        stored.set_certificate(certificate(20));
        repository.save(&stored, &action(company_id)).await.unwrap();
        let warned = expiry(&stored, Some(30));
        let event = EventEnvelope::new(
            &Caller::system(None),
            &CertificateExpiryDetected {
                company_id,
                company_name: "Boa Safra".to_string(),
                expires_at: stored.certificate().unwrap().expires_at(),
                days_left: 20,
            },
        );

        assert!(
            repository
                .warn(&warned, None, &event, &action(company_id))
                .await
                .unwrap()
        );
        assert!(
            !repository
                .warn(&warned, None, &event, &action(company_id))
                .await
                .unwrap()
        );
        repository.save(&stored, &action(company_id)).await.unwrap();

        let found = repository.find(company_id).await.unwrap().unwrap();
        assert_eq!(found.certificate().unwrap().last_warned_days(), Some(30));
        let types = outbox_types(&pool).await;
        assert_eq!(
            types
                .iter()
                .filter(|kind| *kind == "CertificateExpiryDetected")
                .count(),
            1
        );
    }
}
