use std::sync::Arc;

use shared_kernel::{Caller, PageMeta, PageRequest, UseCaseError};

use crate::application::repositories::traits::company_logo_repository::CompanyLogoRepository;
use crate::application::repositories::traits::company_repository::CompanyRepository;
use crate::enterprise::entities::company::Company;
use crate::enterprise::entities::company_logo::CompanyLogo;

pub struct ListCompaniesRequest {
    pub page: Option<u32>,
    pub per_page: Option<u32>,
    pub removed: bool,
}

pub struct ListCompaniesResponse {
    pub data: Vec<Company>,
    pub meta: PageMeta,
    pub logos: Vec<CompanyLogo>,
}

pub struct ListCompaniesUseCase {
    company_repository: Arc<dyn CompanyRepository>,
    company_logo_repository: Arc<dyn CompanyLogoRepository>,
}

impl ListCompaniesUseCase {
    pub fn new(
        company_repository: Arc<dyn CompanyRepository>,
        company_logo_repository: Arc<dyn CompanyLogoRepository>,
    ) -> Self {
        Self {
            company_repository,
            company_logo_repository,
        }
    }

    pub async fn handle(
        &self,
        caller: &Caller,
        request: ListCompaniesRequest,
    ) -> Result<ListCompaniesResponse, UseCaseError> {
        let user_id = caller.require_user()?;
        let page = PageRequest::new(request.page, request.per_page)?;

        let companies = if request.removed {
            self.company_repository
                .list_removed_owned_by(user_id, &page)
                .await?
        } else {
            self.company_repository
                .list_by_member(user_id, &page)
                .await?
        };

        let ids: Vec<_> = companies.items.iter().map(Company::id).collect();
        let logos = self.company_logo_repository.find_many(&ids).await?;

        Ok(ListCompaniesResponse {
            data: companies.items,
            meta: PageMeta::new(&page, companies.total),
            logos,
        })
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use shared_kernel::DomainError;
    use shared_kernel::value_objects::{CompanyKind, Document};
    use uuid::Uuid;

    use super::*;
    use crate::application::repositories::fakes::company_logo_repository::FakeCompanyLogoRepository;
    use crate::application::repositories::fakes::company_repository::FakeCompanyRepository;
    use crate::application::usecases::fixtures::{
        anonymous, company_owned_by, logo_of, no_logos, user_caller,
    };
    use crate::enterprise::value_objects::member::role::Role;

    fn request(page: u32, per_page: u32) -> ListCompaniesRequest {
        ListCompaniesRequest {
            page: Some(page),
            per_page: Some(per_page),
            removed: false,
        }
    }

    #[tokio::test]
    async fn each_listed_company_comes_with_its_logo_and_no_other_companys() {
        let user_id = Uuid::now_v7();
        let with_logo = company_owned_by(user_id);
        let without_logo = farm_owned_by(user_id, "11444777000161");
        let someone_elses = farm_owned_by(Uuid::now_v7(), "12345678909");
        let repository = Arc::new(FakeCompanyRepository::with(vec![
            with_logo.clone(),
            without_logo,
            someone_elses.clone(),
        ]));
        let logo = logo_of(with_logo.id());
        let logos = Arc::new(FakeCompanyLogoRepository::with(vec![
            logo.clone(),
            logo_of(someone_elses.id()),
        ]));

        let response = ListCompaniesUseCase::new(repository, logos)
            .handle(&user_caller(user_id), request(1, 20))
            .await
            .unwrap();

        assert_eq!(response.data.len(), 2);
        assert_eq!(response.logos, [logo]);
    }

    #[tokio::test]
    async fn with_removed_lists_only_the_removed_companies_the_user_owns() {
        let user_id = Uuid::now_v7();
        let active = company_owned_by(user_id);
        let mut owned = farm_owned_by(user_id, "11444777000161");
        owned.remove();
        let mut restricted = farm_owned_by(Uuid::now_v7(), "52998224725");
        restricted
            .add_member(user_id, Role::Restricted, BTreeSet::new())
            .unwrap();
        restricted.remove();
        let mut left = farm_owned_by(Uuid::now_v7(), "11144477735");
        let membership = left
            .add_member(user_id, Role::Owner, BTreeSet::new())
            .unwrap()
            .id();
        left.remove_member(membership).unwrap();
        left.remove();
        let mut someone_elses = farm_owned_by(Uuid::now_v7(), "12345678909");
        someone_elses.remove();
        let repository = Arc::new(FakeCompanyRepository::with(vec![
            active,
            owned.clone(),
            restricted,
            left,
            someone_elses,
        ]));

        let response = ListCompaniesUseCase::new(repository, no_logos())
            .handle(
                &user_caller(user_id),
                ListCompaniesRequest {
                    removed: true,
                    ..request(1, 20)
                },
            )
            .await
            .unwrap();

        assert_eq!(response.data, [owned]);
        assert_eq!(response.meta.total, 1);
    }

    fn removed_at(company: &Company, at: chrono::DateTime<chrono::Utc>) -> Company {
        Company::restore(crate::enterprise::entities::company::CompanyRecord {
            id: company.id(),
            name: company.name().to_string(),
            document: company.document().clone(),
            kind: company.kind(),
            assistant_enabled: company.assistant_enabled(),
            version: company.version(),
            created_at: company.created_at(),
            deleted_at: Some(at),
            members: company.members().to_vec(),
            purge_request: None,
        })
        .unwrap()
    }

    #[tokio::test]
    async fn the_removed_companies_come_newest_removal_first() {
        let user_id = Uuid::now_v7();
        let now = chrono::Utc::now();
        let created_first_removed_today = removed_at(&company_owned_by(user_id), now);
        let created_last_removed_yesterday = removed_at(
            &farm_owned_by(user_id, "11444777000161"),
            now - chrono::TimeDelta::days(1),
        );
        let repository = Arc::new(FakeCompanyRepository::with(vec![
            created_last_removed_yesterday.clone(),
            created_first_removed_today.clone(),
        ]));

        let response = ListCompaniesUseCase::new(repository, no_logos())
            .handle(
                &user_caller(user_id),
                ListCompaniesRequest {
                    removed: true,
                    ..request(1, 20)
                },
            )
            .await
            .unwrap();

        let ids: Vec<Uuid> = response.data.iter().map(Company::id).collect();
        assert_eq!(
            ids,
            [
                created_first_removed_today.id(),
                created_last_removed_yesterday.id()
            ]
        );
    }

    #[tokio::test]
    async fn with_removed_still_needs_a_logged_in_user() {
        let repository = Arc::new(FakeCompanyRepository::default());

        assert!(matches!(
            ListCompaniesUseCase::new(repository, no_logos())
                .handle(
                    &anonymous(),
                    ListCompaniesRequest {
                        removed: true,
                        ..request(1, 20)
                    }
                )
                .await,
            Err(UseCaseError::Unauthenticated)
        ));
    }

    fn farm_owned_by(user_id: Uuid, document: &str) -> Company {
        Company::new(
            "Fazenda",
            Document::new(document).unwrap(),
            CompanyKind::Farm,
            user_id,
        )
        .unwrap()
    }

    #[tokio::test]
    async fn lists_only_the_active_companies_the_user_is_a_member_of() {
        let user_id = Uuid::now_v7();
        let owned = company_owned_by(user_id);
        let mut joined = farm_owned_by(Uuid::now_v7(), "11444777000161");
        joined
            .add_member(user_id, Role::Restricted, BTreeSet::new())
            .unwrap();
        let mut left = farm_owned_by(Uuid::now_v7(), "52998224725");
        let membership = left
            .add_member(user_id, Role::Restricted, BTreeSet::new())
            .unwrap()
            .id();
        left.remove_member(membership).unwrap();
        let mut removed = farm_owned_by(user_id, "11144477735");
        removed.remove();
        let other = farm_owned_by(Uuid::now_v7(), "12345678909");
        let repository = Arc::new(FakeCompanyRepository::with(vec![
            owned.clone(),
            joined.clone(),
            left,
            removed,
            other,
        ]));

        let response = ListCompaniesUseCase::new(repository, no_logos())
            .handle(&user_caller(user_id), request(1, 20))
            .await
            .unwrap();

        let ids: Vec<Uuid> = response.data.iter().map(Company::id).collect();
        assert_eq!(ids, [joined.id(), owned.id()]);
        assert_eq!(response.meta.total, 2);
    }

    #[tokio::test]
    async fn paginates() {
        let user_id = Uuid::now_v7();
        let first = company_owned_by(user_id);
        let second = farm_owned_by(user_id, "11444777000161");
        let repository = Arc::new(FakeCompanyRepository::with(vec![first.clone(), second]));

        let response = ListCompaniesUseCase::new(repository, no_logos())
            .handle(&user_caller(user_id), request(2, 1))
            .await
            .unwrap();

        assert_eq!(response.data, [first]);
        assert_eq!(
            response.meta,
            PageMeta {
                page: 2,
                per_page: 1,
                total: 2
            }
        );
    }

    #[tokio::test]
    async fn rejects_an_invalid_page_size() {
        let repository = Arc::new(FakeCompanyRepository::default());

        assert!(matches!(
            ListCompaniesUseCase::new(repository, no_logos())
                .handle(&user_caller(Uuid::now_v7()), request(1, 101))
                .await,
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "per_page",
                ..
            }))
        ));
    }

    #[tokio::test]
    async fn rejects_an_anonymous_caller() {
        let repository = Arc::new(FakeCompanyRepository::default());

        assert!(matches!(
            ListCompaniesUseCase::new(repository, no_logos())
                .handle(&anonymous(), request(1, 20))
                .await,
            Err(UseCaseError::Unauthenticated)
        ));
    }

    #[tokio::test]
    async fn rejects_page_zero_and_per_page_zero() {
        let repository = Arc::new(FakeCompanyRepository::default());
        let usecase = ListCompaniesUseCase::new(repository, no_logos());
        let caller = user_caller(Uuid::now_v7());

        for (page, per_page, field) in [(0, 20, "page"), (1, 0, "per_page")] {
            match usecase.handle(&caller, request(page, per_page)).await {
                Err(UseCaseError::Domain(DomainError::Invalid { field: found, .. })) => {
                    assert_eq!(found, field)
                }
                other => panic!("expected invalid {field}, got {:?}", other.err()),
            }
        }
    }

    #[tokio::test]
    async fn accepts_one_hundred_per_page() {
        let user_id = Uuid::now_v7();
        let repository = Arc::new(FakeCompanyRepository::with(vec![company_owned_by(user_id)]));

        let response = ListCompaniesUseCase::new(repository, no_logos())
            .handle(&user_caller(user_id), request(1, 100))
            .await
            .unwrap();

        assert_eq!(response.data.len(), 1);
        assert_eq!(response.meta.per_page, 100);
    }

    fn removed_request(page: u32, per_page: u32) -> ListCompaniesRequest {
        ListCompaniesRequest {
            removed: true,
            ..request(page, per_page)
        }
    }

    #[tokio::test]
    async fn the_removed_list_rejects_bad_bounds_like_the_active_one() {
        let usecase =
            ListCompaniesUseCase::new(Arc::new(FakeCompanyRepository::default()), no_logos());
        let caller = user_caller(Uuid::now_v7());

        for (page, per_page, field) in [(0, 20, "page"), (1, 0, "per_page"), (1, 101, "per_page")] {
            match usecase
                .handle(&caller, removed_request(page, per_page))
                .await
            {
                Err(UseCaseError::Domain(DomainError::Invalid { field: found, .. })) => {
                    assert_eq!(found, field)
                }
                other => panic!("expected invalid {field}, got {:?}", other.err()),
            }
        }
    }

    #[tokio::test]
    async fn the_removed_list_pages_with_the_total_of_all_pages() {
        let user_id = Uuid::now_v7();
        let now = chrono::Utc::now();
        let newest = removed_at(&company_owned_by(user_id), now);
        let middle = removed_at(
            &farm_owned_by(user_id, "11444777000161"),
            now - chrono::TimeDelta::days(1),
        );
        let oldest = removed_at(
            &farm_owned_by(user_id, "52998224725"),
            now - chrono::TimeDelta::days(2),
        );
        let repository = Arc::new(FakeCompanyRepository::with(vec![
            oldest.clone(),
            newest.clone(),
            middle.clone(),
        ]));
        let usecase = ListCompaniesUseCase::new(repository, no_logos());
        let caller = user_caller(user_id);

        let first = usecase
            .handle(&caller, removed_request(1, 2))
            .await
            .unwrap();
        let second = usecase
            .handle(&caller, removed_request(2, 2))
            .await
            .unwrap();

        assert_eq!(first.data, [newest, middle]);
        assert_eq!(second.data, [oldest]);
        assert_eq!(
            second.meta,
            PageMeta {
                page: 2,
                per_page: 2,
                total: 3
            }
        );
    }

    #[tokio::test]
    async fn a_removed_company_in_its_export_is_listed_with_its_request() {
        let user_id = Uuid::now_v7();
        let mut company = company_owned_by(user_id);
        let request_id = company
            .request_purge(user_id, shared_kernel::value_objects::Channel::Email)
            .unwrap()
            .id();
        company
            .confirm_purge(
                request_id,
                user_id,
                chrono::Utc::now() - chrono::TimeDelta::hours(25),
            )
            .unwrap();
        company.start_purge(chrono::Utc::now()).unwrap();
        let repository = Arc::new(FakeCompanyRepository::with(vec![company.clone()]));

        let response = ListCompaniesUseCase::new(repository, no_logos())
            .handle(&user_caller(user_id), removed_request(1, 20))
            .await
            .unwrap();

        assert_eq!(response.data.len(), 1);
        assert!(response.data[0].is_exporting());
        assert_eq!(response.data[0].purge_request().unwrap().id(), request_id);
    }

    #[tokio::test]
    async fn the_removed_list_of_an_integration_key_is_forbidden() {
        let key = shared_kernel::Caller::new(
            None,
            shared_kernel::CallerKind::Integration(Uuid::now_v7()),
        );

        assert!(matches!(
            ListCompaniesUseCase::new(Arc::new(FakeCompanyRepository::default()), no_logos())
                .handle(&key, removed_request(1, 20))
                .await,
            Err(UseCaseError::Forbidden("user"))
        ));
    }

    #[tokio::test]
    async fn an_integration_key_cannot_list_companies() {
        let repository = Arc::new(FakeCompanyRepository::default());
        let key = shared_kernel::Caller::new(
            None,
            shared_kernel::CallerKind::Integration(Uuid::now_v7()),
        );

        assert!(matches!(
            ListCompaniesUseCase::new(repository, no_logos())
                .handle(&key, request(1, 20))
                .await,
            Err(UseCaseError::Forbidden("user"))
        ));
    }
}
