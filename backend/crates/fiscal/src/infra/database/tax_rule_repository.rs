use async_trait::async_trait;
use chrono::{DateTime, Utc};
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Page, PageRequest, RepositoryError, outbox};
use sqlx::PgPool;
use uuid::Uuid;

use super::partner_tax_profile_repository::lock_profile;
use super::{conflict, corrupt};
use crate::application::repositories::traits::tax_rule_repository::{
    TaxRuleFilter, TaxRuleRepository,
};
use crate::enterprise::entities::tax_rule::{TaxRule, TaxRuleData, TaxRuleRecord, TaxRuleScope};
use crate::enterprise::value_objects::cfop::Cfop;
use crate::enterprise::value_objects::destination::Destination;
use crate::enterprise::value_objects::fiscal_operation::FiscalOperation;
use crate::enterprise::value_objects::ncm::Ncm;

macro_rules! select_rules {
    () => {
        "SELECT id, company_id, name, operation, profile_id, destination, ncm, nature, cfop,
                taxes, additional_info, created_at, deleted_at
         FROM fiscal.tax_rules"
    };
}

macro_rules! filter_rules {
    () => {
        " WHERE company_id = $1 AND deleted_at IS NULL
            AND ($2::text IS NULL OR operation = $2)
            AND ($3::uuid IS NULL OR profile_id = $3)
            AND ($4::text IS NULL OR destination = $4)
            AND ($5::text IS NULL OR ncm = $5)"
    };
}

#[derive(sqlx::FromRow)]
struct TaxRuleRow {
    id: Uuid,
    company_id: Uuid,
    name: String,
    operation: String,
    profile_id: Uuid,
    destination: String,
    ncm: Option<String>,
    nature: String,
    cfop: String,
    taxes: serde_json::Value,
    additional_info: Option<String>,
    created_at: DateTime<Utc>,
    deleted_at: Option<DateTime<Utc>>,
}

