use async_trait::async_trait;
use chrono::{DateTime, NaiveDate, Utc};
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Page, PageRequest, RepositoryError, outbox};
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use super::partner_tax_profile_repository::lock_profile;
use super::{conflict, corrupt};
use crate::application::repositories::traits::tax_rule_repository::{
    LAST_VERSION_CONFLICT, RULE_GONE, TaxRuleFilter, TaxRuleRepository, VERSION_GONE,
    VERSION_IN_USE_CONFLICT, VERSION_STALE_CONFLICT, VersionChange, VersionEdit,
};
use crate::enterprise::entities::tax_rule::{
    TaxRule, TaxRuleRecord, TaxRuleScope, TaxRuleVersion, TaxRuleVersionRecord, VersionData,
};
use crate::enterprise::value_objects::cfop::Cfop;
use crate::enterprise::value_objects::destination::Destination;
use crate::enterprise::value_objects::fiscal_operation::FiscalOperation;
use crate::enterprise::value_objects::ncm::Ncm;

macro_rules! select_rules {
    () => {
        "SELECT r.id AS rule_id, r.company_id AS rule_company_id, r.name AS rule_name,
                r.operation AS rule_operation, r.profile_id AS rule_profile_id,
                r.destination AS rule_destination, r.ncm AS rule_ncm,
                r.revision AS rule_revision, r.created_at AS rule_created_at,
                r.deleted_at AS rule_deleted_at,
                v.id AS version_id, v.company_id AS version_company_id,
                v.valid_from AS version_valid_from, v.nature AS version_nature,
                v.cfop AS version_cfop, v.taxes AS version_taxes,
                v.additional_info AS version_additional_info,
                v.created_at AS version_created_at,
                (SELECT min(n.valid_from) FROM fiscal.tax_rule_versions n
                 WHERE n.rule_id = r.id AND n.deleted_at IS NULL AND n.valid_from > $ON)
                  AS next_change_on
         FROM fiscal.tax_rules r
         LEFT JOIN LATERAL (
           SELECT w.id, w.company_id, w.valid_from, w.nature, w.cfop, w.taxes,
                  w.additional_info, w.created_at
           FROM fiscal.tax_rule_versions w
           WHERE w.rule_id = r.id AND w.deleted_at IS NULL
             AND (w.valid_from IS NULL OR w.valid_from <= $ON)
           ORDER BY w.valid_from DESC NULLS LAST
           LIMIT 1
         ) v ON TRUE"
    };
}

macro_rules! filter_rules {
    () => {
        " WHERE r.company_id = $1 AND r.deleted_at IS NULL
            AND ($2::text IS NULL OR r.operation = $2)
            AND ($3::uuid IS NULL OR r.profile_id = $3)
            AND ($4::text IS NULL OR r.destination = $4)
            AND ($5::text IS NULL OR r.ncm = $5)"
    };
}

macro_rules! select_versions {
    () => {
        "SELECT id, company_id, rule_id, valid_from, nature, cfop, taxes, additional_info,
                created_at, deleted_at
         FROM fiscal.tax_rule_versions"
    };
}

fn at(query: &str, on_parameter: &str) -> String {
    query.replace("$ON", on_parameter)
}

#[derive(sqlx::FromRow)]
struct TaxRuleRow {
    rule_id: Uuid,
    rule_company_id: Uuid,
    rule_name: String,
    rule_operation: String,
    rule_profile_id: Uuid,
    rule_destination: String,
    rule_ncm: Option<String>,
    rule_revision: i64,
    rule_created_at: DateTime<Utc>,
    rule_deleted_at: Option<DateTime<Utc>>,
    version_id: Option<Uuid>,
    version_company_id: Option<Uuid>,
    version_valid_from: Option<NaiveDate>,
    version_nature: Option<String>,
    version_cfop: Option<String>,
    version_taxes: Option<serde_json::Value>,
    version_additional_info: Option<String>,
    version_created_at: Option<DateTime<Utc>>,
    next_change_on: Option<NaiveDate>,
}

impl TaxRuleRow {
    fn into_rule(self) -> Result<TaxRule, RepositoryError> {
        let version = match (
            self.version_id,
            self.version_company_id,
            self.version_nature,
            self.version_cfop,
            self.version_taxes,
            self.version_created_at,
        ) {
            (
                Some(id),
                Some(company_id),
                Some(nature),
                Some(cfop),
                Some(taxes),
                Some(created_at),
            ) => Some(
                TaxRuleVersion::restore(TaxRuleVersionRecord {
                    id,
                    company_id,
                    rule_id: self.rule_id,
                    data: VersionData {
                        valid_from: self.version_valid_from,
                        nature,
                        cfop: Cfop::new(&cfop).map_err(corrupt)?,
                        taxes,
                        additional_info: self.version_additional_info,
                    },
                    created_at,
                    deleted_at: None,
                })
                .map_err(corrupt)?,
            ),
            _ => None,
        };
        TaxRule::restore(TaxRuleRecord {
            id: self.rule_id,
            company_id: self.rule_company_id,
            name: self.rule_name,
            scope: TaxRuleScope {
                operation: self
                    .rule_operation
                    .parse::<FiscalOperation>()
                    .map_err(corrupt)?,
                profile_id: self.rule_profile_id,
                destination: self
                    .rule_destination
                    .parse::<Destination>()
                    .map_err(corrupt)?,
                ncm: self
                    .rule_ncm
                    .as_deref()
                    .map(Ncm::new)
                    .transpose()
                    .map_err(corrupt)?,
            },
            revision: self.rule_revision,
            version,
            next_change_on: self.next_change_on,
            created_at: self.rule_created_at,
            deleted_at: self.rule_deleted_at,
        })
        .map_err(corrupt)
    }
}

#[derive(sqlx::FromRow)]
struct VersionRow {
    id: Uuid,
    company_id: Uuid,
    rule_id: Uuid,
    valid_from: Option<NaiveDate>,
    nature: String,
    cfop: String,
    taxes: serde_json::Value,
    additional_info: Option<String>,
    created_at: DateTime<Utc>,
    deleted_at: Option<DateTime<Utc>>,
}

impl VersionRow {
    fn into_version(self) -> Result<TaxRuleVersion, RepositoryError> {
        TaxRuleVersion::restore(TaxRuleVersionRecord {
            id: self.id,
            company_id: self.company_id,
            rule_id: self.rule_id,
            data: VersionData {
                valid_from: self.valid_from,
                nature: self.nature,
                cfop: Cfop::new(&self.cfop).map_err(corrupt)?,
                taxes: self.taxes,
                additional_info: self.additional_info,
            },
            created_at: self.created_at,
            deleted_at: self.deleted_at,
        })
        .map_err(corrupt)
    }
}

pub struct PgTaxRuleRepository {
    pool: PgPool,
}

impl PgTaxRuleRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

async fn lock_live_rule(
    conn: &mut PgConnection,
    company_id: Uuid,
    rule_id: Uuid,
) -> Result<(), RepositoryError> {
    let locked: Option<Uuid> = sqlx::query_scalar(
        "SELECT id FROM fiscal.tax_rules
         WHERE id = $1 AND company_id = $2 AND deleted_at IS NULL
         FOR UPDATE",
    )
    .bind(rule_id)
    .bind(company_id)
    .fetch_optional(&mut *conn)
    .await?;
    if locked.is_none() {
        return Err(conflict(RULE_GONE));
    }
    Ok(())
}

