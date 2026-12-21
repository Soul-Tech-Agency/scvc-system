use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use shared_kernel::UseCaseError;
use tokio::sync::{OwnedSemaphorePermit, Semaphore};
use uuid::Uuid;

pub const READS_AT_ONCE: usize = 2;
pub const READ_WAIT: Duration = Duration::from_secs(5);
pub const BUSY: &str = "reconciliation_busy";

#[derive(Default)]
pub struct ReadGate {
    companies: Mutex<HashMap<Uuid, Arc<Semaphore>>>,
}

pub struct ReadPermit {
    permit: Option<OwnedSemaphorePermit>,
    gate: Arc<ReadGate>,
    company_id: Uuid,
}

pub(crate) fn busy() -> UseCaseError {
    UseCaseError::RateLimited {
        code: BUSY,
        message: "A requisição demorou demais. Tente novamente em instantes.".to_string(),
    }
}

pub fn is_busy(error: &UseCaseError) -> bool {
    matches!(error, UseCaseError::RateLimited { code, .. } if *code == BUSY)
}

impl ReadGate {
    fn companies(&self) -> MutexGuard<'_, HashMap<Uuid, Arc<Semaphore>>> {
        self.companies
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    pub async fn enter(self: &Arc<Self>, company_id: Uuid) -> Result<ReadPermit, UseCaseError> {
        let semaphore = self
            .companies()
            .entry(company_id)
            .or_insert_with(|| Arc::new(Semaphore::new(READS_AT_ONCE)))
            .clone();
        let acquired = tokio::time::timeout(READ_WAIT, semaphore.acquire_owned()).await;
        match acquired {
            Ok(Ok(permit)) => Ok(ReadPermit {
                permit: Some(permit),
                gate: self.clone(),
                company_id,
            }),
            _ => {
                self.forget_idle(company_id);
                Err(busy())
            }
        }
    }

    fn forget_idle(&self, company_id: Uuid) {
        let mut companies = self.companies();
        let idle = companies.get(&company_id).is_some_and(|semaphore| {
            Arc::strong_count(semaphore) == 1 && semaphore.available_permits() == READS_AT_ONCE
        });
        if idle {
            companies.remove(&company_id);
        }
    }

    #[cfg(test)]
    pub fn tracked(&self) -> usize {
        self.companies().len()
    }
}

impl Drop for ReadPermit {
    fn drop(&mut self) {
        drop(self.permit.take());
        self.gate.forget_idle(self.company_id);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test(start_paused = true)]
    async fn a_third_read_of_a_company_waits_then_gives_up() {
        let gate = Arc::new(ReadGate::default());
        let company_id = Uuid::now_v7();
        let first = gate.enter(company_id).await.unwrap();
        let _second = gate.enter(company_id).await.unwrap();
        assert!(is_busy(&gate.enter(company_id).await.err().unwrap()));
        assert!(gate.enter(Uuid::now_v7()).await.is_ok());
        drop(first);
        assert!(gate.enter(company_id).await.is_ok());
    }

    #[tokio::test(start_paused = true)]
    async fn forgets_a_company_with_no_read_running() {
        let gate = Arc::new(ReadGate::default());
        let company_id = Uuid::now_v7();
        let first = gate.enter(company_id).await.unwrap();
        let second = gate.enter(company_id).await.unwrap();
        assert_eq!(gate.tracked(), 1);
        drop(first);
        assert_eq!(gate.tracked(), 1);
        drop(second);
        assert_eq!(gate.tracked(), 0);
        for _ in 0..100 {
            drop(gate.enter(Uuid::now_v7()).await.unwrap());
        }
        assert_eq!(gate.tracked(), 0);
    }
}
