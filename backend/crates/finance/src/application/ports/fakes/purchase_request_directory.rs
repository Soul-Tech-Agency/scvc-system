use std::sync::Mutex;

use async_trait::async_trait;
use shared_kernel::UseCaseError;
use uuid::Uuid;

use crate::application::ports::purchase_request_directory::{
    PurchaseRequestDirectory, PurchaseRequestInfo,
};

#[derive(Default)]
struct State {
    requests: Vec<(Uuid, PurchaseRequestInfo)>,
    calls: Vec<Vec<Uuid>>,
    failing: bool,
}

#[derive(Default)]
pub struct FakePurchaseRequestDirectory {
    state: Mutex<State>,
}

impl FakePurchaseRequestDirectory {
    pub fn set(&self, company_id: Uuid, request: PurchaseRequestInfo) {
        self.state
            .lock()
            .unwrap()
            .requests
            .push((company_id, request));
    }

    pub fn forget(&self, id: Uuid) {
        self.state
            .lock()
            .unwrap()
            .requests
            .retain(|(_, request)| request.id != id);
    }

    pub fn fail(&self) {
        self.state.lock().unwrap().failing = true;
    }

    pub fn calls(&self) -> Vec<Vec<Uuid>> {
        self.state.lock().unwrap().calls.clone()
    }
}

#[async_trait]
impl PurchaseRequestDirectory for FakePurchaseRequestDirectory {
    async fn find(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<Vec<PurchaseRequestInfo>, UseCaseError> {
        let mut state = self.state.lock().unwrap();
        state.calls.push(ids.to_vec());
        if state.failing {
            return Err(UseCaseError::Repository(
                shared_kernel::RepositoryError::Unexpected("procurement is down".into()),
            ));
        }
        Ok(state
            .requests
            .iter()
            .filter(|(company, request)| *company == company_id && ids.contains(&request.id))
            .map(|(_, request)| request.clone())
            .collect())
    }
}