async fn lock_current(
    conn: &mut PgConnection,
    before: &TaxRuleVersion,
) -> Result<(), RepositoryError> {
    let locked = sqlx::query_as::<_, VersionRow>(concat!(
        select_versions!(),
        " WHERE company_id = $1 AND rule_id = $2 AND id = $3 AND deleted_at IS NULL
          FOR UPDATE"
    ))
    .bind(before.company_id())
    .bind(before.rule_id())
    .bind(before.id())
    .fetch_optional(&mut *conn)
    .await?
    .map(VersionRow::into_version)
    .transpose()?
    .ok_or_else(|| conflict(VERSION_GONE))?;
    if &locked != before {
        return Err(conflict(VERSION_STALE_CONFLICT));
    }
    Ok(())
}

async fn refuse_used(conn: &mut PgConnection, version_id: Uuid) -> Result<(), RepositoryError> {
    let used: bool = sqlx::query_scalar(
        "SELECT EXISTS (
           SELECT 1 FROM fiscal.issued_invoices WHERE tax_rule_version_id = $1)",
    )
    .bind(version_id)
    .fetch_one(&mut *conn)
    .await?;
    if used {
        return Err(conflict(VERSION_IN_USE_CONFLICT));
    }
    Ok(())
}

async fn bump(
    conn: &mut PgConnection,
    company_id: Uuid,
    rule_id: Uuid,
) -> Result<(), RepositoryError> {
    sqlx::query(
        "UPDATE fiscal.tax_rules SET revision = revision + 1 WHERE id = $1 AND company_id = $2",
    )
    .bind(rule_id)
    .bind(company_id)
    .execute(&mut *conn)
    .await?;
    Ok(())
}

async fn insert_version(
    conn: &mut PgConnection,
    version: &TaxRuleVersion,
) -> Result<(), RepositoryError> {
    sqlx::query(
        "INSERT INTO fiscal.tax_rule_versions
           (id, company_id, rule_id, valid_from, nature, cfop, taxes, additional_info,
            created_at, deleted_at)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)",
    )
    .bind(version.id())
    .bind(version.company_id())
    .bind(version.rule_id())
    .bind(version.valid_from())
    .bind(version.nature())
    .bind(version.cfop().as_str())
    .bind(version.taxes())
    .bind(version.additional_info())
    .bind(version.created_at())
    .bind(version.deleted_at())
    .execute(&mut *conn)
    .await?;
    Ok(())
}

async fn update_version(
    conn: &mut PgConnection,
    version: &TaxRuleVersion,
) -> Result<(), RepositoryError> {
    let updated = sqlx::query(
        "UPDATE fiscal.tax_rule_versions SET
           valid_from = $4, nature = $5, cfop = $6, taxes = $7, additional_info = $8,
           deleted_at = $9
         WHERE id = $1 AND rule_id = $2 AND company_id = $3 AND deleted_at IS NULL",
    )
    .bind(version.id())
    .bind(version.rule_id())
    .bind(version.company_id())
    .bind(version.valid_from())
    .bind(version.nature())
    .bind(version.cfop().as_str())
    .bind(version.taxes())
    .bind(version.additional_info())
    .bind(version.deleted_at())
    .execute(&mut *conn)
    .await?;
    if updated.rows_affected() != 1 {
        return Err(conflict("fiscal.tax_rule_versions"));
    }
    Ok(())
}

impl PgTaxRuleRepository {
    async fn rules(
        &self,
        query: &str,
        company_id: Uuid,
        id: Uuid,
        on: NaiveDate,
    ) -> Result<Option<TaxRule>, RepositoryError> {
        sqlx::query_as::<_, TaxRuleRow>(sqlx::AssertSqlSafe(query.to_string()))
            .bind(company_id)
            .bind(id)
            .bind(on)
            .fetch_optional(&self.pool)
            .await?
            .map(TaxRuleRow::into_rule)
            .transpose()
    }
}

#[async_trait]
impl TaxRuleRepository for PgTaxRuleRepository {
    async fn find_by_id(
        &self,
        company_id: Uuid,
        id: Uuid,
        on: NaiveDate,
    ) -> Result<Option<TaxRule>, RepositoryError> {
        let query = at(
            concat!(
                select_rules!(),
                " WHERE r.company_id = $1 AND r.id = $2 AND r.deleted_at IS NULL"
            ),
            "$3",
        );
        self.rules(&query, company_id, id, on).await
    }

    async fn find_any(
        &self,
        company_id: Uuid,
        id: Uuid,
        on: NaiveDate,
    ) -> Result<Option<TaxRule>, RepositoryError> {
        let query = at(
            concat!(select_rules!(), " WHERE r.company_id = $1 AND r.id = $2"),
            "$3",
        );
        self.rules(&query, company_id, id, on).await
    }

    async fn find_many(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
        on: NaiveDate,
    ) -> Result<Vec<TaxRule>, RepositoryError> {
        let query = at(
            concat!(
                select_rules!(),
                " WHERE r.company_id = $1 AND r.id = ANY($2)"
            ),
            "$3",
        );
        sqlx::query_as::<_, TaxRuleRow>(sqlx::AssertSqlSafe(query))
            .bind(company_id)
            .bind(ids)
            .bind(on)
            .fetch_all(&self.pool)
            .await?
            .into_iter()
            .map(TaxRuleRow::into_rule)
            .collect()
    }

    async fn find_with_version(
        &self,
        company_id: Uuid,
        version_id: Uuid,
    ) -> Result<Option<TaxRule>, RepositoryError> {
        let Some(version) = sqlx::query_as::<_, VersionRow>(concat!(
            select_versions!(),
            " WHERE company_id = $1 AND id = $2"
        ))
        .bind(company_id)
        .bind(version_id)
        .fetch_optional(&self.pool)
        .await?
        .map(VersionRow::into_version)
        .transpose()?
        else {
            return Ok(None);
        };
        let Some(rule) = self
            .find_any(company_id, version.rule_id(), Utc::now().date_naive())
            .await?
        else {
            return Ok(None);
        };
        TaxRule::restore(TaxRuleRecord {
            id: rule.id(),
            company_id: rule.company_id(),
            name: rule.name().to_string(),
            scope: rule.scope().clone(),
            revision: rule.revision(),
            version: Some(version),
            next_change_on: None,
            created_at: rule.created_at(),
            deleted_at: rule.deleted_at(),
        })
        .map(Some)
        .map_err(corrupt)
    }

