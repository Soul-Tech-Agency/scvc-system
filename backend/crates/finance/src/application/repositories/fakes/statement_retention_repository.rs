use std::sync::{Mutex, MutexGuard};

use async_trait::async_trait;
use chrono::NaiveDate;
use shared_kernel::RepositoryError;
use shared_kernel::events::ActionPerformed;

use crate::application::repositories::traits::statement_retention_repository::{
    PurgedStatement, StatementPurgeAction, StatementRetentionRepository,
};

#[derive(Default)]
pub struct FakeRetentionState {
    pub statements: Vec<PurgedStatement>,
    pub actions: Vec<ActionPerformed>,
    pub calls: Vec<usize>,
    pub fail: bool,
    pub fail_on_call: Option<usize>,
    pub lock_timeout_on_call: Option<usize>,
}

#[derive(Default)]
pub struct FakeStatementRetentionRepository {
    state: Mutex<FakeRetentionState>,
}

impl FakeStatementRetentionRepository {
    pub fn with(statements: Vec<PurgedStatement>) -> Self {
        Self {
            state: Mutex::new(FakeRetentionState {
                statements,
                ..FakeRetentionState::default()
            }),
        }
    }

    pub fn state(&self) -> MutexGuard<'_, FakeRetentionState> {
        self.state.lock().unwrap()
    }
}

#[async_trait]
impl StatementRetentionRepository for FakeStatementRetentionRepository {
    async fn purge_expired(
        &self,
        today: NaiveDate,
        limit: usize,
        action: &StatementPurgeAction<'_>,
    ) -> Result<Vec<PurgedStatement>, RepositoryError> {
        let mut state = self.state();
        state.calls.push(limit);
        if state.fail || state.fail_on_call == Some(state.calls.len()) {
            return Err(RepositoryError::Unexpected("purge failed".into()));
        }
        if state.lock_timeout_on_call == Some(state.calls.len()) {
            return Err(RepositoryError::Conflict(
                shared_kernel::CONTENTION.to_string(),
            ));
        }
        let mut expired: Vec<PurgedStatement> = state
            .statements
            .iter()
            .filter(|statement| statement.retain_until < today)
            .cloned()
            .collect();
        expired.sort_by_key(|statement| (statement.retain_until, statement.id));
        expired.truncate(limit);
        state
            .statements
            .retain(|statement| !expired.iter().any(|purged| purged.id == statement.id));
        let actions: Vec<ActionPerformed> = expired.iter().map(action).collect();
        state.actions.extend(actions);
        Ok(expired)
    }
}
