mod companies;
mod members;
mod partners;
mod users;

use std::sync::Arc;

use axum::Router;
use axum::routing::{get, post};
use serde::{Deserialize, Deserializer};
use shared_kernel::value_objects::PermissionKinds;
use sqlx::PgPool;
use utoipa::{IntoParams, OpenApi};

use crate::application::ports::stock_directory::StockDirectory;
use crate::application::repositories::{
    CompanyRepository, MemberRepository, PartnerRepository, UserPurgeRequestRepository,
    UserRepository,
};
use crate::application::usecases::{company, member, partner, user};
use crate::infra::database::{
    PgCompanyRepository, PgMemberRepository, PgPartnerRepository, PgUserPurgeRequestRepository,
    PgUserRepository,
};

#[derive(OpenApi)]
#[openapi(
    paths(
        users::register,
        users::get,
        users::update,
        users::remove,
        users::request_purge,
        users::cancel_purge,
        companies::register,
        companies::list,
        companies::get,
        companies::update,
        companies::remove,
        members::get_own,
        members::list,
        members::get,
        members::update,
        members::remove,
        members::purge,
        partners::register,
        partners::list,
        partners::get,
        partners::update,
        partners::remove,
        partners::purge,
    ),
    components(schemas(shared_kernel::http::ErrorBody, shared_kernel::PageMeta)),
    tags((name = "party", description = "Usuários, empresas, membros e parceiros"))
)]
pub struct ApiDoc;

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub(crate) struct PageQuery {
    page: Option<u32>,
    per_page: Option<u32>,
}

impl PageQuery {
    fn page_request(&self) -> Result<shared_kernel::PageRequest, shared_kernel::UseCaseError> {
        Ok(shared_kernel::PageRequest::new(self.page, self.per_page)?)
    }
}

fn double_option<'de, T, D>(deserializer: D) -> Result<Option<Option<T>>, D::Error>
where
    T: Deserialize<'de>,
    D: Deserializer<'de>,
{
    Option::<T>::deserialize(deserializer).map(Some)
}

pub(crate) struct UseCases {
    register_user: user::register::RegisterUserUseCase,
    get_user: user::get::GetUserUseCase,
    update_user: user::update::UpdateUserUseCase,
    remove_user: user::remove::RemoveUserUseCase,
    request_user_purge: user::request_purge::RequestUserPurgeUseCase,
    cancel_user_purge: user::cancel_purge::CancelUserPurgeUseCase,
    register_company: company::register::RegisterCompanyUseCase,
    list_companies: company::list::ListCompaniesUseCase,
    get_company: company::get::GetCompanyUseCase,
    update_company: company::update::UpdateCompanyUseCase,
    remove_company: company::remove::RemoveCompanyUseCase,
    get_own_membership: member::get_own::GetOwnMembershipUseCase,
    list_members: member::list::ListMembersUseCase,
    get_member: member::get::GetMemberUseCase,
    update_member: member::update::UpdateMemberUseCase,
    remove_member: member::remove::RemoveMemberUseCase,
    purge_member: member::purge::PurgeMemberUseCase,
    register_partner: partner::register::RegisterPartnerUseCase,
    list_partners: partner::list::ListPartnersUseCase,
    get_partner: partner::get::GetPartnerUseCase,
    update_partner: partner::update::UpdatePartnerUseCase,
    remove_partner: partner::remove::RemovePartnerUseCase,
    purge_partner: partner::purge::PurgePartnerUseCase,
}

pub(crate) type State = axum::extract::State<Arc<UseCases>>;

