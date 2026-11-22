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
use crate::application::usecases::{company, member, partner, user};
use crate::infra::database::{
    PgCompanyRepository, PgMemberRepository, PgPartnerRepository, PgUserRepository,
};

#[derive(OpenApi)]
#[openapi(
    paths(
        users::register,
        users::get,
        users::update,
        users::remove,
        users::purge,
        companies::register,
        companies::list,
        companies::get,
        companies::update,
        companies::remove,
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
    purge_user: user::purge::PurgeUserUseCase,
    register_company: company::register::RegisterCompanyUseCase,
    list_companies: company::list::ListCompaniesUseCase,
    get_company: company::get::GetCompanyUseCase,
    update_company: company::update::UpdateCompanyUseCase,
    remove_company: company::remove::RemoveCompanyUseCase,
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
    let users = Arc::new(PgUserRepository::new(
        pool.clone(),
        permission_catalog.clone(),
    ));
    let companies = Arc::new(PgCompanyRepository::new(
        pool.clone(),
        permission_catalog.clone(),
    ));
    let members = Arc::new(PgMemberRepository::new(
        pool.clone(),
        permission_catalog.clone(),
    ));
    let partners = Arc::new(PgPartnerRepository::new(pool));

    let usecases = Arc::new(UseCases {
        register_user: user::register::RegisterUserUseCase::new(users.clone()),
        get_user: user::get::GetUserUseCase::new(users.clone()),
        update_user: user::update::UpdateUserUseCase::new(users.clone()),
        remove_user: user::remove::RemoveUserUseCase::new(users.clone(), companies.clone()),
        purge_user: user::purge::PurgeUserUseCase::new(users.clone(), companies.clone()),
        register_company: company::register::RegisterCompanyUseCase::new(companies.clone(), users),
        list_companies: company::list::ListCompaniesUseCase::new(companies.clone()),
        get_company: company::get::GetCompanyUseCase::new(companies.clone()),
        update_company: company::update::UpdateCompanyUseCase::new(companies.clone()),
        remove_company: company::remove::RemoveCompanyUseCase::new(companies.clone()),
        list_members: member::list::ListMembersUseCase::new(members.clone()),
        get_member: member::get::GetMemberUseCase::new(members.clone()),
        update_member: member::update::UpdateMemberUseCase::new(
            companies.clone(),
            members.clone(),
            permission_catalog,
            permission_kinds,
        ),
        remove_member: member::remove::RemoveMemberUseCase::new(companies.clone(), members.clone()),
        purge_member: member::purge::PurgeMemberUseCase::new(companies, members),
        register_partner: partner::register::RegisterPartnerUseCase::new(partners.clone()),
        list_partners: partner::list::ListPartnersUseCase::new(partners.clone()),
        get_partner: partner::get::GetPartnerUseCase::new(partners.clone()),
        update_partner: partner::update::UpdatePartnerUseCase::new(partners.clone()),
        remove_partner: partner::remove::RemovePartnerUseCase::new(partners.clone()),
        purge_partner: partner::purge::PurgePartnerUseCase::new(partners, stock),
    });

    Router::new()
        .route("/users", post(users::register))
        .route(
            "/me",
            get(users::get).patch(users::update).delete(users::remove),
        )
        .route("/me/purge", post(users::purge))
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
