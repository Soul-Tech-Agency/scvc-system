use std::sync::Mutex;

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use shared_kernel::events::{ActionPerformed, InboxEntry};
use shared_kernel::{Page, PageRequest, RepositoryError};
use uuid::Uuid;

use super::{Inbox, paginate};
use crate::application::repositories::traits::assistant_repository::{
    AssistantRepository, ConnectionOwner,
};
use crate::enterprise::entities::assistant_authorization::AssistantAuthorization;
use crate::enterprise::entities::assistant_connection::{AssistantConnection, AssistantToken};
use crate::enterprise::value_objects::secret::SecretHash;

fn owned_by(connection: &AssistantConnection, owner: ConnectionOwner) -> bool {
    match owner {
        ConnectionOwner::Company(id) => connection.company_id == id,
        ConnectionOwner::User(id) => connection.user_id == id,
    }
}

fn conflict(table: &str) -> RepositoryError {
    RepositoryError::Conflict(table.to_string())
}

#[derive(Default)]
pub struct FakeAssistantRepository {
    authorizations: Mutex<Vec<AssistantAuthorization>>,
    connections: Mutex<Vec<AssistantConnection>>,
    tokens: Mutex<Vec<AssistantToken>>,
    actions: Mutex<Vec<ActionPerformed>>,
    inbox: Inbox,
}

impl FakeAssistantRepository {
    pub fn with(
        authorizations: Vec<AssistantAuthorization>,
        connections: Vec<AssistantConnection>,
        tokens: Vec<AssistantToken>,
    ) -> Self {
        Self {
            authorizations: Mutex::new(authorizations),
            connections: Mutex::new(connections),
            tokens: Mutex::new(tokens),
            ..Self::default()
        }
    }

    pub fn authorization(&self, id: Uuid) -> Option<AssistantAuthorization> {
        self.authorizations
            .lock()
            .unwrap()
            .iter()
            .find(|stored| stored.id() == id)
            .cloned()
    }

    pub fn connections(&self) -> Vec<AssistantConnection> {
        self.connections.lock().unwrap().clone()
    }

    pub fn connection(&self, id: Uuid) -> Option<AssistantConnection> {
        self.connections()
            .into_iter()
            .find(|stored| stored.id == id)
    }

    pub fn tokens(&self) -> Vec<AssistantToken> {
        self.tokens.lock().unwrap().clone()
    }

    pub fn actions(&self) -> Vec<ActionPerformed> {
        self.actions.lock().unwrap().clone()
    }

    pub fn inbox_contains(&self, entry: &InboxEntry) -> bool {
        self.inbox.contains(entry)
    }

    fn act(&self, action: &ActionPerformed) {
        self.actions.lock().unwrap().push(action.clone());
    }

    fn replace(&self, authorization: &AssistantAuthorization) {
        let mut stored = self.authorizations.lock().unwrap();
        stored.retain(|other| other.id() != authorization.id());
        stored.push(authorization.clone());
    }

    fn revoke_ids(&self, ids: &[Uuid], revoked_at: DateTime<Utc>) -> usize {
        let mut changed = 0;
        for connection in self.connections.lock().unwrap().iter_mut() {
            if ids.contains(&connection.id) && connection.revoked_at.is_none() {
                connection.revoked_at = Some(revoked_at);
                changed += 1;
            }
        }
        changed
    }
}

#[async_trait]
impl AssistantRepository for FakeAssistantRepository {
    async fn find_authorization(
        &self,
        id: Uuid,
    ) -> Result<Option<AssistantAuthorization>, RepositoryError> {
        Ok(self.authorization(id))
    }

    async fn find_authorization_by_code(
        &self,
        code_hash: &SecretHash,
    ) -> Result<Option<AssistantAuthorization>, RepositoryError> {
        Ok(self
            .authorizations
            .lock()
            .unwrap()
            .iter()
            .find(|stored| {
                stored
                    .grant()
                    .is_some_and(|grant| &grant.code_hash == code_hash)
            })
            .cloned())
    }

    async fn register_authorization(
        &self,
        authorization: &AssistantAuthorization,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        self.authorizations
            .lock()
            .unwrap()
            .push(authorization.clone());
        self.act(action);
        Ok(())
    }

    async fn decide_authorization(
        &self,
        authorization: &AssistantAuthorization,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        if self
            .authorization(authorization.id())
            .is_none_or(|stored| stored.decision().is_some())
        {
            return Err(conflict("auth.assistant_authorizations"));
        }
        self.replace(authorization);
        self.act(action);
        Ok(())
    }

    async fn redeem_code(
        &self,
        authorization: &AssistantAuthorization,
        connection: &AssistantConnection,
        tokens: &[AssistantToken],
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        if self
            .authorization(authorization.id())
            .and_then(|stored| stored.grant().map(|grant| grant.used_at.is_none()))
            != Some(true)
        {
            return Err(conflict("auth.assistant_codes"));
        }
        self.replace(authorization);
        self.connections.lock().unwrap().push(connection.clone());
        self.tokens.lock().unwrap().extend_from_slice(tokens);
        self.act(action);
        Ok(())
    }