pub(crate) fn router(
    pool: PgPool,
    permission_catalog: Arc<[&'static str]>,
    permission_kinds: PermissionKinds,
    stock: Arc<dyn StockDirectory>,
) -> Router {
    routes(UseCases::with(
        Repositories {
            users: Arc::new(PgUserRepository::new(
                pool.clone(),
                permission_catalog.clone(),
            )),
            companies: Arc::new(PgCompanyRepository::new(
                pool.clone(),
                permission_catalog.clone(),
            )),
            members: Arc::new(PgMemberRepository::new(
                pool.clone(),
                permission_catalog.clone(),
            )),
            partners: Arc::new(PgPartnerRepository::new(pool.clone())),
            purge_requests: Arc::new(PgUserPurgeRequestRepository::new(pool)),
        },
        permission_catalog,
        permission_kinds,
        stock,
    ))
}

pub(crate) struct Repositories {
    pub(crate) users: Arc<dyn UserRepository>,
    pub(crate) companies: Arc<dyn CompanyRepository>,
    pub(crate) members: Arc<dyn MemberRepository>,
    pub(crate) partners: Arc<dyn PartnerRepository>,
    pub(crate) purge_requests: Arc<dyn UserPurgeRequestRepository>,
}

impl UseCases {
    pub(crate) fn with(
        repositories: Repositories,
        permission_catalog: Arc<[&'static str]>,
        permission_kinds: PermissionKinds,
        stock: Arc<dyn StockDirectory>,
    ) -> Self {
        let Repositories {
            users,
            companies,
            members,
            partners,
            purge_requests,
        } = repositories;
        Self {
            register_user: user::register::RegisterUserUseCase::new(users.clone()),
            get_user: user::get::GetUserUseCase::new(users.clone(), purge_requests.clone()),
            update_user: user::update::UpdateUserUseCase::new(users.clone()),
            remove_user: user::remove::RemoveUserUseCase::new(users.clone(), companies.clone()),
            request_user_purge: user::request_purge::RequestUserPurgeUseCase::new(
                users.clone(),
                companies.clone(),
                purge_requests.clone(),
            ),
            cancel_user_purge: user::cancel_purge::CancelUserPurgeUseCase::new(purge_requests),
            register_company: company::register::RegisterCompanyUseCase::new(
                companies.clone(),
                users,
            ),
            list_companies: company::list::ListCompaniesUseCase::new(companies.clone()),
            get_company: company::get::GetCompanyUseCase::new(companies.clone()),
            update_company: company::update::UpdateCompanyUseCase::new(companies.clone()),
            remove_company: company::remove::RemoveCompanyUseCase::new(companies.clone()),
            get_own_membership: member::get_own::GetOwnMembershipUseCase::new(
                companies.clone(),
                permission_catalog.clone(),
                permission_kinds.clone(),
            ),
            list_members: member::list::ListMembersUseCase::new(members.clone()),
            get_member: member::get::GetMemberUseCase::new(members.clone()),
            update_member: member::update::UpdateMemberUseCase::new(
                companies.clone(),
                members.clone(),
                permission_catalog,
                permission_kinds,
            ),
            remove_member: member::remove::RemoveMemberUseCase::new(
                companies.clone(),
                members.clone(),
            ),
            purge_member: member::purge::PurgeMemberUseCase::new(companies, members),
            register_partner: partner::register::RegisterPartnerUseCase::new(partners.clone()),
            list_partners: partner::list::ListPartnersUseCase::new(partners.clone()),
            get_partner: partner::get::GetPartnerUseCase::new(partners.clone()),
            update_partner: partner::update::UpdatePartnerUseCase::new(partners.clone()),
            remove_partner: partner::remove::RemovePartnerUseCase::new(partners.clone()),
            purge_partner: partner::purge::PurgePartnerUseCase::new(partners, stock),
        }
    }
}

pub(crate) fn routes(usecases: UseCases) -> Router {
    let usecases = Arc::new(usecases);
    Router::new()
        .route("/users", post(users::register))
        .route(
            "/me",
            get(users::get).patch(users::update).delete(users::remove),
        )
        .route("/me/membership", get(members::get_own))
        .route("/me/purge", post(users::request_purge))
        .route("/me/purge/cancel", post(users::cancel_purge))
        .route("/companies", post(companies::register).get(companies::list))
        .route(
            "/company",
            get(companies::get)
                .patch(companies::update)
                .delete(companies::remove),
        )
        .route("/members", get(members::list))
        .route(
            "/members/{id}",
            get(members::get)
                .patch(members::update)
                .delete(members::remove),
        )
        .route("/members/{id}/purge", post(members::purge))
        .route("/partners", post(partners::register).get(partners::list))
        .route(
            "/partners/{id}",
            get(partners::get)
                .patch(partners::update)
                .delete(partners::remove),
        )
        .route("/partners/{id}/purge", post(partners::purge))
        .with_state(usecases)
}

#[cfg(test)]
mod tests;
