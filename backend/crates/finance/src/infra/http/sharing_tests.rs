use std::collections::BTreeSet;
use std::sync::Arc;

use axum::Router;
use axum::body::{Body, to_bytes};
use axum::http::{Method, Request, StatusCode};
use serde_json::{Value, json};
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, Caller};
use sqlx::PgPool;
use tower::ServiceExt;
use uuid::Uuid;

use super::sharing_router;
use crate::application::ports::fakes::owner_directory::FakeOwnerDirectory;
use crate::application::repositories::traits::unit_of_work::{Changes, Stored, UnitOfWork};
use crate::application::usecases::fixtures::date;
use crate::enterprise::entities::account::Account;
use crate::enterprise::value_objects::account_kind::AccountKind;
use crate::infra::database::testing::migrate;
use crate::infra::database::unit_of_work::PgUnitOfWork;

enum Who<'a> {
    Owner,
    Member(&'a [&'a str]),
    Key,
}

struct Api {
    pool: PgPool,
    router: Router,
    owners: Arc<FakeOwnerDirectory>,
    grain: Uuid,
    farm: Uuid,
    third: Uuid,
    owner: Uuid,
}

impl Api {
    async fn new(pool: &PgPool) -> Self {
        migrate(pool).await;
        let owners = Arc::new(FakeOwnerDirectory::default());
        let (grain, farm, third, owner) = (
            Uuid::now_v7(),
            Uuid::now_v7(),
            Uuid::now_v7(),
            Uuid::now_v7(),
        );
        owners.company(grain, "Cerealista Pioneiro");
        owners.company(farm, "Fazenda São Carlos");
        owners.company(third, "Agro Terceira");
        owners.own(grain, owner);
        owners.own(farm, owner);
        Self {
            pool: pool.clone(),
            router: sharing_router(pool.clone(), owners.clone()),
            owners,
            grain,
            farm,
            third,
            owner,
        }
    }

    async fn account(&self, company_id: Uuid, name: &str) -> Uuid {
        let account = Account::new(
            company_id,
            name,
            AccountKind::Cash,
            None,
            0,
            date("2026-01-01"),
        )
        .unwrap();
        let mut changes = Changes::audited(ActionPerformed::new(
            &Caller::system(None),
            "finance.test",
            "account",
            account.id(),
        ));
        changes.accounts.push(Stored::New(account.clone()));
        PgUnitOfWork::new(self.pool.clone())
            .commit(changes)
            .await
            .unwrap();
        account.id()
    }

    async fn call(
        &self,
        company_id: Uuid,
        who: Who<'_>,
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
        let actor = match who {
            Who::Owner => Actor::user(None, self.owner, company_id, true, BTreeSet::new()),
            Who::Member(granted) => Actor::user(
                None,
                Uuid::now_v7(),
                company_id,
                false,
                granted.iter().map(|p| p.to_string()).collect(),
            ),
            Who::Key => Actor::integration(
                None,
                Uuid::now_v7(),
                company_id,
                ["shared_account:use".to_string()].into(),
            ),
        };
        let extensions = request.extensions_mut();
        extensions.insert(actor.caller().clone());
        extensions.insert(actor);
        let response = self.router.clone().oneshot(request).await.unwrap();
        let status = response.status();
        let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        (
            status,
            serde_json::from_slice(&bytes).unwrap_or(Value::Null),
        )
    }

    async fn link(&self) -> Value {
        let (status, body) = self
            .call(
                self.grain,
                Who::Owner,
                Method::POST,
                "/sharing-links",
                Some(json!({ "company_id": self.farm })),
            )
            .await;
        assert_eq!(status, StatusCode::CREATED, "{body}");
        body
    }

    async fn offer(&self, link_id: &str, account_id: Uuid) -> (StatusCode, Value) {
        self.call(
            self.farm,
            Who::Owner,
            Method::POST,
            &format!("/sharing-links/{link_id}/offers"),
            Some(json!({ "account_id": account_id })),
        )
        .await
    }

    fn assert_no_id_of(&self, body: &Value, company_id: Uuid) {
        assert!(
            !body.to_string().contains(&company_id.to_string()),
            "{body} carries {company_id}"
        );
    }
}

#[sqlx::test(migrations = false)]
async fn the_link_and_the_offers_cross_only_names(pool: PgPool) {
    let api = Api::new(&pool).await;
    let card = api.account(api.farm, "Cartão SCVC").await;

    let created = api.link().await;
    assert_eq!(
        created["data"]["other_company"],
        json!({ "name": "Fazenda São Carlos" })
    );
    assert_eq!(created["data"]["shared_owner"], true);
    api.assert_no_id_of(&created, api.farm);
    let link_id = created["data"]["id"].as_str().unwrap().to_string();

    let (status, offered) = api
        .call(
            api.farm,
            Who::Owner,
            Method::POST,
            &format!("/sharing-links/{link_id}/offers"),
            Some(json!({ "account_id": card })),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{offered}");
    assert_eq!(
        offered["data"]["offered_by_us"],
        json!([{ "account_id": card, "account_name": "Cartão SCVC" }])
    );
    api.assert_no_id_of(&offered, api.grain);

    let (status, links) = api
        .call(api.grain, Who::Owner, Method::GET, "/sharing-links", None)
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        links["data"][0]["offered_to_us"],
        json!([{ "account_id": card, "account_name": "Cartão SCVC" }])
    );
    api.assert_no_id_of(&links, api.farm);

    let (status, accounts) = api
        .call(
            api.grain,
            Who::Member(&["shared_account:use"]),
            Method::GET,
            "/offered-accounts",
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        accounts,
        json!({ "data": [{ "account_id": card, "account_name": "Cartão SCVC", "company_name": "Fazenda São Carlos", "credit_card": false }] })
    );
}

