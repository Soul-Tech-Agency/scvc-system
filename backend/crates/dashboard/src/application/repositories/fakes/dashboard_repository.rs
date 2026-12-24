use std::collections::HashMap;
use std::sync::Mutex;

use async_trait::async_trait;
use shared_kernel::RepositoryError;
use shared_kernel::events::{ActionPerformed, InboxEntry};
use uuid::Uuid;

use crate::application::repositories::traits::dashboard_repository::{
    DashboardRepository, PurgeScope,
};
use crate::enterprise::entities::dashboard::Dashboard;

#[derive(Default)]
pub struct FakeDashboardRepository {
    rows: Mutex<HashMap<(Uuid, Uuid), Dashboard>>,
    actions: Mutex<Vec<ActionPerformed>>,
}

impl FakeDashboardRepository {
    pub fn actions(&self) -> Vec<ActionPerformed> {
        self.actions.lock().unwrap().clone()
    }

    pub fn store(&self, dashboard: Dashboard) {
        self.rows
            .lock()
            .unwrap()
            .insert((dashboard.company_id(), dashboard.user_id()), dashboard);
    }
}

fn in_scope(scope: PurgeScope, dashboard: &Dashboard) -> bool {
    match scope {
        PurgeScope::User(id) => dashboard.user_id() == id,
        PurgeScope::Company(id) => dashboard.company_id() == id,
    }
}

#[async_trait]
impl DashboardRepository for FakeDashboardRepository {
    async fn find(
        &self,
        company_id: Uuid,
        user_id: Uuid,
    ) -> Result<Option<Dashboard>, RepositoryError> {
        Ok(self
            .rows
            .lock()
            .unwrap()
            .get(&(company_id, user_id))
            .cloned())
    }

    async fn insert(
        &self,
        dashboard: &Dashboard,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        self.store(dashboard.clone());
        self.actions.lock().unwrap().push(action.clone());
        Ok(())
    }

    async fn update(
        &self,
        dashboard: &Dashboard,
        _read_version: i32,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        self.store(dashboard.clone());
        self.actions.lock().unwrap().push(action.clone());
        Ok(())
    }

    async fn count(&self, scope: PurgeScope) -> Result<i64, RepositoryError> {
        let rows = self.rows.lock().unwrap();
        let count = rows.values().filter(|row| in_scope(scope, row)).count();
        Ok(i64::try_from(count).unwrap())
    }

    async fn purge(
        &self,
        scope: PurgeScope,
        action: &ActionPerformed,
        _inbox: &InboxEntry,
    ) -> Result<bool, RepositoryError> {
        self.rows
            .lock()
            .unwrap()
            .retain(|_, row| !in_scope(scope, row));
        self.actions.lock().unwrap().push(action.clone());
        Ok(true)
    }

    async fn record_inbox(&self, _inbox: &InboxEntry) -> Result<(), RepositoryError> {
        Ok(())
    }
}
