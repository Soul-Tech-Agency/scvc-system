use std::collections::BTreeSet;

use axum::body::{Body, to_bytes};
use axum::http::{Method, Request, StatusCode};
use serde_json::{Value, json};
use shared_kernel::{Actor, Caller, CallerKind};
use tower::ServiceExt;
use uuid::Uuid;

use super::*;
use crate::application::ports::fakes::finance_directory::FakeFinanceDirectory;
use crate::application::ports::fakes::grain_merchant_tickets::FakeGrainMerchantTickets;
use crate::application::ports::fakes::harvest_catalog::FakeHarvestCatalog;
use crate::application::ports::fakes::partner_directory::FakePartnerDirectory;
use crate::application::ports::fakes::product_catalog::FakeProductCatalog;
use crate::application::ports::fakes::stock_directory::FakeStockDirectory;
use crate::infra::database::testing::{actions, migrate};

#[derive(Clone, Copy)]
pub(super) enum As {
    Owner,
    Member(&'static [&'static str]),
}

pub(super) struct Api {
    pub(super) router: Router,
    pub(super) company_id: Uuid,
    pub(super) harvests: Arc<FakeHarvestCatalog>,
    pub(super) finance: Arc<FakeFinanceDirectory>,
    pub(super) products: Arc<FakeProductCatalog>,
    pub(super) stock: Arc<FakeStockDirectory>,
    pub(super) partners: Arc<FakePartnerDirectory>,
    pub(super) tickets: Arc<FakeGrainMerchantTickets>,
}

impl Api {
    pub(super) async fn new(pool: &PgPool) -> Self {
        migrate(pool).await;
        let harvests = Arc::new(FakeHarvestCatalog::default());
        let finance = Arc::new(FakeFinanceDirectory::default());
        let products = Arc::new(FakeProductCatalog::default());
        let stock = Arc::new(FakeStockDirectory::default());
        let partners = Arc::new(FakePartnerDirectory::default());
        let tickets = Arc::new(FakeGrainMerchantTickets::default());
        Self {
            router: router(
                pool.clone(),
                Ports {
                    harvests: harvests.clone(),
                    finance: finance.clone(),
                    products: products.clone(),
                    stock: stock.clone(),
                    partners: partners.clone(),
                    tickets: tickets.clone(),
                },
            ),
            company_id: Uuid::now_v7(),
            harvests,
            finance,
            products,
            stock,
            partners,
            tickets,
        }
    }

    pub(super) async fn call(
        &self,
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
        let user_id = Uuid::now_v7();
        let actor = match who {
            As::Owner => Actor::user(None, user_id, self.company_id, true, BTreeSet::new()),
            As::Member(permissions) => Actor::user(
                None,
                user_id,
                self.company_id,
                false,
                permissions.iter().map(|p| p.to_string()).collect(),
            ),
        };
        request
            .extensions_mut()
            .insert(Caller::new(None, CallerKind::User(user_id)));
        request.extensions_mut().insert(actor);
        let response = self.router.clone().oneshot(request).await.unwrap();
        let status = response.status();
        let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        (
            status,
            serde_json::from_slice(&bytes).unwrap_or(Value::Null),
        )
    }

    pub(super) async fn owner(
        &self,
        method: Method,
        uri: &str,
        body: Option<Value>,
    ) -> (StatusCode, Value) {
        self.call(As::Owner, method, uri, body).await
    }

    pub(super) async fn created(&self, uri: &str, body: Value) -> Value {
        let (status, body) = self.owner(Method::POST, uri, Some(body)).await;
        assert_eq!(status, StatusCode::CREATED, "{body}");
        body["data"].clone()
    }
}

