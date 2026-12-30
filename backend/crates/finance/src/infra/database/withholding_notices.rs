use chrono::{DateTime, NaiveDate, Utc};
use shared_kernel::{DomainError, RepositoryError};
use sqlx::PgPool;
use uuid::Uuid;

use super::corrupt;
use crate::application::repositories::traits::withholding_tax_repository::MAX_NOTICES;
use crate::enterprise::entities::withholding_notice::{WithholdingChange, WithholdingNotice};
use crate::enterprise::value_objects::withholding_rate::WithholdingRate;
use crate::enterprise::value_objects::withholding_reason::WithholdingReason;

#[derive(sqlx::FromRow)]
struct NoticeRow {
    id: Uuid,
    company_id: Uuid,
    kind: String,
    purchase_id: Option<Uuid>,
    tax_name: String,
    reason: Option<String>,
    previous_rate: Option<i32>,
    rate: Option<i32>,
    previous_month: Option<NaiveDate>,
    month: Option<NaiveDate>,
    changed_by: Option<Uuid>,
    created_at: DateTime<Utc>,
    producer_id: Option<Uuid>,
}

impl NoticeRow {
    fn into_notice(self) -> Result<WithholdingNotice, RepositoryError> {
        let reason = self
            .reason
            .as_deref()
            .map(|reason| WithholdingReason::parse("reason", reason))
            .transpose()
            .map_err(corrupt)?;
        let rate_of = |rate: Option<i32>| rate.map(WithholdingRate::new).transpose();
        let change = match (
            self.kind.as_str(),
            self.purchase_id,
            reason,
            rate_of(self.previous_rate).map_err(corrupt)?,
            rate_of(self.rate).map_err(corrupt)?,
            self.previous_month,
            self.month,
            self.producer_id,
        ) {
            ("tax_removed", Some(purchase_id), Some(reason), ..) => WithholdingChange::TaxRemoved {
                purchase_id,
                reason,
            },
            ("rate_changed", _, Some(reason), Some(previous), Some(rate), ..) => {
                WithholdingChange::RateChanged {
                    reason,
                    previous,
                    rate,
                }
            }
            ("month_moved", Some(purchase_id), _, _, _, Some(previous), Some(month), _) => {
                WithholdingChange::MonthMoved {
                    purchase_id,
                    previous,
                    month,
                }
            }
            ("tax_stopped", _, Some(reason), ..) => WithholdingChange::TaxStopped { reason },
            ("producer_stopped", _, Some(reason), _, _, _, _, Some(producer_id)) => {
                WithholdingChange::ProducerStopped {
                    producer_id,
                    reason,
                }
            }
            _ => {
                return Err(corrupt(DomainError::Invalid {
                    field: "kind",
                    message: "Aviso de retenção inválido.".to_string(),
                }));
            }
        };
        Ok(WithholdingNotice {
            id: self.id,
            company_id: self.company_id,
            tax_name: self.tax_name,
            change,
            changed_by: self.changed_by,
            created_at: self.created_at,
        })
    }
}

pub(super) async fn notices_since(
    pool: &PgPool,
    company_id: Uuid,
    since: DateTime<Utc>,
    only_moves: bool,
) -> Result<Vec<WithholdingNotice>, RepositoryError> {
    sqlx::query_as::<_, NoticeRow>(
        "SELECT id, company_id, kind, purchase_id, tax_name, reason, previous_rate, rate,
                previous_month, month, changed_by, created_at, producer_id
         FROM finance.withholding_notices
         WHERE company_id = $1 AND created_at >= $2 AND (NOT $3 OR kind = 'month_moved')
         ORDER BY created_at DESC, id DESC
         LIMIT $4",
    )
    .bind(company_id)
    .bind(since)
    .bind(only_moves)
    .bind(MAX_NOTICES as i64)
    .fetch_all(pool)
    .await?
    .into_iter()
    .map(NoticeRow::into_notice)
    .collect()
}

#[cfg(test)]
mod tests {
    use shared_kernel::Caller;
    use shared_kernel::events::ActionPerformed;

    use super::*;
    use crate::application::repositories::traits::company_data_repository::CompanyDataRepository;
    use crate::application::usecases::fixtures::{date, inbox};
    use crate::infra::database::company_data_repository::PgCompanyDataRepository;
    use crate::infra::database::testing::migrate;

