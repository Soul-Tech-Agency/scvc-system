mod common;
mod company;
mod member;
mod partner;
mod user;

use std::sync::Arc;

use axum::Router;
use axum::routing::{get, post};
use sqlx::PgPool;
use utoipa::openapi::{Ref, RefOr};
use utoipa::{Modify, OpenApi};

use crate::application::repositories::traits::company_repository::CompanyRepository;
use crate::application::repositories::traits::contact_change_repository::ContactChangeRepository;
use crate::application::repositories::traits::member_repository::MemberRepository;
use crate::application::repositories::traits::partner_repository::PartnerRepository;
use crate::application::repositories::traits::user_repository::UserRepository;
use crate::application::usecases::company::cancel_purge::CancelCompanyPurgeUseCase;
use crate::application::usecases::company::get::GetCompanyUseCase;
use crate::application::usecases::company::list::ListCompaniesUseCase;
use crate::application::usecases::company::register::RegisterCompanyUseCase;
use crate::application::usecases::company::remove::RemoveCompanyUseCase;
use crate::application::usecases::company::request_purge::RequestCompanyPurgeUseCase;
use crate::application::usecases::company::update::UpdateCompanyUseCase;
use crate::application::usecases::member::get::GetMemberUseCase;
use crate::application::usecases::member::list::ListMembersUseCase;
use crate::application::usecases::member::purge::PurgeMemberUseCase;
use crate::application::usecases::member::register::RegisterMemberUseCase;
use crate::application::usecases::member::remove::RemoveMemberUseCase;
use crate::application::usecases::member::update::UpdateMemberUseCase;
use crate::application::usecases::partner::get::GetPartnerUseCase;
use crate::application::usecases::partner::list::ListPartnersUseCase;
use crate::application::usecases::partner::purge::PurgePartnerUseCase;
use crate::application::usecases::partner::register::RegisterPartnerUseCase;
use crate::application::usecases::partner::remove::RemovePartnerUseCase;
use crate::application::usecases::partner::update::UpdatePartnerUseCase;
use crate::application::usecases::user::get::GetUserUseCase;
use crate::application::usecases::user::purge::PurgeUserUseCase;
use crate::application::usecases::user::register::RegisterUserUseCase;
use crate::application::usecases::user::remove::RemoveUserUseCase;
use crate::application::usecases::user::request_contact_change::RequestContactChangeUseCase;
use crate::application::usecases::user::update::UpdateUserUseCase;
use crate::infra::database::company_repository::PgCompanyRepository;
use crate::infra::database::contact_change_repository::PgContactChangeRepository;
use crate::infra::database::member_repository::PgMemberRepository;
use crate::infra::database::partner_repository::PgPartnerRepository;
use crate::infra::database::user_repository::PgUserRepository;

struct UseCases {
    register_user: RegisterUserUseCase,
    get_user: GetUserUseCase,
    update_user: UpdateUserUseCase,
    remove_user: RemoveUserUseCase,
    purge_user: PurgeUserUseCase,
    request_contact_change: RequestContactChangeUseCase,
    register_company: RegisterCompanyUseCase,
    list_companies: ListCompaniesUseCase,
    get_company: GetCompanyUseCase,
    update_company: UpdateCompanyUseCase,
    remove_company: RemoveCompanyUseCase,
    request_company_purge: RequestCompanyPurgeUseCase,
    cancel_company_purge: CancelCompanyPurgeUseCase,
    register_member: RegisterMemberUseCase,
    list_members: ListMembersUseCase,
    get_member: GetMemberUseCase,
    update_member: UpdateMemberUseCase,
    remove_member: RemoveMemberUseCase,
    purge_member: PurgeMemberUseCase,
    register_partner: RegisterPartnerUseCase,
    list_partners: ListPartnersUseCase,
    get_partner: GetPartnerUseCase,
    update_partner: UpdatePartnerUseCase,
    remove_partner: RemovePartnerUseCase,
    purge_partner: PurgePartnerUseCase,
}

type PartyState = axum::extract::State<Arc<UseCases>>;

pub fn router(pool: PgPool, permission_catalog: Arc<[&'static str]>) -> Router {
    let users: Arc<dyn UserRepository> = Arc::new(PgUserRepository::new(pool.clone()));
    let companies: Arc<dyn CompanyRepository> = Arc::new(PgCompanyRepository::new(pool.clone()));
    let contact_changes: Arc<dyn ContactChangeRepository> =
        Arc::new(PgContactChangeRepository::new(pool.clone()));
    let members: Arc<dyn MemberRepository> = Arc::new(PgMemberRepository::new(pool.clone()));
    let partners: Arc<dyn PartnerRepository> = Arc::new(PgPartnerRepository::new(pool));

    let usecases = UseCases {
        register_user: RegisterUserUseCase::new(users.clone()),
        get_user: GetUserUseCase::new(users.clone()),
        update_user: UpdateUserUseCase::new(users.clone()),
        remove_user: RemoveUserUseCase::new(users.clone(), companies.clone()),
        purge_user: PurgeUserUseCase::new(users.clone(), companies.clone()),
        request_contact_change: RequestContactChangeUseCase::new(users.clone(), contact_changes),
        register_company: RegisterCompanyUseCase::new(users.clone(), companies.clone()),
        list_companies: ListCompaniesUseCase::new(companies.clone()),
        get_company: GetCompanyUseCase::new(companies.clone()),
        update_company: UpdateCompanyUseCase::new(companies.clone()),
        remove_company: RemoveCompanyUseCase::new(companies.clone()),
        request_company_purge: RequestCompanyPurgeUseCase::new(users.clone(), companies.clone()),
        cancel_company_purge: CancelCompanyPurgeUseCase::new(companies.clone()),
        register_member: RegisterMemberUseCase::new(
            users,
            companies.clone(),
            permission_catalog.clone(),
        ),
        list_members: ListMembersUseCase::new(members.clone()),
        get_member: GetMemberUseCase::new(members),
        update_member: UpdateMemberUseCase::new(companies.clone(), permission_catalog),
        remove_member: RemoveMemberUseCase::new(companies.clone()),
        purge_member: PurgeMemberUseCase::new(companies),
        register_partner: RegisterPartnerUseCase::new(partners.clone()),
        list_partners: ListPartnersUseCase::new(partners.clone()),
        get_partner: GetPartnerUseCase::new(partners.clone()),
        update_partner: UpdatePartnerUseCase::new(partners.clone()),
        remove_partner: RemovePartnerUseCase::new(partners.clone()),
        purge_partner: PurgePartnerUseCase::new(partners),
    };

    Router::new()
        .route("/users", post(user::register))
        .route(
            "/me",
            get(user::get).patch(user::update).delete(user::remove),
        )
        .route("/me/purge", post(user::purge))
        .route("/me/contact-changes", post(user::request_contact_change))
        .route("/companies", post(company::register).get(company::list))
        .route(
            "/companies/{id}/purge",
            post(company::request_removed_purge),
        )
        .route(
            "/companies/{id}/purge/cancel",
            post(company::cancel_removed_purge),
        )
        .route(
            "/company",
            get(company::get)
                .patch(company::update)
                .delete(company::remove),
        )
        .route("/company/purge", post(company::request_purge))
        .route("/company/purge/cancel", post(company::cancel_purge))
        .route("/members", post(member::register).get(member::list))
        .route(
            "/members/{id}",
            get(member::get)
                .patch(member::update)
                .delete(member::remove),
        )
        .route("/members/{id}/purge", post(member::purge))
        .route("/partners", post(partner::register).get(partner::list))
        .route(
            "/partners/{id}",
            get(partner::get)
                .patch(partner::update)
                .delete(partner::remove),
        )
        .route("/partners/{id}/purge", post(partner::purge))
        .with_state(Arc::new(usecases))
}

#[derive(OpenApi)]
#[openapi(
    paths(
        user::register,
        user::get,
        user::update,
        user::remove,
        user::purge,
        user::request_contact_change,
        company::register,
        company::list,
        company::get,
        company::update,
        company::remove,
        company::request_purge,
        company::cancel_purge,
        company::request_removed_purge,
        company::cancel_removed_purge,
        member::register,
        member::list,
        member::get,
        member::update,
        member::remove,
        member::purge,
        partner::register,
        partner::list,
        partner::get,
        partner::update,
        partner::remove,
        partner::purge,
    ),
    components(schemas(
        shared_kernel::value_objects::Channel,
        shared_kernel::value_objects::CompanyKind,
        shared_kernel::value_objects::PartnerType,
        common::MemberRole,
        user::RegisterUserBody,
        user::UpdateUserBody,
        user::UserData,
        user::UserBody,
        user::NewEmailBody,
        user::NewPhoneBody,
        user::RequestContactChangeBody,
        user::ContactChangeData,
        user::ContactChangeBody,
        company::RegisterCompanyBody,
        company::UpdateCompanyBody,
        company::MembershipData,
        company::CompanyData,
        company::CompanyBody,
        company::CompanyListBody,
        company::CompanyPurgeStatus,
        company::CompanyPurgeData,
        company::RequestCompanyPurgeBody,
        company::CompanyPurgeRequestData,
        company::CompanyPurgeRequestBody,
        member::RegisterMemberBody,
        member::UpdateMemberBody,
        member::MemberData,
        member::MemberBody,
        member::MemberDetailsData,
        member::MemberDetailsBody,
        member::MemberListBody,
        partner::PartnerAddressInput,
        partner::RegisterPartnerBody,
        partner::UpdatePartnerBody,
        partner::PartnerAddressData,
        partner::PartnerData,
        partner::PartnerBody,
        partner::PartnerListBody,
    )),
    modifiers(&ActiveCompanyHeader),
    tags((name = "party", description = "Users, companies, members, and partners"))
)]
pub struct ApiDoc;

const COMPANY_HEADER: &str = "#/components/parameters/XCompanyId";

const COMPANY_PATHS: [&str; 9] = [
    "/company",
    "/company/purge",
    "/company/purge/cancel",
    "/members",
    "/members/{id}",
    "/members/{id}/purge",
    "/partners",
    "/partners/{id}",
    "/partners/{id}/purge",
];

struct ActiveCompanyHeader;

