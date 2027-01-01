use async_trait::async_trait;
use chrono::{DateTime, Utc};
use inventory::{STOCK_CHANGE_ACTIONS, StockChange};
use serde::Deserialize;
use serde_json::json;
use shared_kernel::value_objects::MovementKind;
use shared_kernel::{Page, UseCaseError};
use sqlx::PgPool;
use uuid::Uuid;

/// `inventory::StockChangeDirectory` over `audit::changes_by_others`: who registered a movement is
/// only in the audit.
pub struct AuditStockChanges {
    pool: PgPool,
}

impl AuditStockChanges {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[derive(Deserialize)]
struct RegisteredLine {
    product_id: Uuid,
}

#[derive(Deserialize)]
struct Registered {
    id: Uuid,
    kind: MovementKind,
    #[serde(default)]
    without_charge: bool,
    reason: Option<String>,
    lines: Vec<RegisteredLine>,
}

fn unreadable(error: impl std::error::Error + Send + Sync + 'static) -> UseCaseError {
    UseCaseError::Gateway {
        service: "audit",
        source: Box::new(error),
    }
}

#[async_trait]
impl inventory::StockChangeDirectory for AuditStockChanges {
    async fn registered_since(
        &self,
        company_id: Uuid,
        since: DateTime<Utc>,
        except_user_id: Uuid,
        limit: i64,
    ) -> Result<Page<StockChange>, UseCaseError> {
        let changes = audit::changes_by_others(
            &self.pool,
            company_id,
            STOCK_CHANGE_ACTIONS,
            &[
                json!({ "kind": "loss" }),
                json!({ "kind": "adjustment" }),
                json!({ "transfer_purpose": "correction" }),
            ],
            since,
            except_user_id,
            limit,
        )
        .await
        .map_err(unreadable)?;
        let items = changes
            .items
            .into_iter()
            .map(|change| {
                let movement: Registered =
                    serde_json::from_value(change.after.unwrap_or_default()).map_err(unreadable)?;
                let line = movement
                    .lines
                    .first()
                    .ok_or_else(|| unreadable(std::io::Error::other("a movement without lines")))?;
                Ok(StockChange {
                    movement_id: movement.id,
                    kind: movement.kind,
                    without_charge: movement.without_charge,
                    product_id: line.product_id,
                    reason: movement.reason,
                    registered_by: change.actor,
                    registered_at: change.at,
                })
            })
            .collect::<Result<_, UseCaseError>>()?;
        Ok(Page {
            items,
            total: changes.total,
        })
    }
}

#[cfg(test)]
mod tests {
    use chrono::TimeDelta;
    use inventory::StockChangeDirectory as _;
    use serde_json::Value;
    use shared_kernel::CallerKind;

    use super::*;

    async fn record(
        pool: &PgPool,
        company_id: Uuid,
        actor: CallerKind,
        action: &str,
        seconds_ago: i64,
        after: Value,
    ) {
        let (kind, actor_id) = match actor {
            CallerKind::User(id) => ("user", id),
            CallerKind::Integration(id) => ("integration", id),
            other => panic!("not a test actor: {other:?}"),
        };
        sqlx::query(
            "INSERT INTO audit.change_records
               (id, request_id, company_id, actor_kind, actor_id, action, entity, entity_id,
                before, after, personal_fields, subject_ids, assistant_connection_id, occurred_at)
             VALUES ($1, NULL, $2, $3, $4, $5, 'movement', $6, NULL, $7, '{}', '{}', NULL, $8)",
        )
        .bind(Uuid::now_v7())
        .bind(company_id)
        .bind(kind)
        .bind(actor_id)
        .bind(action)
        .bind(Uuid::now_v7())
        .bind(after)
        .bind(Utc::now() - TimeDelta::seconds(seconds_ago))
        .execute(pool)
        .await
        .unwrap();
    }

    fn movement(kind: &str, purpose: Option<&str>) -> Value {
        json!({
            "id": Uuid::now_v7(), "kind": kind, "transfer_purpose": purpose, "reason": "Quebra",
            "lines": [{ "product_id": Uuid::now_v7(), "quantity": -10 }]
        })
    }

    #[sqlx::test]
    async fn tells_the_losses_adjustments_and_corrections_others_registered_newest_first(
        pool: PgPool,
    ) {
        audit::migrate(&pool).await.unwrap();
        audit::ensure_partitions(pool.clone(), None).await.unwrap();
        sqlx::query(
            "CREATE TABLE audit.change_records_older PARTITION OF audit.change_records DEFAULT",
        )
        .execute(&pool)
        .await
        .unwrap();
        let (company_id, owner, ana) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
        let by_ana = CallerKind::User(ana);
        let by_key = CallerKind::Integration(Uuid::now_v7());
        let [register, batch] = STOCK_CHANGE_ACTIONS else {
            panic!("the actions changed")
        };
        let loss = movement("loss", None);
        let adjustment = movement("adjustment", None);
        let mut free = movement("transfer", Some("correction"));
        free["without_charge"] = json!(true);
        record(&pool, company_id, by_ana, register, 30, loss.clone()).await;
        record(&pool, company_id, by_key, batch, 20, adjustment.clone()).await;
        record(&pool, company_id, by_ana, register, 10, free.clone()).await;
        for (company, actor, action, seconds_ago, after) in [
            (
                company_id,
                CallerKind::User(owner),
                *register,
                5,
                loss.clone(),
            ),
            (Uuid::now_v7(), by_ana, *register, 5, loss.clone()),
            (
                company_id,
                by_ana,
                "inventory.movement.reverse",
                5,
                loss.clone(),
            ),
            (company_id, by_ana, *register, 5, movement("exit", None)),
            (
                company_id,
                by_ana,
                *register,
                5,
                movement("transfer", Some("sale")),
            ),
            (company_id, by_ana, *register, 7_200, loss.clone()),
        ] {
            record(&pool, company, actor, action, seconds_ago, after).await;
        }
        let changes = AuditStockChanges::new(pool);
        let since = Utc::now() - TimeDelta::hours(1);

        let told = changes
            .registered_since(company_id, since, owner, 20)
            .await
            .unwrap();
        let newest = changes
            .registered_since(company_id, since, owner, 1)
            .await
            .unwrap();

        assert_eq!((told.total, newest.total), (3, 3));
        let told = told.items;
        let rows: Vec<_> = told
            .iter()
            .map(|change| {
                (
                    json!(change.movement_id),
                    json!(change.product_id),
                    change.without_charge,
                    change.registered_by,
                )
            })
            .collect();
        assert_eq!(
            rows,
            [
                (&free, true, by_ana),
                (&adjustment, false, by_key),
                (&loss, false, by_ana)
            ]
            .map(|(after, without_charge, by)| (
                after["id"].clone(),
                after["lines"][0]["product_id"].clone(),
                without_charge,
                by
            ))
        );
        assert_eq!(told[0].reason.as_deref(), Some("Quebra"));
        assert_eq!(newest.items, told[..1]);
    }

    #[sqlx::test]
    async fn a_failed_audit_read_is_a_gateway_error(pool: PgPool) {
        let error = AuditStockChanges::new(pool)
            .registered_since(Uuid::now_v7(), Utc::now(), Uuid::now_v7(), 20)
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