    async fn list(
        &self,
        company_id: Uuid,
        filter: &TaxRuleFilter,
        page: &PageRequest,
        on: NaiveDate,
    ) -> Result<Page<TaxRule>, RepositoryError> {
        let operation = filter.operation.map(|operation| operation.as_str());
        let destination = filter.destination.map(|destination| destination.as_str());
        let ncm = filter.ncm.as_ref().map(Ncm::as_str);
        let query = at(
            concat!(
                select_rules!(),
                filter_rules!(),
                " ORDER BY r.created_at DESC, r.id DESC LIMIT $6 OFFSET $7"
            ),
            "$8",
        );
        let items = sqlx::query_as::<_, TaxRuleRow>(sqlx::AssertSqlSafe(query))
            .bind(company_id)
            .bind(operation)
            .bind(filter.profile_id)
            .bind(destination)
            .bind(ncm)
            .bind(page.limit())
            .bind(page.offset())
            .bind(on)
            .fetch_all(&self.pool)
            .await?
            .into_iter()
            .map(TaxRuleRow::into_rule)
            .collect::<Result<_, _>>()?;
        let total: i64 = sqlx::query_scalar(concat!(
            "SELECT count(*) FROM fiscal.tax_rules r",
            filter_rules!()
        ))
        .bind(company_id)
        .bind(operation)
        .bind(filter.profile_id)
        .bind(destination)
        .bind(ncm)
        .fetch_one(&self.pool)
        .await?;
        Ok(Page { items, total })
    }

    async fn of_scope(
        &self,
        company_id: Uuid,
        operation: FiscalOperation,
        profile_id: Uuid,
        destination: Destination,
        on: NaiveDate,
    ) -> Result<Vec<TaxRule>, RepositoryError> {
        let query = at(
            concat!(
                select_rules!(),
                " WHERE r.company_id = $1 AND r.operation = $2 AND r.profile_id = $3
                    AND r.destination = $4 AND r.deleted_at IS NULL AND v.id IS NOT NULL
                  ORDER BY r.ncm NULLS LAST, r.id"
            ),
            "$5",
        );
        sqlx::query_as::<_, TaxRuleRow>(sqlx::AssertSqlSafe(query))
            .bind(company_id)
            .bind(operation.as_str())
            .bind(profile_id)
            .bind(destination.as_str())
            .bind(on)
            .fetch_all(&self.pool)
            .await?
            .into_iter()
            .map(TaxRuleRow::into_rule)
            .collect()
    }

    async fn versions(
        &self,
        company_id: Uuid,
        rule_id: Uuid,
    ) -> Result<Vec<TaxRuleVersion>, RepositoryError> {
        sqlx::query_as::<_, VersionRow>(concat!(
            select_versions!(),
            " WHERE company_id = $1 AND rule_id = $2 AND deleted_at IS NULL
              ORDER BY valid_from NULLS FIRST, id"
        ))
        .bind(company_id)
        .bind(rule_id)
        .fetch_all(&self.pool)
        .await?
        .into_iter()
        .map(VersionRow::into_version)
        .collect()
    }

    async fn version(
        &self,
        company_id: Uuid,
        rule_id: Uuid,
        version_id: Uuid,
    ) -> Result<Option<TaxRuleVersion>, RepositoryError> {
        sqlx::query_as::<_, VersionRow>(concat!(
            select_versions!(),
            " WHERE company_id = $1 AND rule_id = $2 AND id = $3 AND deleted_at IS NULL"
        ))
        .bind(company_id)
        .bind(rule_id)
        .bind(version_id)
        .fetch_optional(&self.pool)
        .await?
        .map(VersionRow::into_version)
        .transpose()
    }