impl Modify for ActiveCompanyHeader {
    fn modify(&self, openapi: &mut utoipa::openapi::OpenApi) {
        for (path, item) in openapi.paths.paths.iter_mut() {
            if !COMPANY_PATHS.contains(&path.as_str()) {
                continue;
            }
            let operations = [
                &mut item.get,
                &mut item.post,
                &mut item.put,
                &mut item.patch,
                &mut item.delete,
            ];
            for operation in operations.into_iter().flatten() {
                operation
                    .parameters
                    .get_or_insert_with(Vec::new)
                    .insert(0, RefOr::Ref(Ref::new(COMPANY_HEADER)));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use axum::body::{Body, to_bytes};
    use axum::http::{Method, Request, StatusCode};
    use serde_json::{Value, json};
    use shared_kernel::events::ActionPerformed;
    use shared_kernel::{Actor, Caller, CallerKind};
    use tower::ServiceExt;
    use uuid::Uuid;

    use super::*;
    use crate::application::usecases::fixtures::{
        CATALOG, ana, anonymous, bruno, company_owned_by,
    };
    use crate::enterprise::entities::company::Company;
    use crate::enterprise::entities::user::User;
    use crate::enterprise::value_objects::member::role::Role;
    use crate::infra::database::testing::migrate;

    enum As {
        Anonymous,
        User(Uuid),
        Owner(Uuid, Uuid),
        Member(Uuid, Uuid, &'static [&'static str]),
        Key(Uuid, Uuid, &'static [&'static str]),
    }

    async fn send(
        pool: &PgPool,
        who: As,
        method: Method,
        uri: &str,
        body: Option<Value>,
    ) -> (StatusCode, Value) {
        let mut request = Request::builder()
            .method(method)
            .uri(uri)
            .header("content-type", "application/json")
            .body(body.map_or_else(Body::empty, |body| Body::from(body.to_string())))
            .unwrap();
        let extensions = request.extensions_mut();
        match who {
            As::Anonymous => {
                extensions.insert(Caller::new(None, CallerKind::Anonymous));
            }
            As::User(user_id) => {
                extensions.insert(Caller::new(None, CallerKind::User(user_id)));
            }
            As::Owner(user_id, company_id) => {
                extensions.insert(Caller::new(None, CallerKind::User(user_id)));
                extensions.insert(Actor::user(
                    None,
                    user_id,
                    company_id,
                    true,
                    BTreeSet::new(),
                ));
            }
            As::Member(user_id, company_id, granted) => {
                extensions.insert(Caller::new(None, CallerKind::User(user_id)));
                extensions.insert(Actor::user(
                    None,
                    user_id,
                    company_id,
                    false,
                    granted.iter().map(|value| value.to_string()).collect(),
                ));
            }
            As::Key(key_id, company_id, granted) => {
                extensions.insert(Caller::new(None, CallerKind::Integration(key_id)));
                extensions.insert(Actor::integration(
                    None,
                    key_id,
                    company_id,
                    granted.iter().map(|value| value.to_string()).collect(),
                ));
            }
        }

        let response = router(pool.clone(), CATALOG.into())
            .oneshot(request)
            .await
            .unwrap();
        let status = response.status();
        let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        let body = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
        (status, body)
    }

    async fn seed(pool: &PgPool) -> (User, User, Company) {
        let (owner, ana) = (bruno(), ana());
        let users = PgUserRepository::new(pool.clone());
        for user in [&owner, &ana] {
            let action = ActionPerformed::new(&anonymous(), "test", "user", user.id());
            users.register(user, &action, &[]).await.unwrap();
        }
        let company = company_owned_by(owner.id());
        let action = ActionPerformed::new(&anonymous(), "test", "company", company.id());
        PgCompanyRepository::new(pool.clone())
            .register(&company, &action)
            .await
            .unwrap();
        (owner, ana, company)
    }

    fn sign_up() -> Value {
        json!({
            "name": "Dora",
            "email": "dora@example.com",
            "phone": "(14) 95555-5555",
            "document": "390.533.447-05",
            "confirmation_channel": "whatsapp"
        })
    }

    #[sqlx::test(migrations = false)]
    async fn sign_up_answers_201_with_the_unconfirmed_user(pool: PgPool) {
        migrate(&pool).await;

        let (status, body) = send(
            &pool,
            As::Anonymous,
            Method::POST,
            "/users",
            Some(sign_up()),
        )
        .await;

        assert_eq!(status, StatusCode::CREATED);
        assert_eq!(body["data"]["email"], "dora@example.com");
        assert_eq!(body["data"]["phone"], "+5514955555555");
        assert_eq!(body["data"]["document"], "39053344705");
        assert!(body["data"]["confirmed_at"].is_null());
    }

    #[sqlx::test(migrations = false)]
    async fn a_taken_email_answers_409_with_its_code(pool: PgPool) {
        migrate(&pool).await;
        send(
            &pool,
            As::Anonymous,
            Method::POST,
            "/users",
            Some(sign_up()),
        )
        .await;
        let mut again = sign_up();
        again["phone"] = json!("+5514911111111");
        again["document"] = json!("12345678909");

        let (status, body) = send(&pool, As::Anonymous, Method::POST, "/users", Some(again)).await;

        assert_eq!(status, StatusCode::CONFLICT);
        assert_eq!(body["error"]["code"], "email_in_use");
        assert_eq!(
            body["error"]["message"],
            "Este e-mail já está em uso por outra conta."
        );
    }

    #[sqlx::test(migrations = false)]
    async fn an_invalid_field_answers_422_with_the_field(pool: PgPool) {
        migrate(&pool).await;
        let mut body = sign_up();
        body["document"] = json!("39053344700");

        let (status, body) = send(&pool, As::Anonymous, Method::POST, "/users", Some(body)).await;

        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(body["error"]["code"], "invalid");
        assert_eq!(body["error"]["field"], "document");
    }

    #[sqlx::test(migrations = false)]
    async fn the_profile_needs_a_user_and_a_company_route_needs_an_actor(pool: PgPool) {
        migrate(&pool).await;

        let (me, _) = send(&pool, As::Anonymous, Method::GET, "/me", None).await;
        let (partners, _) = send(&pool, As::Anonymous, Method::GET, "/partners", None).await;
        let (no_company, body) = send(
            &pool,
            As::User(Uuid::now_v7()),
            Method::GET,
            "/company",
            None,
        )
        .await;

        assert_eq!(me, StatusCode::UNAUTHORIZED);
        assert_eq!(partners, StatusCode::UNAUTHORIZED);
        assert_eq!(no_company, StatusCode::BAD_REQUEST);
        assert_eq!(body["error"]["code"], "company_required");
    }

    #[sqlx::test(migrations = false)]
    async fn the_company_and_the_companies_carry_the_callers_membership(pool: PgPool) {
        migrate(&pool).await;
        let (owner, _, company) = seed(&pool).await;
        let member_id = company.active_member_of(owner.id()).unwrap().id();

        let (status, body) = send(
            &pool,
            As::Owner(owner.id(), company.id()),
            Method::GET,
            "/company",
            None,
        )
        .await;
        let (_, list) = send(
            &pool,
            As::User(owner.id()),
            Method::GET,
            "/companies?page=1&per_page=10",
            None,
        )
        .await;

        assert_eq!(status, StatusCode::OK);
        assert_eq!(body["data"]["kind"], "grain_merchant");
        assert_eq!(
            body["data"]["membership"],
            json!({ "member_id": member_id, "role": "owner", "permissions": [] })
        );
        assert_eq!(list["data"][0]["membership"]["member_id"], json!(member_id));
        assert_eq!(
            list["meta"],
            json!({ "page": 1, "per_page": 10, "total": 1 })
        );
    }

    #[sqlx::test(migrations = false)]
    async fn members_are_added_by_contact_and_listed_with_their_contacts(pool: PgPool) {
        migrate(&pool).await;
        let (owner, ana, company) = seed(&pool).await;
        let who = || As::Owner(owner.id(), company.id());
        let request = json!({ "contact": "(14) 99999-9999", "role": "restricted", "permissions": ["ticket:read"] });

        let (created, member) = send(
            &pool,
            who(),
            Method::POST,
            "/members",
            Some(request.clone()),
        )
        .await;
        let (again, conflict) = send(&pool, who(), Method::POST, "/members", Some(request)).await;
        let (_, list) = send(&pool, who(), Method::GET, "/members", None).await;

        assert_eq!(created, StatusCode::CREATED);
        assert_eq!(member["data"]["user_id"], json!(ana.id()));
        assert_eq!(member["data"]["permissions"], json!(["ticket:read"]));
        assert_eq!(again, StatusCode::CONFLICT);
        assert_eq!(conflict["error"]["code"], "member_already_exists");
        assert_eq!(list["meta"]["total"], 2);
        assert_eq!(list["data"][0]["name"], "Ana");
        assert_eq!(list["data"][0]["email"], "ana@example.com");
        assert_eq!(list["data"][0]["phone"], "+5514999999999");
    }

    #[sqlx::test(migrations = false)]
    async fn partners_are_registered_listed_and_patched(pool: PgPool) {
        migrate(&pool).await;
        let (owner, _, company) = seed(&pool).await;
        let who = || As::Owner(owner.id(), company.id());
        let request = json!({
            "name": "JOÃO da Silva",
            "phone": "(14) 98888-7777",
            "document": "529.982.247-25",
            "types": ["producer", "driver"],
            "address": {
                "street": "Rua das Flores", "number": "100", "district": "Centro",
                "city": "Bauru", "city_code": "3506003", "state": "sp", "zip": "17010-000"
            }
        });

        let (created, partner) = send(&pool, who(), Method::POST, "/partners", Some(request)).await;
        let id = partner["data"]["id"].as_str().unwrap().to_string();
        let (_, found) = send(
            &pool,
            who(),
            Method::GET,
            "/partners?type=driver&search=joao",
            None,
        )
        .await;
        let (_, none) = send(&pool, who(), Method::GET, "/partners?type=carrier", None).await;
        let (patched, cleared) = send(
            &pool,
            who(),
            Method::PATCH,
            &format!("/partners/{id}"),
            Some(json!({ "address": null })),
        )
        .await;

        assert_eq!(created, StatusCode::CREATED);
        assert_eq!(partner["data"]["types"], json!(["producer", "driver"]));
        assert_eq!(partner["data"]["address"]["state"], "SP");
        assert_eq!(partner["data"]["address"]["zip"], "17010000");
        assert_eq!(found["meta"]["total"], 1);
        assert_eq!(none["meta"]["total"], 0);
        assert_eq!(patched, StatusCode::OK);
        assert!(cleared["data"]["address"].is_null());
        assert_eq!(cleared["data"]["name"], "JOÃO da Silva");
    }

    #[sqlx::test(migrations = false)]
    async fn a_malformed_id_answers_400(pool: PgPool) {
        migrate(&pool).await;
        let (owner, _, company) = seed(&pool).await;

        let (status, body) = send(
            &pool,
            As::Owner(owner.id(), company.id()),
            Method::GET,
            "/partners/42",
            None,
        )
        .await;

        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_eq!(body["error"]["code"], "bad_request");
    }

    async fn outbox_payloads(pool: &PgPool, event_type: &str) -> Vec<Value> {
        sqlx::query_scalar(
            "SELECT payload FROM outbox.events WHERE event_type = $1 ORDER BY created_at, id",
        )
        .bind(event_type)
        .fetch_all(pool)
        .await
        .unwrap()
    }

    async fn member_count(pool: &PgPool, company_id: Uuid) -> i64 {
        sqlx::query_scalar(
            "SELECT count(*) FROM party.members WHERE company_id = $1 AND deleted_at IS NULL",
        )
        .bind(company_id)
        .fetch_one(pool)
        .await
        .unwrap()
    }

    fn member_request(contact: &str, role: &str, permissions: Value) -> Value {
        json!({ "contact": contact, "role": role, "permissions": permissions })
    }

    #[sqlx::test(migrations = false)]
    async fn ac1_the_owner_adds_the_member_with_exactly_the_given_permission(pool: PgPool) {
        migrate(&pool).await;
        let (owner, ana, company) = seed(&pool).await;

        let (status, body) = send(
            &pool,
            As::Owner(owner.id(), company.id()),
            Method::POST,
            "/members",
            Some(member_request(
                "ana@example.com",
                "restricted",
                json!(["ticket:read"]),
            )),
        )
        .await;

        assert_eq!(status, StatusCode::CREATED);
        assert_eq!(body["data"]["user_id"], json!(ana.id()));
        assert_eq!(body["data"]["role"], "restricted");
        assert_eq!(body["data"]["permissions"], json!(["ticket:read"]));
        assert_eq!(member_count(&pool, company.id()).await, 2);
    }

    #[sqlx::test(migrations = false)]
    async fn ac3_an_unknown_contact_answers_422_with_the_message_and_writes_nothing(pool: PgPool) {
        migrate(&pool).await;
        let (owner, _, company) = seed(&pool).await;

        let (status, body) = send(
            &pool,
            As::Owner(owner.id(), company.id()),
            Method::POST,
            "/members",
            Some(member_request(
                "nobody@example.com",
                "restricted",
                json!([]),
            )),
        )
        .await;

        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(body["error"]["code"], "user_not_found");
        assert_eq!(
            body["error"]["message"],
            "Nenhuma conta confirmada com este e-mail ou telefone. Peça para a pessoa se cadastrar primeiro."
        );
        assert!(body["error"].get("field").is_none());
        assert_eq!(member_count(&pool, company.id()).await, 1);
        assert!(outbox_payloads(&pool, "MemberAdded").await.is_empty());
        assert!(
            outbox_payloads(&pool, "ActionPerformed")
                .await
                .iter()
                .all(|row| row["payload"]["action"] != "party.member.register")
        );
    }

    #[sqlx::test(migrations = false)]
    async fn ac3_an_unconfirmed_account_is_not_found_either(pool: PgPool) {
        migrate(&pool).await;
        let (owner, _, company) = seed(&pool).await;
        send(
            &pool,
            As::Anonymous,
            Method::POST,
            "/users",
            Some(sign_up()),
        )
        .await;

        let (by_email, body) = send(
            &pool,
            As::Owner(owner.id(), company.id()),
            Method::POST,
            "/members",
            Some(member_request("dora@example.com", "restricted", json!([]))),
        )
        .await;
        let (by_phone, _) = send(
            &pool,
            As::Owner(owner.id(), company.id()),
            Method::POST,
            "/members",
            Some(member_request("(14) 95555-5555", "restricted", json!([]))),
        )
        .await;

        assert_eq!(by_email, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(body["error"]["code"], "user_not_found");
        assert_eq!(by_phone, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(member_count(&pool, company.id()).await, 1);
    }

    #[sqlx::test(migrations = false)]
    async fn ac3_a_removed_account_is_not_found_either(pool: PgPool) {
        migrate(&pool).await;
        let (owner, ana, company) = seed(&pool).await;
        let (removed, _) = send(&pool, As::User(ana.id()), Method::DELETE, "/me", None).await;

        let (status, body) = send(
            &pool,
            As::Owner(owner.id(), company.id()),
            Method::POST,
            "/members",
            Some(member_request("ana@example.com", "restricted", json!([]))),
        )
        .await;

        assert_eq!(removed, StatusCode::OK);
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(body["error"]["code"], "user_not_found");
    }

    #[sqlx::test(migrations = false)]
    async fn ac4_a_restricted_member_cannot_grant_a_permission_they_lack(pool: PgPool) {
        migrate(&pool).await;
        let (_, _, company) = seed(&pool).await;

        let (status, body) = send(
            &pool,
            As::Member(
                Uuid::now_v7(),
                company.id(),
                &["member:create", "ticket:read"],
            ),
            Method::POST,
            "/members",
            Some(member_request(
                "ana@example.com",
                "restricted",
                json!(["ticket:update"]),
            )),
        )
        .await;

        assert_eq!(status, StatusCode::FORBIDDEN);
        assert_eq!(body["error"]["code"], "forbidden");
        assert_eq!(member_count(&pool, company.id()).await, 1);
    }

    #[sqlx::test(migrations = false)]
    async fn ac4_a_restricted_member_grants_the_permissions_they_hold(pool: PgPool) {
        migrate(&pool).await;
        let (_, _, company) = seed(&pool).await;

        let (status, body) = send(
            &pool,
            As::Member(
                Uuid::now_v7(),
                company.id(),
                &["member:create", "ticket:read"],
            ),
            Method::POST,
            "/members",
            Some(member_request(
                "ana@example.com",
                "restricted",
                json!(["ticket:read"]),
            )),
        )
        .await;

        assert_eq!(status, StatusCode::CREATED);
        assert_eq!(body["data"]["permissions"], json!(["ticket:read"]));
    }

    #[sqlx::test(migrations = false)]
    async fn ac5_a_restricted_member_cannot_add_an_owner(pool: PgPool) {
        migrate(&pool).await;
        let (_, _, company) = seed(&pool).await;

        let (status, body) = send(
            &pool,
            As::Member(Uuid::now_v7(), company.id(), &["member:create"]),
            Method::POST,
            "/members",
            Some(member_request("ana@example.com", "owner", json!([]))),
        )
        .await;

        assert_eq!(status, StatusCode::FORBIDDEN);
        assert_eq!(body["error"]["code"], "forbidden");
        assert_eq!(member_count(&pool, company.id()).await, 1);
    }

    #[sqlx::test(migrations = false)]
    async fn without_member_create_the_answer_is_403_before_anything_else(pool: PgPool) {
        migrate(&pool).await;
        let (_, _, company) = seed(&pool).await;

        let (status, _) = send(
            &pool,
            As::Member(Uuid::now_v7(), company.id(), &["member:read"]),
            Method::POST,
            "/members",
            Some(member_request(
                "nobody@example.com",
                "restricted",
                json!([]),
            )),
        )
        .await;

        assert_eq!(status, StatusCode::FORBIDDEN);
    }

    #[sqlx::test(migrations = false)]
    async fn ac6_adding_the_same_person_twice_is_a_409_that_changes_nothing(pool: PgPool) {
        migrate(&pool).await;
        let (owner, _, company) = seed(&pool).await;
        let who = || As::Owner(owner.id(), company.id());
        send(
            &pool,
            who(),
            Method::POST,
            "/members",
            Some(member_request(
                "ana@example.com",
                "restricted",
                json!(["ticket:read"]),
            )),
        )
        .await;

        let (status, body) = send(
            &pool,
            who(),
            Method::POST,
            "/members",
            Some(member_request(
                "(14) 99999-9999",
                "restricted",
                json!(["ticket:update"]),
            )),
        )
        .await;
        let (_, list) = send(&pool, who(), Method::GET, "/members", None).await;

        assert_eq!(status, StatusCode::CONFLICT);
        assert_eq!(body["error"]["code"], "member_already_exists");
        assert_eq!(
            body["error"]["message"],
            "Esta pessoa já é membro da companhia."
        );
        assert_eq!(list["meta"]["total"], 2);
        assert_eq!(list["data"][0]["permissions"], json!(["ticket:read"]));
        assert_eq!(outbox_payloads(&pool, "MemberAdded").await.len(), 1);
    }

    #[sqlx::test(migrations = false)]
    async fn ac9_the_registration_is_audited_and_member_added_is_published(pool: PgPool) {
        migrate(&pool).await;
        let (owner, ana, company) = seed(&pool).await;

        let (_, created) = send(
            &pool,
            As::Owner(owner.id(), company.id()),
            Method::POST,
            "/members",
            Some(member_request(
                "ana@example.com",
                "restricted",
                json!(["ticket:read"]),
            )),
        )
        .await;

        let added = outbox_payloads(&pool, "MemberAdded").await;
        assert_eq!(added.len(), 1);
        assert_eq!(
            added[0]["payload"],
            json!({
                "company_id": company.id(),
                "company_name": "Cerealista Boa Safra",
                "user_id": ana.id(),
            })
        );
        let audits: Vec<Value> = outbox_payloads(&pool, "ActionPerformed")
            .await
            .into_iter()
            .filter(|row| row["payload"]["action"] == "party.member.register")
            .collect();
        assert_eq!(audits.len(), 1);
        let audit = &audits[0]["payload"];
        assert_eq!(audit["entity"], "member");
        assert_eq!(audit["entity_id"], created["data"]["id"]);
        assert_eq!(audit["company_id"], json!(company.id()));
        assert_eq!(audit["subject_ids"], json!([ana.id()]));
        assert_eq!(audit["before"], Value::Null);
        assert_eq!(audit["after"]["permissions"], json!(["ticket:read"]));
        assert_eq!(audit["actor"], json!({ "kind": "user", "id": owner.id() }));
    }

    #[sqlx::test(migrations = false)]
    async fn an_invalid_contact_and_an_unknown_permission_answer_422_with_the_field(pool: PgPool) {
        migrate(&pool).await;
        let (owner, _, company) = seed(&pool).await;
        let who = || As::Owner(owner.id(), company.id());

        let (contact, contact_body) = send(
            &pool,
            who(),
            Method::POST,
            "/members",
            Some(member_request("ana@", "restricted", json!([]))),
        )
        .await;
        let (permission, permission_body) = send(
            &pool,
            who(),
            Method::POST,
            "/members",
            Some(member_request(
                "ana@example.com",
                "restricted",
                json!(["rocket:launch"]),
            )),
        )
        .await;

        assert_eq!(contact, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(contact_body["error"]["field"], "contact");
        assert_eq!(permission, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(permission_body["error"]["field"], "permission");
    }

    #[sqlx::test(migrations = false)]
    async fn an_unknown_role_is_a_400(pool: PgPool) {
        migrate(&pool).await;
        let (owner, _, company) = seed(&pool).await;

        let (status, body) = send(
            &pool,
            As::Owner(owner.id(), company.id()),
            Method::POST,
            "/members",
            Some(member_request("ana@example.com", "admin", json!([]))),
        )
        .await;

        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_eq!(body["error"]["code"], "bad_request");
    }

    #[sqlx::test(migrations = false)]
    async fn the_list_pages_newest_first_and_rejects_bad_bounds(pool: PgPool) {
        migrate(&pool).await;
        let (owner, _, company) = seed(&pool).await;
        let who = || As::Owner(owner.id(), company.id());
        send(
            &pool,
            who(),
            Method::POST,
            "/members",
            Some(member_request("ana@example.com", "restricted", json!([]))),
        )
        .await;

        let (_, first) = send(
            &pool,
            who(),
            Method::GET,
            "/members?page=1&per_page=1",
            None,
        )
        .await;
        let (_, second) = send(
            &pool,
            who(),
            Method::GET,
            "/members?page=2&per_page=1",
            None,
        )
        .await;
        let (zero, zero_body) = send(&pool, who(), Method::GET, "/members?page=0", None).await;
        let (big, big_body) = send(&pool, who(), Method::GET, "/members?per_page=101", None).await;
        let (junk, _) = send(&pool, who(), Method::GET, "/members?per_page=abc", None).await;

        assert_eq!(first["data"][0]["name"], "Ana");
        assert_eq!(second["data"][0]["name"], "Bruno");
        assert_eq!(
            second["meta"],
            json!({ "page": 2, "per_page": 1, "total": 2 })
        );
        assert_eq!(zero, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(zero_body["error"]["field"], "page");
        assert_eq!(big, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(big_body["error"]["field"], "per_page");
        assert_eq!(junk, StatusCode::BAD_REQUEST);
    }

    #[sqlx::test(migrations = false)]
    async fn a_member_is_patched_read_removed_and_purged(pool: PgPool) {
        migrate(&pool).await;
        let (owner, _, company) = seed(&pool).await;
        let who = || As::Owner(owner.id(), company.id());
        let (_, created) = send(
            &pool,
            who(),
            Method::POST,
            "/members",
            Some(member_request(
                "ana@example.com",
                "restricted",
                json!(["ticket:read"]),
            )),
        )
        .await;
        let id = created["data"]["id"].as_str().unwrap().to_string();

        let (patched, patched_body) = send(
            &pool,
            who(),
            Method::PATCH,
            &format!("/members/{id}"),
            Some(json!({ "permissions": ["ticket:update", "partner:read"] })),
        )
        .await;
        let (_, read) = send(&pool, who(), Method::GET, &format!("/members/{id}"), None).await;
        let (removed, removed_body) = send(
            &pool,
            who(),
            Method::DELETE,
            &format!("/members/{id}"),
            None,
        )
        .await;
        let (gone, _) = send(&pool, who(), Method::GET, &format!("/members/{id}"), None).await;
        let (purged, purged_body) = send(
            &pool,
            who(),
            Method::POST,
            &format!("/members/{id}/purge"),
            None,
        )
        .await;
        let (purged_again, _) = send(
            &pool,
            who(),
            Method::POST,
            &format!("/members/{id}/purge"),
            None,
        )
        .await;

        assert_eq!(patched, StatusCode::OK);
        assert_eq!(
            patched_body["data"]["permissions"],
            json!(["partner:read", "ticket:update"])
        );
        assert_eq!(read["data"]["email"], "ana@example.com");
        assert_eq!(
            read["data"]["permissions"],
            json!(["partner:read", "ticket:update"])
        );
        assert_eq!(removed, StatusCode::OK);
        assert!(!removed_body["data"]["deleted_at"].is_null());
        assert_eq!(gone, StatusCode::NOT_FOUND);
        assert_eq!(purged, StatusCode::OK);
        assert_eq!(purged_body["data"]["id"], json!(id));
        assert_eq!(purged_again, StatusCode::NOT_FOUND);
        let rows: i64 = sqlx::query_scalar("SELECT count(*) FROM party.member_permissions")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(rows, 0);
    }

    #[sqlx::test(migrations = false)]
    async fn a_member_leaves_the_company_but_the_last_owner_cannot(pool: PgPool) {
        migrate(&pool).await;
        let (owner, ana, company) = seed(&pool).await;
        let who = || As::Owner(owner.id(), company.id());
        let (_, created) = send(
            &pool,
            who(),
            Method::POST,
            "/members",
            Some(member_request("ana@example.com", "restricted", json!([]))),
        )
        .await;
        let ana_member = created["data"]["id"].as_str().unwrap().to_string();
        let owner_member = company.active_member_of(owner.id()).unwrap().id();

        let (leave_owner, owner_body) = send(
            &pool,
            who(),
            Method::DELETE,
            &format!("/members/{owner_member}"),
            None,
        )
        .await;
        let (other, _) = send(
            &pool,
            As::Member(ana.id(), company.id(), &[]),
            Method::DELETE,
            &format!("/members/{owner_member}"),
            None,
        )
        .await;
        let (leave_ana, _) = send(
            &pool,
            As::Member(ana.id(), company.id(), &[]),
            Method::DELETE,
            &format!("/members/{ana_member}"),
            None,
        )
        .await;

        assert_eq!(leave_owner, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(owner_body["error"]["code"], "last_owner");
        assert_eq!(other, StatusCode::FORBIDDEN);
        assert_eq!(leave_ana, StatusCode::OK);
        assert_eq!(member_count(&pool, company.id()).await, 1);
    }

    #[sqlx::test(migrations = false)]
    async fn a_member_of_another_company_is_a_404_over_http(pool: PgPool) {
        migrate(&pool).await;
        let (owner, ana, company) = seed(&pool).await;
        let other = {
            let other = crate::enterprise::entities::company::Company::new(
                "Fazenda",
                shared_kernel::value_objects::Document::new("11444777000161").unwrap(),
                shared_kernel::value_objects::CompanyKind::Farm,
                ana.id(),
            )
            .unwrap();
            let action = ActionPerformed::new(&anonymous(), "test", "company", other.id());
            PgCompanyRepository::new(pool.clone())
                .register(&other, &action)
                .await
                .unwrap();
            other
        };
        let foreign = other.active_member_of(ana.id()).unwrap().id();

        for (method, uri) in [
            (Method::GET, format!("/members/{foreign}")),
            (Method::PATCH, format!("/members/{foreign}")),
            (Method::DELETE, format!("/members/{foreign}")),
            (Method::POST, format!("/members/{foreign}/purge")),
        ] {
            let (status, _) = send(
                &pool,
                As::Owner(owner.id(), company.id()),
                method,
                &uri,
                Some(json!({ "permissions": [] })),
            )
            .await;
            assert_eq!(status, StatusCode::NOT_FOUND, "{uri}");
        }
        assert_eq!(member_count(&pool, other.id()).await, 1);
    }

    #[sqlx::test(migrations = false)]
    async fn the_profile_is_read_renamed_removed_and_purged_by_the_user(pool: PgPool) {
        migrate(&pool).await;
        let (_, ana, _) = seed(&pool).await;

        let (read, read_body) = send(&pool, As::User(ana.id()), Method::GET, "/me", None).await;
        let (renamed, renamed_body) = send(
            &pool,
            As::User(ana.id()),
            Method::PATCH,
            "/me",
            Some(json!({ "name": "Ana Maria" })),
        )
        .await;
        let (removed, removed_body) =
            send(&pool, As::User(ana.id()), Method::DELETE, "/me", None).await;
        let (after, _) = send(&pool, As::User(ana.id()), Method::GET, "/me", None).await;

        assert_eq!(read, StatusCode::OK);
        assert_eq!(read_body["data"]["email"], "ana@example.com");
        assert_eq!(renamed, StatusCode::OK);
        assert_eq!(renamed_body["data"]["name"], "Ana Maria");
        assert_eq!(removed, StatusCode::OK);
        assert!(!removed_body["data"]["deleted_at"].is_null());
        assert_eq!(after, StatusCode::NOT_FOUND);
        let removed_events = outbox_payloads(&pool, "UserRemoved").await;
        assert_eq!(removed_events.len(), 1);
        assert_eq!(removed_events[0]["payload"]["user_id"], json!(ana.id()));
    }

    #[sqlx::test(migrations = false)]
    async fn purging_the_profile_deletes_the_user_and_publishes_user_purged(pool: PgPool) {
        migrate(&pool).await;
        let (_, ana, _) = seed(&pool).await;

        let (purged, body) = send(&pool, As::User(ana.id()), Method::POST, "/me/purge", None).await;
        let (after, _) = send(&pool, As::User(ana.id()), Method::GET, "/me", None).await;

        assert_eq!(purged, StatusCode::OK);
        assert_eq!(body["data"]["id"], json!(ana.id()));
        assert_eq!(after, StatusCode::NOT_FOUND);
        let left: i64 = sqlx::query_scalar("SELECT count(*) FROM party.users WHERE id = $1")
            .bind(ana.id())
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(left, 0);
        assert_eq!(outbox_payloads(&pool, "UserPurged").await.len(), 1);
    }

    #[sqlx::test(migrations = false)]
    async fn the_only_owner_cannot_remove_or_purge_their_user(pool: PgPool) {
        migrate(&pool).await;
        let (owner, _, _) = seed(&pool).await;

        let (removed, removed_body) =
            send(&pool, As::User(owner.id()), Method::DELETE, "/me", None).await;
        let (purged, purged_body) =
            send(&pool, As::User(owner.id()), Method::POST, "/me/purge", None).await;

        assert_eq!(removed, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(removed_body["error"]["code"], "last_owner");
        assert_eq!(purged, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(purged_body["error"]["code"], "last_owner");
        assert!(outbox_payloads(&pool, "UserRemoved").await.is_empty());
        assert!(outbox_payloads(&pool, "UserPurged").await.is_empty());
    }

    #[sqlx::test(migrations = false)]
    async fn an_integration_key_is_not_a_user_on_the_profile_routes(pool: PgPool) {
        migrate(&pool).await;
        let (_, _, company) = seed(&pool).await;
        let key = || As::Key(Uuid::now_v7(), company.id(), &["partner:read"]);

        for (method, uri) in [
            (Method::GET, "/me"),
            (Method::DELETE, "/me"),
            (Method::POST, "/me/purge"),
            (Method::GET, "/companies"),
        ] {
            let (status, body) = send(&pool, key(), method, uri, None).await;
            assert_eq!(status, StatusCode::FORBIDDEN, "{uri}");
            assert_eq!(body["error"]["code"], "forbidden");
        }
    }

    #[sqlx::test(migrations = false)]
    async fn an_unconfirmed_user_cannot_create_a_company(pool: PgPool) {
        migrate(&pool).await;
        let (_, body) = send(
            &pool,
            As::Anonymous,
            Method::POST,
            "/users",
            Some(sign_up()),
        )
        .await;
        let user_id: Uuid = body["data"]["id"].as_str().unwrap().parse().unwrap();

        let (status, _) = send(
            &pool,
            As::User(user_id),
            Method::POST,
            "/companies",
            Some(json!({ "name": "Fazenda", "document": "11444777000161", "kind": "farm" })),
        )
        .await;

        assert_eq!(status, StatusCode::FORBIDDEN);
    }

    #[sqlx::test(migrations = false)]
    async fn a_company_is_created_with_its_owner_and_its_document_is_unique(pool: PgPool) {
        migrate(&pool).await;
        let (_, ana, _) = seed(&pool).await;
        let new_company = json!({ "name": "Fazenda Santa Rita", "document": "11.444.777/0001-61", "kind": "farm" });

        let (created, body) = send(
            &pool,
            As::User(ana.id()),
            Method::POST,
            "/companies",
            Some(new_company.clone()),
        )
        .await;
        let (duplicate, duplicate_body) = send(
            &pool,
            As::User(ana.id()),
            Method::POST,
            "/companies",
            Some(new_company),
        )
        .await;
        let (_, listed) = send(&pool, As::User(ana.id()), Method::GET, "/companies", None).await;

        assert_eq!(created, StatusCode::CREATED);
        assert_eq!(body["data"]["document"], "11444777000161");
        assert_eq!(body["data"]["kind"], "farm");
        assert_eq!(body["data"]["membership"]["role"], "owner");
        assert_eq!(duplicate, StatusCode::CONFLICT);
        assert_eq!(duplicate_body["error"]["code"], "company_document_in_use");
        assert_eq!(listed["meta"]["total"], 1);
    }

    #[sqlx::test(migrations = false)]
    async fn an_invalid_company_kind_is_a_400(pool: PgPool) {
        migrate(&pool).await;
        let (_, ana, _) = seed(&pool).await;

        let (status, _) = send(
            &pool,
            As::User(ana.id()),
            Method::POST,
            "/companies",
            Some(json!({ "name": "Fazenda", "document": "11444777000161", "kind": "mine" })),
        )
        .await;

        assert_eq!(status, StatusCode::BAD_REQUEST);
    }

    #[sqlx::test(migrations = false)]
    async fn the_company_is_renamed_and_removed_with_the_right_permissions(pool: PgPool) {
        migrate(&pool).await;
        let (owner, _, company) = seed(&pool).await;
        let member = Uuid::now_v7();

        let (forbidden, _) = send(
            &pool,
            As::Member(member, company.id(), &["partner:read"]),
            Method::PATCH,
            "/company",
            Some(json!({ "name": "Nova" })),
        )
        .await;
        let (renamed, renamed_body) = send(
            &pool,
            As::Member(member, company.id(), &["company:update"]),
            Method::PATCH,
            "/company",
            Some(json!({ "name": "Nova Safra" })),
        )
        .await;
        let (delete_forbidden, _) = send(
            &pool,
            As::Member(member, company.id(), &["company:update"]),
            Method::DELETE,
            "/company",
            None,
        )
        .await;
        let (removed, removed_body) = send(
            &pool,
            As::Owner(owner.id(), company.id()),
            Method::DELETE,
            "/company",
            None,
        )
        .await;
        let (after, _) = send(
            &pool,
            As::Owner(owner.id(), company.id()),
            Method::GET,
            "/company",
            None,
        )
        .await;

        assert_eq!(forbidden, StatusCode::FORBIDDEN);
        assert_eq!(renamed, StatusCode::OK);
        assert_eq!(renamed_body["data"]["name"], "Nova Safra");
        assert_eq!(delete_forbidden, StatusCode::FORBIDDEN);
        assert_eq!(removed, StatusCode::OK);
        assert!(!removed_body["data"]["deleted_at"].is_null());
        assert_eq!(after, StatusCode::NOT_FOUND);
        let events = outbox_payloads(&pool, "CompanyRemoved").await;
        assert_eq!(events.len(), 1);
        assert_eq!(events[0]["payload"]["company_id"], json!(company.id()));
        assert_eq!(member_count(&pool, company.id()).await, 1);
    }

    #[sqlx::test(migrations = false)]
    async fn an_integration_key_reads_the_company_without_a_membership(pool: PgPool) {
        migrate(&pool).await;
        let (_, _, company) = seed(&pool).await;

        let (status, body) = send(
            &pool,
            As::Key(Uuid::now_v7(), company.id(), &[]),
            Method::GET,
            "/company",
            None,
        )
        .await;

        assert_eq!(status, StatusCode::OK);
        assert!(body["data"]["membership"].is_null());
    }

    fn partner_request(document: &str) -> Value {
        json!({
            "name": "João da Silva",
            "phone": "(14) 98888-7777",
            "document": document,
            "types": ["producer"]
        })
    }

    #[sqlx::test(migrations = false)]
    async fn partner_permissions_are_enforced_per_action(pool: PgPool) {
        migrate(&pool).await;
        let (owner, _, company) = seed(&pool).await;
        let (_, created) = send(
            &pool,
            As::Owner(owner.id(), company.id()),
            Method::POST,
            "/partners",
            Some(partner_request("529.982.247-25")),
        )
        .await;
        let id = created["data"]["id"].as_str().unwrap().to_string();
        let nothing = || As::Member(Uuid::now_v7(), company.id(), &[]);

        for (method, uri, body) in [
            (
                Method::POST,
                "/partners".to_string(),
                Some(partner_request("111.444.777-35")),
            ),
            (Method::GET, "/partners".to_string(), None),
            (Method::GET, format!("/partners/{id}"), None),
            (
                Method::PATCH,
                format!("/partners/{id}"),
                Some(json!({ "name": "X" })),
            ),
            (Method::DELETE, format!("/partners/{id}"), None),
            (Method::POST, format!("/partners/{id}/purge"), None),
        ] {
            let (status, response) = send(&pool, nothing(), method.clone(), &uri, body).await;
            assert_eq!(status, StatusCode::FORBIDDEN, "{method} {uri}");
            assert_eq!(response["error"]["code"], "forbidden");
        }
    }

    #[sqlx::test(migrations = false)]
    async fn purging_a_partner_is_for_the_owner_and_publishes_partner_purged(pool: PgPool) {
        migrate(&pool).await;
        let (owner, _, company) = seed(&pool).await;
        let (_, created) = send(
            &pool,
            As::Owner(owner.id(), company.id()),
            Method::POST,
            "/partners",
            Some(partner_request("529.982.247-25")),
        )
        .await;
        let id = created["data"]["id"].as_str().unwrap().to_string();

        let (not_owner, _) = send(
            &pool,
            As::Member(
                Uuid::now_v7(),
                company.id(),
                &["partner:delete", "partner:read"],
            ),
            Method::POST,
            &format!("/partners/{id}/purge"),
            None,
        )
        .await;
        let (removed, _) = send(
            &pool,
            As::Owner(owner.id(), company.id()),
            Method::DELETE,
            &format!("/partners/{id}"),
            None,
        )
        .await;
        let (read_removed, _) = send(
            &pool,
            As::Owner(owner.id(), company.id()),
            Method::GET,
            &format!("/partners/{id}"),
            None,
        )
        .await;
        let (purged, purged_body) = send(
            &pool,
            As::Owner(owner.id(), company.id()),
            Method::POST,
            &format!("/partners/{id}/purge"),
            None,
        )
        .await;

        assert_eq!(not_owner, StatusCode::FORBIDDEN);
        assert_eq!(removed, StatusCode::OK);
        assert_eq!(read_removed, StatusCode::NOT_FOUND);
        assert_eq!(purged, StatusCode::OK);
        assert!(!purged_body["data"]["deleted_at"].is_null());
        let events = outbox_payloads(&pool, "PartnerPurged").await;
        assert_eq!(events.len(), 1);
        assert_eq!(
            events[0]["payload"],
            json!({ "partner_id": id, "company_id": company.id() })
        );
        let audit: Vec<Value> = outbox_payloads(&pool, "ActionPerformed")
            .await
            .into_iter()
            .filter(|row| row["payload"]["action"] == "party.partner.purge")
            .collect();
        assert_eq!(audit.len(), 1);
        assert_eq!(
            audit[0]["payload"]["personal_fields"],
            json!([
                "/name",
                "/phone",
                "/document",
                "/state_registration",
                "/address/street",
                "/address/number",
                "/address/complement",
                "/address/district",
                "/address/zip"
            ])
        );
        assert_eq!(audit[0]["payload"]["after"], Value::Null);
    }

    #[sqlx::test(migrations = false)]
    async fn every_partner_audit_record_marks_the_personal_fields_and_names_the_partner(
        pool: PgPool,
    ) {
        migrate(&pool).await;
        let (owner, _, company) = seed(&pool).await;
        let who = || As::Owner(owner.id(), company.id());
        let address = |street: &str| {
            json!({
                "street": street, "number": "100", "complement": "Sala 2", "district": "Centro",
                "city": "Bauru", "city_code": "3506003", "state": "SP", "zip": "17010-000"
            })
        };
        let mut request = partner_request("529.982.247-25");
        request["state_registration"] = json!("110.042.490.114");
        request["address"] = address("Rua das Flores");

        let (_, created) = send(&pool, who(), Method::POST, "/partners", Some(request)).await;
        let id = created["data"]["id"].as_str().unwrap().to_string();
        send(
            &pool,
            who(),
            Method::PATCH,
            &format!("/partners/{id}"),
            Some(json!({ "address": address("Avenida Nova") })),
        )
        .await;
        send(
            &pool,
            who(),
            Method::DELETE,
            &format!("/partners/{id}"),
            None,
        )
        .await;
        send(
            &pool,
            who(),
            Method::POST,
            &format!("/partners/{id}/purge"),
            None,
        )
        .await;

        let records: Vec<Value> = outbox_payloads(&pool, "ActionPerformed")
            .await
            .into_iter()
            .map(|row| row["payload"].clone())
            .filter(|payload| payload["entity"] == "partner")
            .collect();
        let actions: Vec<&str> = records
            .iter()
            .map(|record| record["action"].as_str().unwrap())
            .collect();
        assert_eq!(
            actions,
            [
                "party.partner.register",
                "party.partner.update",
                "party.partner.remove",
                "party.partner.purge"
            ]
        );
        for record in &records {
            assert_eq!(record["subject_ids"], json!([id]));
            assert_eq!(record["entity_id"], json!(id));
            let paths: Vec<&str> = record["personal_fields"]
                .as_array()
                .unwrap()
                .iter()
                .map(|path| path.as_str().unwrap())
                .collect();
            assert_eq!(
                paths,
                [
                    "/name",
                    "/phone",
                    "/document",
                    "/state_registration",
                    "/address/street",
                    "/address/number",
                    "/address/complement",
                    "/address/district",
                    "/address/zip"
                ]
            );
            let mut anonymized = Vec::new();
            for key in ["before", "after"] {
                let mut state = record[key].clone();
                if state.is_null() {
                    continue;
                }
                for path in &paths {
                    let value = state.pointer_mut(path).unwrap();
                    assert!(value.is_string(), "{key} {path}");
                    *value = json!("[anonymized]");
                }
                anonymized.push(state.to_string());
            }
            assert!(!anonymized.is_empty());
            for text in anonymized {
                for identifying in [
                    "João da Silva",
                    "5514988887777",
                    "52998224725",
                    "110042490114",
                    "Rua das Flores",
                    "Avenida Nova",
                    "Sala 2",
                    "Centro",
                    "17010000",
                ] {
                    assert!(!text.contains(identifying), "{identifying}");
                }
                assert!(text.contains("Bauru") && text.contains("3506003"));
            }
        }
        assert!(records[0]["before"].is_null());
        assert!(records[3]["after"].is_null());
        assert_eq!(records[1]["before"]["address"]["street"], "Rua das Flores");
        assert_eq!(records[1]["after"]["address"]["street"], "Avenida Nova");
    }

    #[sqlx::test(migrations = false)]
    async fn a_duplicate_partner_document_is_a_409_and_the_removed_one_frees_it(pool: PgPool) {
        migrate(&pool).await;
        let (owner, _, company) = seed(&pool).await;
        let who = || As::Owner(owner.id(), company.id());
        let (_, first) = send(
            &pool,
            who(),
            Method::POST,
            "/partners",
            Some(partner_request("529.982.247-25")),
        )
        .await;
        let id = first["data"]["id"].as_str().unwrap().to_string();

        let (duplicate, body) = send(
            &pool,
            who(),
            Method::POST,
            "/partners",
            Some(partner_request("52998224725")),
        )
        .await;
        send(
            &pool,
            who(),
            Method::DELETE,
            &format!("/partners/{id}"),
            None,
        )
        .await;
        let (again, _) = send(
            &pool,
            who(),
            Method::POST,
            "/partners",
            Some(partner_request("52998224725")),
        )
        .await;

        assert_eq!(duplicate, StatusCode::CONFLICT);
        assert_eq!(body["error"]["code"], "partner_document_in_use");
        assert_eq!(again, StatusCode::CREATED);
    }

    #[sqlx::test(migrations = false)]
    async fn the_same_partner_document_is_free_in_another_company(pool: PgPool) {
        migrate(&pool).await;
        let (owner, ana, company) = seed(&pool).await;
        let other = {
            let other = crate::enterprise::entities::company::Company::new(
                "Fazenda",
                shared_kernel::value_objects::Document::new("11444777000161").unwrap(),
                shared_kernel::value_objects::CompanyKind::Farm,
                ana.id(),
            )
            .unwrap();
            let action = ActionPerformed::new(&anonymous(), "test", "company", other.id());
            PgCompanyRepository::new(pool.clone())
                .register(&other, &action)
                .await
                .unwrap();
            other
        };

        let (first, _) = send(
            &pool,
            As::Owner(owner.id(), company.id()),
            Method::POST,
            "/partners",
            Some(partner_request("529.982.247-25")),
        )
        .await;
        let (second, _) = send(
            &pool,
            As::Owner(ana.id(), other.id()),
            Method::POST,
            "/partners",
            Some(partner_request("529.982.247-25")),
        )
        .await;
        let (_, theirs) = send(
            &pool,
            As::Owner(ana.id(), other.id()),
            Method::GET,
            "/partners",
            None,
        )
        .await;

        assert_eq!(first, StatusCode::CREATED);
        assert_eq!(second, StatusCode::CREATED);
        assert_eq!(theirs["meta"]["total"], 1);
    }

    #[sqlx::test(migrations = false)]
    async fn partner_validation_errors_name_the_field(pool: PgPool) {
        migrate(&pool).await;
        let (owner, _, company) = seed(&pool).await;
        let who = || As::Owner(owner.id(), company.id());
        let mut bad_state_registration = partner_request("529.982.247-25");
        bad_state_registration["state_registration"] = json!("12A45");
        let mut no_types = partner_request("529.982.247-25");
        no_types["types"] = json!([]);
        let mut duplicate_types = partner_request("529.982.247-25");
        duplicate_types["types"] = json!(["driver", "driver"]);
        let mut bad_document = partner_request("529.982.247-24");
        bad_document["name"] = json!("João");
        let mut bad_state = partner_request("529.982.247-25");
        bad_state["address"] = json!({
            "street": "Rua", "number": "1", "district": "Centro", "city": "Bauru",
            "city_code": "3506003", "state": "XX", "zip": "17010-000"
        });

        for (body, field) in [
            (bad_state_registration, "state_registration"),
            (no_types, "types"),
            (duplicate_types, "types"),
            (bad_document, "document"),
            (bad_state, "state"),
        ] {
            let (status, response) =
                send(&pool, who(), Method::POST, "/partners", Some(body)).await;
            assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{field}");
            assert_eq!(response["error"]["code"], "invalid");
            assert_eq!(response["error"]["field"], field);
        }
        let (_, listed) = send(&pool, who(), Method::GET, "/partners", None).await;
        assert_eq!(listed["meta"]["total"], 0);
    }

    #[sqlx::test(migrations = false)]
    async fn an_unknown_partner_type_is_a_400(pool: PgPool) {
        migrate(&pool).await;
        let (owner, _, company) = seed(&pool).await;
        let mut body = partner_request("529.982.247-25");
        body["types"] = json!(["landlord"]);

        let (status, response) = send(
            &pool,
            As::Owner(owner.id(), company.id()),
            Method::POST,
            "/partners",
            Some(body),
        )
        .await;
        let (filter, _) = send(
            &pool,
            As::Owner(owner.id(), company.id()),
            Method::GET,
            "/partners?type=landlord",
            None,
        )
        .await;

        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_eq!(response["error"]["code"], "bad_request");
        assert_eq!(filter, StatusCode::BAD_REQUEST);
    }

    #[sqlx::test(migrations = false)]
    async fn a_partner_of_another_company_is_a_404_over_http(pool: PgPool) {
        migrate(&pool).await;
        let (owner, ana, company) = seed(&pool).await;
        let other = {
            let other = crate::enterprise::entities::company::Company::new(
                "Fazenda",
                shared_kernel::value_objects::Document::new("11444777000161").unwrap(),
                shared_kernel::value_objects::CompanyKind::Farm,
                ana.id(),
            )
            .unwrap();
            let action = ActionPerformed::new(&anonymous(), "test", "company", other.id());
            PgCompanyRepository::new(pool.clone())
                .register(&other, &action)
                .await
                .unwrap();
            other
        };
        let (_, theirs) = send(
            &pool,
            As::Owner(ana.id(), other.id()),
            Method::POST,
            "/partners",
            Some(partner_request("529.982.247-25")),
        )
        .await;
        let id = theirs["data"]["id"].as_str().unwrap().to_string();

        for (method, uri) in [
            (Method::GET, format!("/partners/{id}")),
            (Method::PATCH, format!("/partners/{id}")),
            (Method::DELETE, format!("/partners/{id}")),
            (Method::POST, format!("/partners/{id}/purge")),
        ] {
            let (status, _) = send(
                &pool,
                As::Owner(owner.id(), company.id()),
                method,
                &uri,
                Some(json!({ "name": "Invasor" })),
            )
            .await;
            assert_eq!(status, StatusCode::NOT_FOUND, "{uri}");
        }
        let (_, still) = send(
            &pool,
            As::Owner(ana.id(), other.id()),
            Method::GET,
            &format!("/partners/{id}"),
            None,
        )
        .await;
        assert_eq!(still["data"]["name"], "João da Silva");
    }

    #[sqlx::test(migrations = false)]
    async fn the_partner_list_searches_pages_and_rejects_bad_bounds(pool: PgPool) {
        migrate(&pool).await;
        let (owner, _, company) = seed(&pool).await;
        let who = || As::Owner(owner.id(), company.id());
        for (name, document) in [
            ("JOÃO da Silva", "529.982.247-25"),
            ("Maria Souza", "111.444.777-35"),
            ("Pedro Alves", "123.456.789-09"),
        ] {
            let mut body = partner_request(document);
            body["name"] = json!(name);
            send(&pool, who(), Method::POST, "/partners", Some(body)).await;
        }

        let (_, by_name) = send(&pool, who(), Method::GET, "/partners?search=joao", None).await;
        let (_, by_document) =
            send(&pool, who(), Method::GET, "/partners?search=111.444", None).await;
        let (_, paged) = send(
            &pool,
            who(),
            Method::GET,
            "/partners?page=2&per_page=2",
            None,
        )
        .await;
        let (zero, zero_body) = send(&pool, who(), Method::GET, "/partners?page=0", None).await;
        let (big, big_body) = send(&pool, who(), Method::GET, "/partners?per_page=101", None).await;
        let (wildcard, _) = send(&pool, who(), Method::GET, "/partners?search=%25", None).await;

        assert_eq!(by_name["data"][0]["name"], "JOÃO da Silva");
        assert_eq!(by_name["meta"]["total"], 1);
        assert_eq!(by_document["data"][0]["name"], "Maria Souza");
        assert_eq!(paged["data"].as_array().unwrap().len(), 1);
        assert_eq!(paged["data"][0]["name"], "JOÃO da Silva");
        assert_eq!(
            paged["meta"],
            json!({ "page": 2, "per_page": 2, "total": 3 })
        );
        assert_eq!(zero, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(zero_body["error"]["field"], "page");
        assert_eq!(big, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(big_body["error"]["field"], "per_page");
        assert_eq!(wildcard, StatusCode::OK);
    }

    #[sqlx::test(migrations = false)]
    async fn clearing_the_state_registration_with_null_removes_it(pool: PgPool) {
        migrate(&pool).await;
        let (owner, _, company) = seed(&pool).await;
        let who = || As::Owner(owner.id(), company.id());
        let mut body = partner_request("529.982.247-25");
        body["state_registration"] = json!("110.042.490.114");
        let (_, created) = send(&pool, who(), Method::POST, "/partners", Some(body)).await;
        let id = created["data"]["id"].as_str().unwrap().to_string();

        let (absent, kept) = send(
            &pool,
            who(),
            Method::PATCH,
            &format!("/partners/{id}"),
            Some(json!({ "name": "Novo" })),
        )
        .await;
        let (cleared_status, cleared) = send(
            &pool,
            who(),
            Method::PATCH,
            &format!("/partners/{id}"),
            Some(json!({ "state_registration": null })),
        )
        .await;

        assert_eq!(created["data"]["state_registration"], "110042490114");
        assert_eq!(absent, StatusCode::OK);
        assert_eq!(kept["data"]["state_registration"], "110042490114");
        assert_eq!(cleared_status, StatusCode::OK);
        assert!(cleared["data"]["state_registration"].is_null());
    }

    #[sqlx::test(migrations = false)]
    async fn the_party_routes_answer_405_for_a_method_they_do_not_serve(pool: PgPool) {
        migrate(&pool).await;
        let (owner, _, company) = seed(&pool).await;

        let (status, _) = send(
            &pool,
            As::Owner(owner.id(), company.id()),
            Method::PUT,
            "/partners",
            None,
        )
        .await;

        assert_eq!(status, StatusCode::METHOD_NOT_ALLOWED);
    }

    fn documented_operations() -> Vec<(Method, String)> {
        let spec = serde_json::to_value(ApiDoc::openapi()).unwrap();
        spec["paths"]
            .as_object()
            .unwrap()
            .iter()
            .flat_map(|(path, methods)| {
                methods.as_object().unwrap().keys().map(move |method| {
                    (
                        Method::from_bytes(method.to_uppercase().as_bytes()).unwrap(),
                        path.clone(),
                    )
                })
            })
            .collect()
    }

    async fn status_without_credentials(method: &Method, path: &str) -> StatusCode {
        let pool = PgPool::connect_lazy("postgres://nobody@localhost:1/none").unwrap();
        let uri = path.replace("{id}", &Uuid::now_v7().to_string());
        let mut request = Request::builder()
            .method(method.clone())
            .uri(uri)
            .header("content-type", "application/json")
            .body(Body::empty())
            .unwrap();
        request
            .extensions_mut()
            .insert(Caller::new(None, CallerKind::Anonymous));

        router(pool, CATALOG.into())
            .oneshot(request)
            .await
            .unwrap()
            .status()
    }

    #[tokio::test]
    async fn every_documented_operation_is_routed() {
        let operations = documented_operations();

        assert_eq!(operations.len(), 27);
        for (method, path) in operations {
            let status = status_without_credentials(&method, &path).await;
            assert!(
                status != StatusCode::NOT_FOUND && status != StatusCode::METHOD_NOT_ALLOWED,
                "{method} {path} answered {status}"
            );
        }
    }

    #[tokio::test]
    async fn a_documented_path_serves_no_method_that_is_not_documented() {
        let operations = documented_operations();

        for (_, path) in operations.iter() {
            for method in [
                Method::GET,
                Method::POST,
                Method::PUT,
                Method::PATCH,
                Method::DELETE,
            ] {
                if operations.contains(&(method.clone(), path.clone())) {
                    continue;
                }
                assert_eq!(
                    status_without_credentials(&method, path).await,
                    StatusCode::METHOD_NOT_ALLOWED,
                    "{method} {path} is routed but not documented"
                );
            }
        }
    }

    #[tokio::test]
    async fn every_secured_route_without_a_body_answers_401_to_an_anonymous_caller() {
        let spec = serde_json::to_value(ApiDoc::openapi()).unwrap();

        for (method, path) in documented_operations() {
            let operation = &spec["paths"][&path][method.as_str().to_lowercase()];
            if operation["security"].is_null() || operation["requestBody"].is_object() {
                continue;
            }
            assert_eq!(
                status_without_credentials(&method, &path).await,
                StatusCode::UNAUTHORIZED,
                "{method} {path}"
            );
        }
    }

    #[tokio::test]
    async fn a_secured_route_with_a_body_never_reaches_the_usecase_with_an_empty_body() {
        let spec = serde_json::to_value(ApiDoc::openapi()).unwrap();

        for (method, path) in documented_operations() {
            let operation = &spec["paths"][&path][method.as_str().to_lowercase()];
            if operation["security"].is_null() || !operation["requestBody"].is_object() {
                continue;
            }
            let status = status_without_credentials(&method, &path).await;
            assert!(
                status == StatusCode::BAD_REQUEST || status == StatusCode::UNAUTHORIZED,
                "{method} {path} answered {status}"
            );
        }
    }
    fn partner_body() -> Value {
        json!({
            "name": "João",
            "phone": "(14) 98888-7777",
            "document": "529.982.247-25",
            "types": ["producer"]
        })
    }

    fn assert_invalid_field((status, body): (StatusCode, Value), field: &str) {
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
        assert_eq!(body["error"]["code"], "invalid");
        assert_eq!(body["error"]["field"], field);
    }

    #[sqlx::test(migrations = false)]
    async fn a_control_character_in_a_text_field_answers_422_on_that_field(pool: PgPool) {
        migrate(&pool).await;
        let (owner, _, company) = seed(&pool).await;
        let owner_in = || As::Owner(owner.id(), company.id());
        let mut name = sign_up();
        name["name"] = json!("Dora\u{0}");
        let mut email = sign_up();
        email["email"] = json!("dora\u{0}@example.com");
        let mut street = partner_body();
        street["address"] = json!({
            "street": "Rua\u{0}", "number": "1", "district": "Centro",
            "city": "Bauru", "city_code": "3506003", "state": "SP", "zip": "17010000"
        });

        assert_invalid_field(
            send(&pool, As::Anonymous, Method::POST, "/users", Some(name)).await,
            "name",
        );
        assert_invalid_field(
            send(&pool, As::Anonymous, Method::POST, "/users", Some(email)).await,
            "email",
        );
        assert_invalid_field(
            send(&pool, owner_in(), Method::POST, "/partners", Some(street)).await,
            "street",
        );
        assert_invalid_field(
            send(
                &pool,
                owner_in(),
                Method::PATCH,
                "/company",
                Some(json!({ "name": "Nova\u{1b}" })),
            )
            .await,
            "name",
        );
    }

    #[sqlx::test(migrations = false)]
    async fn a_name_above_two_hundred_characters_answers_422(pool: PgPool) {
        migrate(&pool).await;
        let (owner, _, _) = seed(&pool).await;

        assert_invalid_field(
            send(
                &pool,
                As::User(owner.id()),
                Method::PATCH,
                "/me",
                Some(json!({ "name": "a".repeat(201) })),
            )
            .await,
            "name",
        );
    }

    #[sqlx::test(migrations = false)]
    async fn a_patch_with_an_unknown_field_answers_400_and_changes_nothing(pool: PgPool) {
        migrate(&pool).await;
        let (owner, ana, company) = seed(&pool).await;
        let owner_in = || As::Owner(owner.id(), company.id());
        let member_id = company.active_member_of(owner.id()).unwrap().id();
        let (_, partner) = send(
            &pool,
            owner_in(),
            Method::POST,
            "/partners",
            Some(partner_body()),
        )
        .await;
        let partner_id = partner["data"]["id"].as_str().unwrap().to_string();

        let answers = [
            send(
                &pool,
                As::User(owner.id()),
                Method::PATCH,
                "/me",
                Some(json!({ "email": "other@example.com" })),
            )
            .await,
            send(
                &pool,
                owner_in(),
                Method::PATCH,
                "/company",
                Some(json!({ "name": "Nova", "document": "11444777000161" })),
            )
            .await,
            send(
                &pool,
                owner_in(),
                Method::PATCH,
                &format!("/members/{member_id}"),
                Some(json!({ "user_id": ana.id() })),
            )
            .await,
            send(
                &pool,
                owner_in(),
                Method::PATCH,
                &format!("/partners/{partner_id}"),
                Some(json!({ "name": "Outro", "company_id": Uuid::now_v7() })),
            )
            .await,
        ];

        for (status, body) in answers {
            assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
            assert_eq!(body["error"]["code"], "bad_request");
        }
        let (_, me) = send(&pool, As::User(owner.id()), Method::GET, "/me", None).await;
        let (_, current) = send(&pool, owner_in(), Method::GET, "/company", None).await;
        let (_, stored) = send(
            &pool,
            owner_in(),
            Method::GET,
            &format!("/partners/{partner_id}"),
            None,
        )
        .await;
        assert_eq!(me["data"]["email"], "bruno@example.com");
        assert_eq!(current["data"]["name"], company.name());
        assert_eq!(stored["data"]["name"], "João");
    }

    async fn contact_change(pool: &PgPool, who: As, body: Value) -> (StatusCode, Value) {
        send(pool, who, Method::POST, "/me/contact-changes", Some(body)).await
    }

    #[sqlx::test(migrations = false)]
    async fn ac1_a_contact_change_answers_202_and_the_profile_keeps_the_old_email(pool: PgPool) {
        migrate(&pool).await;
        let (_, ana, _) = seed(&pool).await;

        let (status, body) = contact_change(
            &pool,
            As::User(ana.id()),
            json!({ "email": " Nova@Example.com " }),
        )
        .await;

        assert_eq!(status, StatusCode::ACCEPTED, "{body}");
        assert_eq!(body["data"]["channel"], "email");
        assert_eq!(body["data"]["destination"], "nova@example.com");
        assert!(body["data"]["id"].is_string());
        assert!(body["data"]["created_at"].is_string());
        let (_, me) = send(&pool, As::User(ana.id()), Method::GET, "/me", None).await;
        assert_eq!(me["data"]["email"], "ana@example.com");
        let requested = outbox_payloads(&pool, "ContactChangeRequested").await;
        assert_eq!(requested.len(), 1);
        let payload = &requested[0]["payload"];
        assert_eq!(payload["user_id"], ana.id().to_string());
        assert_eq!(payload["channel"], "email");
        assert_eq!(payload["destination"], "nova@example.com");
    }

    #[sqlx::test(migrations = false)]
    async fn ac2_a_phone_change_goes_by_whatsapp(pool: PgPool) {
        migrate(&pool).await;
        let (_, ana, _) = seed(&pool).await;

        let (status, body) = contact_change(
            &pool,
            As::User(ana.id()),
            json!({ "phone": "(14) 97777-6666" }),
        )
        .await;

        assert_eq!(status, StatusCode::ACCEPTED, "{body}");
        assert_eq!(body["data"]["channel"], "whatsapp");
        assert_eq!(body["data"]["destination"], "+5514977776666");
    }

    #[sqlx::test(migrations = false)]
    async fn ac3_the_contact_of_another_user_answers_422_and_publishes_nothing(pool: PgPool) {
        migrate(&pool).await;
        let (owner, ana, _) = seed(&pool).await;

        let (status, body) = contact_change(
            &pool,
            As::User(ana.id()),
            json!({ "email": owner.email().as_str() }),
        )
        .await;

        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(body["error"]["code"], "contact_in_use");
        assert_eq!(
            body["error"]["message"],
            "Este e-mail ou telefone já está em uso por outra conta."
        );
        assert!(body["error"]["field"].is_null());
        assert!(
            outbox_payloads(&pool, "ContactChangeRequested")
                .await
                .is_empty()
        );
    }

    #[sqlx::test(migrations = false)]
    async fn ac4_the_current_contact_answers_422_contact_unchanged(pool: PgPool) {
        migrate(&pool).await;
        let (_, ana, _) = seed(&pool).await;

        for body in [
            json!({ "email": "ana@example.com" }),
            json!({ "phone": "(14) 99999-9999" }),
        ] {
            let (status, error) = contact_change(&pool, As::User(ana.id()), body).await;

            assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
            assert_eq!(error["error"]["code"], "contact_unchanged");
            assert_eq!(error["error"]["message"], "Este já é o seu contato atual.");
        }
    }

    #[sqlx::test(migrations = false)]
    async fn a_contact_change_takes_exactly_one_of_email_or_phone(pool: PgPool) {
        migrate(&pool).await;
        let (_, ana, _) = seed(&pool).await;

        for body in [
            json!({}),
            json!({ "email": "nova@example.com", "phone": "(14) 97777-6666" }),
            json!({ "email": "nova@example.com", "name": "Ana" }),
            json!({ "contact": "nova@example.com" }),
        ] {
            let (status, error) = contact_change(&pool, As::User(ana.id()), body.clone()).await;

            assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
            assert_eq!(error["error"]["code"], "bad_request");
        }
        assert!(
            outbox_payloads(&pool, "ContactChangeRequested")
                .await
                .is_empty()
        );
    }

    #[sqlx::test(migrations = false)]
    async fn an_invalid_new_contact_answers_422_on_its_field(pool: PgPool) {
        migrate(&pool).await;
        let (_, ana, _) = seed(&pool).await;

        assert_invalid_field(
            contact_change(
                &pool,
                As::User(ana.id()),
                json!({ "email": "nova\u{0}@example.com" }),
            )
            .await,
            "email",
        );
        assert_invalid_field(
            contact_change(
                &pool,
                As::User(ana.id()),
                json!({ "email": format!("{}@example.com", "a".repeat(250)) }),
            )
            .await,
            "email",
        );
        assert_invalid_field(
            contact_change(
                &pool,
                As::User(ana.id()),
                json!({ "phone": "(14) 9\n7777-6666" }),
            )
            .await,
            "phone",
        );
    }

    #[sqlx::test(migrations = false)]
    async fn a_contact_change_is_only_for_a_logged_in_user(pool: PgPool) {
        migrate(&pool).await;
        let (_, _, company) = seed(&pool).await;
        let body = json!({ "email": "nova@example.com" });

        let (anonymous, _) = contact_change(&pool, As::Anonymous, body.clone()).await;
        let (key, _) =
            contact_change(&pool, As::Key(Uuid::now_v7(), company.id(), &[]), body).await;

        assert_eq!(anonymous, StatusCode::UNAUTHORIZED);
        assert_eq!(key, StatusCode::FORBIDDEN);
    }

    fn party_spec() -> Value {
        serde_json::to_value(ApiDoc::openapi()).unwrap()
    }

    #[test]
    fn always_present_nullable_fields_are_required_and_nullable() {
        let spec = party_spec();
        let expected: [(&str, &[&str]); 7] = [
            ("UserData", &["confirmed_at", "deleted_at"]),
            ("CompanyData", &["deleted_at", "membership", "purge"]),
            ("CompanyPurgeRequestData", &["purge_at", "canceled_by"]),
            ("CompanyPurgeData", &["requested_by_name"]),
            ("MemberData", &["deleted_at"]),
            (
                "PartnerData",
                &["state_registration", "address", "deleted_at"],
            ),
            ("PartnerAddressData", &["complement"]),
        ];

        for (name, fields) in expected {
            let schema = &spec["components"]["schemas"][name];
            let required = schema["required"].as_array().unwrap();
            for field in fields {
                assert!(
                    required.contains(&json!(field)),
                    "{name}.{field} is not required"
                );
                assert!(
                    schema["properties"][field].to_string().contains("\"null\""),
                    "{name}.{field} is not nullable"
                );
            }
        }
    }

    #[test]
    fn only_the_company_routes_reference_the_company_header_component() {
        let spec = party_spec();

        for (path, methods) in spec["paths"].as_object().unwrap() {
            for (method, operation) in methods.as_object().unwrap() {
                let parameters = operation["parameters"]
                    .as_array()
                    .cloned()
                    .unwrap_or_default();
                let references = parameters
                    .iter()
                    .filter(|parameter| parameter["$ref"] == COMPANY_HEADER)
                    .count();

                assert_eq!(
                    references,
                    usize::from(COMPANY_PATHS.contains(&path.as_str())),
                    "{method} {path}"
                );
                assert!(
                    parameters
                        .iter()
                        .all(|parameter| parameter["name"] != "X-Company-Id"),
                    "{method} {path} declares the header inline"
                );
            }
        }
    }

    async fn add_owner(pool: &PgPool, company: &Company, user: &User) {
        let repository = PgCompanyRepository::new(pool.clone());
        let mut loaded = repository.find_by_id(company.id()).await.unwrap().unwrap();
        loaded
            .add_member(user.id(), Role::Owner, BTreeSet::new())
            .unwrap();
        let action = ActionPerformed::new(&anonymous(), "test", "company", company.id());
        repository.save(&loaded, &action, &[]).await.unwrap();
    }

    async fn confirm_purge_code(pool: &PgPool, purge_request_id: &Value, user: &User) {
        let event = shared_kernel::events::EventEnvelope::new(
            &Caller::system(None),
            &shared_kernel::events::CompanyPurgeConfirmed {
                purge_request_id: serde_json::from_value(purge_request_id.clone()).unwrap(),
                user_id: user.id(),
            },
        );
        let subscribers = crate::infra::events::subscribers(pool.clone());
        subscribers
            .iter()
            .find(|subscriber| subscriber.name() == "party.CompanyPurgeConfirmed")
            .unwrap()
            .handle(&event)
            .await
            .unwrap();
    }

    #[sqlx::test(migrations = false)]
    async fn ac1_an_owner_asks_with_email_gets_202_and_the_company_is_unchanged(pool: PgPool) {
        migrate(&pool).await;
        let (owner, _, company) = seed(&pool).await;
        let who = || As::Owner(owner.id(), company.id());

        let (status, body) = send(
            &pool,
            who(),
            Method::POST,
            "/company/purge",
            Some(json!({ "channel": "email" })),
        )
        .await;

        assert_eq!(status, StatusCode::ACCEPTED, "{body}");
        assert_eq!(body["data"]["status"], "awaiting_code");
        assert_eq!(body["data"]["channel"], "email");
        assert_eq!(body["data"]["requested_by"], json!(owner.id()));
        assert!(body["data"]["purge_at"].is_null());
        assert!(body["data"]["canceled_by"].is_null());
        let requested = outbox_payloads(&pool, "CompanyPurgeRequested").await;
        assert_eq!(
            requested[0]["payload"]["purge_request_id"],
            body["data"]["id"]
        );
        assert_eq!(requested[0]["payload"]["destination"], "bruno@example.com");
        assert_eq!(requested[0]["payload"]["channel"], "email");
        let (_, company_body) = send(&pool, who(), Method::GET, "/company", None).await;
        assert!(company_body["data"]["deleted_at"].is_null());
        assert!(company_body["data"]["purge"].is_null());
        assert_eq!(member_count(&pool, company.id()).await, 1);
    }

    #[sqlx::test(migrations = false)]
    async fn ac2_a_restricted_member_or_a_key_asking_gets_403(pool: PgPool) {
        migrate(&pool).await;
        let (_, ana, company) = seed(&pool).await;

        let (member, _) = send(
            &pool,
            As::Member(ana.id(), company.id(), &["company:update"]),
            Method::POST,
            "/company/purge",
            Some(json!({ "channel": "email" })),
        )
        .await;
        let (key, _) = send(
            &pool,
            As::Key(Uuid::now_v7(), company.id(), &["company:update"]),
            Method::POST,
            "/company/purge",
            Some(json!({ "channel": "whatsapp" })),
        )
        .await;

        assert_eq!(member, StatusCode::FORBIDDEN);
        assert_eq!(key, StatusCode::FORBIDDEN);
        assert!(
            outbox_payloads(&pool, "CompanyPurgeRequested")
                .await
                .is_empty()
        );
    }

    #[sqlx::test(migrations = false)]
    async fn a_purge_request_takes_only_a_known_channel(pool: PgPool) {
        migrate(&pool).await;
        let (owner, _, company) = seed(&pool).await;

        for body in [
            json!({ "channel": "email", "destination": "x@example.com" }),
            json!({ "channel": "sms" }),
            json!({}),
        ] {
            let (status, answer) = send(
                &pool,
                As::Owner(owner.id(), company.id()),
                Method::POST,
                "/company/purge",
                Some(body),
            )
            .await;
            assert_eq!(status, StatusCode::BAD_REQUEST, "{answer}");
        }
    }

    #[sqlx::test(migrations = false)]
    async fn ac3_ac5_ac6_ac7_a_confirmed_purge_shows_on_the_company_and_another_owner_cancels_it(
        pool: PgPool,
    ) {
        migrate(&pool).await;
        let (owner, ana, company) = seed(&pool).await;
        add_owner(&pool, &company, &ana).await;
        let (_, requested) = send(
            &pool,
            As::Owner(owner.id(), company.id()),
            Method::POST,
            "/company/purge",
            Some(json!({ "channel": "whatsapp" })),
        )
        .await;

        confirm_purge_code(&pool, &requested["data"]["id"], &owner).await;

        let (status, read) = send(
            &pool,
            As::Member(Uuid::now_v7(), company.id(), &[]),
            Method::GET,
            "/company",
            None,
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(read["data"]["purge"]["status"], "scheduled");
        assert_eq!(read["data"]["purge"]["requested_by"], json!(owner.id()));
        assert_eq!(read["data"]["purge"]["requested_by_name"], "Bruno");
        let purge_at: chrono::DateTime<chrono::Utc> =
            serde_json::from_value(read["data"]["purge"]["purge_at"].clone()).unwrap();
        let minutes_left = (purge_at - chrono::Utc::now()).num_minutes();
        assert!(
            (23 * 60..=24 * 60).contains(&minutes_left),
            "{minutes_left}"
        );
        let scheduled = outbox_payloads(&pool, "CompanyPurgeScheduled").await;
        assert_eq!(scheduled[0]["payload"]["requested_by"], json!(owner.id()));

        let (status, again) = send(
            &pool,
            As::Owner(ana.id(), company.id()),
            Method::POST,
            "/company/purge",
            Some(json!({ "channel": "email" })),
        )
        .await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(again["error"]["code"], "purge_already_scheduled");
        assert_eq!(
            again["error"]["message"],
            "Já existe um pedido para apagar esta companhia."
        );

        let (status, canceled) = send(
            &pool,
            As::Owner(ana.id(), company.id()),
            Method::POST,
            "/company/purge/cancel",
            None,
        )
        .await;
        assert_eq!(status, StatusCode::OK, "{canceled}");
        assert_eq!(canceled["data"]["status"], "canceled");
        assert_eq!(canceled["data"]["canceled_by"], json!(ana.id()));
        let notices = outbox_payloads(&pool, "CompanyPurgeCanceled").await;
        assert_eq!(notices[0]["payload"]["canceled_by"], json!(ana.id()));
        let (_, after) = send(
            &pool,
            As::Owner(owner.id(), company.id()),
            Method::GET,
            "/company",
            None,
        )
        .await;
        assert!(after["data"]["purge"].is_null());
        assert!(after["data"]["deleted_at"].is_null());
        assert_eq!(member_count(&pool, company.id()).await, 2);
    }

    #[sqlx::test(migrations = false)]
    async fn canceling_without_a_request_is_a_404_and_a_restricted_member_gets_403(pool: PgPool) {
        migrate(&pool).await;
        let (owner, ana, company) = seed(&pool).await;

        let (none, _) = send(
            &pool,
            As::Owner(owner.id(), company.id()),
            Method::POST,
            "/company/purge/cancel",
            None,
        )
        .await;
        let (restricted, _) = send(
            &pool,
            As::Member(ana.id(), company.id(), &["company:update"]),
            Method::POST,
            "/company/purge/cancel",
            None,
        )
        .await;

        assert_eq!(none, StatusCode::NOT_FOUND);
        assert_eq!(restricted, StatusCode::FORBIDDEN);
    }

    #[sqlx::test(migrations = false)]
    async fn an_owner_lists_their_removed_companies_and_asks_and_cancels_their_purge(pool: PgPool) {
        migrate(&pool).await;
        let (owner, ana, company) = seed(&pool).await;
        send(
            &pool,
            As::Owner(owner.id(), company.id()),
            Method::DELETE,
            "/company",
            None,
        )
        .await;

        let (status, removed) = send(
            &pool,
            As::User(owner.id()),
            Method::GET,
            "/companies?removed=true",
            None,
        )
        .await;
        let (_, active) = send(&pool, As::User(owner.id()), Method::GET, "/companies", None).await;
        let (_, strangers) = send(
            &pool,
            As::User(ana.id()),
            Method::GET,
            "/companies?removed=true",
            None,
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(removed["meta"]["total"], 1);
        assert_eq!(removed["data"][0]["id"], json!(company.id()));
        assert_eq!(removed["data"][0]["membership"]["role"], "owner");
        assert!(removed["data"][0]["purge"].is_null());
        assert!(!removed["data"][0]["deleted_at"].is_null());
        assert_eq!(active["meta"]["total"], 0);
        assert_eq!(strangers["meta"]["total"], 0);

        let purge = format!("/companies/{}/purge", company.id());
        let cancel = format!("/companies/{}/purge/cancel", company.id());
        let (stranger, _) = send(
            &pool,
            As::User(ana.id()),
            Method::POST,
            &purge,
            Some(json!({ "channel": "email" })),
        )
        .await;
        let (status, requested) = send(
            &pool,
            As::User(owner.id()),
            Method::POST,
            &purge,
            Some(json!({ "channel": "whatsapp" })),
        )
        .await;
        assert_eq!(stranger, StatusCode::NOT_FOUND);
        assert_eq!(status, StatusCode::ACCEPTED, "{requested}");
        assert_eq!(requested["data"]["company_id"], json!(company.id()));
        let event = outbox_payloads(&pool, "CompanyPurgeRequested").await;
        assert_eq!(event[0]["payload"]["destination"], "+5514988888888");

        confirm_purge_code(&pool, &requested["data"]["id"], &owner).await;
        let (_, listed) = send(
            &pool,
            As::User(owner.id()),
            Method::GET,
            "/companies?removed=true",
            None,
        )
        .await;
        assert_eq!(listed["data"][0]["purge"]["status"], "scheduled");

        let (status, canceled) =
            send(&pool, As::User(owner.id()), Method::POST, &cancel, None).await;
        let (again, _) = send(&pool, As::User(owner.id()), Method::POST, &cancel, None).await;
        assert_eq!(status, StatusCode::OK, "{canceled}");
        assert_eq!(canceled["data"]["status"], "canceled");
        assert_eq!(again, StatusCode::NOT_FOUND);
    }

    #[sqlx::test(migrations = false)]
    async fn the_removed_company_routes_do_not_serve_an_active_company(pool: PgPool) {
        migrate(&pool).await;
        let (owner, _, company) = seed(&pool).await;

        let (status, _) = send(
            &pool,
            As::User(owner.id()),
            Method::POST,
            &format!("/companies/{}/purge", company.id()),
            Some(json!({ "channel": "email" })),
        )
        .await;

        assert_eq!(status, StatusCode::NOT_FOUND);
    }

    async fn add_restricted(pool: &PgPool, company: &Company, user: &User) {
        let repository = PgCompanyRepository::new(pool.clone());
        let mut loaded = repository.find_by_id(company.id()).await.unwrap().unwrap();
        loaded
            .add_member(user.id(), Role::Restricted, BTreeSet::new())
            .unwrap();
        let action = ActionPerformed::new(&anonymous(), "test", "company", company.id());
        repository.save(&loaded, &action, &[]).await.unwrap();
    }

    async fn start_the_purge(pool: &PgPool, purge_request_id: &Value) {
        sqlx::query(
            "UPDATE party.company_purge_requests SET purge_at = now() - interval '1 minute'
             WHERE id = $1 AND status = 'scheduled'",
        )
        .bind(serde_json::from_value::<Uuid>(purge_request_id.clone()).unwrap())
        .execute(pool)
        .await
        .unwrap();
        let started = crate::infra::jobs::start_scheduled_company_purges(pool.clone(), None)
            .await
            .unwrap();
        assert_eq!(started, 1);
    }

    #[sqlx::test(migrations = false)]
    async fn ac9_a_started_purge_answers_422_to_a_cancel_and_to_another_request(pool: PgPool) {
        migrate(&pool).await;
        let (owner, ana, company) = seed(&pool).await;
        add_restricted(&pool, &company, &ana).await;
        let (_, requested) = send(
            &pool,
            As::Owner(owner.id(), company.id()),
            Method::POST,
            "/company/purge",
            Some(json!({ "channel": "email" })),
        )
        .await;
        confirm_purge_code(&pool, &requested["data"]["id"], &owner).await;
        start_the_purge(&pool, &requested["data"]["id"]).await;
        let cancel = format!("/companies/{}/purge/cancel", company.id());
        let ask = format!("/companies/{}/purge", company.id());

        let (cancel_status, cancel_body) =
            send(&pool, As::User(owner.id()), Method::POST, &cancel, None).await;
        let (ask_status, ask_body) = send(
            &pool,
            As::User(owner.id()),
            Method::POST,
            &ask,
            Some(json!({ "channel": "whatsapp" })),
        )
        .await;
        let (_, listed) = send(
            &pool,
            As::User(owner.id()),
            Method::GET,
            "/companies?removed=true",
            None,
        )
        .await;
        let (active_status, _) = send(
            &pool,
            As::Owner(owner.id(), company.id()),
            Method::POST,
            "/company/purge/cancel",
            None,
        )
        .await;

        assert_eq!(cancel_status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(cancel_body["error"]["code"], "purge_not_cancelable");
        assert_eq!(
            cancel_body["error"]["message"],
            "A exportação da companhia já começou e o pedido não pode mais ser cancelado."
        );
        assert_eq!(ask_status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(ask_body["error"]["code"], "purge_already_scheduled");
        assert_eq!(
            ask_body["error"]["message"],
            "Já existe um pedido para apagar esta companhia."
        );
        assert_eq!(listed["data"][0]["purge"]["status"], "exporting");
        assert_eq!(listed["data"][0]["purge"]["requested_by_name"], "Bruno");
        assert!(listed["data"][0]["purge"]["purge_at"].is_string());
        assert!(!listed["data"][0]["deleted_at"].is_null());
        assert_eq!(active_status, StatusCode::NOT_FOUND);
        assert_eq!(
            outbox_payloads(&pool, "CompanyExportRequested").await.len(),
            1
        );
        assert_eq!(
            outbox_payloads(&pool, "CompanyPurgeCanceled").await.len(),
            0
        );
    }

    #[sqlx::test(migrations = false)]
    async fn the_removed_company_routes_refuse_a_member_who_is_not_an_owner(pool: PgPool) {
        migrate(&pool).await;
        let (owner, ana, company) = seed(&pool).await;
        add_restricted(&pool, &company, &ana).await;
        send(
            &pool,
            As::Owner(owner.id(), company.id()),
            Method::DELETE,
            "/company",
            None,
        )
        .await;
        let ask = format!("/companies/{}/purge", company.id());
        let cancel = format!("/companies/{}/purge/cancel", company.id());

        let (asked, _) = send(
            &pool,
            As::User(ana.id()),
            Method::POST,
            &ask,
            Some(json!({ "channel": "email" })),
        )
        .await;
        let (canceled, _) = send(&pool, As::User(ana.id()), Method::POST, &cancel, None).await;
        let (listed, list) = send(
            &pool,
            As::User(ana.id()),
            Method::GET,
            "/companies?removed=true",
            None,
        )
        .await;
        let (anonymous_ask, _) = send(
            &pool,
            As::Anonymous,
            Method::POST,
            &ask,
            Some(json!({ "channel": "email" })),
        )
        .await;
        let (key_ask, _) = send(
            &pool,
            As::Key(Uuid::now_v7(), company.id(), &["company:update"]),
            Method::POST,
            &ask,
            Some(json!({ "channel": "email" })),
        )
        .await;
        let (bad_id, bad_body) = send(
            &pool,
            As::User(owner.id()),
            Method::POST,
            "/companies/not-a-uuid/purge",
            Some(json!({ "channel": "email" })),
        )
        .await;

        assert_eq!(asked, StatusCode::FORBIDDEN);
        assert_eq!(canceled, StatusCode::FORBIDDEN);
        assert_eq!(listed, StatusCode::OK);
        assert_eq!(list["meta"]["total"], 0);
        assert_eq!(anonymous_ask, StatusCode::UNAUTHORIZED);
        assert_eq!(key_ask, StatusCode::FORBIDDEN);
        assert_eq!(bad_id, StatusCode::BAD_REQUEST);
        assert_eq!(bad_body["error"]["code"], "bad_request");
        assert!(
            outbox_payloads(&pool, "CompanyPurgeRequested")
                .await
                .is_empty()
        );
    }

    #[sqlx::test(migrations = false)]
    async fn the_removed_list_pages_and_rejects_bad_bounds(pool: PgPool) {
        migrate(&pool).await;
        let (owner, _, company) = seed(&pool).await;
        send(
            &pool,
            As::Owner(owner.id(), company.id()),
            Method::DELETE,
            "/company",
            None,
        )
        .await;
        let who = || As::User(owner.id());

        let (_, second_page) = send(
            &pool,
            who(),
            Method::GET,
            "/companies?removed=true&page=2&per_page=1",
            None,
        )
        .await;
        let (zero, zero_body) = send(
            &pool,
            who(),
            Method::GET,
            "/companies?removed=true&page=0",
            None,
        )
        .await;
        let (big, big_body) = send(
            &pool,
            who(),
            Method::GET,
            "/companies?removed=true&per_page=101",
            None,
        )
        .await;
        let (junk, _) = send(&pool, who(), Method::GET, "/companies?removed=maybe", None).await;
        let (key, _) = send(
            &pool,
            As::Key(Uuid::now_v7(), company.id(), &[]),
            Method::GET,
            "/companies?removed=true",
            None,
        )
        .await;
        let (explicit_false, listed) =
            send(&pool, who(), Method::GET, "/companies?removed=false", None).await;

        assert_eq!(second_page["data"], json!([]));
        assert_eq!(
            second_page["meta"],
            json!({ "page": 2, "per_page": 1, "total": 1 })
        );
        assert_eq!(zero, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(zero_body["error"]["field"], "page");
        assert_eq!(big, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(big_body["error"]["field"], "per_page");
        assert_eq!(junk, StatusCode::BAD_REQUEST);
        assert_eq!(key, StatusCode::FORBIDDEN);
        assert_eq!(explicit_false, StatusCode::OK);
        assert_eq!(listed["meta"]["total"], 0);
    }

    #[sqlx::test(migrations = false)]
    async fn the_scheduled_purge_names_nobody_once_the_requester_was_removed(pool: PgPool) {
        migrate(&pool).await;
        let (owner, ana, company) = seed(&pool).await;
        add_owner(&pool, &company, &ana).await;
        let (_, requested) = send(
            &pool,
            As::Owner(owner.id(), company.id()),
            Method::POST,
            "/company/purge",
            Some(json!({ "channel": "email" })),
        )
        .await;
        confirm_purge_code(&pool, &requested["data"]["id"], &owner).await;
        sqlx::query("UPDATE party.users SET deleted_at = now() WHERE id = $1")
            .bind(owner.id())
            .execute(&pool)
            .await
            .unwrap();

        let (status, read) = send(
            &pool,
            As::Owner(ana.id(), company.id()),
            Method::GET,
            "/company",
            None,
        )
        .await;

        assert_eq!(status, StatusCode::OK);
        let purge = read["data"]["purge"].as_object().unwrap();
        assert_eq!(purge["requested_by"], json!(owner.id()));
        assert!(purge.get("requested_by_name").unwrap().is_null());
        assert_eq!(purge["status"], "scheduled");
    }

    #[sqlx::test(migrations = false)]
    async fn the_purge_routes_answer_405_for_a_method_they_do_not_serve(pool: PgPool) {
        migrate(&pool).await;
        let (owner, _, company) = seed(&pool).await;

        for (method, path) in [
            (Method::GET, "/company/purge".to_string()),
            (Method::DELETE, "/company/purge".to_string()),
            (Method::GET, "/company/purge/cancel".to_string()),
            (Method::GET, format!("/companies/{}/purge", company.id())),
            (
                Method::GET,
                format!("/companies/{}/purge/cancel", company.id()),
            ),
        ] {
            let (status, _) = send(
                &pool,
                As::Owner(owner.id(), company.id()),
                method.clone(),
                &path,
                None,
            )
            .await;
            assert_eq!(status, StatusCode::METHOD_NOT_ALLOWED, "{method} {path}");
        }
    }
}
