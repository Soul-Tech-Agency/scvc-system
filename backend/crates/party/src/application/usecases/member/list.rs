use std::sync::Arc;

use shared_kernel::{Actor, PageMeta, PageRequest, UseCaseError};

use crate::application::repositories::traits::member_repository::{
    MemberDetails, MemberRepository,
};

pub struct ListMembersRequest {
    pub page: Option<u32>,
    pub per_page: Option<u32>,
}

pub struct ListMembersResponse {
    pub data: Vec<MemberDetails>,
    pub meta: PageMeta,
}

pub struct ListMembersUseCase {
    member_repository: Arc<dyn MemberRepository>,
}

impl ListMembersUseCase {
    pub fn new(member_repository: Arc<dyn MemberRepository>) -> Self {
        Self { member_repository }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ListMembersRequest,
    ) -> Result<ListMembersResponse, UseCaseError> {
        actor.require("member:read")?;
        let page = PageRequest::new(request.page, request.per_page)?;

        let members = self
            .member_repository
            .list(actor.company_id(), &page)
            .await?;

        Ok(ListMembersResponse {
            data: members.items,
            meta: PageMeta::new(&page, members.total),
        })
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use uuid::Uuid;

    use super::*;
    use crate::application::repositories::fakes::member_repository::FakeMemberRepository;
    use crate::application::usecases::fixtures::{
        ana, bruno, company_owned_by, owner_of, restricted_in,
    };
    use crate::enterprise::entities::member::Member;
    use crate::enterprise::entities::user::User;
    use crate::enterprise::value_objects::member::role::Role;

    fn details(member: &Member, user: &User) -> MemberDetails {
        MemberDetails {
            member: member.clone(),
            name: user.name().to_string(),
            email: user.email().cloned(),
            phone: user.phone().clone(),
        }
    }

    fn request() -> ListMembersRequest {
        ListMembersRequest {
            page: None,
            per_page: None,
        }
    }

    #[tokio::test]
    async fn lists_the_active_members_of_the_company_newest_first() {
        let (owner, ana) = (bruno(), ana());
        let mut company = company_owned_by(owner.id());
        let joined = company
            .add_member(ana.id(), Role::Restricted, BTreeSet::new())
            .unwrap()
            .clone();
        let gone = company
            .add_member(Uuid::now_v7(), Role::Restricted, BTreeSet::new())
            .unwrap()
            .id();
        company.remove_member(gone).unwrap();
        let other = company_owned_by(Uuid::now_v7());
        let rows = vec![
            details(&company.members()[0], &owner),
            details(&joined, &ana),
            details(company.member(gone).unwrap(), &ana),
            details(&other.members()[0], &owner),
        ];
        let repository = Arc::new(FakeMemberRepository::with(rows));

        let response = ListMembersUseCase::new(repository)
            .handle(&owner_of(&company, owner.id()), request())
            .await
            .unwrap();

        let ids: Vec<Uuid> = response.data.iter().map(|row| row.member.id()).collect();
        assert_eq!(ids, [joined.id(), company.members()[0].id()]);
        assert_eq!(response.data[0].email.as_ref(), ana.email());
        assert_eq!(response.meta.total, 2);
        assert_eq!(response.meta.per_page, 20);
    }

    #[tokio::test]
    async fn requires_member_read() {
        let company = company_owned_by(Uuid::now_v7());
        let repository = Arc::new(FakeMemberRepository::default());

        assert!(matches!(
            ListMembersUseCase::new(repository)
                .handle(&restricted_in(&company, Uuid::now_v7(), &[]), request())
                .await,
            Err(UseCaseError::Forbidden("member:read"))
        ));
    }

    fn three_members() -> (
        crate::enterprise::entities::company::Company,
        Vec<MemberDetails>,
    ) {
        let owner = bruno();
        let mut company = company_owned_by(owner.id());
        let mut rows = vec![details(&company.members()[0], &owner)];
        for _ in 0..2 {
            let user = ana();
            let member = company
                .add_member(Uuid::now_v7(), Role::Restricted, BTreeSet::new())
                .unwrap()
                .clone();
            rows.push(details(&member, &user));
        }
        (company, rows)
    }

    #[tokio::test]
    async fn paginates_newest_first_and_reports_the_total() {
        let (company, rows) = three_members();
        let owner_id = company.members()[0].user_id();
        let newest_first: Vec<Uuid> = rows.iter().rev().map(|row| row.member.id()).collect();
        let repository = Arc::new(FakeMemberRepository::with(rows));
        let usecase = ListMembersUseCase::new(repository);

        let first = usecase
            .handle(
                &owner_of(&company, owner_id),
                ListMembersRequest {
                    page: Some(1),
                    per_page: Some(2),
                },
            )
            .await
            .unwrap();
        let second = usecase
            .handle(
                &owner_of(&company, owner_id),
                ListMembersRequest {
                    page: Some(2),
                    per_page: Some(2),
                },
            )
            .await
            .unwrap();

        let ids = |response: &ListMembersResponse| -> Vec<Uuid> {
            response.data.iter().map(|row| row.member.id()).collect()
        };
        assert_eq!(ids(&first), newest_first[..2]);
        assert_eq!(ids(&second), newest_first[2..]);
        assert_eq!(first.meta.total, 3);
        assert_eq!(second.meta.page, 2);
        assert_eq!(second.meta.per_page, 2);
    }

    #[tokio::test]
    async fn rejects_page_zero_and_per_page_out_of_bounds() {
        let (company, rows) = three_members();
        let owner_id = company.members()[0].user_id();
        let usecase = ListMembersUseCase::new(Arc::new(FakeMemberRepository::with(rows)));
        let actor = owner_of(&company, owner_id);

        for (page, per_page, field) in [
            (Some(0), None, "page"),
            (None, Some(0), "per_page"),
            (None, Some(101), "per_page"),
        ] {
            match usecase
                .handle(&actor, ListMembersRequest { page, per_page })
                .await
            {
                Err(UseCaseError::Domain(shared_kernel::DomainError::Invalid {
                    field: found,
                    ..
                })) => assert_eq!(found, field),
                other => panic!("expected invalid {field}, got {:?}", other.err()),
            }
        }
    }

    #[tokio::test]
    async fn accepts_one_hundred_per_page_and_a_page_past_the_end() {
        let (company, rows) = three_members();
        let owner_id = company.members()[0].user_id();
        let usecase = ListMembersUseCase::new(Arc::new(FakeMemberRepository::with(rows)));
        let actor = owner_of(&company, owner_id);

        let full = usecase
            .handle(
                &actor,
                ListMembersRequest {
                    page: Some(1),
                    per_page: Some(100),
                },
            )
            .await
            .unwrap();
        let beyond = usecase
            .handle(
                &actor,
                ListMembersRequest {
                    page: Some(2),
                    per_page: Some(100),
                },
            )
            .await
            .unwrap();

        assert_eq!(full.data.len(), 3);
        assert!(beyond.data.is_empty());
        assert_eq!(beyond.meta.total, 3);
    }

    #[tokio::test]
    async fn a_member_with_only_member_read_lists_the_company() {
        let (company, rows) = three_members();
        let usecase = ListMembersUseCase::new(Arc::new(FakeMemberRepository::with(rows)));
        let actor = restricted_in(&company, Uuid::now_v7(), &["member:read"]);

        assert_eq!(
            usecase.handle(&actor, request()).await.unwrap().data.len(),
            3
        );
    }
}
