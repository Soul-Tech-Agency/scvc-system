use super::*;

const IMAGES: &str = "/printable-forms/images";
const PHOTO: &[u8] = include_bytes!("../../../../../shared_kernel/src/progressive.jpg");
const FORM: &str = "multipart/form-data; boundary=limit";
const MEGABYTE: usize = 1024 * 1024;

fn part(disposition: &str, content: &[u8]) -> Vec<u8> {
    let header = format!("--limit\r\nContent-Disposition: form-data; {disposition}\r\n\r\n");
    [header.as_bytes(), content, b"\r\n"].concat()
}

fn closed(parts: &[Vec<u8>]) -> Vec<u8> {
    [&parts.concat(), b"--limit--\r\n".as_slice()].concat()
}

fn name(value: &str) -> Vec<u8> {
    part("name=\"name\"", value.as_bytes())
}

fn purpose(value: &str) -> Vec<u8> {
    part("name=\"purpose\"", value.as_bytes())
}

fn file(content: &[u8]) -> Vec<u8> {
    part("name=\"file\"; filename=\"RG de Fulano.svg\"", content)
}

fn padded(bytes: usize) -> Vec<u8> {
    let mut photo = PHOTO.to_vec();
    photo.resize(bytes, 0);
    photo
}

async fn send(api: &Api, who: As, body: Vec<u8>) -> Reply {
    api.send(who, Method::POST, IMAGES, FORM, Body::from(body))
        .await
}

async fn images(api: &Api) -> i64 {
    sqlx::query_scalar("SELECT count(*) FROM printable_forms.logos")
        .fetch_one(&api.pool)
        .await
        .unwrap()
}

#[sqlx::test(migrations = false)]
async fn an_image_is_sent_and_the_same_one_again_answers_the_first(pool: PgPool) {
    let api = api(pool).await;
    let form = || closed(&[name("Fachada"), purpose("image"), file(PHOTO)]);

    let created = send(&api, As::Manager, form()).await;
    let again = send(&api, As::Owner, form()).await;
    let other_company = send(&api, As::OtherOwner, form()).await;

    assert_eq!(created.status, StatusCode::CREATED, "{:?}", created.body);
    assert_eq!(
        keys(created.data()),
        [
            "height_px",
            "id",
            "media_type",
            "name",
            "purpose",
            "size_bytes",
            "uploaded_at",
            "width_px"
        ]
    );
    assert_eq!(created.data()["name"], "Fachada");
    assert_eq!(created.data()["purpose"], "image");
    assert_eq!(created.data()["media_type"], "image/jpeg");
    assert_eq!(again.status, StatusCode::OK);
    assert_eq!(again.data()["id"], created.data()["id"]);
    assert_eq!(other_company.status, StatusCode::CREATED);
    assert_ne!(other_company.data()["id"], created.data()["id"]);
    assert_eq!(images(&api).await, 2);
    assert_eq!(api.storage.keys().len(), 4);
    assert_eq!(api.events().await, ["printable_forms.image.upload"; 2]);
    let events: Vec<Value> = sqlx::query_scalar("SELECT payload FROM outbox.events")
        .fetch_all(&api.pool)
        .await
        .unwrap();
    for event in events {
        assert!(!event.to_string().contains("Fachada"));
        assert!(!event.to_string().contains("Fulano"));
    }
}

#[sqlx::test(migrations = false)]
async fn whoever_may_not_send_is_refused_before_the_body_is_read(pool: PgPool) {
    let api = api(pool).await;

    for who in [As::Issuer, As::Reader, As::Nobody, As::Assistant, As::Key] {
        let unread = Body::from_stream(futures_util::stream::poll_fn(
            |_| -> std::task::Poll<Option<Result<bytes::Bytes, std::io::Error>>> {
                panic!("the body was read")
            },
        ));
        let reply = api.send(who, Method::POST, IMAGES, FORM, unread).await;

        assert_eq!(reply.status, StatusCode::FORBIDDEN, "{who:?}");
        assert_eq!(reply.code(), "forbidden", "{who:?}");
    }
    assert!(api.storage.keys().is_empty());
}

