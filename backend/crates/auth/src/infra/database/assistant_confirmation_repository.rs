use async_trait::async_trait;
use chrono::{DateTime, Utc};
use serde_json::Value;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{RepositoryError, outbox};
use sqlx::PgPool;
use uuid::Uuid;

use super::corrupt;
use crate::application::repositories::traits::assistant_confirmation_repository::AssistantConfirmationRepository;
use crate::enterprise::entities::assistant_confirmation::{
    Approval, AssistantConfirmation, ConfirmationItem, ConfirmationOwner, ItemState,
};
use crate::enterprise::value_objects::secret::SecretHash;

pub struct PgAssistantConfirmationRepository {
    pool: PgPool,
}

impl PgAssistantConfirmationRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[derive(sqlx::FromRow)]
struct ConfirmationRow {
    id: Uuid,
    token_hash: String,
    batch_sha256: String,
    user_id: Uuid,
    company_id: Uuid,
    connection_id: Uuid,
    tool: String,
    summary: Option<Value>,
    approval: Option<String>,
    decided_at: Option<DateTime<Utc>>,
    created_at: DateTime<Utc>,
    expires_at: DateTime<Utc>,
}

#[derive(sqlx::FromRow)]
struct ItemRow {
    index: i32,
    item_sha256: String,
    state: String,
    started_at: Option<DateTime<Utc>>,
    status: Option<i16>,
    response: Option<Value>,
}

fn unexpected(message: &str) -> RepositoryError {
    RepositoryError::Unexpected(message.to_string().into())
}

impl TryFrom<ItemRow> for ConfirmationItem {
    type Error = RepositoryError;

    fn try_from(row: ItemRow) -> Result<Self, Self::Error> {
        let answer = || -> Result<(u16, Value), RepositoryError> {
            let status = row
                .status
                .and_then(|status| u16::try_from(status).ok())
                .ok_or_else(|| unexpected("confirmation item without status"))?;
            Ok((status, row.response.clone().unwrap_or(Value::Null)))
        };
        let state = match row.state.as_str() {
            "pending" => ItemState::Pending,
            "running" => ItemState::Running {
                started_at: row
                    .started_at
                    .ok_or_else(|| unexpected("running item without start"))?,
            },
            "done" => {
                let (status, response) = answer()?;
                ItemState::Done { status, response }
            }
            "failed" => {
                let (status, response) = answer()?;
                ItemState::Failed { status, response }
            }
            _ => return Err(unexpected("unknown confirmation item state")),
        };
        Ok(Self {
            index: row.index,
            item_sha256: row.item_sha256,
            state,
        })
    }
}

macro_rules! confirmation_select {
    () => {
        "SELECT id, token_hash, batch_sha256, user_id, company_id, connection_id, tool,
                summary, approval, decided_at, created_at, expires_at
         FROM auth.assistant_confirmations"
    };
}

impl PgAssistantConfirmationRepository {
    async fn with_items(
        &self,
        row: Option<ConfirmationRow>,
    ) -> Result<Option<AssistantConfirmation>, RepositoryError> {
        let Some(row) = row else {
            return Ok(None);
        };
        let items: Vec<ItemRow> = sqlx::query_as(
            "SELECT index, item_sha256, state, started_at, status, response
             FROM auth.assistant_confirmation_items
             WHERE confirmation_id = $1 ORDER BY index",
        )
        .bind(row.id)
        .fetch_all(&self.pool)
        .await?;
        let approval = match row.approval.as_deref() {
            None => None,
            Some(value) => {
                Some(Approval::parse(value).ok_or_else(|| unexpected("unknown approval state"))?)
            }
        };
        let summary = match row.summary {
            None => None,
            Some(value) => Some(
                serde_json::from_value(value)
                    .map_err(|_| unexpected("confirmation summary is not lines"))?,
            ),
        };
        Ok(Some(AssistantConfirmation {
            id: row.id,
            token_hash: SecretHash::restore(&row.token_hash).map_err(corrupt)?,
            batch_sha256: row.batch_sha256,
            owner: ConfirmationOwner {
                user_id: row.user_id,
                company_id: row.company_id,
                connection_id: row.connection_id,
            },
            tool: row.tool,
            items: items
                .into_iter()
                .map(ConfirmationItem::try_from)
                .collect::<Result<_, _>>()?,
            summary,
            approval,
            decided_at: row.decided_at,
            created_at: row.created_at,
            expires_at: row.expires_at,
        }))
    }
}

