use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use shared_kernel::events::{ActionPerformed, InboxEntry};
use shared_kernel::{Page, PageRequest, RepositoryError};
use uuid::Uuid;

use super::{Inbox, paginate};
use crate::application::repositories::traits::assistant_repository::{
    AssistantRepository, CompanyConnection, ConnectionOwner, ConnectionsEnd, RETRY_CONFLICT,
    RowRemoval,
};
use crate::enterprise::entities::assistant_authorization::AssistantAuthorization;
use crate::enterprise::entities::assistant_connection::{
    AssistantConnection, AssistantToken, CompanyRemoval, RevokeReason,
};
use crate::enterprise::value_objects::secret::SecretHash;

type LastUse = (Option<DateTime<Utc>>, DateTime<Utc>, Uuid);

fn owned_by(connection: &AssistantConnection, owner: ConnectionOwner) -> bool {
    match owner {
        ConnectionOwner::Company(id) => connection.active_company(id).is_some(),
        ConnectionOwner::User(id) => connection.user_id == id && !connection.is_revoked(),
    }
}

fn conflict(table: &str) -> RepositoryError {
    RepositoryError::Conflict(table.to_string())
}

fn last_used_first<T>(items: &mut [T], key: impl Fn(&T) -> LastUse) {
    items.sort_by_key(|item| {
        let (last_used_at, created_at, id) = key(item);
        (
            last_used_at.is_none(),
            std::cmp::Reverse((last_used_at, created_at, id)),
        )
    });
}

#[derive(Default)]
pub struct FakeAssistantRepository {
    authorizations: Mutex<Vec<AssistantAuthorization>>,
    connections: Mutex<Vec<AssistantConnection>>,
    tokens: Mutex<Vec<AssistantToken>>,
    actions: Mutex<Vec<ActionPerformed>>,
    inbox: Inbox,
    abort_next: AtomicBool,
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

    /// The next `redeem_code` or `rotate` fails as a transaction the database aborted.
    pub fn abort_next_transaction(&self) {
        self.abort_next.store(true, Ordering::SeqCst);
    }

    fn aborted(&self) -> Result<(), RepositoryError> {
        if self.abort_next.swap(false, Ordering::SeqCst) {
            return Err(RepositoryError::Conflict(RETRY_CONFLICT.to_string()));
        }
        Ok(())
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

    fn act_all(&self, actions: &[ActionPerformed]) {
        self.actions.lock().unwrap().extend_from_slice(actions);
    }

    fn replace(&self, authorization: &AssistantAuthorization) {
        let mut stored = self.authorizations.lock().unwrap();
        stored.retain(|other| other.id() != authorization.id());
        stored.push(authorization.clone());
    }

    fn revoke_ids(&self, ids: &[Uuid], reason: RevokeReason, revoked_at: DateTime<Utc>) -> usize {
        self.connections
            .lock()
            .unwrap()
            .iter_mut()
            .filter(|connection| ids.contains(&connection.id))
            .map(|connection| connection.revoke(reason, revoked_at))
            .filter(|changed| *changed)
            .count()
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
        actions: &[ActionPerformed],
    ) -> Result<(), RepositoryError> {
        if self
            .authorization(authorization.id())
            .is_none_or(|stored| stored.decision().is_some())
        {
            return Err(conflict("auth.assistant_authorizations"));
        }
        self.replace(authorization);
        self.act_all(actions);
        Ok(())
    }

    async fn redeem_code(
        &self,
        authorization: &AssistantAuthorization,
        connection: &AssistantConnection,
        tokens: &[AssistantToken],
        replaced: &[Uuid],
        actions: &[ActionPerformed],
    ) -> Result<(), RepositoryError> {
        self.aborted()?;
        if self
            .authorization(authorization.id())
            .and_then(|stored| stored.grant().map(|grant| grant.used_at.is_none()))
            != Some(true)
        {
            return Err(conflict("auth.assistant_codes"));
        }
        let replaceable = self
            .connections()
            .into_iter()
            .filter(|previous| connection.replaces(previous))
            .all(|previous| replaced.contains(&previous.id));
        if !replaceable {
            return Err(conflict("auth.assistant_connections"));
        }
        self.replace(authorization);
        self.revoke_ids(replaced, RevokeReason::Replaced, connection.created_at);
        self.connections.lock().unwrap().push(connection.clone());
        self.tokens.lock().unwrap().extend_from_slice(tokens);
        self.act_all(actions);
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
        actions: &[ActionPerformed],
    ) -> Result<(), RepositoryError> {
        self.aborted()?;
        if self
            .connection(spent.connection_id)
            .is_none_or(|connection| connection.is_revoked())
        {
            return Err(conflict("auth.assistant_connections"));
        }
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
            if connection.id == spent.connection_id && !connection.is_revoked() {
                connection.last_refreshed_at = spent.spent_at;
            }
        }
        self.act_all(actions);
        Ok(())
    }

    async fn find_connection(
        &self,
        id: Uuid,
    ) -> Result<Option<AssistantConnection>, RepositoryError> {
        Ok(self.connection(id))
    }

    async fn find_replaceable(
        &self,
        user_id: Uuid,
        client_id: &str,
        redirect_uri: &str,
        resource: &str,
    ) -> Result<Vec<AssistantConnection>, RepositoryError> {
        Ok(self
            .connections()
            .into_iter()
            .filter(|connection| {
                !connection.is_revoked()
                    && connection.user_id == user_id
                    && connection.client_id == client_id
                    && connection.redirect_uri.as_deref() == Some(redirect_uri)
                    && connection.resource == resource
            })
            .collect())
    }

