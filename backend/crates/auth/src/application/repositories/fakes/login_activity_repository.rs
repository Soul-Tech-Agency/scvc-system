use std::sync::Mutex;

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use shared_kernel::RepositoryError;
use uuid::Uuid;

use crate::application::repositories::traits::login_activity_repository::LoginActivityRepository;
use crate::enterprise::entities::login_activity::{LoginActivity, TRY_WINDOW, Tried, is_locked};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LoginNotice {
    pub user_id: Uuid,
    pub notified_at: DateTime<Utc>,
}

#[derive(Default)]
pub struct FakeLoginActivityRepository {
    activity: Mutex<Vec<LoginActivity>>,
    notices: Mutex<Vec<LoginNotice>>,
}

impl FakeLoginActivityRepository {
    pub fn with(activity: Vec<LoginActivity>, notices: Vec<LoginNotice>) -> Self {
        Self {
            activity: Mutex::new(activity),
            notices: Mutex::new(notices),
        }
    }

    pub fn all(&self) -> Vec<LoginActivity> {
        self.activity.lock().unwrap().clone()
    }

    pub fn notices(&self) -> Vec<LoginNotice> {
        self.notices.lock().unwrap().clone()
    }

    pub fn remove_where(&self, condition: impl Fn(&LoginActivity) -> bool) {
        self.activity.lock().unwrap().retain(|row| !condition(row));
    }

    pub fn remove_notices_where(&self, condition: impl Fn(&LoginNotice) -> bool) {
        self.notices.lock().unwrap().retain(|row| !condition(row));
    }
}

#[async_trait]
impl LoginActivityRepository for FakeLoginActivityRepository {
    async fn record_try(&self, activity: &LoginActivity) -> Result<Tried, RepositoryError> {
        let now = activity.occurred_at();
        let mut rows = self.activity.lock().unwrap();
        let of_source = |row: &&LoginActivity| {
            row.source_key().is_some() && row.source_key() == activity.source_key()
        };
        let mut tries: Vec<DateTime<Utc>> = rows
            .iter()
            .filter(of_source)
            .map(LoginActivity::occurred_at)
            .collect();
        tries.sort();
        if is_locked(&tries, now) {
            return Ok(Tried::Locked);
        }

        rows.push(activity.clone());
        let recent: Vec<&LoginActivity> = rows
            .iter()
            .filter(|row| row.occurred_at() > now - TRY_WINDOW)
            .collect();
        let account = recent
            .iter()
            .filter(|row| row.account_key() == activity.account_key())
            .count();
        let source = recent.iter().filter(|row| of_source(row)).count();
        Ok(Tried::of(account as i64, source as i64))
    }
}
