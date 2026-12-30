use chrono::{DateTime, NaiveDate, Utc};
use shared_kernel::{DomainError, RepositoryError};
use sqlx::{PgConnection, PgPool};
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
    fn of(notice: &WithholdingNotice) -> Self {
        let row = Self {
            id: notice.id,
            company_id: notice.company_id,
            kind: notice.change.kind().to_string(),
            purchase_id: None,
            tax_name: notice.tax_name.clone(),
            reason: None,
            previous_rate: None,
            rate: None,
            previous_month: None,
            month: None,
            changed_by: notice.changed_by,
            created_at: notice.created_at,
            producer_id: None,
        };
        match &notice.change {
            WithholdingChange::TaxRemoved {
                purchase_id,
                reason,
            } => Self {
                purchase_id: Some(*purchase_id),
                reason: Some(reason.as_str().to_string()),
                ..row
            },
            WithholdingChange::RateChanged {
                reason,
                previous,
                rate,
            } => Self {
                reason: Some(reason.as_str().to_string()),
                previous_rate: Some(previous.hundredths()),
                rate: Some(rate.hundredths()),
                ..row
            },
            WithholdingChange::MonthMoved {
                purchase_id,
                previous,
                month,
            } => Self {
                purchase_id: Some(*purchase_id),
                previous_month: Some(*previous),
                month: Some(*month),
                ..row
            },
            WithholdingChange::TaxStopped { reason } => Self {
                reason: Some(reason.as_str().to_string()),
                ..row
            },
            WithholdingChange::ProducerStopped {
                producer_id,
                reason,
            } => Self {
                producer_id: Some(*producer_id),
                reason: Some(reason.as_str().to_string()),
                ..row
            },
        }
    }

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

pub(super) async fn write_notices(
    conn: &mut PgConnection,
    notices: &[WithholdingNotice],
) -> Result<(), RepositoryError> {
    if notices.is_empty() {
        return Ok(());
    }
    let rows: Vec<NoticeRow> = notices.iter().map(NoticeRow::of).collect();
    sqlx::query(
        "INSERT INTO finance.withholding_notices
           (id, company_id, kind, purchase_id, tax_name, reason, previous_rate, rate,
            previous_month, month, changed_by, created_at, producer_id)
         SELECT * FROM UNNEST($1::uuid[], $2::uuid[], $3::text[], $4::uuid[], $5::text[],
           $6::text[], $7::int[], $8::int[], $9::date[], $10::date[], $11::uuid[],
           $12::timestamptz[], $13::uuid[])",
    )
    .bind(rows.iter().map(|row| row.id).collect::<Vec<_>>())
    .bind(rows.iter().map(|row| row.company_id).collect::<Vec<_>>())
    .bind(rows.iter().map(|row| row.kind.clone()).collect::<Vec<_>>())
    .bind(rows.iter().map(|row| row.purchase_id).collect::<Vec<_>>())
    .bind(
        rows.iter()
            .map(|row| row.tax_name.clone())
            .collect::<Vec<_>>(),
    )
    .bind(
        rows.iter()
            .map(|row| row.reason.clone())
            .collect::<Vec<_>>(),
    )
    .bind(rows.iter().map(|row| row.previous_rate).collect::<Vec<_>>())
    .bind(rows.iter().map(|row| row.rate).collect::<Vec<_>>())
    .bind(
        rows.iter()
            .map(|row| row.previous_month)
            .collect::<Vec<_>>(),
    )
    .bind(rows.iter().map(|row| row.month).collect::<Vec<_>>())
    .bind(rows.iter().map(|row| row.changed_by).collect::<Vec<_>>())
    .bind(rows.iter().map(|row| row.created_at).collect::<Vec<_>>())
    .bind(rows.iter().map(|row| row.producer_id).collect::<Vec<_>>())
    .execute(&mut *conn)
    .await?;
    Ok(())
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
