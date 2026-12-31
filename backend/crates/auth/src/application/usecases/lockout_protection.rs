use std::sync::Arc;
use std::time::Duration;

use shared_kernel::{RepositoryError, UseCaseError};
use tokio::sync::Semaphore;
use tokio::time::Instant;
use uuid::Uuid;

use super::answer_floor::{self, ANSWER_FLOOR};
use super::login_code::too_many_attempts;
use super::login_source::source_of;
use crate::application::repositories::traits::login_activity_repository::LoginActivityRepository;
use crate::application::repositories::traits::session_repository::SessionRepository;
use crate::enterprise::entities::login_activity::{CodeRequest, LoginActivity, Source, Tried};
use crate::enterprise::value_objects::contact::Contact;
use crate::enterprise::value_objects::login_code::code_secret::CodeSecret;
use crate::enterprise::value_objects::secret::Secret;

/// The switch of the lock-out protection (ADR 0014, Amendment 1, A7). While it is off, the caps per
/// user hold instead.
pub const LOCKOUT_PROTECTION_ACTIVE: bool = false;
const MAX_WAITING: usize = 256;

/// Counts who confirms codes and who asks for them, and holds the refusals back. The usecases share
/// one, because the refusals of all of them wait in the same places.
pub struct LockoutProtection {
    login_activity: Arc<dyn LoginActivityRepository>,
    sessions: Arc<dyn SessionRepository>,
    code_secret: CodeSecret,
    places: Semaphore,
}

impl LockoutProtection {
    pub fn new(
        login_activity: Arc<dyn LoginActivityRepository>,
        sessions: Arc<dyn SessionRepository>,
        code_secret: CodeSecret,
    ) -> Self {
        Self {
            login_activity,
            sessions,
            code_secret,
            places: Semaphore::new(MAX_WAITING),
        }
    }

    /// `user_id` is empty when the contact has no account.
    pub async fn count_login(
        &self,
        contact: &Contact,
        user_id: Option<Uuid>,
        ip: Option<&str>,
        device: Option<&str>,
    ) -> Result<(LoginActivity, Tried), RepositoryError> {
        let source = self.source(user_id, ip, device).await?;
        let now = shared_kernel::now();
        let activity =
            LoginActivity::login_try(&self.code_secret, contact, user_id, source.as_ref(), now);
        let tried = self.login_activity.record_try(&activity).await?;
        Ok((activity, tried))
    }

    /// For a signed-in confirmation whose code will be compared: how long its refusal waits.
    pub async fn count_confirmation(
        &self,
        user_id: Uuid,
        ip: Option<&str>,
        device: Option<&str>,
    ) -> Result<(LoginActivity, Duration), UseCaseError> {
        let activity = self.confirmation(user_id, ip, device).await?;
        match self.login_activity.record_try(&activity).await? {
            Tried::Locked => Err(too_many_attempts()),
            Tried::Counted { delay } => Ok((activity, delay)),
        }
    }

    /// For a signed-in confirmation without a code to compare, which counts nothing.
    pub async fn refuse_if_locked(
        &self,
        user_id: Uuid,
        ip: Option<&str>,
        device: Option<&str>,
    ) -> Result<(), UseCaseError> {
        let activity = self.confirmation(user_id, ip, device).await?;
        if self.login_activity.is_source_locked(&activity).await? {
            return Err(too_many_attempts());
        }
        Ok(())
    }

    /// Without a source there is nobody to count, and only the limits per contact hold.
    pub async fn allows_code_request(
        &self,
        user_id: Option<Uuid>,
        ip: Option<&str>,
        device: Option<&str>,
    ) -> Result<bool, RepositoryError> {
        let Some(source) = self.source(user_id, ip, device).await? else {
            return Ok(true);
        };
        let request = CodeRequest::new(&self.code_secret, &source, shared_kernel::now());
        self.login_activity.record_code_request(&request).await
    }

    /// Waits until `delay` after `started`. When every place is taken, the answer comes at the
    /// usual floor instead.
    pub async fn wait_out(&self, started: Instant, delay: Duration, answer: &'static str) {
        if delay.is_zero() {
            return;
        }
        let place = (delay > ANSWER_FLOOR).then(|| self.places.try_acquire());
        let delay = match place {
            Some(Err(_)) => ANSWER_FLOOR,
            _ => delay,
        };
        answer_floor::wait_out(started, delay, answer).await;
        drop(place);
    }

    async fn confirmation(
        &self,
        user_id: Uuid,
        ip: Option<&str>,
        device: Option<&str>,
    ) -> Result<LoginActivity, RepositoryError> {
        let source = self.source(Some(user_id), ip, device).await?;
        let now = shared_kernel::now();
        Ok(LoginActivity::confirmation_try(
            &self.code_secret,
            user_id,
            source.as_ref(),
            now,
        ))
    }

    async fn source(
        &self,
        user_id: Option<Uuid>,
        ip: Option<&str>,
        device: Option<&str>,
    ) -> Result<Option<Source>, RepositoryError> {
        let browser = device.and_then(Secret::parse).map(|device| device.hash());
        let ip = ip.and_then(|ip| ip.parse().ok());
        source_of(self.sessions.as_ref(), user_id, browser, ip).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::fixtures::lockout_protection;
    use crate::enterprise::entities::login_activity::MAX_DELAY;

    #[tokio::test(start_paused = true)]
    async fn past_256_refusals_waiting_at_once_the_next_one_comes_after_one_second() {
        let protection = lockout_protection(&Arc::default(), &Arc::default()).unwrap();
        let started = Instant::now();
        let waiting: Vec<_> = (0..MAX_WAITING)
            .map(|_| {
                let protection = protection.clone();
                tokio::spawn(async move { protection.wait_out(started, MAX_DELAY, "test").await })
            })
            .collect();
        tokio::time::sleep(Duration::from_millis(1)).await;

        protection.wait_out(started, Duration::ZERO, "test").await;
        assert!(started.elapsed() < ANSWER_FLOOR);
        protection.wait_out(started, MAX_DELAY, "test").await;
        assert_eq!(started.elapsed(), ANSWER_FLOOR);

        for refusal in waiting {
            refusal.await.unwrap();
        }
        assert_eq!(started.elapsed(), MAX_DELAY);
        let later = Instant::now();
        protection.wait_out(later, MAX_DELAY, "test").await;
        assert_eq!(later.elapsed(), MAX_DELAY);
    }
}
