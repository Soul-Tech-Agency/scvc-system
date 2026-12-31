use std::sync::Mutex;

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use shared_kernel::RepositoryError;
use uuid::Uuid;

use crate::application::repositories::traits::login_activity_repository::LoginActivityRepository;
use crate::enterprise::entities::login_activity::{
    CODE_REQUEST_WINDOW, CodeRequest, LoginActivity, SOURCE_CODE_REQUESTS, TRY_WINDOW, Tried,
    is_locked,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LoginNotice {
    pub user_id: Uuid,
    pub notified_at: DateTime<Utc>,
}

#[derive(Default)]
pub struct FakeLoginActivityRepository {
    activity: Mutex<Vec<LoginActivity>>,
    code_requests: Mutex<Vec<CodeRequest>>,
    notices: Mutex<Vec<LoginNotice>>,
}

fn same_source(row: &LoginActivity, activity: &LoginActivity) -> bool {
    row.source_key().is_some() && row.source_key() == activity.source_key()
}

fn locked(rows: &[LoginActivity], activity: &LoginActivity) -> bool {
    let mut tries: Vec<DateTime<Utc>> = rows
        .iter()
        .filter(|row| same_source(row, activity))
        .map(LoginActivity::occurred_at)
        .collect();
    tries.sort();
    is_locked(&tries, activity.occurred_at())
}

impl FakeLoginActivityRepository {
    pub fn with(activity: Vec<LoginActivity>, notices: Vec<LoginNotice>) -> Self {
        Self {
            activity: Mutex::new(activity),
            notices: Mutex::new(notices),
            ..Self::default()
        }
    }

    pub fn all(&self) -> Vec<LoginActivity> {
        self.activity.lock().unwrap().clone()
    }

    pub fn code_requests(&self) -> Vec<CodeRequest> {
        self.code_requests.lock().unwrap().clone()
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
        if locked(&rows, activity) {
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
        let source = recent
            .iter()
            .filter(|row| same_source(row, activity))
            .count();
        Ok(Tried::of(account as i64, source as i64))
    }

    async fn is_source_locked(&self, activity: &LoginActivity) -> Result<bool, RepositoryError> {
        Ok(locked(&self.activity.lock().unwrap(), activity))
    }

    async fn record_code_request(&self, request: &CodeRequest) -> Result<bool, RepositoryError> {
        let mut requests = self.code_requests.lock().unwrap();
        let since = request.occurred_at() - CODE_REQUEST_WINDOW;
        let made = requests
            .iter()
            .filter(|row| row.source_key() == request.source_key() && row.occurred_at() > since)
            .count() as i64;
        if made >= SOURCE_CODE_REQUESTS {
            return Ok(false);
        }
        requests.push(request.clone());
        Ok(true)
    }
}