#[sqlx::test(migrations = false)]
async fn the_company_at_200_images_is_refused_before_the_body_is_read(pool: PgPool) {
    let api = api(pool).await;
    sqlx::query(
        "INSERT INTO printable_forms.logos
           (id, company_id, file_id, media_type, width_px, height_px, size_bytes, sha256,
            uploaded_by, uploaded_at, name, purpose)
         SELECT gen_random_uuid(), $1, gen_random_uuid(), 'image/png', 1, 1, 1,
                decode(repeat('00', 32), 'hex'), $1, now(), 'Imagem ' || n, 'image'
         FROM generate_series(1, 200) n",
    )
    .bind(api.company)
    .execute(&api.pool)
    .await
    .unwrap();

    let refused = send(&api, As::Owner, b"not a form".to_vec()).await;
    let other = send(
        &api,
        As::OtherOwner,
        closed(&[name("Fachada"), purpose("image"), file(PHOTO)]),
    )
    .await;

    assert_eq!(refused.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(refused.body["error"]["field"], "file");
    assert_eq!(
        refused.body["error"]["message"],
        "A companhia já tem o máximo de 200 imagens de modelos. \
         Use uma das já enviadas ou exclua uma que nenhum modelo usa."
    );
    assert_eq!(other.status, StatusCode::CREATED);
}

#[sqlx::test(migrations = false)]
async fn the_size_is_held_to_the_purpose_before_or_after_the_file(pool: PgPool) {
    let api = api(pool).await;
    let logo = "O logotipo deve ter no máximo 1 MB.";
    let image = "A imagem deve ter no máximo 5 MB.";

    for (parts, message) in [
        (
            [name("Marca"), purpose("logo"), file(&padded(MEGABYTE + 1))],
            logo,
        ),
        (
            [file(&padded(MEGABYTE + 1)), name("Marca"), purpose("logo")],
            logo,
        ),
        (
            [
                name("Fachada"),
                purpose("image"),
                file(&padded(5 * MEGABYTE + 1)),
            ],
            image,
        ),
        (
            [
                file(&padded(7 * MEGABYTE)),
                name("Fachada"),
                purpose("image"),
            ],
            image,
        ),
    ] {
        let reply = send(&api, As::Owner, closed(&parts)).await;

        assert_eq!(reply.status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(reply.body["error"]["field"], "file");
        assert_eq!(reply.body["error"]["message"], message);
    }
    let largest = closed(&[
        name("Fachada"),
        purpose("image"),
        file(&padded(5 * MEGABYTE)),
    ]);
    assert_eq!(
        send(&api, As::Owner, largest).await.status,
        StatusCode::CREATED
    );
    assert_eq!(images(&api).await, 1);
}

#[sqlx::test(migrations = false)]
async fn a_bad_form_is_refused_and_stores_nothing(pool: PgPool) {
    let api = api(pool).await;

    for parts in [
        vec![name("Fachada"), purpose("image")],
        vec![name("Fachada"), purpose("image"), file(PHOTO), file(PHOTO)],
        vec![
            name("Fachada"),
            name("Outra"),
            purpose("image"),
            file(PHOTO),
        ],
        vec![
            name("Fachada"),
            purpose("image"),
            part("name=\"company_id\"", b"1"),
            file(PHOTO),
        ],
    ] {
        let reply = send(&api, As::Owner, closed(&parts)).await;
        assert_eq!(reply.status, StatusCode::BAD_REQUEST, "{:?}", reply.body);
        assert_eq!(reply.code(), "bad_request");
    }
    let cut = [name("Fachada"), purpose("image"), file(PHOTO)].concat();
    assert_eq!(
        send(&api, As::Owner, cut).await.status,
        StatusCode::BAD_REQUEST
    );
    let json = api
        .call(As::Owner, Method::POST, IMAGES, Some(json!({})))
        .await;
    assert_eq!(json.status, StatusCode::BAD_REQUEST);
    for (parts, field) in [
        ([name(""), purpose("image"), file(PHOTO)], "name"),
        ([name("Fachada"), purpose("photo"), file(PHOTO)], "purpose"),
        ([name("Fachada"), purpose("image"), file(b"<svg/>")], "file"),
        ([name("Fachada"), purpose("image"), file(b"")], "file"),
    ] {
        let reply = send(&api, As::Owner, closed(&parts)).await;
        assert_eq!(reply.status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(reply.body["error"]["field"], field);
    }
    assert_eq!(images(&api).await, 0);
    assert!(api.storage.keys().is_empty());
}

pub(super) async fn sent_image(api: &Api, who: As, title: &str, use_as: &str) -> Uuid {
    let form = closed(&[name(title), purpose(use_as), file(PHOTO)]);
    let created = send(api, who, form).await;
    assert_eq!(created.status, StatusCode::CREATED, "{:?}", created.body);
    created.data()["id"].as_str().unwrap().parse().unwrap()
}

#[sqlx::test(migrations = false)]
async fn the_library_lists_shows_and_deletes_only_what_is_of_the_company(pool: PgPool) {
    let api = api(pool).await;
    let photo = sent_image(&api, As::Manager, "Fachada", "image").await;
    let logo = sent_image(&api, As::Manager, "Marca", "logo").await;
    let foreign = sent_image(&api, As::OtherOwner, "Alheia", "image").await;
    let list = |query: &str| format!("{IMAGES}{query}");

    let all = api.call(As::Owner, Method::GET, IMAGES, None).await;
    let logos = api
        .call(As::Owner, Method::GET, &list("?purpose=logo"), None)
        .await;
    let unknown = api
        .call(As::Owner, Method::GET, &list("?purpose=photo"), None)
        .await;

    assert_eq!(all.status, StatusCode::OK);
    assert_eq!(keys(&all.body), ["data", "meta"]);
    assert_eq!(all.body["meta"]["total"], 2);
    assert_eq!(all.data()[0]["id"], logo.to_string());
    assert_eq!(all.data()[1]["id"], photo.to_string());
    assert_eq!(logos.data().as_array().unwrap().len(), 1);
    assert_eq!(unknown.status, StatusCode::BAD_REQUEST);

    let thumbnail = format!("{IMAGES}/{photo}/thumbnail");
    let mut request = Request::builder()
        .uri(thumbnail)
        .body(Body::empty())
        .unwrap();
    let user = Uuid::from_u128(0xA0);
    let actor = Actor::user(None, user, api.company, true, BTreeSet::new());
    request.extensions_mut().insert(actor);
    let shown = api.router.clone().oneshot(request).await.unwrap();
    assert_eq!(shown.status(), StatusCode::OK);
    for (header, value) in [
        ("content-type", "image/jpeg"),
        ("content-disposition", "inline; filename=\"imagem.jpg\""),
        ("cache-control", "no-store"),
        ("x-content-type-options", "nosniff"),
    ] {
        assert_eq!(shown.headers()[header], value);
    }
    let bytes = to_bytes(shown.into_body(), usize::MAX).await.unwrap();
    assert!(bytes.starts_with(&[0xFF, 0xD8, 0xFF]));

    for (method, uri) in [
        (Method::GET, format!("{IMAGES}/{foreign}/thumbnail")),
        (Method::DELETE, format!("{IMAGES}/{foreign}")),
        (Method::DELETE, format!("{IMAGES}/{}", Uuid::now_v7())),
    ] {
        let reply = api.call(As::Owner, method, &uri, None).await;
        assert_eq!(reply.status, StatusCode::NOT_FOUND, "{uri}");
    }
    let uri = format!("{IMAGES}/{photo}");
    let deleted = api.call(As::Manager, Method::DELETE, &uri, None).await;
    let again = api.call(As::Manager, Method::DELETE, &uri, None).await;
    assert_eq!(deleted.status, StatusCode::NO_CONTENT);
    assert_eq!(again.status, StatusCode::NOT_FOUND);
    assert_eq!(images(&api).await, 2);
}

#[sqlx::test(migrations = false)]
async fn only_who_manages_templates_uses_the_library(pool: PgPool) {
    let api = api(pool).await;
    let id = sent_image(&api, As::Owner, "Fachada", "image").await;

    for who in [As::Issuer, As::Reader, As::Nobody, As::Assistant, As::Key] {
        for (method, uri) in [
            (Method::GET, IMAGES.to_string()),
            (Method::GET, format!("{IMAGES}/{id}/thumbnail")),
            (Method::DELETE, format!("{IMAGES}/{id}")),
        ] {
            let reply = api.call(who, method.clone(), &uri, None).await;
            let listing = who == As::Assistant && method == Method::GET && uri == IMAGES;
            let expected = if listing {
                StatusCode::OK
            } else {
                StatusCode::FORBIDDEN
            };
            assert_eq!(reply.status, expected, "{method} {who:?}");
        }
    }
    assert_eq!(images(&api).await, 1);
}

#[sqlx::test(migrations = false)]
async fn a_draft_holds_its_images_by_an_id_in_any_case(pool: PgPool) {
    let api = api(pool).await;
    let photo = sent_image(&api, As::Owner, "Fachada", "image").await;
    let logo = sent_image(&api, As::Owner, "Marca", "logo").await;
    let foreign = sent_image(&api, As::OtherOwner, "Alheia", "image").await;
    let template = api.create("Contrato").await;
    let definition = |image: String, logo: Uuid| {
        let mut definition = document_definition_json(&designed());
        definition["body"][0]["image_id"] = json!(image);
        definition["header"]["logo"]["logo_id"] = json!(logo);
        definition
    };

    let refused = api
        .save(template, definition(foreign.to_string(), photo), 1)
        .await;
    assert_eq!(refused.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(
        refused.body["error"]["message"],
        "Imagem não encontrada. Envie a imagem de novo."
    );
    let paths: Vec<&str> = refused.body["error"]["details"]
        .as_array()
        .unwrap()
        .iter()
        .map(|detail| detail["path"].as_str().unwrap())
        .collect();
    assert_eq!(paths, ["header.logo.logo_id", "body.0.image_id"]);

    let upper = photo.to_string().to_uppercase();
    let saved = api.save(template, definition(upper, logo), 1).await;
    assert_eq!(saved.status, StatusCode::OK, "{:?}", saved.body);
    let copy = api
        .call(
            As::Owner,
            Method::POST,
            &format!("/printable-forms/templates/{template}/copy"),
            Some(json!({})),
        )
        .await;
    assert_eq!(copy.status, StatusCode::CREATED, "{:?}", copy.body);

    for id in [photo, logo] {
        let reply = api
            .call(As::Owner, Method::DELETE, &format!("{IMAGES}/{id}"), None)
            .await;
        assert_eq!(reply.status, StatusCode::CONFLICT);
        assert_eq!(reply.code(), "image_in_use");
        assert_eq!(
            reply.body["error"]["message"],
            "Esta imagem está em um modelo e não pode ser excluída."
        );
    }
    assert_eq!(images(&api).await, 3);
}

#[sqlx::test(migrations = false)]
async fn a_template_draws_only_images_of_its_company_made_for_that_place(pool: PgPool) {
    let api = api(pool.clone()).await;
    let photo = sent_image(&api, As::Manager, "Fachada", "image").await;
    let logo = sent_image(&api, As::Manager, "Marca", "logo").await;
    let foreign = sent_image(&api, As::OtherOwner, "Alheia", "image").await;
    let foreign_logo = sent_image(&api, As::OtherOwner, "Marca", "logo").await;
    let with = |image: Uuid, logo: Uuid| {
        let mut definition =
            document_definition_json(&crate::enterprise::services::fixtures::designed());
        definition["body"][0]["image_id"] = json!(image);
        definition["header"]["logo"]["logo_id"] = json!(logo);
        definition
    };

    for route in ["document-preview", "convert-definition"] {
        let uri = format!("/printable-forms/templates/{route}");
        let send = |definition: Value| {
            let body = json!({ "definition": definition });
            api.call(As::Manager, Method::POST, &uri, Some(body))
        };
        let own = send(with(photo, logo)).await;
        assert_eq!(own.status, StatusCode::OK, "{:?}", own.body);
        for (image, logo, path) in [
            (foreign, logo, "body.0.image_id"),
            (photo, foreign_logo, "header.logo.logo_id"),
            (logo, logo, "body.0.image_id"),
            (photo, photo, "header.logo.logo_id"),
            (Uuid::now_v7(), logo, "body.0.image_id"),
        ] {
            let refused = send(with(image, logo)).await;
            assert_eq!(refused.status, StatusCode::UNPROCESSABLE_ENTITY);
            let details = &refused.body["error"]["details"];
            assert_eq!(details[0]["path"], path, "{details}");
            assert_eq!(
                details[0]["message"],
                "Imagem não encontrada. Envie a imagem de novo."
            );
        }
    }

    let id = api.create("Contrato").await;
    let saved = api.save(id, with(photo, logo), 1).await;
    assert_eq!(saved.status, StatusCode::OK, "{:?}", saved.body);
    let row_version = saved.data()["draft"]["row_version"].clone();
    sqlx::raw_sql(sqlx::AssertSqlSafe(format!(
        "BEGIN; SET LOCAL session_replication_role = replica;
         UPDATE printable_forms.logos SET company_id = '{}' WHERE id = '{photo}'; COMMIT;",
        api.other_company
    )))
    .execute(&pool)
    .await
    .unwrap();
    let uri = format!("/printable-forms/templates/{id}/publish");
    let body = json!({ "row_version": row_version });
    let refused = api.call(As::Manager, Method::POST, &uri, Some(body)).await;
    assert_eq!(refused.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(
        refused.body["error"]["details"][0]["path"],
        "body.0.image_id"
    );
}