#[sqlx::test(migrations = false)]
async fn a_body_cannot_steer_the_target_company(pool: PgPool) {
    let api = Api::new(&pool).await;
    let card = api.account(api.farm, "Cartão SCVC").await;
    let link_id = api.link().await["data"]["id"].as_str().unwrap().to_string();

    let (status, _) = api
        .call(
            api.grain,
            Who::Owner,
            Method::POST,
            "/sharing-links",
            Some(json!({ "company_id": api.third, "low_company_id": api.grain })),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, _) = api
        .call(
            api.farm,
            Who::Owner,
            Method::POST,
            &format!("/sharing-links/{link_id}/offers"),
            Some(json!({ "account_id": card, "offered_to_company_id": api.third })),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let count: i64 = sqlx::query_scalar("SELECT count(*) FROM finance.account_offers")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(count, 0);
}

#[sqlx::test(migrations = false)]
async fn link_creation_answers_one_403_then_422_for_itself_then_409(pool: PgPool) {
    let api = Api::new(&pool).await;
    let body = |company_id: Uuid| Some(json!({ "company_id": company_id }));

    for (who, company_id) in [
        (
            Who::Member(&["shared_account:use", "account:create"]),
            api.farm,
        ),
        (Who::Key, api.farm),
        (Who::Owner, api.third),
        (Who::Owner, Uuid::now_v7()),
    ] {
        let (status, error) = api
            .call(
                api.grain,
                who,
                Method::POST,
                "/sharing-links",
                body(company_id),
            )
            .await;
        assert_eq!(status, StatusCode::FORBIDDEN);
        assert_eq!(error["error"]["code"], "forbidden");
    }

    let (status, error) = api
        .call(
            api.grain,
            Who::Owner,
            Method::POST,
            "/sharing-links",
            body(api.grain),
        )
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(
        error["error"],
        json!({ "code": "invalid", "field": "company_id", "message": "Escolha outra companhia." })
    );

    api.link().await;
    let (status, error) = api
        .call(
            api.farm,
            Who::Owner,
            Method::POST,
            "/sharing-links",
            body(api.grain),
        )
        .await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(
        error["error"],
        json!({ "code": "company_link_exists", "message": "Estas companhias já estão vinculadas." })
    );
}

#[sqlx::test(migrations = false)]
async fn forged_link_and_account_ids_answer_404_and_change_nothing(pool: PgPool) {
    let api = Api::new(&pool).await;
    let farm_card = api.account(api.farm, "Cartão SCVC").await;
    let grain_bank = api.account(api.grain, "Banco").await;
    let link_id = api.link().await["data"]["id"].as_str().unwrap().to_string();
    let offers = format!("/sharing-links/{link_id}/offers");

    for (company_id, account_id) in [(api.farm, grain_bank), (api.farm, Uuid::now_v7())] {
        let (status, _) = api
            .call(
                company_id,
                Who::Owner,
                Method::POST,
                &offers,
                Some(json!({ "account_id": account_id })),
            )
            .await;
        assert_eq!(status, StatusCode::NOT_FOUND);
    }
    api.owners.own(api.third, api.owner);
    let third_account = api.account(api.third, "Banco da terceira").await;
    for (method, uri, body) in [
        (
            Method::POST,
            offers.clone(),
            Some(json!({ "account_id": third_account })),
        ),
        (Method::DELETE, format!("/sharing-links/{link_id}"), None),
        (Method::DELETE, format!("{offers}/{third_account}"), None),
    ] {
        let (status, _) = api.call(api.third, Who::Owner, method, &uri, body).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{uri}");
    }
    let (status, _) = api
        .call(
            api.grain,
            Who::Owner,
            Method::DELETE,
            &format!("{offers}/{farm_card}"),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = api
        .call(
            api.farm,
            Who::Owner,
            Method::POST,
            &format!("/sharing-links/{}/offers", Uuid::now_v7()),
            Some(json!({ "account_id": farm_card })),
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (offers_count, links_count): (i64, i64) = sqlx::query_as(
        "SELECT (SELECT count(*) FROM finance.account_offers),
                (SELECT count(*) FROM finance.sharing_links WHERE removed_at IS NULL)",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!((offers_count, links_count), (0, 1));
}

#[sqlx::test(migrations = false)]
async fn only_owners_write_and_see_links_and_only_holders_see_offered_accounts(pool: PgPool) {
    let api = Api::new(&pool).await;
    let card = api.account(api.farm, "Cartão SCVC").await;
    let link_id = api.link().await["data"]["id"].as_str().unwrap().to_string();

    for (company_id, method, uri, body) in [
        (api.grain, Method::GET, "/sharing-links".to_string(), None),
        (
            api.farm,
            Method::POST,
            format!("/sharing-links/{link_id}/offers"),
            Some(json!({ "account_id": card })),
        ),
        (
            api.farm,
            Method::DELETE,
            format!("/sharing-links/{link_id}"),
            None,
        ),
        (
            api.farm,
            Method::DELETE,
            format!("/sharing-links/{link_id}/offers/{card}"),
            None,
        ),
    ] {
        let (status, _) = api
            .call(
                company_id,
                Who::Member(&["shared_account:use", "account:update", "account:delete"]),
                method,
                &uri,
                body,
            )
            .await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{uri}");
    }
    let (status, _) = api
        .call(
            api.grain,
            Who::Member(&["settlement:create", "account:read"]),
            Method::GET,
            "/offered-accounts",
            None,
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, _) = api
        .call(api.grain, Who::Key, Method::GET, "/sharing-links", None)
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
}

#[sqlx::test(migrations = false)]
async fn withdrawing_and_unlinking_answer_204_and_stop_the_offer_at_once(pool: PgPool) {
    let api = Api::new(&pool).await;
    let card = api.account(api.farm, "Cartão SCVC").await;
    let link_id = api.link().await["data"]["id"].as_str().unwrap().to_string();
    assert_eq!(api.offer(&link_id, card).await.0, StatusCode::CREATED);
    let (status, error) = api.offer(&link_id, card).await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(error["error"]["code"], "account_already_offered");

    let (status, _) = api
        .call(
            api.farm,
            Who::Owner,
            Method::DELETE,
            &format!("/sharing-links/{link_id}/offers/{card}"),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (_, accounts) = api
        .call(
            api.grain,
            Who::Owner,
            Method::GET,
            "/offered-accounts",
            None,
        )
        .await;
    assert_eq!(accounts, json!({ "data": [] }));

    assert_eq!(api.offer(&link_id, card).await.0, StatusCode::CREATED);
    let (status, _) = api
        .call(
            api.farm,
            Who::Owner,
            Method::DELETE,
            &format!("/sharing-links/{link_id}"),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (_, accounts) = api
        .call(
            api.grain,
            Who::Owner,
            Method::GET,
            "/offered-accounts",
            None,
        )
        .await;
    assert_eq!(accounts, json!({ "data": [] }));
    let (_, links) = api
        .call(api.grain, Who::Owner, Method::GET, "/sharing-links", None)
        .await;
    assert_eq!(links, json!({ "data": [] }));
}

#[sqlx::test(migrations = false)]
async fn without_a_shared_owner_the_offer_is_422_and_the_account_is_not_listed(pool: PgPool) {
    let api = Api::new(&pool).await;
    let card = api.account(api.farm, "Cartão SCVC").await;
    let cash = api.account(api.farm, "Caixa").await;
    let link_id = api.link().await["data"]["id"].as_str().unwrap().to_string();
    let (status, _) = api
        .call(
            api.farm,
            Who::Owner,
            Method::POST,
            &format!("/sharing-links/{link_id}/offers"),
            Some(json!({ "account_id": card })),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED);

    api.owners.disown(api.grain, api.owner);
    let other_owner = Uuid::now_v7();
    api.owners.own(api.grain, other_owner);

    let (status, error) = api
        .call(
            api.farm,
            Who::Owner,
            Method::POST,
            &format!("/sharing-links/{link_id}/offers"),
            Some(json!({ "account_id": cash })),
        )
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(
        error["error"],
        json!({ "code": "link_owner_not_shared", "message": "As companhias não têm mais um dono em comum." })
    );
    let (_, accounts) = api
        .call(
            api.grain,
            Who::Owner,
            Method::GET,
            "/offered-accounts",
            None,
        )
        .await;
    assert_eq!(accounts, json!({ "data": [] }));
    let (_, links) = api
        .call(api.farm, Who::Owner, Method::GET, "/sharing-links", None)
        .await;
    assert_eq!(links["data"][0]["shared_owner"], false);
    assert_eq!(
        links["data"][0]["offered_by_us"],
        json!([{ "account_id": card, "account_name": "Cartão SCVC" }])
    );
    let (_, links) = api
        .call(api.grain, Who::Owner, Method::GET, "/sharing-links", None)
        .await;
    assert_eq!(links["data"][0]["shared_owner"], false);
    assert_eq!(
        links["data"][0]["other_company"]["name"],
        "Fazenda São Carlos"
    );
    assert_eq!(links["data"][0]["offered_to_us"], json!([]));
}
