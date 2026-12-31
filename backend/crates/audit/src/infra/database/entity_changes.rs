use chrono::{DateTime, Utc};
use shared_kernel::{CallerKind, Page, PageRequest, RepositoryError};
use sqlx::{FromRow, PgPool};
use uuid::Uuid;

use super::corrupt;
use crate::enterprise::value_objects::actor_kind::ActorKind;

const MAX_PER_PAGE: i64 = 100;

#[derive(Debug, Clone, PartialEq)]
pub struct EntityChange {
    pub action: String,
    pub actor: CallerKind,
    pub by_assistant: bool,
    pub before: Option<serde_json::Value>,
    pub after: Option<serde_json::Value>,
    pub at: DateTime<Utc>,
}

#[derive(FromRow)]
struct EntityChangeRow {
    action: String,
    actor_kind: String,
    actor_id: Option<Uuid>,
    by_assistant: bool,
    before: Option<serde_json::Value>,
    after: Option<serde_json::Value>,
    occurred_at: DateTime<Utc>,
}

fn actor(kind: &str, id: Option<Uuid>) -> Result<CallerKind, RepositoryError> {
    kind.parse::<ActorKind>()
        .and_then(|kind| kind.with_id(id))
        .map_err(corrupt)
}

impl EntityChangeRow {
    fn into_change(self) -> Result<EntityChange, RepositoryError> {
        Ok(EntityChange {
            action: self.action,
            actor: actor(&self.actor_kind, self.actor_id)?,
            by_assistant: self.by_assistant,
            before: self.before,
            after: self.after,
            at: self.occurred_at,
        })
    }
}

pub async fn entity_changes(
    pool: &PgPool,
    company_id: Uuid,
    entity: &str,
    entity_id: Uuid,
    action_prefix: &str,
    page: &PageRequest,
) -> Result<Page<EntityChange>, RepositoryError> {
    let items = sqlx::query_as::<_, EntityChangeRow>(
        "SELECT action, actor_kind, actor_id, assistant_connection_id IS NOT NULL AS by_assistant,
                before, after, occurred_at
         FROM audit.change_records
         WHERE company_id = $1 AND entity = $2 AND entity_id = $3
           AND left(action, length($4)) = $4
         ORDER BY occurred_at DESC, id DESC
         LIMIT $5 OFFSET $6",
    )
    .bind(company_id)
    .bind(entity)
    .bind(entity_id)
    .bind(action_prefix)
    .bind(page.limit().min(MAX_PER_PAGE))
    .bind(page.offset())
    .fetch_all(pool)
    .await?
    .into_iter()
    .map(EntityChangeRow::into_change)
    .collect::<Result<_, _>>()?;

    let total: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit.change_records
         WHERE company_id = $1 AND entity = $2 AND entity_id = $3
           AND left(action, length($4)) = $4",
    )
    .bind(company_id)
    .bind(entity)
    .bind(entity_id)
    .bind(action_prefix)
    .fetch_one(pool)
    .await?;

    Ok(Page { items, total })
}

/// The company's newest `limit` changes since `since` whose action is one of `actions` and whose
/// `after` contains one of `shapes`, newest first, without what `except_user_id` did, and how many
/// there are in all.
pub async fn changes_by_others(
    pool: &PgPool,
    company_id: Uuid,
    actions: &[&str],
    shapes: &[serde_json::Value],
    since: DateTime<Utc>,
    except_user_id: Uuid,
    limit: i64,
) -> Result<Page<EntityChange>, RepositoryError> {
    let items = sqlx::query_as::<_, EntityChangeRow>(
        "SELECT action, actor_kind, actor_id, assistant_connection_id IS NOT NULL AS by_assistant,
                before, after, occurred_at
         FROM audit.change_records
         WHERE company_id = $1 AND occurred_at >= $2 AND action = ANY($3)
           AND after @> ANY($4::jsonb[]) AND actor_id IS DISTINCT FROM $5
         ORDER BY occurred_at DESC, id DESC
         LIMIT $6",
    )
    .bind(company_id)
    .bind(since)
    .bind(actions)
    .bind(shapes)
    .bind(except_user_id)
    .bind(limit.min(MAX_PER_PAGE))
    .fetch_all(pool)
    .await?
    .into_iter()
    .map(EntityChangeRow::into_change)
    .collect::<Result<_, _>>()?;

    let total: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit.change_records
         WHERE company_id = $1 AND occurred_at >= $2 AND action = ANY($3)
           AND after @> ANY($4::jsonb[]) AND actor_id IS DISTINCT FROM $5",
    )
    .bind(company_id)
    .bind(since)
    .bind(actions)
    .bind(shapes)
    .bind(except_user_id)
    .fetch_one(pool)
    .await?;

    Ok(Page { items, total })
}