#[sqlx::test(migrations = false)]
async fn a_talhao_of_100_alqueires_paulistas_is_kept_as_2_420_000_square_meters(pool: PgPool) {
    let api = Api::new(&pool).await;
    let parauna = api
        .created("/properties", json!({ "name": "Paraúna" }))
        .await;

    let field = api
        .created(
            "/fields",
            json!({ "property_id": parauna["id"], "name": "Talhão A", "area_m2": 2_420_000 }),
        )
        .await;
    let (status, found) = api
        .owner(
            Method::GET,
            &format!("/fields/{}", field["id"].as_str().unwrap()),
            None,
        )
        .await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(found["data"]["area_m2"], 2_420_000);
    assert_eq!(found["data"]["property_name"], "Paraúna");
    assert_eq!(found["data"]["property_id"], parauna["id"]);
    let recorded: Vec<String> = actions(&pool)
        .await
        .into_iter()
        .map(|action| action.action)
        .collect();
    assert_eq!(
        recorded,
        ["farming.property.register", "farming.field.register"]
    );
}

#[sqlx::test(migrations = false)]
async fn an_area_of_zero_or_a_bad_name_answers_422_and_a_repeated_name_409(pool: PgPool) {
    let api = Api::new(&pool).await;
    let parauna = api
        .created("/properties", json!({ "name": "Paraúna" }))
        .await;
    let zebu = api.created("/properties", json!({ "name": "Zebu" })).await;
    api.created(
        "/fields",
        json!({ "property_id": parauna["id"], "name": "Talhão A", "area_m2": 10_000 }),
    )
    .await;

    let (zero, zero_body) = api
        .owner(
            Method::POST,
            "/fields",
            Some(json!({ "name": "Talhão B", "area_m2": 0 })),
        )
        .await;
    let (missing, missing_body) = api
        .owner(Method::POST, "/fields", Some(json!({ "name": "Talhão B" })))
        .await;
    let (long, long_body) = api
        .owner(
            Method::POST,
            "/fields",
            Some(json!({ "name": "T".repeat(201), "area_m2": 10 })),
        )
        .await;
    let (bad, bad_body) = api
        .owner(
            Method::POST,
            "/fields",
            Some(json!({ "name": "Talhão\u{1}", "area_m2": 10 })),
        )
        .await;
    let (taken, taken_body) = api
        .owner(
            Method::POST,
            "/fields",
            Some(json!({ "property_id": parauna["id"], "name": "TALHÃO A", "area_m2": 10 })),
        )
        .await;
    let (elsewhere, _) = api
        .owner(
            Method::POST,
            "/fields",
            Some(json!({ "property_id": zebu["id"], "name": "Talhão A", "area_m2": 10 })),
        )
        .await;
    let (without, _) = api
        .owner(
            Method::POST,
            "/fields",
            Some(json!({ "name": "Talhão A", "area_m2": 10 })),
        )
        .await;

    assert_eq!(zero, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(zero_body["error"]["field"], "area_m2");
    assert_eq!(
        zero_body["error"]["message"],
        "A área deve ser maior que zero."
    );
    assert_eq!(missing, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(missing_body["error"]["field"], "area_m2");
    assert_eq!(
        missing_body["error"]["message"],
        "Informe a área do talhão."
    );
    assert_eq!(long, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(long_body["error"]["field"], "name");
    assert_eq!(
        long_body["error"]["message"],
        "O nome deve ter no máximo 200 caracteres."
    );
    assert_eq!(bad, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(bad_body["error"]["field"], "name");
    assert_eq!(taken, StatusCode::CONFLICT);
    assert_eq!(taken_body["error"]["code"], "field_name_in_use");
    assert_eq!(
        taken_body["error"]["message"],
        "Já existe um talhão com este nome nesta propriedade."
    );
    assert_eq!(elsewhere, StatusCode::CREATED);
    assert_eq!(without, StatusCode::CREATED);
}

#[sqlx::test(migrations = false)]
async fn the_field_area_on_the_wire_answers_by_its_shape(pool: PgPool) {
    let api = Api::new(&pool).await;
    let post = |body: Value| api.owner(Method::POST, "/fields", Some(body));

    let (null, null_body) = post(json!({ "name": "Talhão N", "area_m2": null })).await;
    let (negative, negative_body) = post(json!({ "name": "Talhão N", "area_m2": -1 })).await;
    let (text, text_body) = post(json!({ "name": "Talhão N", "area_m2": "10" })).await;
    let (overflow, _) = post(json!({ "name": "Talhão N", "area_m2": 1e20 })).await;
    let (largest, largest_body) = post(json!({ "name": "Talhão M", "area_m2": i64::MAX })).await;
    let field = api
        .created("/fields", json!({ "name": "Talhão A", "area_m2": 10_000 }))
        .await;
    let uri = format!("/fields/{}", field["id"].as_str().unwrap());
    let (zero_patch, zero_patch_body) = api
        .owner(Method::PATCH, &uri, Some(json!({ "area_m2": 0 })))
        .await;
    let (null_patch, null_patch_body) = api
        .owner(Method::PATCH, &uri, Some(json!({ "area_m2": null })))
        .await;
    let (text_patch, _) = api
        .owner(Method::PATCH, &uri, Some(json!({ "area_m2": "10" })))
        .await;

    assert_eq!(null, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(null_body["error"]["field"], "area_m2");
    assert_eq!(null_body["error"]["message"], "Informe a área do talhão.");
    assert_eq!(negative, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(negative_body["error"]["field"], "area_m2");
    assert_eq!(
        negative_body["error"]["message"],
        "A área deve ser maior que zero."
    );
    assert_eq!(text, StatusCode::BAD_REQUEST, "{text_body}");
    assert_eq!(text_body["error"]["code"], "bad_request");
    assert_eq!(overflow, StatusCode::BAD_REQUEST);
    assert_eq!(largest, StatusCode::CREATED, "{largest_body}");
    assert_eq!(largest_body["data"]["area_m2"], i64::MAX);
    assert_eq!(zero_patch, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(zero_patch_body["error"]["field"], "area_m2");
    assert_eq!(
        zero_patch_body["error"]["message"],
        "A área deve ser maior que zero."
    );
    assert_eq!(null_patch, StatusCode::OK, "{null_patch_body}");
    assert_eq!(null_patch_body["data"]["area_m2"], 10_000);
    assert_eq!(text_patch, StatusCode::BAD_REQUEST);
}

#[sqlx::test(migrations = false)]
async fn plantings_carry_the_safras_crop_and_type_and_stay_within_the_field(pool: PgPool) {
    let api = Api::new(&pool).await;
    let field = api
        .created(
            "/fields",
            json!({ "name": "Talhão A", "area_m2": 2_420_000 }),
        )
        .await;
    let soybean = api.harvests.add(
        api.company_id,
        "Soja 2025/26",
        "soybean",
        None,
        ("2025-09-01", "2026-04-30"),
    );
    let corn = api.harvests.add(
        api.company_id,
        "Milho safrinha 2026",
        "corn",
        Some("second"),
        ("2026-01-01", "2026-08-31"),
    );

    let soja = api
        .created(
            "/plantings",
            json!({ "field_id": field["id"], "harvest_id": soybean.id }),
        )
        .await;
    let milho = api
        .created(
            "/plantings",
            json!({ "field_id": field["id"], "harvest_id": corn.id, "planted_area_m2": 1_210_000 }),
        )
        .await;
    let (above, above_body) = api
        .owner(
            Method::PATCH,
            &format!("/plantings/{}", milho["id"].as_str().unwrap()),
            Some(json!({ "planted_area_m2": 2_420_001 })),
        )
        .await;
    let (again, again_body) = api
        .owner(
            Method::POST,
            "/plantings",
            Some(json!({ "field_id": field["id"], "harvest_id": soybean.id })),
        )
        .await;
    let (moved, _) = api
        .owner(
            Method::PATCH,
            &format!("/plantings/{}", milho["id"].as_str().unwrap()),
            Some(json!({ "field_id": field["id"] })),
        )
        .await;
    let (_, listed) = api
        .owner(
            Method::GET,
            &format!("/plantings?field_id={}", field["id"].as_str().unwrap()),
            None,
        )
        .await;

    assert_eq!(soja["planted_area_m2"], 2_420_000);
    assert_eq!(soja["crop"], "soybean");
    assert_eq!(soja["season"], Value::Null);
    assert_eq!(soja["field_name"], "Talhão A");
    assert_eq!(milho["season"], "second");
    assert_eq!(milho["harvest_name"], "Milho safrinha 2026");
    assert_eq!(milho["starts_on"], "2026-01-01");
    assert_eq!(above, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(
        above_body["error"]["message"],
        "A área plantada não pode passar da área do talhão."
    );
    assert_eq!(again, StatusCode::CONFLICT);
    assert_eq!(again_body["error"]["code"], "planting_exists");
    assert_eq!(moved, StatusCode::BAD_REQUEST);
    let order: Vec<&str> = listed["data"]
        .as_array()
        .unwrap()
        .iter()
        .map(|planting| planting["harvest_name"].as_str().unwrap())
        .collect();
    assert_eq!(order, ["Milho safrinha 2026", "Soja 2025/26"]);
}

#[sqlx::test(migrations = false)]
async fn a_new_area_keeps_the_plantings_and_a_removed_field_keeps_its_history(pool: PgPool) {
    let api = Api::new(&pool).await;
    let field = api
        .created(
            "/fields",
            json!({ "name": "Talhão A", "area_m2": 2_420_000 }),
        )
        .await;
    let field_uri = format!("/fields/{}", field["id"].as_str().unwrap());
    let soybean = api.harvests.add(
        api.company_id,
        "Soja 2025/26",
        "soybean",
        None,
        ("2025-09-01", "2026-04-30"),
    );
    let corn = api.harvests.add(
        api.company_id,
        "Milho 2026",
        "corn",
        None,
        ("2026-01-01", "2026-08-31"),
    );
    let planting = api
        .created(
            "/plantings",
            json!({ "field_id": field["id"], "harvest_id": soybean.id }),
        )
        .await;
    let planting_uri = format!("/plantings/{}", planting["id"].as_str().unwrap());

    let (changed, _) = api
        .owner(
            Method::PATCH,
            &field_uri,
            Some(json!({ "area_m2": 1_000_000 })),
        )
        .await;
    let (_, kept) = api.owner(Method::GET, &planting_uri, None).await;
    let (removed, _) = api.owner(Method::DELETE, &field_uri, None).await;
    let (_, fields) = api.owner(Method::GET, "/fields", None).await;
    let (_, history) = api.owner(Method::GET, &planting_uri, None).await;
    let (refused, refused_body) = api
        .owner(
            Method::POST,
            "/plantings",
            Some(json!({ "field_id": field["id"], "harvest_id": corn.id })),
        )
        .await;
    let (purge, purge_body) = api
        .owner(Method::POST, &format!("{field_uri}/purge"), None)
        .await;

    assert_eq!(changed, StatusCode::OK);
    assert_eq!(kept["data"]["planted_area_m2"], 2_420_000);
    assert_eq!(removed, StatusCode::OK);
    assert_eq!(fields["meta"]["total"], 0);
    assert_eq!(history["data"]["field_name"], "Talhão A");
    assert_eq!(refused, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(refused_body["error"]["code"], "field_removed");
    assert_eq!(purge, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(purge_body["error"]["code"], "field_in_use");
}

#[sqlx::test(migrations = false)]
async fn a_planting_with_expenses_is_in_use_and_a_free_one_is_removed_then_purged(pool: PgPool) {
    let api = Api::new(&pool).await;
    let field = api
        .created("/fields", json!({ "name": "Talhão A", "area_m2": 10_000 }))
        .await;
    let soybean = api.harvests.add(
        api.company_id,
        "Soja 2025/26",
        "soybean",
        None,
        ("2025-09-01", "2026-04-30"),
    );
    let planting = api
        .created(
            "/plantings",
            json!({ "field_id": field["id"], "harvest_id": soybean.id }),
        )
        .await;
    let id: Uuid = planting["id"].as_str().unwrap().parse().unwrap();
    let uri = format!("/plantings/{id}");
    let other = api.harvests.add(
        api.company_id,
        "Milho 2026",
        "corn",
        None,
        ("2026-01-01", "2026-08-31"),
    );
    let used = api
        .created(
            "/plantings",
            json!({ "field_id": field["id"], "harvest_id": other.id }),
        )
        .await;
    api.finance.add(
        api.company_id,
        used["id"].as_str().unwrap().parse().unwrap(),
        1_200_000,
    );

    let (in_use, in_use_body) = api
        .owner(
            Method::DELETE,
            &format!("/plantings/{}", used["id"].as_str().unwrap()),
            None,
        )
        .await;
    let (removed, _) = api.owner(Method::DELETE, &uri, None).await;
    let (purged, _) = api.owner(Method::POST, &format!("{uri}/purge"), None).await;
    let (after, _) = api.owner(Method::GET, &uri, None).await;
    let left: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM farming.plantings WHERE id = $1 AND deleted_at IS NOT NULL",
    )
    .bind(id)
    .fetch_one(&pool)
    .await
    .unwrap();

    assert_eq!(in_use, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(in_use_body["error"]["code"], "planting_in_use");
    assert_eq!(removed, StatusCode::OK);
    assert_eq!(purged, StatusCode::OK);
    assert_eq!(after, StatusCode::NOT_FOUND);
    assert_eq!(left, 1);
}

#[sqlx::test(migrations = false)]
async fn a_member_without_the_permission_gets_403_and_purge_is_for_the_owner(pool: PgPool) {
    let api = Api::new(&pool).await;
    let property = api
        .created("/properties", json!({ "name": "Paraúna" }))
        .await;
    let uri = format!("/properties/{}", property["id"].as_str().unwrap());

    let (create, _) = api
        .call(
            As::Member(&["field:read"]),
            Method::POST,
            "/fields",
            Some(json!({ "name": "Talhão A", "area_m2": 1 })),
        )
        .await;
    let (read, _) = api
        .call(
            As::Member(&["field:create"]),
            Method::GET,
            "/plantings",
            None,
        )
        .await;
    let (purge, _) = api
        .call(
            As::Member(&["field:delete"]),
            Method::POST,
            &format!("{uri}/purge"),
            None,
        )
        .await;
    let (unknown, _) = api
        .owner(
            Method::PATCH,
            &uri,
            Some(json!({ "company_id": Uuid::now_v7() })),
        )
        .await;
    let (owner_purge, _) = api.owner(Method::POST, &format!("{uri}/purge"), None).await;

    assert_eq!(create, StatusCode::FORBIDDEN);
    assert_eq!(read, StatusCode::FORBIDDEN);
    assert_eq!(purge, StatusCode::FORBIDDEN);
    assert_eq!(unknown, StatusCode::BAD_REQUEST);
    assert_eq!(owner_purge, StatusCode::OK);
}

#[test]
fn every_operation_has_its_own_id_and_the_farming_tag() {
    let spec = ApiDoc::openapi();
    let mut ids = Vec::new();
    for item in spec.paths.paths.values() {
        for operation in [&item.get, &item.post, &item.patch, &item.delete]
            .into_iter()
            .flatten()
        {
            ids.push(operation.operation_id.clone().unwrap());
            assert_eq!(
                operation.tags.as_deref(),
                Some(&["farming".to_string()][..])
            );
        }
    }
    let count = ids.len();
    ids.sort();
    ids.dedup();
    assert_eq!(ids.len(), count);
    assert_eq!(count, 35);
}

#[sqlx::test(migrations = false)]
async fn purging_a_planting_twice_answers_200_audits_each_time_and_keeps_the_field_in_use(
    pool: PgPool,
) {
    let api = Api::new(&pool).await;
    let field = api
        .created("/fields", json!({ "name": "Talhão A", "area_m2": 10_000 }))
        .await;
    let soybean = api.harvests.add(
        api.company_id,
        "Soja 2025/26",
        "soybean",
        None,
        ("2025-09-01", "2026-04-30"),
    );
    let planting = api
        .created(
            "/plantings",
            json!({ "field_id": field["id"], "harvest_id": soybean.id }),
        )
        .await;
    let id: Uuid = planting["id"].as_str().unwrap().parse().unwrap();
    let uri = format!("/plantings/{id}");
    let field_uri = format!("/fields/{}", field["id"].as_str().unwrap());

    let (first, _) = api.owner(Method::POST, &format!("{uri}/purge"), None).await;
    let (stamp, version): (Option<chrono::DateTime<chrono::Utc>>, i64) =
        sqlx::query_as("SELECT deleted_at, version FROM farming.plantings WHERE id = $1")
            .bind(id)
            .fetch_one(&pool)
            .await
            .unwrap();
    let (second, _) = api.owner(Method::POST, &format!("{uri}/purge"), None).await;
    let (again, version_again): (Option<chrono::DateTime<chrono::Utc>>, i64) =
        sqlx::query_as("SELECT deleted_at, version FROM farming.plantings WHERE id = $1")
            .bind(id)
            .fetch_one(&pool)
            .await
            .unwrap();
    let audits: Vec<Value> = sqlx::query_scalar(
        "SELECT payload->'payload' FROM outbox.events
         WHERE event_type = 'ActionPerformed' AND payload->'payload'->>'action' = 'farming.planting.purge'
         ORDER BY id",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    let (field_purge, field_body) = api
        .owner(Method::POST, &format!("{field_uri}/purge"), None)
        .await;

    assert_eq!(first, StatusCode::OK);
    assert_eq!(second, StatusCode::OK);
    assert!(stamp.is_some());
    assert_eq!(again, stamp);
    assert_eq!(version_again, version + 1);
    assert_eq!(audits.len(), 2);
    assert_eq!(audits[0]["before"]["deleted_at"], Value::Null);
    assert_eq!(audits[0]["entity_id"], id.to_string());
    assert!(!audits[1]["before"]["deleted_at"].is_null());
    assert_eq!(field_purge, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(field_body["error"]["code"], "field_in_use");
}

#[sqlx::test(migrations = false)]
async fn a_machine_is_registered_deactivated_and_filtered_over_http(pool: PgPool) {
    let api = Api::new(&pool).await;
    let truck = api
        .created(
            "/machines",
            json!({ "name": "Caminhão", "kind": "truck", "identification": "ABC1D23" }),
        )
        .await;
    let uri = format!("/machines/{}", truck["id"].as_str().unwrap());

    let (repeated, repeated_body) = api
        .owner(
            Method::POST,
            "/machines",
            Some(json!({ "name": "CAMINHÃO", "kind": "truck" })),
        )
        .await;
    let (nameless, nameless_body) = api
        .owner(Method::POST, "/machines", Some(json!({ "kind": "truck" })))
        .await;
    let (forbidden, _) = api
        .call(
            As::Member(&["field:read"]),
            Method::PATCH,
            &uri,
            Some(json!({ "active": false })),
        )
        .await;
    let (unknown, _) = api
        .owner(Method::PATCH, &uri, Some(json!({ "cost_center_id": null })))
        .await;
    let (updated, updated_body) = api
        .owner(
            Method::PATCH,
            &uri,
            Some(json!({ "active": false, "identification": null })),
        )
        .await;
    let (_, active) = api.owner(Method::GET, "/machines?active=true", None).await;
    let (_, inactive) = api.owner(Method::GET, "/machines?active=false", None).await;

    assert_eq!(truck["active"], true);
    assert_eq!(truck["identification"], "ABC1D23");
    assert_eq!(repeated, StatusCode::CONFLICT);
    assert_eq!(repeated_body["error"]["code"], "machine_name_in_use");
    assert_eq!(nameless, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(nameless_body["error"]["field"], "name");
    assert_eq!(forbidden, StatusCode::FORBIDDEN);
    assert_eq!(unknown, StatusCode::BAD_REQUEST);
    assert_eq!(updated, StatusCode::OK);
    assert_eq!(updated_body["data"]["active"], false);
    assert_eq!(updated_body["data"]["identification"], Value::Null);
    assert_eq!(updated_body["data"]["kind"], "truck");
    assert_eq!(active["meta"]["total"], 0);
    assert_eq!(inactive["data"][0]["id"], truck["id"]);
}
