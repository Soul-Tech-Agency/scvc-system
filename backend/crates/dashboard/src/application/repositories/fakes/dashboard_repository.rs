use std::collections::HashMap;
use std::sync::Mutex;

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use shared_kernel::RepositoryError;
use shared_kernel::events::{ActionPerformed, InboxEntry};
use uuid::Uuid;

use crate::application::layout_state::{layout_state, personal_fields};
use crate::application::repositories::traits::dashboard_repository::{
    DashboardRepository, EndedDashboard, PurgeScope,
};
use crate::enterprise::entities::dashboard::Dashboard;

#[derive(Default)]
pub struct FakeDashboardRepository {
    rows: Mutex<HashMap<(Uuid, Uuid), Dashboard>>,
    created: Mutex<HashMap<Uuid, DateTime<Utc>>>,
    actions: Mutex<Vec<ActionPerformed>>,
}

impl FakeDashboardRepository {
    pub fn actions(&self) -> Vec<ActionPerformed> {
        self.actions.lock().unwrap().clone()
    }

    pub fn store_created_at(&self, dashboard: Dashboard, created_at: DateTime<Utc>) {
        self.created
            .lock()
            .unwrap()
            .insert(dashboard.id(), created_at);
        self.store(dashboard);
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

    async fn find_created_until(
        &self,
        company_id: Uuid,
        user_id: Uuid,
        created_until: DateTime<Utc>,
    ) -> Result<Option<EndedDashboard>, RepositoryError> {
        let created = self.created.lock().unwrap();
        Ok(self
            .rows
            .lock()
            .unwrap()
            .get(&(company_id, user_id))
            .filter(|row| {
                created
                    .get(&row.id())
                    .is_some_and(|at| *at <= created_until)
            })
            .map(|row| EndedDashboard {
                id: row.id(),
                company_id,
                user_id,
                version: row.version(),
                layout: layout_state(row.layout()),
                personal_fields: personal_fields(row.layout()),
            }))
    }

    async fn delete(
        &self,
        dashboard: &EndedDashboard,
        action: &ActionPerformed,
        _inbox: &InboxEntry,
    ) -> Result<bool, RepositoryError> {
        self.rows
            .lock()
            .unwrap()
            .remove(&(dashboard.company_id, dashboard.user_id));
        self.actions.lock().unwrap().push(action.clone());
        Ok(true)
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