    /// The five kinds the next release writes, one minute apart, the first the oldest.
    async fn written_by_the_next_release(
        pool: &PgPool,
        company_id: Uuid,
        purchase_id: Uuid,
        producer_id: Uuid,
    ) {
        sqlx::query(
            "INSERT INTO finance.withholding_notices
               (id, company_id, kind, purchase_id, tax_name, reason, previous_rate, rate,
                previous_month, month, changed_by, created_at, producer_id)
             SELECT gen_random_uuid(), $1, kind, purchase_id, 'Funrural', reason, previous_rate,
                    rate, previous_month, month, NULL, now() - make_interval(mins => age),
                    producer_id
             FROM (VALUES
               ('tax_removed', $2::uuid, 'Produtor isento por liminar', NULL::int, NULL::int,
                NULL::date, NULL::date, NULL::uuid, 5),
               ('rate_changed', NULL, 'Nova lei do Funrural', 150, 163, NULL, NULL, NULL, 4),
               ('month_moved', $2::uuid, NULL, NULL, NULL, DATE '2026-09-01', DATE '2026-10-01',
                NULL, 3),
               ('tax_stopped', NULL, 'Lei nova dispensou', NULL, NULL, NULL, NULL, NULL, 2),
               ('producer_stopped', NULL, 'Produtor paga na folha', NULL, NULL, NULL, NULL, $3::uuid, 1)
             ) AS v (kind, purchase_id, reason, previous_rate, rate, previous_month, month,
                     producer_id, age)",
        )
        .bind(company_id)
        .bind(purchase_id)
        .bind(producer_id)
        .execute(pool)
        .await
        .unwrap();
    }

    #[sqlx::test(migrations = false)]
    async fn every_kind_the_next_release_writes_is_read_back(pool: PgPool) {
        migrate(&pool).await;
        let (company_id, purchase_id, producer_id) =
            (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
        written_by_the_next_release(&pool, company_id, purchase_id, producer_id).await;
        written_by_the_next_release(&pool, Uuid::now_v7(), purchase_id, producer_id).await;
        let since = Utc::now() - chrono::TimeDelta::days(7);
        let reason = |text| WithholdingReason::parse("reason", text).unwrap();
        let read = async |only_moves| {
            notices_since(&pool, company_id, since, only_moves)
                .await
                .unwrap()
                .into_iter()
                .map(|notice| notice.change)
                .collect::<Vec<_>>()
        };
        let moved = WithholdingChange::MonthMoved {
            purchase_id,
            previous: date("2026-09-01"),
            month: date("2026-10-01"),
        };

        assert_eq!(
            read(false).await,
            [
                WithholdingChange::ProducerStopped {
                    producer_id,
                    reason: reason("Produtor paga na folha"),
                },
                WithholdingChange::TaxStopped {
                    reason: reason("Lei nova dispensou"),
                },
                moved.clone(),
                WithholdingChange::RateChanged {
                    reason: reason("Nova lei do Funrural"),
                    previous: WithholdingRate::new(150).unwrap(),
                    rate: WithholdingRate::new(163).unwrap(),
                },
                WithholdingChange::TaxRemoved {
                    purchase_id,
                    reason: reason("Produtor isento por liminar"),
                },
            ]
        );
        assert_eq!(read(true).await, [moved]);
    }

    #[sqlx::test(migrations = false)]
    async fn purging_a_company_removes_its_notices_and_keeps_another_ones(pool: PgPool) {
        migrate(&pool).await;
        let (company_id, other) = (Uuid::now_v7(), Uuid::now_v7());
        for company in [company_id, other] {
            written_by_the_next_release(&pool, company, Uuid::now_v7(), Uuid::now_v7()).await;
        }

        let purged = PgCompanyDataRepository::new(pool.clone())
            .purge(
                company_id,
                &ActionPerformed::new(
                    &Caller::system(None),
                    "finance.company_purged",
                    "company",
                    company_id,
                ),
                &inbox("finance.CompanyPurged"),
            )
            .await
            .unwrap();

        assert!(purged);
        let left: Vec<Uuid> =
            sqlx::query_scalar("SELECT DISTINCT company_id FROM finance.withholding_notices")
                .fetch_all(&pool)
                .await
                .unwrap();
        assert_eq!(left, [other]);
    }
}
