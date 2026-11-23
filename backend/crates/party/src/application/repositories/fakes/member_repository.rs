use async_trait::async_trait;
use shared_kernel::{Page, PageRequest, RepositoryError};
use uuid::Uuid;

use super::{FakeParty, State, paginate};
use crate::application::queries::{Membership, NamedMembership};
use crate::application::repositories::{MemberDetails, MemberRepository};
use crate::enterprise::entities::Member;
use crate::enterprise::value_objects::Role;

fn details(state: &State, member: &Member) -> Option<MemberDetails> {
    let user = state.users.iter().find(|u| u.id() == member.user_id())?;
    Some(MemberDetails {
        member: member.clone(),
        name: user.name().to_string(),
        email: user.email().clone(),
        phone: Some(user.phone().clone()),
    })
}

fn active_members(state: &State, company_id: Uuid) -> Vec<MemberDetails> {
    state
        .companies
        .iter()
        .filter(|c| c.id() == company_id && c.deleted_at().is_none())
        .flat_map(|c| c.members().iter().filter(|m| m.is_active()))
        .filter_map(|m| details(state, m))
        .collect()
}

#[async_trait]
impl MemberRepository for FakeParty {
    async fn find_by_id(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<MemberDetails>, RepositoryError> {
        let state = self.state();
        Ok(state
            .companies
            .iter()
            .filter(|c| c.id() == company_id && c.deleted_at().is_none())
            .find_map(|c| c.member(id))
            .and_then(|m| details(&state, m)))
    }

    async fn list(
        &self,
        company_id: Uuid,
        page: &PageRequest,
    ) -> Result<Page<MemberDetails>, RepositoryError> {
        let mut members = active_members(&self.state(), company_id);
        members.sort_by(|a, b| {
            (b.member.created_at(), b.member.id()).cmp(&(a.member.created_at(), a.member.id()))
        });
        Ok(paginate(members, page))
    }

    async fn find_membership(
        &self,
        company_id: Uuid,
        user_id: Uuid,
    ) -> Result<Option<NamedMembership>, RepositoryError> {
        let state = self.state();
        Ok(state
            .companies
            .iter()
            .filter(|c| c.id() == company_id && c.deleted_at().is_none())
            .find_map(|company| {
                let member = company
                    .members()
                    .iter()
                    .find(|m| m.user_id() == user_id && m.is_active())?;
                let owner = member.role() == Role::Owner;
                Some(NamedMembership {
                    membership: Membership {
                        owner,
                        permissions: member
                            .permissions()
                            .iter()
                            .map(|p| p.as_str().to_string())
                            .collect(),
                        kind: company.kind(),
                    },
                    company_name: company.name().to_string(),
                })
            }))
    }
}