#[async_trait]
impl AssistantConfirmationRepository for PgAssistantConfirmationRepository {
    async fn register(&self, confirmation: &AssistantConfirmation) -> Result<(), RepositoryError> {
        let mut tx = self.pool.begin().await?;
        sqlx::query(
            "INSERT INTO auth.assistant_confirmations
                 (id, token_hash, batch_sha256, user_id, company_id, connection_id, tool,
                  item_count, created_at, expires_at, summary, approval)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12)",
        )
        .bind(confirmation.id)
        .bind(confirmation.token_hash.as_str())
        .bind(&confirmation.batch_sha256)
        .bind(confirmation.owner.user_id)
        .bind(confirmation.owner.company_id)
        .bind(confirmation.owner.connection_id)
        .bind(&confirmation.tool)
        .bind(i32::try_from(confirmation.items.len()).unwrap_or(i32::MAX))
        .bind(confirmation.created_at)
        .bind(confirmation.expires_at)
        .bind(
            confirmation
                .summary
                .as_ref()
                .map(|summary| serde_json::json!(summary)),
        )
        .bind(confirmation.approval.map(|approval| approval.as_str()))
        .execute(&mut *tx)
        .await?;
        let indexes: Vec<i32> = confirmation.items.iter().map(|item| item.index).collect();
        let hashes: Vec<&str> = confirmation
            .items
            .iter()
            .map(|item| item.item_sha256.as_str())
            .collect();
        sqlx::query(
            "INSERT INTO auth.assistant_confirmation_items (confirmation_id, index, item_sha256, state)
             SELECT $1, index, item_sha256, 'pending'
             FROM unnest($2::INTEGER[], $3::TEXT[]) AS items (index, item_sha256)",
        )
        .bind(confirmation.id)
        .bind(&indexes)
        .bind(&hashes)
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(())
    }

    async fn find_by_token(
        &self,
        token_hash: &SecretHash,
    ) -> Result<Option<AssistantConfirmation>, RepositoryError> {
        let row: Option<ConfirmationRow> =
            sqlx::query_as(concat!(confirmation_select!(), " WHERE token_hash = $1"))
                .bind(token_hash.as_str())
                .fetch_optional(&self.pool)
                .await?;
        self.with_items(row).await
    }

    async fn is_held_by(
        &self,
        token_hash: &SecretHash,
        owner: ConfirmationOwner,
    ) -> Result<bool, RepositoryError> {
        Ok(sqlx::query_scalar(
            "SELECT EXISTS (
               SELECT 1 FROM auth.assistant_confirmations
               WHERE token_hash = $1 AND user_id = $2 AND company_id = $3 AND connection_id = $4)",
        )
        .bind(token_hash.as_str())
        .bind(owner.user_id)
        .bind(owner.company_id)
        .bind(owner.connection_id)
        .fetch_one(&self.pool)
        .await?)
    }

    async fn start_item(
        &self,
        confirmation_id: Uuid,
        index: i32,
        now: DateTime<Utc>,
    ) -> Result<bool, RepositoryError> {
        let started = sqlx::query(
            "UPDATE auth.assistant_confirmation_items SET state = 'running', started_at = $3
             WHERE confirmation_id = $1 AND index = $2 AND state = 'pending'",
        )
        .bind(confirmation_id)
        .bind(index)
        .bind(now)
        .execute(&self.pool)
        .await?;
        Ok(started.rows_affected() == 1)
    }

    async fn finish_item(
        &self,
        confirmation_id: Uuid,
        index: i32,
        state: &ItemState,
        now: DateTime<Utc>,
    ) -> Result<(), RepositoryError> {
        let (ItemState::Done { status, response } | ItemState::Failed { status, response }) = state
        else {
            return Err(unexpected("finishing an item needs its answer"));
        };
        sqlx::query(
            "UPDATE auth.assistant_confirmation_items
             SET state = $3, status = $4, response = $5, finished_at = $6
             WHERE confirmation_id = $1 AND index = $2 AND state = 'running'",
        )
        .bind(confirmation_id)
        .bind(index)
        .bind(state.as_str())
        .bind(i16::try_from(*status).unwrap_or(i16::MAX))
        .bind(response)
        .bind(now)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    async fn find_by_id(&self, id: Uuid) -> Result<Option<AssistantConfirmation>, RepositoryError> {
        let row: Option<ConfirmationRow> =
            sqlx::query_as(concat!(confirmation_select!(), " WHERE id = $1"))
                .bind(id)
                .fetch_optional(&self.pool)
                .await?;
        self.with_items(row).await
    }

    async fn client_name(&self, connection_id: Uuid) -> Result<Option<String>, RepositoryError> {
        Ok(
            sqlx::query_scalar("SELECT client_name FROM auth.assistant_connections WHERE id = $1")
                .bind(connection_id)
                .fetch_optional(&self.pool)
                .await?,
        )
    }

    async fn decide(
        &self,
        confirmation: &AssistantConfirmation,
        action: &ActionPerformed,
    ) -> Result<bool, RepositoryError> {
        let (Some(approval), Some(decided_at)) = (confirmation.approval, confirmation.decided_at)
        else {
            return Err(unexpected("deciding a confirmation needs its decision"));
        };
        let mut tx = self.pool.begin().await?;
        let decided = sqlx::query(
            "UPDATE auth.assistant_confirmations SET approval = $2, decided_at = $3
             WHERE id = $1 AND approval = 'required' AND expires_at > $3",
        )
        .bind(confirmation.id)
        .bind(approval.as_str())
        .bind(decided_at)
        .execute(&mut *tx)
        .await?;
        if decided.rows_affected() != 1 {
            return Ok(false);
        }
        outbox::enqueue(&mut tx, action, &[]).await?;
        tx.commit().await?;
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::application::usecases::fixtures::secret;
    use crate::enterprise::entities::assistant_confirmation::{Claim, ItemClaim, ItemInput};
    use crate::infra::database::testing::migrate;

    fn owner() -> ConfirmationOwner {
        ConfirmationOwner {
            user_id: Uuid::now_v7(),
            company_id: Uuid::now_v7(),
            connection_id: Uuid::now_v7(),
        }
    }

    async fn registered(
        pool: &PgPool,
    ) -> (PgAssistantConfirmationRepository, AssistantConfirmation) {
        migrate(pool).await;
        let repository = PgAssistantConfirmationRepository::new(pool.clone());
        let items: Vec<ItemInput> = ["Ana", "Bia"]
            .into_iter()
            .map(|name| ItemInput {
                method: "POST".to_string(),
                path: "/partners".to_string(),
                body: json!({ "name": name }),
                summary: None,
            })
            .collect();
        let (_, confirmation) = AssistantConfirmation::issue(
            owner(),
            "party_preview_partners",
            &items,
            false,
            &secret(3),
            Utc::now(),
        )
        .unwrap();
        repository.register(&confirmation).await.unwrap();
        (repository, confirmation)
    }

    #[sqlx::test(migrations = false)]
    async fn stores_and_finds_a_confirmation_by_its_token_hash(pool: PgPool) {
        let (repository, confirmation) = registered(&pool).await;

        let found = repository
            .find_by_token(&confirmation.token_hash)
            .await
            .unwrap()
            .unwrap();

        assert_eq!(found.id, confirmation.id);
        assert_eq!(found.owner, confirmation.owner);
        assert_eq!(found.batch_sha256, confirmation.batch_sha256);
        assert_eq!(found.items, confirmation.items);
        assert!(
            repository
                .find_by_token(&SecretHash::of("scc_unknown"))
                .await
                .unwrap()
                .is_none()
        );
    }

    #[sqlx::test(migrations = false)]
    async fn a_confirmation_is_held_only_by_its_member_company_and_connection(pool: PgPool) {
        let (repository, confirmation) = registered(&pool).await;
        let own = confirmation.owner;
        let another = Uuid::now_v7();
        for (owner, held) in [
            (own, true),
            (
                ConfirmationOwner {
                    user_id: another,
                    ..own
                },
                false,
            ),
            (
                ConfirmationOwner {
                    company_id: another,
                    ..own
                },
                false,
            ),
            (
                ConfirmationOwner {
                    connection_id: another,
                    ..own
                },
                false,
            ),
        ] {
            assert_eq!(
                repository
                    .is_held_by(&confirmation.token_hash, owner)
                    .await
                    .unwrap(),
                held,
                "{owner:?}"
            );
        }
        assert!(
            !repository
                .is_held_by(&SecretHash::of("scc_unknown"), own)
                .await
                .unwrap()
        );
    }

    #[sqlx::test(migrations = false)]
    async fn concurrent_starts_of_one_item_give_one_run(pool: PgPool) {
        let (repository, confirmation) = registered(&pool).await;
        let now = Utc::now();

        let (first, second) = tokio::join!(
            repository.start_item(confirmation.id, 0, now),
            repository.start_item(confirmation.id, 0, now),
        );

        assert_eq!(
            [first.unwrap(), second.unwrap()]
                .iter()
                .filter(|started| **started)
                .count(),
            1
        );
    }

    #[sqlx::test(migrations = false)]
    async fn a_finished_item_keeps_its_answer_for_the_replay(pool: PgPool) {
        let (repository, confirmation) = registered(&pool).await;
        let now = Utc::now();
        assert!(
            repository
                .start_item(confirmation.id, 0, now)
                .await
                .unwrap()
        );
        let answer = json!({ "data": { "id": "x", "name": "Ana" } });
        repository
            .finish_item(
                confirmation.id,
                0,
                &ItemState::Done {
                    status: 201,
                    response: answer.clone(),
                },
                now,
            )
            .await
            .unwrap();

        let found = repository
            .find_by_token(&confirmation.token_hash)
            .await
            .unwrap()
            .unwrap();
        let claim = ItemClaim {
            batch_sha256: &found.batch_sha256,
            index: 0,
            item_sha256: &found.items[0].item_sha256,
        };
        assert_eq!(
            found.claim(found.owner, &claim, now),
            Ok(Claim::Replay {
                status: 201,
                response: answer.clone()
            })
        );
        assert!(
            !repository
                .start_item(confirmation.id, 0, now)
                .await
                .unwrap()
        );
        assert_eq!(
            found.claim(found.owner, &claim, found.expires_at),
            Ok(Claim::Replay {
                status: 201,
                response: answer
            })
        );
    }

    #[sqlx::test(migrations = false)]
    async fn keeps_the_summary_and_decides_an_awaiting_confirmation_once(pool: PgPool) {
        migrate(&pool).await;
        let repository = PgAssistantConfirmationRepository::new(pool.clone());
        let (_, mut confirmation) = AssistantConfirmation::issue(
            owner(),
            "preview_write",
            &[ItemInput {
                method: "POST".to_string(),
                path: "/invoices/issue".to_string(),
                body: json!({ "sale_id": Uuid::now_v7() }),
                summary: Some(vec!["Empresa: X".to_string(), "Emitir".to_string()]),
            }],
            true,
            &secret(4),
            Utc::now(),
        )
        .unwrap();
        repository.register(&confirmation).await.unwrap();

        let found = repository
            .find_by_id(confirmation.id)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(found.id, confirmation.id);
        assert_eq!(found.batch_sha256, confirmation.batch_sha256);
        assert_eq!(found.items, confirmation.items);
        assert_eq!(found.summary, confirmation.summary);
        assert_eq!(found.approval, Some(Approval::Required));
        assert_eq!(found.decided_at, None);

        let owner = confirmation.owner;
        confirmation
            .decide(owner.user_id, owner.company_id, true, Utc::now())
            .unwrap();
        let action = ActionPerformed::new(
            &shared_kernel::Actor::user(
                None,
                owner.user_id,
                owner.company_id,
                false,
                Default::default(),
            ),
            "assistant.confirmation.approve",
            "assistant_confirmation",
            confirmation.id,
        );
        let (first, second) = tokio::join!(
            repository.decide(&confirmation, &action),
            repository.decide(&confirmation, &action),
        );
        assert_eq!(
            [first.unwrap(), second.unwrap()]
                .iter()
                .filter(|done| **done)
                .count(),
            1
        );
        let stored = repository
            .find_by_id(confirmation.id)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(stored.approval, Some(Approval::Approved));
        assert!(stored.decided_at.is_some());
        let events: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM outbox.events
             WHERE event_type = 'ActionPerformed' AND payload::text LIKE '%assistant.confirmation.approve%'",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(events, 1);
        assert!(
            repository
                .find_by_id(Uuid::now_v7())
                .await
                .unwrap()
                .is_none()
        );
    }

    #[sqlx::test(migrations = false)]
    async fn a_confirmation_past_its_expiry_is_never_decided(pool: PgPool) {
        migrate(&pool).await;
        let repository = PgAssistantConfirmationRepository::new(pool.clone());
        let (_, mut confirmation) = AssistantConfirmation::issue(
            owner(),
            "preview_write",
            &[ItemInput {
                method: "POST".to_string(),
                path: "/invoices/issue".to_string(),
                body: json!({}),
                summary: Some(vec!["Emitir".to_string()]),
            }],
            true,
            &secret(5),
            Utc::now() - chrono::TimeDelta::minutes(11),
        )
        .unwrap();
        repository.register(&confirmation).await.unwrap();
        confirmation.approval = Some(Approval::Approved);
        confirmation.decided_at = Some(Utc::now());
        let action = ActionPerformed::new(
            &shared_kernel::Actor::system(None, confirmation.owner.company_id),
            "assistant.confirmation.approve",
            "assistant_confirmation",
            confirmation.id,
        );

        assert!(!repository.decide(&confirmation, &action).await.unwrap());
    }
}