impl TaxRuleRow {
    fn into_rule(self) -> Result<TaxRule, RepositoryError> {
        TaxRule::restore(TaxRuleRecord {
            id: self.id,
            company_id: self.company_id,
            data: TaxRuleData {
                name: self.name,
                scope: TaxRuleScope {
                    operation: self.operation.parse::<FiscalOperation>().map_err(corrupt)?,
                    profile_id: self.profile_id,
                    destination: self.destination.parse::<Destination>().map_err(corrupt)?,
                    ncm: self
                        .ncm
                        .as_deref()
                        .map(Ncm::new)
                        .transpose()
                        .map_err(corrupt)?,
                },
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

#[async_trait]
impl TaxRuleRepository for PgTaxRuleRepository {
    async fn find_by_id(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<TaxRule>, RepositoryError> {
        sqlx::query_as::<_, TaxRuleRow>(concat!(
            select_rules!(),
            " WHERE company_id = $1 AND id = $2 AND deleted_at IS NULL"
        ))
        .bind(company_id)
        .bind(id)
        .fetch_optional(&self.pool)
        .await?
        .map(TaxRuleRow::into_rule)
        .transpose()
    }

    async fn find_many(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<Vec<TaxRule>, RepositoryError> {
        sqlx::query_as::<_, TaxRuleRow>(concat!(
            select_rules!(),
            " WHERE company_id = $1 AND id = ANY($2)"
        ))
        .bind(company_id)
        .bind(ids)
        .fetch_all(&self.pool)
        .await?
        .into_iter()
        .map(TaxRuleRow::into_rule)
        .collect()
    }

    async fn list(
        &self,
        company_id: Uuid,
        filter: &TaxRuleFilter,
        page: &PageRequest,
    ) -> Result<Page<TaxRule>, RepositoryError> {
        let operation = filter.operation.map(|operation| operation.as_str());
        let destination = filter.destination.map(|destination| destination.as_str());
        let ncm = filter.ncm.as_ref().map(Ncm::as_str);
        let items = sqlx::query_as::<_, TaxRuleRow>(concat!(
            select_rules!(),
            filter_rules!(),
            " ORDER BY created_at DESC, id DESC LIMIT $6 OFFSET $7"
        ))
        .bind(company_id)
        .bind(operation)
        .bind(filter.profile_id)
        .bind(destination)
        .bind(ncm)
        .bind(page.limit())
        .bind(page.offset())
        .fetch_all(&self.pool)
        .await?
        .into_iter()
        .map(TaxRuleRow::into_rule)
        .collect::<Result<_, _>>()?;
        let total: i64 = sqlx::query_scalar(concat!(
            "SELECT count(*) FROM fiscal.tax_rules",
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
    ) -> Result<Vec<TaxRule>, RepositoryError> {
        sqlx::query_as::<_, TaxRuleRow>(concat!(
            select_rules!(),
            " WHERE company_id = $1 AND operation = $2 AND profile_id = $3 AND destination = $4
                AND deleted_at IS NULL
              ORDER BY ncm NULLS LAST, id"
        ))
        .bind(company_id)
        .bind(operation.as_str())
        .bind(profile_id)
        .bind(destination.as_str())
        .fetch_all(&self.pool)
        .await?
        .into_iter()
        .map(TaxRuleRow::into_rule)
        .collect()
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
               (id, company_id, name, operation, profile_id, destination, ncm, nature, cfop, taxes,
                additional_info, created_at, deleted_at)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13)",
        )
        .bind(rule.id())
        .bind(rule.company_id())
        .bind(rule.name())
        .bind(rule.scope().operation.as_str())
        .bind(rule.scope().profile_id)
        .bind(rule.scope().destination.as_str())
        .bind(rule.scope().ncm.as_ref().map(Ncm::as_str))
        .bind(rule.nature())
        .bind(rule.cfop().as_str())
        .bind(rule.taxes())
        .bind(rule.additional_info())
        .bind(rule.created_at())
        .bind(rule.deleted_at())
        .execute(&mut *tx)
        .await?;
        outbox::enqueue(&mut tx, action, &[]).await?;
        tx.commit().await?;
        Ok(())
    }

    async fn save(&self, rule: &TaxRule, action: &ActionPerformed) -> Result<(), RepositoryError> {
        let mut tx = self.pool.begin().await?;
        if !rule.is_removed() {
            lock_profile(&mut tx, rule.company_id(), rule.scope().profile_id).await?;
        }
        let updated = sqlx::query(
            "UPDATE fiscal.tax_rules SET
               name = $3, operation = $4, profile_id = $5, destination = $6, ncm = $7, nature = $8,
               cfop = $9, taxes = $10, additional_info = $11, deleted_at = $12
             WHERE id = $1 AND company_id = $2",
        )
        .bind(rule.id())
        .bind(rule.company_id())
        .bind(rule.name())
        .bind(rule.scope().operation.as_str())
        .bind(rule.scope().profile_id)
        .bind(rule.scope().destination.as_str())
        .bind(rule.scope().ncm.as_ref().map(Ncm::as_str))
        .bind(rule.nature())
        .bind(rule.cfop().as_str())
        .bind(rule.taxes())
        .bind(rule.additional_info())
        .bind(rule.deleted_at())
        .execute(&mut *tx)
        .await?;
        if updated.rows_affected() != 1 {
            return Err(conflict("fiscal.tax_rules"));
        }
        outbox::enqueue(&mut tx, action, &[]).await?;
        tx.commit().await?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::repositories::traits::customer_tax_profile_repository::CustomerTaxProfileRepository;
    use crate::application::usecases::fixtures::{rule_data, tax_profile, tax_rule};
    use crate::infra::database::customer_tax_profile_repository::PgCustomerTaxProfileRepository;
    use crate::infra::database::testing::{action, migrate};

    async fn profile(pool: &PgPool, company_id: Uuid) -> Uuid {
        let profile = tax_profile(company_id, "Produtor");
        PgCustomerTaxProfileRepository::new(pool.clone())
            .register(&profile, &action(profile.id()))
            .await
            .unwrap();
        profile.id()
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
        assert!(
            repository
                .scope_taken(company_id, general.scope(), None)
                .await
                .unwrap()
        );
        assert!(
            !repository
                .scope_taken(company_id, general.scope(), Some(general.id()))
                .await
                .unwrap()
        );
        let chosen = repository
            .of_scope(
                company_id,
                FiscalOperation::Sale,
                profile_id,
                Destination::InState,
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
    async fn keeps_the_taxes_as_given_and_frees_the_scope_once_removed(pool: PgPool) {
        migrate(&pool).await;
        let repository = PgTaxRuleRepository::new(pool.clone());
        let company_id = Uuid::now_v7();
        let profile_id = profile(&pool, company_id).await;
        let mut rule = tax_rule(
            company_id,
            profile_id,
            Destination::OutOfState,
            None,
            "6101",
        );
        repository
            .register(&rule, &action(rule.id()))
            .await
            .unwrap();

        let found = repository
            .find_by_id(company_id, rule.id())
            .await
            .unwrap()
            .unwrap();
        assert_eq!(found.data(), rule.data());
        let page = PageRequest::new(None, None).unwrap();
        let filtered = repository
            .list(
                company_id,
                &TaxRuleFilter {
                    destination: Some(Destination::OutOfState),
                    ..TaxRuleFilter::default()
                },
                &page,
            )
            .await
            .unwrap();
        assert_eq!(filtered.total, 1);

        rule.remove();
        repository.save(&rule, &action(rule.id())).await.unwrap();
        assert!(
            repository
                .find_by_id(company_id, rule.id())
                .await
                .unwrap()
                .is_none()
        );
        assert_eq!(
            repository
                .find_many(company_id, &[rule.id()])
                .await
                .unwrap()
                .len(),
            1
        );
        let again = tax_rule(
            company_id,
            profile_id,
            Destination::OutOfState,
            None,
            "6101",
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
}
