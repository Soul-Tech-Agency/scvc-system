use std::sync::Arc;

use shared_kernel::{Actor, PageMeta, PageRequest, UseCaseError};

use crate::application::repositories::traits::member_repository::{MemberName, MemberRepository};
use crate::enterprise::value_objects::partner::normalized_name::NormalizedName;

pub struct ListMemberNamesRequest {
    pub search: Option<String>,
    pub page: Option<u32>,
    pub per_page: Option<u32>,
}

pub struct ListMemberNamesResponse {
    pub data: Vec<MemberName>,
    pub meta: PageMeta,
}

/// The names of the company's members for other modules' pickers: any member reads it, without
/// `member:read`, because it shows only `user_id` and `name`. An integration key is refused.
pub struct ListMemberNamesUseCase {
    member_repository: Arc<dyn MemberRepository>,
}

impl ListMemberNamesUseCase {
    pub fn new(member_repository: Arc<dyn MemberRepository>) -> Self {
        Self { member_repository }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ListMemberNamesRequest,
    ) -> Result<ListMemberNamesResponse, UseCaseError> {
        actor.caller().require_user()?;
        let page = PageRequest::new(request.page, request.per_page)?;
        let search = request
            .search
            .as_deref()
            .map(NormalizedName::new)
            .filter(|search| !search.is_empty());

        let mut names = self.member_repository.names(actor.company_id()).await?;
        if let Some(search) = search {
            names.retain(|member| {
                NormalizedName::new(&member.name)
                    .as_str()
                    .contains(search.as_str())
            });
        }
        let total = names.len() as i64;
        let data = names
            .into_iter()
            .skip(usize::try_from(page.offset()).unwrap_or(usize::MAX))
            .take(usize::try_from(page.limit()).unwrap_or(usize::MAX))
            .collect();

        Ok(ListMemberNamesResponse {
            data,
            meta: PageMeta::new(&page, total),
        })
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use shared_kernel::value_objects::Phone;
    use uuid::Uuid;

    use super::*;
    use crate::application::repositories::fakes::member_repository::FakeMemberRepository;
    use crate::application::repositories::traits::member_repository::MemberDetails;
    use crate::application::usecases::fixtures::{company_owned_by, restricted_in};
    use crate::enterprise::entities::company::Company;
    use crate::enterprise::entities::member::Member;
    use crate::enterprise::value_objects::member::role::Role;

    fn details(member: &Member, name: &str) -> MemberDetails {
        MemberDetails {
            member: member.clone(),
            name: name.to_string(),
            email: None,
            phone: Phone::new("11987654321").unwrap(),
        }
    }

    struct World {
        company: Company,
        repository: Arc<FakeMemberRepository>,
        reader: Uuid,
        joao: Uuid,
        conceicao: Uuid,
    }

    fn world() -> World {
        let owner = Uuid::now_v7();
        let mut company = company_owned_by(owner);
        let add = |company: &mut Company| {
            company
                .add_member(Uuid::now_v7(), Role::Restricted, BTreeSet::new())
                .unwrap()
                .clone()
        };
        let (joao, conceicao, gone) = (add(&mut company), add(&mut company), add(&mut company));
        company.remove_member(gone.id()).unwrap();
        let gone = company.member(gone.id()).unwrap().clone();
        let other = company_owned_by(Uuid::now_v7());
        let rows = vec![
            details(&company.members()[0], "Bruno Dono"),
            details(&joao, "João da Silva"),
            details(&conceicao, "Maria Conceição"),
            details(&gone, "João Saiu"),
            details(&other.members()[0], "João de Fora"),
        ];
        World {
            reader: joao.user_id(),
            joao: joao.user_id(),
            conceicao: conceicao.user_id(),
            company,
            repository: Arc::new(FakeMemberRepository::with(rows)),
        }
    }

    fn request(search: Option<&str>) -> ListMemberNamesRequest {
        ListMemberNamesRequest {
            search: search.map(str::to_string),
            page: None,
            per_page: None,
        }
    }

    async fn names(world: &World, search: Option<&str>) -> Vec<String> {
        ListMemberNamesUseCase::new(world.repository.clone())
            .handle(
                &restricted_in(&world.company, world.reader, &[]),
                request(search),
            )
            .await
            .unwrap()
            .data
            .into_iter()
            .map(|member| member.name)
            .collect()
    }

    #[tokio::test]
    async fn any_member_reads_the_active_members_of_his_company_by_name() {
        let world = world();

        let response = ListMemberNamesUseCase::new(world.repository.clone())
            .handle(
                &restricted_in(&world.company, world.reader, &[]),
                request(None),
            )
            .await
            .unwrap();

        let names: Vec<&str> = response.data.iter().map(|m| m.name.as_str()).collect();
        assert_eq!(names, ["Bruno Dono", "João da Silva", "Maria Conceição"]);
        assert_eq!(response.data[1].user_id, world.joao);
        assert_eq!(response.meta.total, 3);
    }

    #[tokio::test]
    async fn the_search_ignores_case_accents_punctuation_and_spaces() {
        let world = world();

        assert_eq!(names(&world, Some("joao")).await, ["João da Silva"]);
        assert_eq!(
            names(&world, Some("  CONCEIÇÃO ")).await,
            ["Maria Conceição"]
        );
        assert_eq!(names(&world, Some("da-silva")).await, Vec::<String>::new());
        assert_eq!(
            names(&world, Some("ão")).await,
            names(&world, Some("ao")).await
        );
        assert_eq!(names(&world, Some("xyz")).await, Vec::<String>::new());
    }

    #[tokio::test]
    async fn a_blank_or_punctuation_only_search_lists_everyone() {
        let world = world();
        let everyone = names(&world, None).await;

        assert_eq!(names(&world, Some("   ")).await, everyone);
        assert_eq!(names(&world, Some("...")).await, everyone);
        assert_eq!(everyone.len(), 3);
    }

    #[tokio::test]
    async fn pages_follow_the_name_order() {
        let world = world();

        let response = ListMemberNamesUseCase::new(world.repository.clone())
            .handle(
                &restricted_in(&world.company, world.reader, &[]),
                ListMemberNamesRequest {
                    search: None,
                    page: Some(2),
                    per_page: Some(2),
                },
            )
            .await
            .unwrap();

        assert_eq!(response.data.len(), 1);
        assert_eq!(response.data[0].user_id, world.conceicao);
        assert_eq!(response.meta.total, 3);
    }

    #[tokio::test]
    async fn an_integration_key_is_refused_even_with_member_read() {
        let world = world();
        let key = Actor::integration(
            None,
            Uuid::now_v7(),
            world.company.id(),
            ["member:read".to_string()].into(),
        );

        let result = ListMemberNamesUseCase::new(world.repository.clone())
            .handle(&key, request(None))
            .await;

        assert!(matches!(result, Err(UseCaseError::Forbidden(_))));
    }
}