/// What one author did to one entity: the state his newest change left, and whether he is the one
/// who registered it.
#[derive(Debug, Clone, PartialEq)]
pub struct LatestChange {
    pub entity_id: Uuid,
    pub registered: bool,
    pub actor: CallerKind,
    pub after: serde_json::Value,
    pub at: DateTime<Utc>,
}

#[derive(FromRow)]
struct LatestChangeRow {
    entity_id: Uuid,
    registered: bool,
    actor_kind: String,
    actor_id: Option<Uuid>,
    after: serde_json::Value,
    occurred_at: DateTime<Utc>,
    total: i64,
}

/// The company's changes since `since` to the entities of a kind, one per entity and author, newest
/// first, and how many there are in all. They are grouped before `limit`, so repeating a change
/// never pushes another one out. A change from a `before` to an `after` that contain the two shapes
/// of `except` doesn't count.
pub async fn latest_changes_by_author(
    pool: &PgPool,
    company_id: Uuid,
    entity: &str,
    actions: &[&str],
    except: (&serde_json::Value, &serde_json::Value),
    since: DateTime<Utc>,
    limit: i64,
) -> Result<Page<LatestChange>, RepositoryError> {
    let rows = sqlx::query_as::<_, LatestChangeRow>(
        "SELECT entity_id, registered, actor_kind, actor_id, after, occurred_at,
                count(*) OVER () AS total
         FROM (
           SELECT DISTINCT ON (entity_id, actor_kind, actor_id)
                  id, entity_id, actor_kind, actor_id, after, occurred_at,
                  bool_or(before IS NULL)
                    OVER (PARTITION BY entity_id, actor_kind, actor_id) AS registered
           FROM audit.change_records
           WHERE company_id = $1 AND entity = $2 AND action = ANY($3) AND occurred_at >= $4
             AND after IS NOT NULL AND (before @> $5 AND after @> $6) IS NOT TRUE
           ORDER BY entity_id, actor_kind, actor_id, occurred_at DESC, id DESC
         ) AS latest
         ORDER BY occurred_at DESC, id DESC
         LIMIT $7",
    )
    .bind(company_id)
    .bind(entity)
    .bind(actions)
    .bind(since)
    .bind(except.0)
    .bind(except.1)
    .bind(limit.clamp(1, MAX_PER_PAGE))
    .fetch_all(pool)
    .await?;

    let total = rows.first().map_or(0, |row| row.total);
    let items = rows
        .into_iter()
        .map(|row| {
            Ok(LatestChange {
                entity_id: row.entity_id,
                registered: row.registered,
                actor: actor(&row.actor_kind, row.actor_id)?,
                after: row.after,
                at: row.occurred_at,
            })
        })
        .collect::<Result<_, RepositoryError>>()?;
    Ok(Page { items, total })
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::application::repositories::traits::change_record_repository::ChangeRecordRepository;
    use crate::application::usecases::fixtures::{change_record_fields, inbox, minutes_ago};
    use crate::enterprise::entities::change_record::ChangeRecord;
    use crate::infra::database::change_record_repository::PgChangeRecordRepository;
    use crate::infra::database::testing::migrate;

    const PREFIX: &str = "fiscal.tax_rule.";

    struct Seed<'a> {
        company_id: Uuid,
        entity_id: Uuid,
        action: &'a str,
        actor: CallerKind,
        minutes_ago: i64,
    }

    async fn seed(pool: &PgPool, seed: Seed<'_>) -> ChangeRecord {
        let mut fields = change_record_fields(
            Some(seed.company_id),
            seed.actor,
            minutes_ago(seed.minutes_ago),
        );
        fields.action = seed.action.to_string();
        fields.entity = "tax_rule".to_string();
        fields.entity_id = seed.entity_id;
        fields.personal_fields = Vec::new();
        fields.before = Some(json!({ "cfop": "5102" }));
        fields.after = Some(json!({ "cfop": "5101" }));
        let record = ChangeRecord::new(fields).unwrap();
        PgChangeRecordRepository::new(pool.clone())
            .register(record.clone(), Utc::now(), &inbox())
            .await
            .unwrap();
        record
    }

    fn page(page: u32, per_page: u32) -> PageRequest {
        PageRequest::new(Some(page), Some(per_page)).unwrap()
    }

    #[sqlx::test(migrations = false)]
    async fn returns_the_entity_changes_newest_first_with_actor_and_states(pool: PgPool) {
        migrate(&pool).await;
        let (company_id, entity_id, user_id) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
        seed(
            &pool,
            Seed {
                company_id,
                entity_id,
                action: "fiscal.tax_rule.register",
                actor: CallerKind::User(user_id),
                minutes_ago: 5,
            },
        )
        .await;
        seed(
            &pool,
            Seed {
                company_id,
                entity_id,
                action: "fiscal.tax_rule.update",
                actor: CallerKind::System,
                minutes_ago: 1,
            },
        )
        .await;

        let changes = entity_changes(
            &pool,
            company_id,
            "tax_rule",
            entity_id,
            PREFIX,
            &page(1, 20),
        )
        .await
        .unwrap();

        assert_eq!(changes.total, 2);
        assert_eq!(changes.items[0].action, "fiscal.tax_rule.update");
        assert_eq!(changes.items[0].actor, CallerKind::System);
        assert_eq!(changes.items[1].actor, CallerKind::User(user_id));
        assert_eq!(changes.items[1].before, Some(json!({ "cfop": "5102" })));
        assert_eq!(changes.items[1].after, Some(json!({ "cfop": "5101" })));
        assert!(!changes.items[1].by_assistant);
    }

    #[sqlx::test(migrations = false)]
    async fn leaves_out_another_company_record_under_the_same_entity_id(pool: PgPool) {
        migrate(&pool).await;
        let (company_id, entity_id) = (Uuid::now_v7(), Uuid::now_v7());
        seed(
            &pool,
            Seed {
                company_id: Uuid::now_v7(),
                entity_id,
                action: "fiscal.tax_rule.update",
                actor: CallerKind::System,
                minutes_ago: 1,
            },
        )
        .await;

        let changes = entity_changes(
            &pool,
            company_id,
            "tax_rule",
            entity_id,
            PREFIX,
            &page(1, 20),
        )
        .await
        .unwrap();

        assert_eq!(
            changes,
            Page {
                items: Vec::new(),
                total: 0
            }
        );
    }

    #[sqlx::test(migrations = false)]
    async fn matches_the_prefix_literally_without_like_wildcards(pool: PgPool) {
        migrate(&pool).await;
        let (company_id, entity_id) = (Uuid::now_v7(), Uuid::now_v7());
        for action in [
            "fiscal.taxXrule.update",
            "fiscal.tax_rules.update",
            "fiscal.tax_rule.remove",
        ] {
            seed(
                &pool,
                Seed {
                    company_id,
                    entity_id,
                    action,
                    actor: CallerKind::System,
                    minutes_ago: 1,
                },
            )
            .await;
        }

        let changes = entity_changes(
            &pool,
            company_id,
            "tax_rule",
            entity_id,
            PREFIX,
            &page(1, 20),
        )
        .await
        .unwrap();

        assert_eq!(changes.total, 1);
        assert_eq!(changes.items[0].action, "fiscal.tax_rule.remove");
    }

    #[sqlx::test(migrations = false)]
    async fn pages_the_changes_and_breaks_ties_by_id(pool: PgPool) {
        migrate(&pool).await;
        let (company_id, entity_id) = (Uuid::now_v7(), Uuid::now_v7());
        let mut ids = Vec::new();
        for _ in 0..3 {
            let record = seed(
                &pool,
                Seed {
                    company_id,
                    entity_id,
                    action: "fiscal.tax_rule.update",
                    actor: CallerKind::System,
                    minutes_ago: 2,
                },
            )
            .await;
            ids.push(record);
        }
        sqlx::query("UPDATE audit.change_records SET occurred_at = $1 WHERE entity_id = $2")
            .bind(ids[0].occurred_at())
            .bind(entity_id)
            .execute(&pool)
            .await
            .unwrap();

        let first = entity_changes(
            &pool,
            company_id,
            "tax_rule",
            entity_id,
            PREFIX,
            &page(1, 2),
        )
        .await
        .unwrap();
        let second = entity_changes(
            &pool,
            company_id,
            "tax_rule",
            entity_id,
            PREFIX,
            &page(2, 2),
        )
        .await
        .unwrap();

        assert_eq!((first.total, first.items.len()), (3, 2));
        assert_eq!((second.total, second.items.len()), (3, 1));
        let again = entity_changes(
            &pool,
            company_id,
            "tax_rule",
            entity_id,
            PREFIX,
            &page(1, 3),
        )
        .await
        .unwrap();
        assert_eq!(again.items[..2], first.items[..]);
        assert_eq!(again.items[2], second.items[0]);
    }

    #[sqlx::test(migrations = false)]
    async fn marks_the_changes_made_by_the_assistant(pool: PgPool) {
        migrate(&pool).await;
        let (company_id, entity_id) = (Uuid::now_v7(), Uuid::now_v7());
        let mut fields = change_record_fields(
            Some(company_id),
            CallerKind::User(Uuid::now_v7()),
            minutes_ago(1),
        );
        fields.action = "fiscal.tax_rule.update".to_string();
        fields.entity = "tax_rule".to_string();
        fields.entity_id = entity_id;
        fields.assistant_connection_id = Some(Uuid::now_v7());
        PgChangeRecordRepository::new(pool.clone())
            .register(ChangeRecord::new(fields).unwrap(), Utc::now(), &inbox())
            .await
            .unwrap();

        let changes = entity_changes(
            &pool,
            company_id,
            "tax_rule",
            entity_id,
            PREFIX,
            &page(1, 20),
        )
        .await
        .unwrap();

        assert!(changes.items[0].by_assistant);
    }
}
