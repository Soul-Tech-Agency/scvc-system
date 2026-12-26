use std::collections::HashSet;

use async_trait::async_trait;
use dashboard::CompanyDashboard;
use data_export::{CompanyDataSource, ExportBatch, FIRST_PAGE};
use serde_json::json;
use shared_kernel::export::ExportEntry;
use shared_kernel::{RepositoryError, UseCaseError};
use sqlx::PgPool;
use uuid::Uuid;

pub struct DashboardCompanyData {
    pool: PgPool,
}

impl DashboardCompanyData {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

fn entry(dashboard: &CompanyDashboard) -> Result<ExportEntry, UseCaseError> {
    let content = json!({
        "user_id": dashboard.user_id,
        "layout": dashboard.layout,
        "updated_at": dashboard.updated_at,
    });
    let bytes = serde_json::to_vec_pretty(&content)
        .map_err(|error| RepositoryError::Unexpected(Box::new(error)))?;
    Ok(ExportEntry::new(
        format!("paineis/{}.json", dashboard.user_id),
        bytes,
    )?)
}

#[async_trait]
impl CompanyDataSource for DashboardCompanyData {
    fn folder(&self) -> &'static str {
        "paineis"
    }

    async fn files(&self, company_id: Uuid, page: u32) -> Result<ExportBatch, UseCaseError> {
        if page != FIRST_PAGE {
            return Ok(ExportBatch::last(Vec::new()));
        }
        let dashboards = dashboard::find_company_dashboards(&self.pool, company_id).await?;
        let members: HashSet<Uuid> = party::find_current_member_ids(&self.pool, company_id)
            .await?
            .into_iter()
            .collect();
        let entries = dashboards
            .iter()
            .filter(|dashboard| members.contains(&dashboard.user_id))
            .map(entry)
            .collect::<Result<Vec<_>, _>>()?;
        Ok(ExportBatch::last(entries))
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use chrono::{TimeDelta, Utc};
    use serde_json::Value;
    use shared_kernel::Caller;
    use shared_kernel::events::{
        CompanyPurged, Event, EventEnvelope, EventSubscriber, MemberRemoved, UserPurged,
    };

    use super::*;
    use crate::adapters::testing::{add_member, company_of, paths_of, sign_up, text_of};

    const TITLE: &str = "Caixa da Maria";
    const LABEL: &str = "Lavoura da Maria";

    async fn save(pool: &PgPool, company_id: Uuid, user_id: Uuid) {
        let card = json!({
            "id": Uuid::now_v7(), "kind": "number", "title": TITLE, "width": 1,
            "format": "auto", "formula": { "const": "1" },
        });
        save_cards(pool, company_id, user_id, &[card]).await;
    }

    async fn save_cards(pool: &PgPool, company_id: Uuid, user_id: Uuid, cards: &[Value]) {
        sqlx::query(
            "INSERT INTO dashboard.dashboards
               (id, company_id, user_id, version, layout_schema, layout, created_at, updated_at)
             VALUES ($1, $2, $3, 1, 1, $4, now(), now())",
        )
        .bind(Uuid::now_v7())
        .bind(company_id)
        .bind(user_id)
        .bind(json!({ "cards": cards }))
        .execute(pool)
        .await
        .unwrap();
    }

    #[sqlx::test]
    async fn hands_the_dashboards_of_the_current_members_of_a_company_already_removed(
        pool: PgPool,
    ) {
        party::migrate(&pool).await.unwrap();
        dashboard::migrate(&pool).await.unwrap();
        let owner = sign_up(&pool, "dono@example.com", "+5514999999999", "52998224725").await;
        let member = sign_up(&pool, "ana@example.com", "+5514988888888", "11144477735").await;
        let former = sign_up(&pool, "ex@example.com", "+5514977777777", "39053344705").await;
        let company_id = company_of(&pool, owner, "11222333000181").await;
        let other = company_of(&pool, owner, "11444777000161").await;
        for contact in ["ana@example.com", "ex@example.com"] {
            add_member(&pool, owner, company_id, contact, &[]).await;
        }
        for user_id in [owner, member, former] {
            save(&pool, company_id, user_id).await;
        }
        save(&pool, other, owner).await;
        sqlx::query("UPDATE party.members SET deleted_at = now() WHERE user_id = $1")
            .bind(former)
            .execute(&pool)
            .await
            .unwrap();
        sqlx::query("UPDATE party.companies SET deleted_at = now() WHERE id = $1")
            .bind(company_id)
            .execute(&pool)
            .await
            .unwrap();
        let source = DashboardCompanyData::new(pool);

        let batch = source.files(company_id, FIRST_PAGE).await.unwrap();

        assert_eq!(source.folder(), "paineis");
        assert!(!batch.has_more);
        let mut paths = paths_of(&batch);
        paths.sort();
        let mut expected = [owner, member].map(|user_id| format!("paineis/{user_id}.json"));
        expected.sort();
        assert_eq!(paths, expected);
        let text = text_of(&batch, &format!("paineis/{member}.json"));
        let file: Value = serde_json::from_str(&text).unwrap();
        let fields: Vec<&String> = file.as_object().unwrap().keys().collect();
        assert_eq!(fields.len(), 3);
        assert_eq!(file["user_id"], member.to_string());
        assert_eq!(file["layout"]["cards"][0]["title"], TITLE);
        assert!(file["updated_at"].is_string());
        assert!(!text.contains("Pessoa") && !text.contains("example.com"));
    }

    #[sqlx::test]
    async fn a_card_this_version_cannot_read_is_exported_as_it_is_stored(pool: PgPool) {
        party::migrate(&pool).await.unwrap();
        dashboard::migrate(&pool).await.unwrap();
        let owner = sign_up(&pool, "dono@example.com", "+5514999999999", "52998224725").await;
        let company_id = company_of(&pool, owner, "11222333000181").await;
        let cards = [
            json!({
                "id": Uuid::now_v7(), "kind": "number", "title": TITLE, "width": 1,
                "format": "auto", "formula": { "const": "1" },
            }),
            json!({
                "id": Uuid::now_v7(), "kind": "chart", "title": "Vendas", "width": 2,
                "series": [{ "label": "Soja", "formula": { "const": "1" } }],
            }),
        ];
        save_cards(&pool, company_id, owner, &cards).await;
        let source = DashboardCompanyData::new(pool);

        let batch = source.files(company_id, FIRST_PAGE).await.unwrap();

        let text = text_of(&batch, &format!("paineis/{owner}.json"));
        let file: Value = serde_json::from_str(&text).unwrap();
        assert_eq!(file["layout"]["cards"], json!(cards));
    }

    #[sqlx::test]
    async fn skips_former_members_and_hands_nothing_on_a_later_page(pool: PgPool) {
        party::migrate(&pool).await.unwrap();
        dashboard::migrate(&pool).await.unwrap();
        let owner = sign_up(&pool, "dono@example.com", "+5514999999999", "52998224725").await;
        let company_id = company_of(&pool, owner, "11222333000181").await;
        for _ in 0..3 {
            save(&pool, company_id, Uuid::now_v7()).await;
        }
        save(&pool, company_id, owner).await;
        let source = DashboardCompanyData::new(pool);

        let first = source.files(company_id, FIRST_PAGE).await.unwrap();
        let second = source.files(company_id, FIRST_PAGE + 1).await.unwrap();

        assert!(!first.has_more);
        assert!(second.entries.is_empty() && !second.has_more);
        assert_eq!(paths_of(&first), [format!("paineis/{owner}.json")]);
    }

    async fn deliver(subscribers: &[Arc<dyn EventSubscriber>], event: &EventEnvelope) {
        for subscriber in subscribers {
            if subscriber.event_type() == event.event_type {
                subscriber.handle(event).await.unwrap();
            }
        }
    }

    async fn deleted_records(pool: &PgPool) -> Vec<(Option<Value>, Vec<Uuid>)> {
        sqlx::query_as(
            "SELECT before, subject_ids FROM audit.change_records
             WHERE action = 'dashboard.dashboard.delete'",
        )
        .fetch_all(pool)
        .await
        .unwrap()
    }

    async fn purge_leaves_no_title(pool: PgPool, purge: impl Fn(Uuid, Uuid) -> EventEnvelope) {
        audit::migrate(&pool).await.unwrap();
        dashboard::migrate(&pool).await.unwrap();
        let audit = audit::subscribers(pool.clone());
        let dashboards = dashboard::subscribers(pool.clone());
        for audited_first in [true, false] {
            sqlx::raw_sql("DELETE FROM outbox.events; TRUNCATE audit.change_records")
                .execute(&pool)
                .await
                .unwrap();
            let (company_id, user_id) = (Uuid::now_v7(), Uuid::now_v7());
            let cards = [
                json!({
                    "id": Uuid::now_v7(), "kind": "number", "title": TITLE, "width": 1,
                    "format": "auto", "formula": { "const": "1" },
                }),
                json!({
                    "id": Uuid::now_v7(), "kind": "chart", "title": "Vendas", "width": 2,
                    "series": [{ "label": LABEL, "formula": { "const": "1" } }],
                }),
            ];
            save_cards(&pool, company_id, user_id, &cards).await;
            let removed = EventEnvelope::new(
                &Caller::system(None),
                &MemberRemoved {
                    company_id,
                    user_id,
                    removed_at: Utc::now() + TimeDelta::seconds(1),
                },
            );
            deliver(&dashboards, &removed).await;
            let stored: Value = sqlx::query_scalar(
                "SELECT payload FROM outbox.events WHERE event_type = 'ActionPerformed'",
            )
            .fetch_one(&pool)
            .await
            .unwrap();
            assert!(stored.to_string().contains(TITLE) && stored.to_string().contains(LABEL));
            let action: EventEnvelope = serde_json::from_value(stored).unwrap();
            let purged = purge(company_id, user_id);

            if audited_first {
                deliver(&audit, &action).await;
                let records = deleted_records(&pool).await;
                assert!(records[0].0.as_ref().unwrap().to_string().contains(TITLE));
                assert!(records[0].1.contains(&user_id));
                deliver(&audit, &purged).await;
            } else {
                deliver(&audit, &purged).await;
                deliver(&audit, &action).await;
            }

            let records = deleted_records(&pool).await;
            assert_eq!(records.len(), 1);
            let left = records[0].0.as_ref().map(Value::to_string);
            let left = left.unwrap_or_default();
            assert!(!left.contains(TITLE) && !left.contains(LABEL));
            if purged.event_type == UserPurged::TYPE {
                assert!(!records[0].1.contains(&user_id));
            }
        }
    }

    #[sqlx::test]
    async fn the_purge_of_a_former_member_leaves_no_title_in_the_audit(pool: PgPool) {
        purge_leaves_no_title(pool, |_, user_id| {
            EventEnvelope::new(&Caller::system(None), &UserPurged { user_id })
        })
        .await;
    }

    #[sqlx::test]
    async fn the_purge_of_the_company_leaves_no_title_of_a_former_member_in_the_audit(
        pool: PgPool,
    ) {
        purge_leaves_no_title(pool, |company_id, _| {
            EventEnvelope::new(&Caller::system(None), &CompanyPurged { company_id })
        })
        .await;
    }
}