    async fn list_own_connections(
        &self,
        user_id: Uuid,
        page: &PageRequest,
    ) -> Result<Page<AssistantConnection>, RepositoryError> {
        let mut connections: Vec<AssistantConnection> = self
            .connections()
            .into_iter()
            .filter(|connection| connection.user_id == user_id && !connection.is_revoked())
            .collect();
        last_used_first(&mut connections, |connection| {
            (
                connection.last_used_at,
                connection.created_at,
                connection.id,
            )
        });
        Ok(paginate(connections, page))
    }

    async fn list_company_connections(
        &self,
        company_id: Uuid,
        page: &PageRequest,
    ) -> Result<Page<CompanyConnection>, RepositoryError> {
        let mut connections: Vec<CompanyConnection> = self
            .connections()
            .into_iter()
            .filter_map(|connection| {
                let row = connection.active_company(company_id)?.clone();
                let other_companies = connection.active_companies().count() as i64 - 1;
                Some(CompanyConnection {
                    connection: AssistantConnection {
                        companies: vec![row],
                        ..connection
                    },
                    other_companies,
                })
            })
            .collect();
        last_used_first(&mut connections, |found| {
            (
                found.connection.companies[0].last_used_at,
                found.connection.created_at,
                found.connection.id,
            )
        });
        Ok(paginate(connections, page))
    }

    async fn revoke_connection(
        &self,
        connection: &AssistantConnection,
        actions: &[ActionPerformed],
    ) -> Result<bool, RepositoryError> {
        let (Some(reason), Some(revoked_at)) = (connection.revoked_reason, connection.revoked_at)
        else {
            return Err(conflict("auth.assistant_connections"));
        };
        let changed = self.revoke_ids(&[connection.id], reason, revoked_at) > 0;
        if changed {
            self.act_all(actions);
        }
        Ok(changed)
    }

    async fn remove_company(
        &self,
        removal: &RowRemoval,
        remove_action: &ActionPerformed,
        revoke_action: &ActionPerformed,
    ) -> Result<CompanyRemoval, RepositoryError> {
        let mut connections = self.connections.lock().unwrap();
        let Some(connection) = connections
            .iter_mut()
            .find(|connection| connection.id == removal.connection_id)
        else {
            return Ok(CompanyRemoval::NotActive);
        };
        let result = connection.remove_company(
            removal.row_id,
            removal.only_company,
            removal.reason,
            removal.removed_by,
            removal.removed_at,
        );
        drop(connections);
        match result {
            CompanyRemoval::NotActive => {}
            CompanyRemoval::Removed => self.act(remove_action),
            CompanyRemoval::ConnectionRevoked => {
                self.act(remove_action);
                self.act(revoke_action);
            }
        }
        Ok(result)
    }

    async fn active_connection_ids(
        &self,
        owner: ConnectionOwner,
    ) -> Result<Vec<Uuid>, RepositoryError> {
        let mut ids: Vec<Uuid> = self
            .connections()
            .into_iter()
            .filter(|connection| owned_by(connection, owner))
            .map(|connection| connection.id)
            .collect();
        ids.sort();
        Ok(ids)
    }

    async fn revoke_connections(
        &self,
        end: ConnectionsEnd,
        revoked_at: DateTime<Utc>,
        action: &ActionPerformed,
        inbox: &InboxEntry,
    ) -> Result<bool, RepositoryError> {
        if !self.inbox.record(inbox) {
            return Ok(false);
        }
        let ids = self.active_connection_ids(end.owner()).await?;
        let changed = match end {
            ConnectionsEnd::UserRemoved(_) => {
                self.revoke_ids(&ids, RevokeReason::UserRemoved, revoked_at)
            }
            ConnectionsEnd::CompanyLeft(company_id, company_reason) => self
                .connections
                .lock()
                .unwrap()
                .iter_mut()
                .filter(|connection| ids.contains(&connection.id))
                .filter_map(|connection| {
                    let row = connection.active_company(company_id)?.id;
                    Some(connection.remove_company(row, None, company_reason, None, revoked_at))
                })
                .filter(|removal| *removal != CompanyRemoval::NotActive)
                .count(),
        };
        if changed > 0 {
            self.act(action);
        }
        Ok(true)
    }

    async fn count_connections(&self, owner: ConnectionOwner) -> Result<i64, RepositoryError> {
        Ok(self
            .connections()
            .iter()
            .filter(|connection| match owner {
                ConnectionOwner::Company(id) => connection
                    .companies
                    .iter()
                    .any(|company| company.company_id == id),
                ConnectionOwner::User(id) => connection.user_id == id,
            })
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
        let touched = self.count_connections(owner).await?;
        let mut connections = self.connections.lock().unwrap();
        match owner {
            ConnectionOwner::Company(id) => {
                for connection in connections.iter_mut() {
                    connection
                        .companies
                        .retain(|company| company.company_id != id);
                }
                connections.retain(|connection| !connection.companies.is_empty());
            }
            ConnectionOwner::User(id) => connections.retain(|connection| connection.user_id != id),
        }
        let kept: Vec<Uuid> = connections.iter().map(|connection| connection.id).collect();
        drop(connections);
        self.tokens
            .lock()
            .unwrap()
            .retain(|token| kept.contains(&token.connection_id));
        if touched > 0 {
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
