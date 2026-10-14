use std::sync::Mutex;

use async_trait::async_trait;
use shared_kernel::{Page, PageRequest, RepositoryError};
use uuid::Uuid;

use super::paginate;
use crate::application::repositories::traits::member_repository::{
    MemberDetails, MemberRepository,
};

#[derive(Default)]
pub struct FakeMemberRepository {
    members: Mutex<Vec<MemberDetails>>,
}

impl FakeMemberRepository {
    pub fn with(members: Vec<MemberDetails>) -> Self {
        Self {
            members: Mutex::new(members),
        }
    }

    fn active(&self, company_id: Uuid) -> Vec<MemberDetails> {
        self.members
            .lock()
            .unwrap()
            .iter()
            .filter(|details| {
                details.member.company_id() == company_id && details.member.is_active()
            })
            .cloned()
            .collect()
    }
}

#[async_trait]
impl MemberRepository for FakeMemberRepository {
    async fn find_by_id(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<MemberDetails>, RepositoryError> {
        Ok(self
            .active(company_id)
            .into_iter()
            .find(|details| details.member.id() == id))
    }

    async fn list(
        &self,
        company_id: Uuid,
        page: &PageRequest,
    ) -> Result<Page<MemberDetails>, RepositoryError> {
        let mut members = self.active(company_id);
        members.sort_by_key(|details| {
            std::cmp::Reverse((details.member.created_at(), details.member.id()))
        });
        Ok(paginate(members, page))
    }
}
