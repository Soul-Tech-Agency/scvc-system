use async_trait::async_trait;
use chrono::{DateTime, Utc};
use party::{PAYMENT_ACCOUNT_REGISTER_ACTION, PAYMENT_ACCOUNT_UPDATE_ACTION, PaymentAccountChange};
use serde::Deserialize;
use serde_json::json;
use shared_kernel::{Page, UseCaseError};
use sqlx::PgPool;
use uuid::Uuid;

const MAX_READ: i64 = 100;

/// `party::PaymentAccountChangeDirectory` over `audit::changes_by_others`: who changed an account
/// is only in the audit. The key, the account and the holder are never read out of the record.
pub struct AuditPaymentAccountChanges {
    pool: PgPool,
}

impl AuditPaymentAccountChanges {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[derive(Deserialize)]
struct Account {
    id: Uuid,
    partner_id: Uuid,
    method: String,
    primary: bool,
}

fn unreadable(error: impl std::error::Error + Send + Sync + 'static) -> UseCaseError {
    UseCaseError::Gateway {
        service: "audit",
        source: Box::new(error),
    }
}

fn account(json: serde_json::Value) -> Result<Account, UseCaseError> {
    serde_json::from_value(json).map_err(unreadable)
}

#[async_trait]
impl party::PaymentAccountChangeDirectory for AuditPaymentAccountChanges {
    async fn changed_since(
        &self,
        company_id: Uuid,
        since: DateTime<Utc>,
        limit: usize,
    ) -> Result<Page<PaymentAccountChange>, UseCaseError> {
        let records = audit::changes_by_others(
            &self.pool,
            company_id,
            &[
                PAYMENT_ACCOUNT_REGISTER_ACTION,
                PAYMENT_ACCOUNT_UPDATE_ACTION,
            ],
            &[json!({})],
            since,
            Uuid::nil(),
            MAX_READ,
        )
        .await
        .map_err(unreadable)?;
        let read = records.items.len();
        let mut items = Vec::with_capacity(read);
        for record in records.items {
            let before = record.before.map(account).transpose()?;
            let after = account(record.after.unwrap_or_default())?;
            if before.is_some_and(|before| before.primary && !after.primary) {
                continue;
            }
            items.push(PaymentAccountChange {
                account_id: after.id,
                partner_id: after.partner_id,
                method: after.method.parse().map_err(unreadable)?,
                added: record.action == PAYMENT_ACCOUNT_REGISTER_ACTION,
                changed_by: record.actor,
                changed_at: record.at,
            });
        }
        let total = records.total - (read - items.len()) as i64;
        items.truncate(limit);
        Ok(Page { items, total })
    }
}

#[cfg(test)]
mod tests {
    use chrono::TimeDelta;
    use party::PaymentAccountChangeDirectory as _;
    use serde_json::Value;
    use shared_kernel::CallerKind;

    use super::*;

    async fn record(
        pool: &PgPool,
        company_id: Uuid,
        user_id: Uuid,
        action: &str,
        seconds_ago: i64,
        (before, after): (Option<Value>, Value),
    ) {
        sqlx::query(
            "INSERT INTO audit.change_records
               (id, request_id, company_id, actor_kind, actor_id, action, entity, entity_id,
                before, after, personal_fields, subject_ids, assistant_connection_id, occurred_at)
             VALUES ($1, NULL, $2, 'user', $3, $4, 'partner_payment_account', $5, $6, $7, '{}',
                     '{}', NULL, $8)",
        )
        .bind(Uuid::now_v7())
        .bind(company_id)
        .bind(user_id)
        .bind(action)
        .bind(Uuid::now_v7())
        .bind(before)
        .bind(after)
        .bind(Utc::now() - TimeDelta::seconds(seconds_ago))
        .execute(pool)
        .await
        .unwrap();
    }

    fn stored(id: Uuid, key: &str, primary: bool) -> Value {
        json!({
            "id": id, "partner_id": Uuid::nil(), "method": "pix", "pix_key": key,
            "primary": primary
        })
    }

    #[sqlx::test]
    async fn tells_each_account_added_or_changed_once_and_never_its_key(pool: PgPool) {
        audit::migrate(&pool).await.unwrap();
        audit::ensure_partitions(pool.clone(), None).await.unwrap();
        let (company_id, ana) = (Uuid::now_v7(), Uuid::now_v7());
        let (old, new) = (Uuid::now_v7(), Uuid::now_v7());
        let register = PAYMENT_ACCOUNT_REGISTER_ACTION;
        let update = PAYMENT_ACCOUNT_UPDATE_ACTION;
        let added = (None, stored(new, "chave-secreta", false));
        for (company, action, seconds_ago, change) in [
            (company_id, register, 30, added.clone()),
            (
                company_id,
                update,
                20,
                (Some(stored(new, "a", false)), stored(new, "a", true)),
            ),
            (
                company_id,
                update,
                19,
                (Some(stored(old, "b", true)), stored(old, "b", false)),
            ),
            (company_id, register, 7_200, added.clone()),
            (Uuid::now_v7(), register, 5, added.clone()),
            (
                company_id,
                "party.partner_payment_account.remove",
                5,
                (added.0.clone(), added.1.clone()),
            ),
        ] {
            record(&pool, company, ana, action, seconds_ago, change).await;
        }
        let changes = AuditPaymentAccountChanges::new(pool);
        let since = Utc::now() - TimeDelta::hours(1);

        let told = changes.changed_since(company_id, since, 20).await.unwrap();
        let newest = changes.changed_since(company_id, since, 1).await.unwrap();

        assert_eq!((told.total, newest.total), (2, 2));
        let rows: Vec<_> = told
            .items
            .iter()
            .map(|change| (change.account_id, change.added, change.changed_by))
            .collect();
        let by_ana = CallerKind::User(ana);
        assert_eq!(rows, [(new, false, by_ana), (new, true, by_ana)]);
        assert!(!format!("{:?}", told.items).contains("chave-secreta"));
        assert_eq!(newest.items, told.items[..1]);
    }

    #[sqlx::test]
    async fn a_failed_audit_read_is_a_gateway_error(pool: PgPool) {
        let error = AuditPaymentAccountChanges::new(pool)
            .changed_since(Uuid::now_v7(), Utc::now(), 20)
            .await
            .unwrap_err();

        assert!(matches!(
            error,
            UseCaseError::Gateway {
                service: "audit",
                ..
            }
        ));
    }
}
