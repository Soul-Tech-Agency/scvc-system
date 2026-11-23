use std::collections::HashSet;
use std::sync::{Arc, Mutex, MutexGuard};

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use shared_kernel::RepositoryError;
use shared_kernel::events::{ActionPerformed, InboxEntry};
use uuid::Uuid;

use crate::application::repositories::{
    CountAudit, LayoutRepository, PurgeTarget, ResetAudit, SaveAudit, Saved,
};
use crate::enterprise::entities::SavedLayout;
use crate::enterprise::value_objects::{Layout, Scope};

#[derive(Default)]
struct State {
    layouts: Vec<SavedLayout>,
    actions: Vec<ActionPerformed>,
    inbox: HashSet<(Uuid, &'static str)>,
}

#[derive(Default)]
pub(crate) struct FakeDashboard {
    state: Mutex<State>,
}

impl FakeDashboard {
    pub(crate) fn new() -> Arc<Self> {
        Arc::new(Self::default())
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap()
    }

    pub(crate) fn add(&self, layout: SavedLayout) -> SavedLayout {
        self.state().layouts.push(layout.clone());
        layout
    }

    pub(crate) fn layouts(&self) -> Vec<SavedLayout> {
        self.state().layouts.clone()
    }

    pub(crate) fn actions(&self) -> Vec<ActionPerformed> {
        self.state().actions.clone()
    }
}

fn matches(layout: &SavedLayout, company_id: Uuid, scope: Scope) -> bool {
    layout.company_id() == company_id && layout.scope() == scope
}

#[async_trait]
impl LayoutRepository for FakeDashboard {
    async fn find(
        &self,
        company_id: Uuid,
        scope: Scope,
    ) -> Result<Option<SavedLayout>, RepositoryError> {
        Ok(self
            .state()
            .layouts
            .iter()
            .find(|l| matches(l, company_id, scope))
            .cloned())
    }

    async fn save(
        &self,
        company_id: Uuid,
        scope: Scope,
        layout: Layout,
        expected_version: Option<i32>,
        now: DateTime<Utc>,
        audit: SaveAudit,
    ) -> Result<Saved, RepositoryError> {
        let mut state = self.state();
        let position = state
            .layouts
            .iter()
            .position(|l| matches(l, company_id, scope));
        let (previous, saved) = match (position, expected_version) {
            (None, None) => (None, SavedLayout::new(company_id, scope, layout, now)),
            (Some(at), Some(version)) if state.layouts[at].version() == version => {
                let previous = state.layouts.remove(at);
                let saved = previous.replaced(layout, now);
                (Some(previous), saved)
            }
            _ => return Ok(Saved::Changed),
        };
        let action = audit(previous.as_ref(), &saved);
        state.actions.push(action);
        state.layouts.push(saved.clone());
        Ok(Saved::Done(saved))
    }

    async fn reset(
        &self,
        company_id: Uuid,
        scope: Scope,
        audit: ResetAudit,
    ) -> Result<Option<SavedLayout>, RepositoryError> {
        let mut state = self.state();
        let Some(at) = state
            .layouts
            .iter()
            .position(|l| matches(l, company_id, scope))
        else {
            return Ok(None);
        };
        let removed = state.layouts.remove(at);
        let action = audit(&removed);
        state.actions.push(action);
        Ok(Some(removed))
    }

    async fn purge(
        &self,
        target: PurgeTarget,
        inbox: &InboxEntry,
        audit: CountAudit,
    ) -> Result<Option<u64>, RepositoryError> {
        let mut state = self.state();
        if !state.inbox.insert((inbox.event_id, inbox.subscriber)) {
            return Ok(None);
        }
        let before = state.layouts.len();
        state.layouts.retain(|l| match target {
            PurgeTarget::Member {
                company_id,
                user_id,
                up_to,
            } => {
                !(l.company_id() == company_id
                    && l.scope() == Scope::Member(user_id)
                    && l.updated_at() <= up_to)
            }
            PurgeTarget::User(user_id) => l.scope() != Scope::Member(user_id),
            PurgeTarget::Company(company_id) => l.company_id() != company_id,
        });
        let deleted = (before - state.layouts.len()) as u64;
        let action = audit(deleted);
        state.actions.push(action);
        Ok(Some(deleted))
    }
}
