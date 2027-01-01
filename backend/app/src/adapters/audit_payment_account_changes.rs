use async_trait::async_trait;
use chrono::{DateTime, Utc};
use party::{PAYMENT_ACCOUNT_REGISTER_ACTION, PAYMENT_ACCOUNT_UPDATE_ACTION, PaymentAccountChange};
use serde::Deserialize;
use serde_json::json;
use shared_kernel::{Page, UseCaseError};
use sqlx::PgPool;
use uuid::Uuid;

const ENTITY: &str = "partner_payment_account";

/// `party::PaymentAccountChangeDirectory` over `audit::latest_changes_by_author`: who changed
/// an account is only in the audit. The key, the account and the holder are never read out of the record.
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
    partner_id: Uuid,
    method: String,
}

fn unreadable(error: impl std::error::Error + Send + Sync + 'static) -> UseCaseError {
    UseCaseError::Gateway {
        service: "audit",
        source: Box::new(error),
    }
}

#[async_trait]
impl party::PaymentAccountChangeDirectory for AuditPaymentAccountChanges {
    async fn changed_since(
        &self,
        company_id: Uuid,
        since: DateTime<Utc>,
        limit: usize,
    ) -> Result<Page<PaymentAccountChange>, UseCaseError> {
        let latest = audit::latest_changes_by_author(
            &self.pool,
            company_id,
            ENTITY,
            &[
                PAYMENT_ACCOUNT_REGISTER_ACTION,
                PAYMENT_ACCOUNT_UPDATE_ACTION,
            ],
            (&json!({ "primary": true }), &json!({ "primary": false })),
            since,
            limit as i64,
        )
        .await
        .map_err(unreadable)?;
        let items = latest
            .items
            .into_iter()
            .map(|change| {
                let after: Account = serde_json::from_value(change.after).map_err(unreadable)?;
                Ok(PaymentAccountChange {
                    account_id: change.entity_id,
                    partner_id: after.partner_id,
                    method: after.method.parse().map_err(unreadable)?,
                    added: change.registered,
                    changed_by: change.actor,
                    changed_at: change.at,
                })
            })
            .collect::<Result<_, UseCaseError>>()?;
        Ok(Page {
            items,
            total: latest.total,
        })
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
        .bind(after["id"].as_str().unwrap().parse::<Uuid>().unwrap())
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
    async fn tells_each_account_once_for_each_author_and_never_its_key(pool: PgPool) {
        audit::migrate(&pool).await.unwrap();
        audit::ensure_partitions(pool.clone(), None).await.unwrap();
        sqlx::query(
            "CREATE TABLE audit.change_records_older PARTITION OF audit.change_records DEFAULT",
        )
        .execute(&pool)
        .await
        .unwrap();
        let (company_id, ana, bia) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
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
        let by_bia = (Some(stored(new, "a", true)), stored(new, "c", true));
        record(&pool, company_id, bia, update, 10, by_bia).await;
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
        assert_eq!(
            rows,
            [
                (new, false, CallerKind::User(bia)),
                (new, true, CallerKind::User(ana)),
            ]
        );
        assert!(!format!("{:?}", told.items).contains("chave-secreta"));
        assert_eq!(newest.items, told.items[..1]);
    }

    #[sqlx::test]
    async fn no_flood_of_changes_hides_one(pool: PgPool) {
        audit::migrate(&pool).await.unwrap();
        audit::ensure_partitions(pool.clone(), None).await.unwrap();
        let (company_id, ana) = (Uuid::now_v7(), Uuid::now_v7());
        let (fraud, noisy) = (Uuid::now_v7(), Uuid::now_v7());
        let edit = |id, key| (Some(stored(id, "a", true)), stored(id, key, true));
        let update = PAYMENT_ACCOUNT_UPDATE_ACTION;
        record(&pool, company_id, ana, update, 900, edit(fraud, "x")).await;
        for second in 0..150 {
            record(&pool, company_id, ana, update, second, edit(noisy, "b")).await;
        }
        let changes = AuditPaymentAccountChanges::new(pool.clone());
        let since = Utc::now() - TimeDelta::hours(1);

        let same_account = changes.changed_since(company_id, since, 20).await.unwrap();
        for second in 0..25 {
            let other = edit(Uuid::now_v7(), "b");
            record(&pool, company_id, ana, update, second, other).await;
        }
        let many_accounts = changes.changed_since(company_id, since, 20).await.unwrap();

        let ids: Vec<_> = same_account
            .items
            .iter()
            .map(|change| change.account_id)
            .collect();
        assert_eq!((ids, same_account.total), (vec![noisy, fraud], 2));
        assert_eq!((many_accounts.items.len(), many_accounts.total), (20, 27));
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