    async fn name_taken(
        &self,
        company_id: Uuid,
        name: &str,
        except: Option<Uuid>,
    ) -> Result<bool, RepositoryError> {
        Ok(sqlx::query_scalar(
            "SELECT EXISTS (
               SELECT 1 FROM fiscal.tax_rules
               WHERE company_id = $1 AND name = $2 AND deleted_at IS NULL
                 AND ($3::uuid IS NULL OR id <> $3))",
        )
        .bind(company_id)
        .bind(name)
        .bind(except)
        .fetch_one(&self.pool)
        .await?)
    }

    async fn scope_taken(
        &self,
        company_id: Uuid,
        scope: &TaxRuleScope,
        except: Option<Uuid>,
    ) -> Result<bool, RepositoryError> {
        Ok(sqlx::query_scalar(
            "SELECT EXISTS (
               SELECT 1 FROM fiscal.tax_rules
               WHERE company_id = $1 AND operation = $2 AND profile_id = $3 AND destination = $4
                 AND ncm IS NOT DISTINCT FROM $5 AND deleted_at IS NULL
                 AND ($6::uuid IS NULL OR id <> $6))",
        )
        .bind(company_id)
        .bind(scope.operation.as_str())
        .bind(scope.profile_id)
        .bind(scope.destination.as_str())
        .bind(scope.ncm.as_ref().map(Ncm::as_str))
        .bind(except)
        .fetch_one(&self.pool)
        .await?)
    }

    async fn register(
        &self,
        rule: &TaxRule,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        let mut tx = self.pool.begin().await?;
        lock_profile(&mut tx, rule.company_id(), rule.scope().profile_id).await?;
        sqlx::query(
            "INSERT INTO fiscal.tax_rules
               (id, company_id, name, operation, profile_id, destination, ncm, created_at,
                deleted_at)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)",
        )
        .bind(rule.id())
        .bind(rule.company_id())
        .bind(rule.name())
        .bind(rule.scope().operation.as_str())
        .bind(rule.scope().profile_id)
        .bind(rule.scope().destination.as_str())
        .bind(rule.scope().ncm.as_ref().map(Ncm::as_str))
        .bind(rule.created_at())
        .bind(rule.deleted_at())
        .execute(&mut *tx)
        .await?;
        if let Some(version) = rule.version() {
            insert_version(&mut tx, version).await?;
        }
        outbox::enqueue(&mut tx, action, &[]).await?;
        tx.commit().await?;
        Ok(())
    }

    async fn save(
        &self,
        rule: &TaxRule,
        version: Option<VersionEdit<'_>>,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        let mut tx = self.pool.begin().await?;
        lock_live_rule(&mut tx, rule.company_id(), rule.id()).await?;
        if !rule.is_removed() {
            lock_profile(&mut tx, rule.company_id(), rule.scope().profile_id).await?;
        }
        if let Some(VersionEdit { before, after }) = version {
            lock_current(&mut tx, before).await?;
            refuse_used(&mut tx, after.id()).await?;
            update_version(&mut tx, after).await?;
        }
        let updated = sqlx::query(
            "UPDATE fiscal.tax_rules SET
               name = $3, operation = $4, profile_id = $5, destination = $6, ncm = $7,
               deleted_at = $8, revision = revision + 1
             WHERE id = $1 AND company_id = $2 AND deleted_at IS NULL AND revision = $9",
        )
        .bind(rule.id())
        .bind(rule.company_id())
        .bind(rule.name())
        .bind(rule.scope().operation.as_str())
        .bind(rule.scope().profile_id)
        .bind(rule.scope().destination.as_str())
        .bind(rule.scope().ncm.as_ref().map(Ncm::as_str))
        .bind(rule.deleted_at())
        .bind(rule.revision())
        .execute(&mut *tx)
        .await?;
        if updated.rows_affected() != 1 {
            return Err(conflict("fiscal.tax_rules"));
        }
        outbox::enqueue(&mut tx, action, &[]).await?;
        tx.commit().await?;
        Ok(())
    }

    async fn change_version(
        &self,
        change: VersionChange<'_>,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        let mut tx = self.pool.begin().await?;
        let target = change.target();
        lock_live_rule(&mut tx, target.company_id(), target.rule_id()).await?;
        match change {
            VersionChange::Register(version) => insert_version(&mut tx, version).await?,
            VersionChange::Update {
                before,
                after: version,
            } => {
                lock_current(&mut tx, before).await?;
                refuse_used(&mut tx, version.id()).await?;
                update_version(&mut tx, version).await?;
            }
            VersionChange::Remove {
                before,
                after: version,
            } => {
                lock_current(&mut tx, before).await?;
                refuse_used(&mut tx, version.id()).await?;
                let others: i64 = sqlx::query_scalar(
                    "SELECT count(*) FROM fiscal.tax_rule_versions
                     WHERE rule_id = $1 AND company_id = $2 AND deleted_at IS NULL AND id <> $3",
                )
                .bind(version.rule_id())
                .bind(version.company_id())
                .bind(version.id())
                .fetch_one(&mut *tx)
                .await?;
                if others == 0 {
                    return Err(conflict(LAST_VERSION_CONFLICT));
                }
                update_version(&mut tx, version).await?;
            }
        }
        bump(&mut tx, target.company_id(), target.rule_id()).await?;
        outbox::enqueue(&mut tx, action, &[]).await?;
        tx.commit().await?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::application::repositories::traits::customer_tax_profile_repository::CustomerTaxProfileRepository;
    use crate::application::repositories::traits::invoice_repository::RULE_CHANGED_CONFLICT;
    use crate::application::usecases::fixtures::{
        COMPANY_CNPJ, FARMER_CPF, date, document, ready_profile,
    };
    use crate::application::usecases::fixtures::{rule_data, tax_profile, tax_rule};
    use crate::enterprise::entities::invoice::{Invoice, IssuedDraft};
    use crate::enterprise::entities::tax_rule::TaxRuleData;
    use crate::enterprise::value_objects::nfe_environment::NfeEnvironment;
    use crate::infra::database::customer_tax_profile_repository::PgCustomerTaxProfileRepository;
    use crate::infra::database::fiscal_profile_repository::PgFiscalProfileRepository;
    use crate::infra::database::invoice_repository::PgInvoiceRepository;
    use crate::infra::database::testing::{action, migrate};

    fn day(text: &str) -> NaiveDate {
        text.parse().unwrap()
    }

    async fn profile(pool: &PgPool, company_id: Uuid) -> Uuid {
        let profile = tax_profile(company_id, "Produtor");
        PgCustomerTaxProfileRepository::new(pool.clone())
            .register(&profile, &action(profile.id()))
            .await
            .unwrap();
        profile.id()
    }

    fn version_from(rule: &TaxRule, valid_from: Option<&str>, cfop: &str) -> TaxRuleVersion {
        TaxRuleVersion::new(
            rule.company_id(),
            rule.id(),
            VersionData {
                valid_from: valid_from.map(day),
                nature: "Venda de produção do estabelecimento".to_string(),
                cfop: Cfop::new(cfop).unwrap(),
                taxes: json!({ "accountant": cfop }),
                additional_info: None,
            },
        )
        .unwrap()
    }

    async fn stored(repository: &PgTaxRuleRepository, version: &TaxRuleVersion) -> TaxRuleVersion {
        repository
            .version(version.company_id(), version.rule_id(), version.id())
            .await
            .unwrap()
            .unwrap()
    }

    async fn read(repository: &PgTaxRuleRepository, rule: &TaxRule, on: &str) -> TaxRule {
        repository
            .of_scope(
                rule.company_id(),
                FiscalOperation::Sale,
                rule.scope().profile_id,
                Destination::InState,
                day(on),
            )
            .await
            .unwrap()
            .remove(0)
    }

    async fn revision(repository: &PgTaxRuleRepository, rule: &TaxRule) -> i64 {
        repository
            .find_by_id(rule.company_id(), rule.id(), day("2026-12-17"))
            .await
            .unwrap()
            .unwrap()
            .revision()
    }

    async fn registered(pool: &PgPool) -> (PgTaxRuleRepository, TaxRule) {
        migrate(pool).await;
        let repository = PgTaxRuleRepository::new(pool.clone());
        let company_id = Uuid::now_v7();
        let profile_id = profile(pool, company_id).await;
        let rule = tax_rule(company_id, profile_id, Destination::InState, None, "5101");
        repository
            .register(&rule, &action(rule.id()))
            .await
            .unwrap();
        (repository, rule)
    }

    #[sqlx::test(migrations = false)]
    async fn one_rule_per_scope_counting_no_ncm_as_a_scope_of_its_own(pool: PgPool) {
        migrate(&pool).await;
        let repository = PgTaxRuleRepository::new(pool.clone());
        let company_id = Uuid::now_v7();
        let profile_id = profile(&pool, company_id).await;
        let general = tax_rule(company_id, profile_id, Destination::InState, None, "5101");
        let corn = tax_rule(
            company_id,
            profile_id,
            Destination::InState,
            Some("10059010"),
            "5102",
        );
        for rule in [&general, &corn] {
            repository.register(rule, &action(rule.id())).await.unwrap();
        }
        let twin = TaxRule::new(
            company_id,
            TaxRuleData {
                name: "Outro nome".to_string(),
                ..rule_data(profile_id, Destination::InState, None, "5103")
            },
        )
        .unwrap();

        assert!(matches!(
            repository.register(&twin, &action(twin.id())).await,
            Err(RepositoryError::Conflict(constraint)) if constraint == "tax_rules_scope_key"
        ));
        let chosen = repository
            .of_scope(
                company_id,
                FiscalOperation::Sale,
                profile_id,
                Destination::InState,
                day("2026-12-17"),
            )
            .await
            .unwrap();
        assert_eq!(chosen.len(), 2);
        assert_eq!(
            TaxRule::choose(&chosen, &Ncm::new("10059010").unwrap())
                .unwrap()
                .id(),
            corn.id()
        );
    }

    #[sqlx::test(migrations = false)]
    async fn a_new_rule_keeps_its_content_in_its_first_version_under_the_rule_s_id(pool: PgPool) {
        let (repository, rule) = registered(&pool).await;

        let found = repository
            .find_by_id(rule.company_id(), rule.id(), day("2026-12-17"))
            .await
            .unwrap()
            .unwrap();
        assert_eq!(
            found.version().map(TaxRuleVersion::data),
            rule.version().map(TaxRuleVersion::data)
        );
        assert_eq!(found.version().unwrap().id(), rule.id());
        let legacy: (Option<String>, Option<String>) =
            sqlx::query_as("SELECT nature, cfop FROM fiscal.tax_rules WHERE id = $1")
                .bind(rule.id())
                .fetch_one(&pool)
                .await
                .unwrap();
        assert_eq!(legacy, (None, None));
        assert!(
            repository
                .find_by_id(Uuid::now_v7(), rule.id(), day("2026-12-17"))
                .await
                .unwrap()
                .is_none()
        );
    }

    #[sqlx::test(migrations = false)]
    async fn each_day_reads_the_latest_version_started_on_or_before_it(pool: PgPool) {
        let (repository, rule) = registered(&pool).await;
        let cbs = version_from(&rule, Some("2027-01-01"), "5102");
        let later = version_from(&rule, Some("2027-03-01"), "5103");
        for version in [&cbs, &later] {
            repository
                .change_version(VersionChange::Register(version), &action(rule.id()))
                .await
                .unwrap();
        }
        let before = read(&repository, &rule, "2026-12-31").await;
        assert_eq!(before.version().unwrap().cfop().as_str(), "5101");
        assert_eq!(before.next_change_on(), Some(day("2027-01-01")));
        assert_eq!(
            read(&repository, &rule, "2027-01-01")
                .await
                .version()
                .unwrap()
                .id(),
            cbs.id()
        );
        let after = read(&repository, &rule, "2027-05-10").await;
        assert_eq!(after.version().unwrap().id(), later.id());
        assert_eq!(after.next_change_on(), None);
        assert_eq!(
            repository
                .versions(rule.company_id(), rule.id())
                .await
                .unwrap()
                .len(),
            3
        );
    }

    #[sqlx::test(migrations = false)]
    async fn a_rule_whose_versions_all_start_later_is_not_chosen_yet(pool: PgPool) {
        migrate(&pool).await;
        let repository = PgTaxRuleRepository::new(pool.clone());
        let company_id = Uuid::now_v7();
        let profile_id = profile(&pool, company_id).await;
        let future = TaxRule::starting(
            company_id,
            rule_data(profile_id, Destination::InState, None, "5101"),
            Some(day("2027-01-01")),
        )
        .unwrap();
        repository
            .register(&future, &action(future.id()))
            .await
            .unwrap();

        let none = repository
            .of_scope(
                company_id,
                FiscalOperation::Sale,
                profile_id,
                Destination::InState,
                day("2026-12-31"),
            )
            .await
            .unwrap();
        let found = repository
            .find_by_id(company_id, future.id(), day("2026-12-31"))
            .await
            .unwrap()
            .unwrap();

        assert!(none.is_empty());
        assert!(found.version().is_none());
        assert_eq!(found.next_change_on(), Some(day("2027-01-01")));
    }

    #[sqlx::test(migrations = false)]
    async fn every_change_bumps_the_revision_and_dates_are_one_per_rule(pool: PgPool) {
        let (repository, rule) = registered(&pool).await;
        let registered = version_from(&rule, Some("2027-01-01"), "5102");

        repository
            .change_version(VersionChange::Register(&registered), &action(rule.id()))
            .await
            .unwrap();
        assert_eq!(revision(&repository, &rule).await, 1);
        let before = stored(&repository, &registered).await;
        let mut version = before.clone();
        let twin = version_from(&rule, Some("2027-01-01"), "5103");
        assert!(matches!(
            repository
                .change_version(VersionChange::Register(&twin), &action(rule.id()))
                .await,
            Err(RepositoryError::Conflict(name)) if name == "tax_rule_versions_date_key"
        ));
        version
            .change(VersionData {
                cfop: Cfop::new("5104").unwrap(),
                ..version.data()
            })
            .unwrap();
        repository
            .change_version(
                VersionChange::Update {
                    before: &before,
                    after: &version,
                },
                &action(rule.id()),
            )
            .await
            .unwrap();
        assert_eq!(revision(&repository, &rule).await, 2);
        let before = version.clone();
        version.remove();
        repository
            .change_version(
                VersionChange::Remove {
                    before: &before,
                    after: &version,
                },
                &action(rule.id()),
            )
            .await
            .unwrap();
        assert_eq!(revision(&repository, &rule).await, 3);
        let first = stored(&repository, rule.version().unwrap()).await;
        let mut only = first.clone();
        only.remove();
        assert!(matches!(
            repository
                .change_version(
                    VersionChange::Remove {
                        before: &first,
                        after: &only,
                    },
                    &action(rule.id()),
                )
                .await,
            Err(RepositoryError::Conflict(name)) if name == LAST_VERSION_CONFLICT
        ));
        assert_eq!(revision(&repository, &rule).await, 3);
    }

    async fn later_version(repository: &PgTaxRuleRepository, rule: &TaxRule) -> TaxRuleVersion {
        let later = version_from(rule, Some("2099-01-01"), "5102");
        repository
            .change_version(VersionChange::Register(&later), &action(rule.id()))
            .await
            .unwrap();
        stored(repository, &later).await
    }

    async fn version_row(pool: &PgPool, id: Uuid) -> (String, bool) {
        sqlx::query_as(
            "SELECT cfop, deleted_at IS NOT NULL FROM fiscal.tax_rule_versions WHERE id = $1",
        )
        .bind(id)
        .fetch_one(pool)
        .await
        .unwrap()
    }

    #[sqlx::test(migrations = false)]
    async fn a_remove_followed_by_a_stale_update_leaves_the_version_removed(pool: PgPool) {
        let (repository, rule) = registered(&pool).await;
        let read = later_version(&repository, &rule).await;
        let mut removed = read.clone();
        removed.remove();
        repository
            .change_version(
                VersionChange::Remove {
                    before: &read,
                    after: &removed,
                },
                &action(rule.id()),
            )
            .await
            .unwrap();
        let mut stale = read.clone();
        stale
            .change(VersionData {
                cfop: Cfop::new("5109").unwrap(),
                ..stale.data()
            })
            .unwrap();

        let refused = repository
            .change_version(
                VersionChange::Update {
                    before: &read,
                    after: &stale,
                },
                &action(rule.id()),
            )
            .await;

        assert!(matches!(
            refused,
            Err(RepositoryError::Conflict(name)) if name == VERSION_GONE
        ));
        assert_eq!(
            version_row(&pool, read.id()).await,
            ("5102".to_string(), true)
        );
        assert_eq!(revision(&repository, &rule).await, 2);
    }

    #[sqlx::test(migrations = false)]
    async fn a_stale_remove_after_an_edit_answers_conflict(pool: PgPool) {
        let (repository, rule) = registered(&pool).await;
        let read = later_version(&repository, &rule).await;
        let mut edited = read.clone();
        edited
            .change(VersionData {
                cfop: Cfop::new("5109").unwrap(),
                ..edited.data()
            })
            .unwrap();
        repository
            .change_version(
                VersionChange::Update {
                    before: &read,
                    after: &edited,
                },
                &action(rule.id()),
            )
            .await
            .unwrap();
        let mut stale = read.clone();
        stale.remove();

        let refused = repository
            .change_version(
                VersionChange::Remove {
                    before: &read,
                    after: &stale,
                },
                &action(rule.id()),
            )
            .await;

        assert!(matches!(
            refused,
            Err(RepositoryError::Conflict(name)) if name == VERSION_STALE_CONFLICT
        ));
        assert_eq!(
            version_row(&pool, read.id()).await,
            ("5109".to_string(), false)
        );
        assert_eq!(revision(&repository, &rule).await, 2);
    }

    #[sqlx::test(migrations = false)]
    async fn a_stale_rule_patch_after_a_version_edit_answers_conflict(pool: PgPool) {
        let (repository, rule) = registered(&pool).await;
        let read = stored(&repository, rule.version().unwrap()).await;
        let mut edited = read.clone();
        edited
            .change(VersionData {
                cfop: Cfop::new("5109").unwrap(),
                ..edited.data()
            })
            .unwrap();
        repository
            .change_version(
                VersionChange::Update {
                    before: &read,
                    after: &edited,
                },
                &action(rule.id()),
            )
            .await
            .unwrap();
        let mut stale = read.clone();
        stale
            .change(VersionData {
                nature: "Venda de mercadoria".to_string(),
                ..stale.data()
            })
            .unwrap();

        let refused = repository
            .save(
                &rule,
                Some(VersionEdit {
                    before: &read,
                    after: &stale,
                }),
                &action(rule.id()),
            )
            .await;

        assert!(matches!(
            refused,
            Err(RepositoryError::Conflict(name)) if name == VERSION_STALE_CONFLICT
        ));
        assert_eq!(
            version_row(&pool, read.id()).await,
            ("5109".to_string(), false)
        );
        assert_eq!(revision(&repository, &rule).await, 1);
    }

    #[sqlx::test(migrations = false)]
    async fn a_rule_patch_on_a_removed_version_answers_not_found(pool: PgPool) {
        let (repository, rule) = registered(&pool).await;
        let later = later_version(&repository, &rule).await;
        let read = stored(&repository, rule.version().unwrap()).await;
        let mut removed = read.clone();
        removed.remove();
        repository
            .change_version(
                VersionChange::Remove {
                    before: &read,
                    after: &removed,
                },
                &action(rule.id()),
            )
            .await
            .unwrap();
        let mut stale = read.clone();
        stale
            .change(VersionData {
                cfop: Cfop::new("5109").unwrap(),
                ..stale.data()
            })
            .unwrap();

        let refused = repository
            .save(
                &rule,
                Some(VersionEdit {
                    before: &read,
                    after: &stale,
                }),
                &action(rule.id()),
            )
            .await;

        assert!(matches!(
            refused,
            Err(RepositoryError::Conflict(name)) if name == VERSION_GONE
        ));
        assert!(version_row(&pool, read.id()).await.1);
        assert_eq!(
            version_row(&pool, later.id()).await,
            ("5102".to_string(), false)
        );
    }

    async fn rule_row(pool: &PgPool, id: Uuid) -> (String, bool, i64) {
        sqlx::query_as(
            "SELECT name, deleted_at IS NOT NULL, revision FROM fiscal.tax_rules WHERE id = $1",
        )
        .bind(id)
        .fetch_one(pool)
        .await
        .unwrap()
    }

    #[sqlx::test(migrations = false)]
    async fn a_rule_patch_after_a_concurrent_remove_leaves_the_rule_removed(pool: PgPool) {
        let (repository, rule) = registered(&pool).await;
        let mut edited = rule.clone();
        let mut removed = rule.clone();
        removed.remove();
        repository
            .save(&removed, None, &action(rule.id()))
            .await
            .unwrap();
        edited
            .rename("Venda renomeada", rule.scope().clone())
            .unwrap();

        let refused = repository.save(&edited, None, &action(rule.id())).await;

        assert!(matches!(
            refused,
            Err(RepositoryError::Conflict(name)) if name == RULE_GONE
        ));
        let (name, gone, revision) = rule_row(&pool, rule.id()).await;
        assert_eq!(name, rule.name());
        assert!(gone);
        assert_eq!(revision, 1);
    }

    #[sqlx::test(migrations = false)]
    async fn a_rule_patch_built_from_an_older_revision_answers_conflict(pool: PgPool) {
        let (repository, rule) = registered(&pool).await;
        later_version(&repository, &rule).await;
        let mut stale = rule.clone();
        stale
            .rename("Venda renomeada", rule.scope().clone())
            .unwrap();

        let refused = repository.save(&stale, None, &action(rule.id())).await;

        assert!(matches!(
            refused,
            Err(RepositoryError::Conflict(name)) if name == "fiscal.tax_rules"
        ));
        let (name, gone, revision) = rule_row(&pool, rule.id()).await;
        assert_eq!(name, rule.name());
        assert!(!gone);
        assert_eq!(revision, 1);
    }

    #[sqlx::test(migrations = false)]
    async fn a_version_of_a_removed_rule_is_neither_added_nor_changed(pool: PgPool) {
        let (repository, rule) = registered(&pool).await;
        let read = later_version(&repository, &rule).await;
        let mut rule = repository
            .find_by_id(rule.company_id(), rule.id(), day("2026-12-17"))
            .await
            .unwrap()
            .unwrap();
        rule.remove();
        repository
            .save(&rule, None, &action(rule.id()))
            .await
            .unwrap();
        let mut removed = read.clone();
        removed.remove();
        let another = version_from(&rule, Some("2099-02-01"), "5103");

        let added = repository
            .change_version(VersionChange::Register(&another), &action(rule.id()))
            .await;
        let gone = repository
            .change_version(
                VersionChange::Remove {
                    before: &read,
                    after: &removed,
                },
                &action(rule.id()),
            )
            .await;

        for result in [added, gone] {
            assert!(matches!(
                result,
                Err(RepositoryError::Conflict(name)) if name == RULE_GONE
            ));
        }
        assert_eq!(
            version_row(&pool, read.id()).await,
            ("5102".to_string(), false)
        );
    }

    #[sqlx::test(migrations = false)]
    async fn a_version_of_another_rule_or_company_is_not_found(pool: PgPool) {
        let (repository, rule) = registered(&pool).await;
        let version_id = rule.version().unwrap().id();

        assert!(
            repository
                .version(rule.company_id(), rule.id(), version_id)
                .await
                .unwrap()
                .is_some()
        );
        assert!(
            repository
                .version(Uuid::now_v7(), rule.id(), version_id)
                .await
                .unwrap()
                .is_none()
        );
        assert!(
            repository
                .version(rule.company_id(), Uuid::now_v7(), version_id)
                .await
                .unwrap()
                .is_none()
        );
        assert!(
            repository
                .find_with_version(Uuid::now_v7(), version_id)
                .await
                .unwrap()
                .is_none()
        );
    }

    #[sqlx::test(migrations = false)]
    async fn removing_a_rule_frees_its_scope_and_keeps_it_readable_among_the_removed(pool: PgPool) {
        let (repository, mut rule) = registered(&pool).await;

        rule.remove();
        repository
            .save(&rule, None, &action(rule.id()))
            .await
            .unwrap();

        assert!(
            repository
                .find_by_id(rule.company_id(), rule.id(), day("2026-12-17"))
                .await
                .unwrap()
                .is_none()
        );
        let removed = repository
            .find_any(rule.company_id(), rule.id(), day("2026-12-17"))
            .await
            .unwrap()
            .unwrap();
        assert!(removed.is_removed());
        assert_eq!(removed.version().unwrap().id(), rule.id());
        let again = tax_rule(
            rule.company_id(),
            rule.scope().profile_id,
            Destination::InState,
            None,
            "5101",
        );
        repository
            .register(&again, &action(again.id()))
            .await
            .unwrap();
    }

    #[sqlx::test(migrations = false)]
    async fn a_rule_for_a_removed_profile_is_a_conflict(pool: PgPool) {
        migrate(&pool).await;
        let repository = PgTaxRuleRepository::new(pool.clone());
        let company_id = Uuid::now_v7();
        let rule = tax_rule(
            company_id,
            Uuid::now_v7(),
            Destination::InState,
            None,
            "5101",
        );

        assert!(matches!(
            repository.register(&rule, &action(rule.id())).await,
            Err(RepositoryError::Conflict(_))
        ));
    }

    async fn note_with(pool: &PgPool, rule: &TaxRule, revision: i64) -> (Invoice, RepositoryError) {
        use crate::application::repositories::traits::fiscal_profile_repository::FiscalProfileRepository;
        use crate::application::repositories::traits::invoice_repository::InvoiceRepository;
        PgFiscalProfileRepository::new(pool.clone())
            .save(
                &ready_profile(rule.company_id()),
                &action(rule.company_id()),
            )
            .await
            .unwrap();
        let note = Invoice::issued(IssuedDraft {
            company_id: rule.company_id(),
            number: 1,
            series: 1,
            issuer_document: document(COMPANY_CNPJ),
            issuer_name: "Cerealista Boa Safra Ltda".to_string(),
            recipient_document: document(FARMER_CPF),
            issued_on: date("2026-10-15"),
            total: 100,
            sale_id: Uuid::now_v7(),
            environment: NfeEnvironment::Homologation,
            tax_rule_id: rule.id(),
            additional_info: None,
        })
        .unwrap()
        .with_rule_version(rule.version().unwrap().id(), revision);
        let error = PgInvoiceRepository::new(pool.clone())
            .register_issued(&note, 1, &action(note.id()))
            .await
            .err()
            .unwrap_or(RepositoryError::Conflict("none".to_string()));
        (note, error)
    }

    #[sqlx::test(migrations = false)]
    async fn an_issue_built_from_an_older_revision_of_its_rule_numbers_nothing(pool: PgPool) {
        use crate::application::repositories::traits::fiscal_profile_repository::FiscalProfileRepository;
        let (repository, rule) = registered(&pool).await;
        let later = version_from(&rule, Some("2099-01-01"), "5102");
        repository
            .change_version(VersionChange::Register(&later), &action(rule.id()))
            .await
            .unwrap();

        let (_, error) = note_with(&pool, &rule, 0).await;

        assert!(matches!(
            error,
            RepositoryError::Conflict(name) if name == RULE_CHANGED_CONFLICT
        ));
        let profile = PgFiscalProfileRepository::new(pool.clone())
            .find(rule.company_id())
            .await
            .unwrap()
            .unwrap();
        assert_eq!(profile.next_number(), Some(1));
        let notes: i64 = sqlx::query_scalar("SELECT count(*) FROM fiscal.invoices")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(notes, 0);
    }

    const WAIT: std::time::Duration = std::time::Duration::from_millis(300);

    #[sqlx::test(migrations = false)]
    async fn an_edit_waits_for_an_issue_holding_the_rule_and_then_goes_on(pool: PgPool) {
        let (repository, rule) = registered(&pool).await;
        let mut holder = pool.begin().await.unwrap();
        sqlx::query("SELECT id FROM fiscal.tax_rules WHERE id = $1 FOR SHARE")
            .bind(rule.id())
            .fetch_one(&mut *holder)
            .await
            .unwrap();
        let later = version_from(&rule, Some("2099-01-01"), "5102");
        let action = action(rule.id());
        let mut edit = tokio::spawn({
            let repository = PgTaxRuleRepository::new(pool.clone());
            async move {
                repository
                    .change_version(VersionChange::Register(&later), &action)
                    .await
            }
        });

        assert!(tokio::time::timeout(WAIT, &mut edit).await.is_err());
        assert_eq!(revision(&repository, &rule).await, 0);
        holder.commit().await.unwrap();

        edit.await.unwrap().unwrap();
        assert_eq!(revision(&repository, &rule).await, 1);
    }

    #[sqlx::test(migrations = false)]
    async fn an_issue_waits_for_an_edit_holding_the_rule_then_sees_its_revision_and_numbers_nothing(
        pool: PgPool,
    ) {
        let (_, rule) = registered(&pool).await;
        let mut editor = pool.begin().await.unwrap();
        sqlx::query("SELECT id FROM fiscal.tax_rules WHERE id = $1 FOR UPDATE")
            .bind(rule.id())
            .fetch_one(&mut *editor)
            .await
            .unwrap();
        let mut issue = tokio::spawn({
            let (pool, rule) = (pool.clone(), rule.clone());
            async move { note_with(&pool, &rule, 0).await.1 }
        });

        assert!(tokio::time::timeout(WAIT, &mut issue).await.is_err());
        sqlx::query("UPDATE fiscal.tax_rules SET revision = revision + 1 WHERE id = $1")
            .bind(rule.id())
            .execute(&mut *editor)
            .await
            .unwrap();
        editor.commit().await.unwrap();

        assert!(matches!(
            issue.await.unwrap(),
            RepositoryError::Conflict(name) if name == RULE_CHANGED_CONFLICT
        ));
        let notes: i64 = sqlx::query_scalar("SELECT count(*) FROM fiscal.invoices")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(notes, 0);
    }

    #[sqlx::test(migrations = false)]
    async fn a_version_a_note_used_is_never_changed_and_the_note_keeps_it(pool: PgPool) {
        let (repository, rule) = registered(&pool).await;
        let (note, error) = note_with(&pool, &rule, 0).await;
        assert!(matches!(error, RepositoryError::Conflict(name) if name == "none"));

        let read = stored(&repository, rule.version().unwrap()).await;
        let mut version = read.clone();
        version
            .change(VersionData {
                cfop: Cfop::new("5109").unwrap(),
                ..version.data()
            })
            .unwrap();
        let edited = repository
            .save(
                &rule,
                Some(VersionEdit {
                    before: &read,
                    after: &version,
                }),
                &action(rule.id()),
            )
            .await;
        let before = stored(&repository, &version).await;
        let mut removed = before.clone();
        removed.remove();
        let gone = repository
            .change_version(
                VersionChange::Remove {
                    before: &before,
                    after: &removed,
                },
                &action(rule.id()),
            )
            .await;

        for result in [edited, gone] {
            assert!(matches!(
                result,
                Err(RepositoryError::Conflict(name)) if name == VERSION_IN_USE_CONFLICT
            ));
        }
        let stored: (Uuid, String) = sqlx::query_as(
            "SELECT s.tax_rule_version_id, v.cfop
             FROM fiscal.issued_invoices s
             JOIN fiscal.tax_rule_versions v ON v.id = s.tax_rule_version_id
             WHERE s.invoice_id = $1",
        )
        .bind(note.id())
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(stored, (rule.id(), "5101".to_string()));
    }

    const T1_VERSION: i64 = 20_261_216_190_000;
    const T1_DOWN: &str =
        include_str!("../../../migrations/20261216190000_add_tax_rule_versions.down.sql");

    const EMPTY_START_VERSION: i64 = 20_261_217_100_000;
    const EMPTY_START_DOWN: &str =
        include_str!("../../../migrations/20261217100000_profile_numbering_starts_empty.down.sql");

    async fn revert_t1(pool: &PgPool) -> sqlx::Result<()> {
        let mut tx = pool.begin().await?;
        sqlx::raw_sql(EMPTY_START_DOWN).execute(&mut *tx).await?;
        sqlx::query("DELETE FROM fiscal._sqlx_migrations WHERE version = $1")
            .bind(EMPTY_START_VERSION)
            .execute(&mut *tx)
            .await?;
        sqlx::raw_sql(T1_DOWN).execute(&mut *tx).await?;
        sqlx::query("DELETE FROM fiscal._sqlx_migrations WHERE version = $1")
            .bind(T1_VERSION)
            .execute(&mut *tx)
            .await?;
        tx.commit().await
    }

    #[sqlx::test(migrations = false)]
    async fn t1_turns_each_rule_into_its_first_version_and_points_each_note_at_it(pool: PgPool) {
        migrate(&pool).await;
        revert_t1(&pool).await.unwrap();
        let company_id = Uuid::now_v7();
        let profile_id = profile(&pool, company_id).await;
        let (rule_id, note_id) = (Uuid::now_v7(), Uuid::now_v7());
        sqlx::raw_sql(sqlx::AssertSqlSafe(format!(
            "INSERT INTO fiscal.tax_rules
               (id, company_id, name, operation, profile_id, destination, nature, cfop, taxes,
                additional_info, created_at)
             VALUES ('{rule_id}', '{company_id}', 'Venda', 'sale', '{profile_id}', 'in_state',
                     'Venda de produção', '5101', '{{\"cst\": \"41\"}}', NULL, now());
             INSERT INTO fiscal.invoices
               (id, company_id, direction, kind, number, series, issuer_document, issuer_name,
                issued_on, total, created_at, environment)
             VALUES ('{note_id}', '{company_id}', 'issued', 'nfe', '1', '1', '11222333000181',
                     'X', CURRENT_DATE, 0, now(), 'homologation');
             INSERT INTO fiscal.issued_invoices
               (invoice_id, sale_id, status, environment, tax_rule_id, processing_since)
             VALUES ('{note_id}', '{}', 'authorized', 'homologation', '{rule_id}', now());",
            Uuid::now_v7()
        )))
        .execute(&pool)
        .await
        .unwrap();

        crate::migrate(&pool).await.unwrap();

        let repository = PgTaxRuleRepository::new(pool.clone());
        let rule = repository
            .find_by_id(company_id, rule_id, day("2026-12-17"))
            .await
            .unwrap()
            .unwrap();
        let version = rule.version().unwrap();
        assert_eq!(version.id(), rule_id);
        assert_eq!(version.valid_from(), None);
        assert_eq!(version.nature(), "Venda de produção");
        assert_eq!(version.taxes(), &json!({ "cst": "41" }));
        assert_eq!(rule.revision(), 0);
        let used: Uuid = sqlx::query_scalar(
            "SELECT tax_rule_version_id FROM fiscal.issued_invoices WHERE invoice_id = $1",
        )
        .bind(note_id)
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(used, rule_id);
    }

    #[sqlx::test(migrations = false)]
    async fn t1_keeps_a_removed_rule_readable_through_the_version_its_note_stored(pool: PgPool) {
        migrate(&pool).await;
        revert_t1(&pool).await.unwrap();
        let company_id = Uuid::now_v7();
        let profile_id = profile(&pool, company_id).await;
        let (rule_id, note_id) = (Uuid::now_v7(), Uuid::now_v7());
        sqlx::raw_sql(sqlx::AssertSqlSafe(format!(
            "INSERT INTO fiscal.tax_rules
               (id, company_id, name, operation, profile_id, destination, nature, cfop, taxes,
                additional_info, created_at, deleted_at)
             VALUES ('{rule_id}', '{company_id}', 'Venda', 'sale', '{profile_id}', 'in_state',
                     'Venda de produção', '5101', '{{}}', 'Texto', now(), now());
             INSERT INTO fiscal.invoices
               (id, company_id, direction, kind, number, series, issuer_document, issuer_name,
                issued_on, total, created_at, environment)
             VALUES ('{note_id}', '{company_id}', 'issued', 'nfe', '1', '1', '11222333000181',
                     'X', CURRENT_DATE, 0, now(), 'homologation');
             INSERT INTO fiscal.issued_invoices
               (invoice_id, sale_id, status, environment, tax_rule_id, processing_since)
             VALUES ('{note_id}', '{}', 'processing', 'homologation', '{rule_id}', now());",
            Uuid::now_v7()
        )))
        .execute(&pool)
        .await
        .unwrap();

        crate::migrate(&pool).await.unwrap();

        let repository = PgTaxRuleRepository::new(pool.clone());
        let rule = repository
            .find_with_version(company_id, rule_id)
            .await
            .unwrap()
            .unwrap();
        assert!(rule.is_removed());
        assert_eq!(rule.version().unwrap().additional_info(), Some("Texto"));
        assert!(
            repository
                .find_with_version(Uuid::now_v7(), rule_id)
                .await
                .unwrap()
                .is_none()
        );
        let refused = repository
            .change_version(
                VersionChange::Update {
                    before: rule.version().unwrap(),
                    after: rule.version().unwrap(),
                },
                &action(rule_id),
            )
            .await;
        assert!(matches!(
            refused,
            Err(RepositoryError::Conflict(name)) if name == RULE_GONE
        ));
    }

    #[sqlx::test(migrations = false)]
    async fn t1_cannot_be_reverted_while_a_rule_has_a_second_version(pool: PgPool) {
        migrate(&pool).await;
        revert_t1(&pool).await.unwrap();
        let company_id = Uuid::now_v7();
        let profile_id = profile(&pool, company_id).await;
        let rule_id = Uuid::now_v7();
        sqlx::raw_sql(sqlx::AssertSqlSafe(format!(
            "INSERT INTO fiscal.tax_rules
               (id, company_id, name, operation, profile_id, destination, nature, cfop, taxes,
                additional_info, created_at)
             VALUES ('{rule_id}', '{company_id}', 'Venda', 'sale', '{profile_id}', 'in_state',
                     'Venda de produção do estabelecimento', '5101', '{{}}', NULL, now());"
        )))
        .execute(&pool)
        .await
        .unwrap();
        crate::migrate(&pool).await.unwrap();
        let repository = PgTaxRuleRepository::new(pool.clone());
        let rule = repository
            .find_by_id(company_id, rule_id, day("2026-12-17"))
            .await
            .unwrap()
            .unwrap();
        later_version(&repository, &rule).await;

        let refused = revert_t1(&pool).await;

        assert!(
            refused.as_ref().is_err_and(|error| {
                let message = error.to_string();
                message.contains("2 versions") && message.contains("T1 cannot be reverted")
            }),
            "{refused:?}"
        );
        let versions: i64 =
            sqlx::query_scalar("SELECT count(*) FROM fiscal.tax_rule_versions WHERE rule_id = $1")
                .bind(rule_id)
                .fetch_one(&pool)
                .await
                .unwrap();
        assert_eq!(versions, 2);
    }

    #[sqlx::test(migrations = false)]
    async fn t1_cannot_be_reverted_once_a_rule_was_registered_without_legacy_content(pool: PgPool) {
        let (_, _) = registered(&pool).await;

        let refused = revert_t1(&pool).await;

        assert!(
            refused
                .as_ref()
                .is_err_and(|error| error.to_string().contains("T1 cannot be reverted")),
            "{refused:?}"
        );
    }
}