    async fn find_token(
        &self,
        token_hash: &SecretHash,
    ) -> Result<Option<(AssistantToken, AssistantConnection)>, RepositoryError> {
        let token = self
            .tokens()
            .into_iter()
            .find(|token| &token.token_hash == token_hash);
        Ok(token.and_then(|token| {
            self.connection(token.connection_id)
                .map(|connection| (token, connection))
        }))
    }

    async fn rotate(
        &self,
        spent: &AssistantToken,
        tokens: &[AssistantToken],
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        let mut stored = self.tokens.lock().unwrap();
        let Some(old) = stored
            .iter_mut()
            .find(|token| token.id == spent.id && token.spent_at.is_none())
        else {
            return Err(conflict("auth.assistant_tokens"));
        };
        old.spent_at = spent.spent_at;
        stored.extend_from_slice(tokens);
        drop(stored);
        for connection in self.connections.lock().unwrap().iter_mut() {
            if connection.id == spent.connection_id {
                connection.last_refreshed_at = spent.spent_at;
            }
        }
        self.act(action);
        Ok(())
    }

    async fn find_connection(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<AssistantConnection>, RepositoryError> {
        Ok(self.connection(id).filter(|connection| {
            connection.company_id == company_id && connection.revoked_at.is_none()
        }))
    }

    async fn list_connections(
        &self,
        company_id: Uuid,
        user_id: Option<Uuid>,
        page: &PageRequest,
    ) -> Result<Page<AssistantConnection>, RepositoryError> {
        let mut connections: Vec<AssistantConnection> = self
            .connections()
            .into_iter()
            .filter(|connection| {
                connection.company_id == company_id
                    && connection.revoked_at.is_none()
                    && user_id.is_none_or(|user_id| connection.user_id == user_id)
            })
            .collect();
        connections.sort_by_key(|connection| {
            (
                connection.last_used_at.is_none(),
                std::cmp::Reverse((
                    connection.last_used_at,
                    connection.created_at,
                    connection.id,
                )),
            )
        });
        Ok(paginate(connections, page))
    }

    async fn revoke_connection(
        &self,
        id: Uuid,
        revoked_at: DateTime<Utc>,
        action: &ActionPerformed,
    ) -> Result<bool, RepositoryError> {
        let changed = self.revoke_ids(&[id], revoked_at) > 0;
        if changed {
            self.act(action);
        }
        Ok(changed)
    }

    async fn active_connection_ids(
        &self,
        owner: ConnectionOwner,
    ) -> Result<Vec<Uuid>, RepositoryError> {
        let mut ids: Vec<Uuid> = self
            .connections()
            .into_iter()
            .filter(|connection| owned_by(connection, owner) && connection.revoked_at.is_none())
            .map(|connection| connection.id)
            .collect();
        ids.sort();
        Ok(ids)
    }

    async fn revoke_connections(
        &self,
        owner: ConnectionOwner,
        revoked_at: DateTime<Utc>,
        action: &ActionPerformed,
        inbox: &InboxEntry,
    ) -> Result<bool, RepositoryError> {
        if !self.inbox.record(inbox) {
            return Ok(false);
        }
        let ids = self.active_connection_ids(owner).await?;
        if self.revoke_ids(&ids, revoked_at) > 0 {
            self.act(action);
        }
        Ok(true)
    }

    async fn count_connections(&self, owner: ConnectionOwner) -> Result<i64, RepositoryError> {
        Ok(self
            .connections()
            .iter()
            .filter(|connection| owned_by(connection, owner))
            .count() as i64)
    }

    async fn purge_connections(
        &self,
        owner: ConnectionOwner,
        action: &ActionPerformed,
        inbox: &InboxEntry,
    ) -> Result<bool, RepositoryError> {
        if !self.inbox.record(inbox) {
            return Ok(false);
        }
        let purged: Vec<Uuid> = self
            .connections()
            .iter()
            .filter(|connection| owned_by(connection, owner))
            .map(|connection| connection.id)
            .collect();
        self.connections
            .lock()
            .unwrap()
            .retain(|connection| !purged.contains(&connection.id));
        self.tokens
            .lock()
            .unwrap()
            .retain(|token| !purged.contains(&token.connection_id));
        if !purged.is_empty() {
            self.act(action);
        }
        Ok(true)
    }

    async fn record_inbox(&self, entry: &InboxEntry) -> Result<(), RepositoryError> {
        self.inbox.record(entry);
        Ok(())
    }

    async fn count_stale(&self, before: DateTime<Utc>) -> Result<i64, RepositoryError> {
        let authorizations = self
            .authorizations
            .lock()
            .unwrap()
            .iter()
            .filter(|stored| stored.created_at() < before)
            .count();
        let tokens = self
            .tokens()
            .iter()
            .filter(|token| token.expires_at < before)
            .count();
        Ok((authorizations + tokens) as i64)
    }

    async fn clean_up(
        &self,
        before: DateTime<Utc>,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        self.authorizations
            .lock()
            .unwrap()
            .retain(|stored| stored.created_at() >= before);
        self.tokens
            .lock()
            .unwrap()
            .retain(|token| token.expires_at >= before);
        self.act(action);
        Ok(())
    }
}
