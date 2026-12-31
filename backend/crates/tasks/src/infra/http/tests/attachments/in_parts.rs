//! ADR 0029 S2: `upload_id` in place of `file`, by the single request's rules.
use std::time::Duration;

use sha2::{Digest, Sha256};
use shared_kernel::storage::{
    MediaType, StagedContent, StagedUploadState, UploadPrecheck, UploadPurpose,
};
use shared_kernel::{DomainError, UseCaseError};

use super::*;
use crate::application::usecases::attachment::precheck::observation_attachment_key;

const NAME: &[u8] = "C:\\fotos\\Ronda do João.jpg".as_bytes();

fn id_of(value: &Value) -> Uuid {
    value["id"].as_str().unwrap().parse().unwrap()
}

fn text_form(parts: &[(&str, &[u8])]) -> Body {
    let mut body = Vec::new();
    for (name, value) in parts {
        body.extend_from_slice(
            format!("--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"{name}\"\r\n\r\n")
                .as_bytes(),
        );
        body.extend_from_slice(value);
        body.extend_from_slice(b"\r\n");
    }
    body.extend_from_slice(format!("--{BOUNDARY}--\r\n").as_bytes());
    Body::from(body)
}

impl Api {
    fn stage_file(
        &self,
        user_id: Uuid,
        observation: &Value,
        media_type: MediaType,
        bytes: &[u8],
    ) -> Uuid {
        let actor = Actor::user(None, user_id, self.company_id, false, BTreeSet::new());
        self.uploads.stage(
            &actor,
            StagedContent {
                purpose: UploadPurpose::TasksObservationAttachment,
                target: observation_attachment_key(id_of(observation)),
                media_type,
                sha256: Sha256::digest(bytes).into(),
                bytes: bytes.to_vec(),
            },
        )
    }

    async fn send_parts(
        &self,
        who: As,
        observation: &Value,
        parts: &[(&str, &[u8])],
    ) -> (StatusCode, Value) {
        let id = observation["id"].as_str().unwrap();
        send_counted(self, who, id, text_form(parts)).await
    }

    async fn send_upload(
        &self,
        who: As,
        observation: &Value,
        upload_id: Uuid,
    ) -> (StatusCode, Value) {
        let upload_id = upload_id.to_string();
        let parts = [("upload_id", upload_id.as_bytes()), ("file_name", NAME)];
        self.send_parts(who, observation, &parts).await
    }

    async fn two_observations(&self) -> [Value; 2] {
        let area = self.area("Barracão").await;
        let sector = self.sector(&area, "Oficina", 7, vec![]).await;
        [
            self.observe(&sector, "ok", None).await,
            self.observe(&sector, "ok", None).await,
        ]
    }
}

/// Two requests that stored their objects (`stored` in all) before either could save, in the
/// order of their status.
async fn at_once(
    pool: &PgPool,
    api: &Api,
    observation: &Value,
    uploads: [Uuid; 2],
    stored: usize,
) -> [(StatusCode, Uuid, Value); 2] {
    let mut holder = pool.begin().await.unwrap();
    sqlx::query("SELECT id FROM tasks.observations WHERE id = $1 FOR UPDATE")
        .bind(id_of(observation))
        .execute(&mut *holder)
        .await
        .unwrap();
    let let_go_when_both_are_stored = async {
        tokio::time::timeout(Duration::from_secs(10), async {
            while api.storage.keys().len() < stored {
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        })
        .await
        .unwrap();
        holder.rollback().await.unwrap();
    };
    let ((first, one), (second, other), ()) = tokio::join!(
        api.send_upload(As::Owner, observation, uploads[0]),
        api.send_upload(As::Owner, observation, uploads[1]),
        let_go_when_both_are_stored
    );
    let mut answers = [(first, uploads[0], one), (second, uploads[1], other)];
    answers.sort_by_key(|(status, ..)| *status);
    answers
}

#[sqlx::test(migrations = false)]
async fn a_photo_and_a_video_sent_in_parts_are_stored_as_in_a_single_request(pool: PgPool) {
    let api = Api::new(&pool).await;
    let observation = api.inspection().await;
    let author = As::Member(api.ana, &[]);
    let jpeg = photo(2048, 1536, ImageFormat::Jpeg);
    let uploads = [
        api.stage_file(api.ana, &observation, MediaType::Jpeg, &jpeg),
        api.stage_file(api.ana, &observation, MediaType::Mp4, &mp4()),
    ];

    let (photo_status, photo) = api.send_upload(author, &observation, uploads[0]).await;
    let (video_status, video) = api.send_upload(author, &observation, uploads[1]).await;
    let uri = file_uri(&observation, &photo["data"]);
    let (_, headers, file) = api.fetch(As::Owner, &uri).await;
    let (preview, ..) = api.fetch(As::Owner, &format!("{uri}/preview")).await;
    let (.., film) = api
        .fetch(As::Owner, &file_uri(&observation, &video["data"]))
        .await;

    assert_eq!(photo_status, StatusCode::CREATED, "{photo}");
    assert_eq!(video_status, StatusCode::CREATED, "{video}");
    assert_eq!(photo["data"]["kind"], "photo");
    assert_eq!(photo["data"]["size_bytes"], jpeg.len());
    assert_eq!(photo["data"]["uploaded_by"]["name"], "Ana");
    assert_eq!(video["data"]["content_type"], "video/mp4");
    assert_eq!(headers["content-type"], "image/jpeg");
    assert_eq!(file, jpeg);
    assert_eq!(preview, StatusCode::OK);
    assert_eq!(film, mp4());
    assert_eq!(api.storage.keys().len(), 3);
    for upload in uploads {
        assert_eq!(api.uploads.state(upload), Some(StagedUploadState::Settled));
    }
    let sends: Vec<Value> = actions(&pool)
        .await
        .into_iter()
        .filter(|action| action.action == "tasks.attachment.send")
        .map(|action| action.after.unwrap())
        .collect();
    assert_eq!(sends.len(), 2);
    assert_eq!(sends[0]["sha256"], hex::encode(Sha256::digest(&jpeg)));
    assert!(sends.iter().all(|sent| !sent.to_string().contains("Ronda")));
}

#[sqlx::test(migrations = false)]
async fn who_may_not_send_is_refused_and_the_upload_stays_as_it_was(pool: PgPool) {
    let api = Api::new(&pool).await;
    let observation = api.inspection().await;
    let upload = api.stage_file(api.joao, &observation, MediaType::Mp4, &mp4());
    let updater = As::Member(api.joao, &["observation:update"]);

    for (who, expected) in [
        (
            As::Member(api.joao, &["observation:read"]),
            StatusCode::FORBIDDEN,
        ),
        (As::Key(&["observation:update"]), StatusCode::FORBIDDEN),
        (
            As::Assistant(api.joao, &["observation:update"], &["observation:update"]),
            StatusCode::FORBIDDEN,
        ),
        (As::SamePersonElsewhere(api.joao), StatusCode::FORBIDDEN),
        (As::Stranger, StatusCode::NOT_FOUND),
        (
            As::Member(api.pedro, &["observation:update"]),
            StatusCode::NOT_FOUND,
        ),
    ] {
        let (status, answer) = api.send_upload(who, &observation, upload).await;
        assert_eq!(status, expected, "{answer}");
    }
    assert_eq!(api.uploads.state(upload), Some(StagedUploadState::Complete));
    assert!(api.storage.keys().is_empty());

    let (status, sent) = api.send_upload(updater, &observation, upload).await;
    assert_eq!(status, StatusCode::CREATED, "{sent}");
}

#[sqlx::test(migrations = false)]
async fn the_same_bytes_find_the_attachment_already_there_until_it_is_removed(pool: PgPool) {
    let api = Api::new(&pool).await;
    let [observation, other] = api.two_observations().await;
    let png = photo(8, 8, ImageFormat::Png);
    let stage = |user_id, record| api.stage_file(user_id, record, MediaType::Png, &png);
    let (first, second, third) = (
        stage(api.ana, &observation),
        stage(api.joao, &observation),
        stage(api.ana, &observation),
    );
    let elsewhere = stage(api.ana, &other);
    let updater = As::Member(api.joao, &["observation:update"]);

    let (created, sent) = api.send_upload(As::Owner, &observation, first).await;
    let stored = api.storage.keys();
    let (over, ended) = api.send_upload(As::Owner, &observation, first).await;
    let (same, found) = api.send_upload(updater, &observation, second).await;
    let kept = api.storage.keys();
    api.owner(Method::DELETE, &file_uri(&observation, &sent["data"]), None)
        .await;
    let (after_removal, anew) = api.send_upload(As::Owner, &observation, third).await;
    let (another_record, its_own) = api.send_upload(As::Owner, &other, elsewhere).await;

    assert_eq!(created, StatusCode::CREATED, "{sent}");
    assert_eq!(over, StatusCode::GONE);
    assert_eq!(ended["error"]["code"], "upload_expired");
    assert_eq!(same, StatusCode::OK, "{found}");
    assert_eq!(found["data"]["id"], sent["data"]["id"]);
    assert_eq!(found["data"]["uploaded_by"]["name"], "Ana");
    assert_eq!(api.uploads.state(second), Some(StagedUploadState::Settled));
    assert_eq!(kept, stored);
    assert_eq!(after_removal, StatusCode::CREATED, "{anew}");
    assert_ne!(anew["data"]["id"], sent["data"]["id"]);
    assert_eq!(another_record, StatusCode::CREATED, "{its_own}");
}

#[sqlx::test(migrations = false)]
async fn a_refused_file_leaves_nothing_stored_and_gives_the_upload_back(pool: PgPool) {
    let api = Api::new(&pool).await;
    let observation = api.inspection().await;
    let mut broken = photo(64, 64, ImageFormat::Png);
    broken.truncate(80);

    for (media, bytes, message) in [
        (
            MediaType::Pdf,
            b"%PDF-1.7 ronda".to_vec(),
            "Este arquivo não é uma foto nem um vídeo válido. Envie uma foto (JPG, PNG ou WEBP) ou um vídeo (MP4, MOV ou WEBM).",
        ),
        (
            MediaType::Png,
            broken,
            "Não foi possível ler esta foto. Envie em JPG, PNG ou WEBP.",
        ),
    ] {
        let upload = api.stage_file(api.ana, &observation, media, &bytes);
        let (status, answer) = api.send_upload(As::Owner, &observation, upload).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{answer}");
        assert_eq!(error_of(&answer), ("file", message));
        assert_eq!(api.uploads.state(upload), Some(StagedUploadState::Complete));
    }
    let corrupt = api.stage_file(api.ana, &observation, MediaType::Mp4, &mp4());
    api.uploads.corrupt(corrupt);
    let (status, answer) = api.send_upload(As::Owner, &observation, corrupt).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{answer}");
    assert_eq!(answer["error"]["code"], "upload_corrupt");
    assert_eq!(api.uploads.state(corrupt), Some(StagedUploadState::Failed));

    let upload = api.stage_file(api.ana, &observation, MediaType::Mp4, &mp4());
    api.storage.fail_puts(true);
    let (status, _) = api.send_upload(As::Owner, &observation, upload).await;
    api.storage.fail_puts(false);
    assert_eq!(status, StatusCode::BAD_GATEWAY);
    assert!(api.storage.keys().is_empty());
    let (status, answer) = api.send_upload(As::Owner, &observation, upload).await;
    assert_eq!(status, StatusCode::CREATED, "{answer}");
}

#[sqlx::test(migrations = false)]
async fn exactly_one_of_the_file_and_the_upload_is_taken(pool: PgPool) {
    let api = Api::new(&pool).await;
    let observation = api.inspection().await;
    let staged = api.stage_file(api.ana, &observation, MediaType::Mp4, &mp4());
    let (id, video) = (staged.to_string(), mp4());
    let file = ("file", video.as_slice());
    let upload = ("upload_id", id.as_bytes());
    let name = ("file_name", NAME);

    for parts in [vec![file, upload], vec![upload, file], vec![name], vec![]] {
        let (status, answer) = api.send_parts(As::Owner, &observation, &parts).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{answer}");
        assert_eq!(error_of(&answer), ("file", "Envie exatamente um arquivo."));
    }
    for parts in [
        vec![("upload_id", b"ronda".as_slice())],
        vec![upload, upload],
        vec![upload, ("note", b"x".as_slice())],
        vec![name, file],
        vec![file, name],
    ] {
        let (status, answer) = api.send_parts(As::Owner, &observation, &parts).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{answer}");
    }
    assert!(api.storage.keys().is_empty());
    assert_eq!(api.uploads.state(staged), Some(StagedUploadState::Complete));
}

#[sqlx::test(migrations = false)]
async fn an_upload_of_another_observation_or_not_ready_is_refused(pool: PgPool) {
    let api = Api::new(&pool).await;
    let [observation, other] = api.two_observations().await;
    let upload = api.stage_file(api.ana, &observation, MediaType::Mp4, &mp4());

    let (elsewhere, answer) = api.send_upload(As::Owner, &other, upload).await;
    let (unknown, missing) = api
        .send_upload(As::Owner, &observation, Uuid::now_v7())
        .await;

    assert_eq!(elsewhere, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(answer["error"]["field"], "upload_id");
    assert_eq!(unknown, StatusCode::NOT_FOUND);
    assert_eq!(missing["error"]["field"], "upload_id");
    for (state, expected, code) in [
        (
            StagedUploadState::Open,
            StatusCode::CONFLICT,
            "upload_incomplete",
        ),
        (
            StagedUploadState::Claimed,
            StatusCode::CONFLICT,
            "upload_in_use",
        ),
        (
            StagedUploadState::Expired,
            StatusCode::GONE,
            "upload_expired",
        ),
    ] {
        api.uploads.set_state(upload, state);
        let (status, answer) = api.send_upload(As::Owner, &observation, upload).await;
        assert_eq!(status, expected, "{answer}");
        assert_eq!(answer["error"]["code"], code);
    }
    assert!(api.storage.keys().is_empty());
}

#[sqlx::test(migrations = false)]
async fn two_completed_at_once_never_pass_ten_photos_or_three_videos(pool: PgPool) {
    let api = Api::new(&pool).await;
    let observation = api.inspection().await;
    sqlx::query(
        "INSERT INTO tasks.attachments
           (id, company_id, observation_id, kind, content_type, size_bytes, sha256,
            uploaded_by, uploaded_at)
         SELECT gen_random_uuid(), o.company_id, o.id, k.kind, k.content_type, 4,
                lpad(to_hex(n), 64, '0'), o.author_id, now()
         FROM tasks.observations AS o,
              (VALUES ('photo', 'image/png', 9), ('video', 'video/mp4', 2))
                AS k (kind, content_type, kept),
              generate_series(1, k.kept) AS n",
    )
    .execute(&pool)
    .await
    .unwrap();
    let longer = [mp4(), vec![7]].concat();

    for (media, files, stored, message) in [
        (
            MediaType::Png,
            [
                photo(8, 8, ImageFormat::Png),
                photo(16, 8, ImageFormat::Png),
            ],
            4,
            "Esta observação já tem 10 fotos.",
        ),
        (
            MediaType::Mp4,
            [mp4(), longer],
            2,
            "Esta observação já tem 3 vídeos.",
        ),
    ] {
        let uploads = files.map(|file| api.stage_file(api.ana, &observation, media, &file));
        let stored = api.storage.keys().len() + stored;

        let [sent, refused] = at_once(&pool, &api, &observation, uploads, stored).await;

        assert_eq!(sent.0, StatusCode::CREATED, "{}", sent.2);
        assert_eq!(refused.0, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(error_of(&refused.2), ("attachment_limit", message));
        assert_eq!(api.uploads.state(sent.1), Some(StagedUploadState::Settled));
        assert_eq!(
            api.uploads.state(refused.1),
            Some(StagedUploadState::Complete)
        );
    }
    assert_eq!(api.storage.keys().len(), 3);
    let kept: i64 = sqlx::query_scalar("SELECT count(*) FROM tasks.attachments")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(kept, 13);
}

#[sqlx::test(migrations = false)]
async fn the_same_photo_completed_at_once_is_attached_once(pool: PgPool) {
    let api = Api::new(&pool).await;
    let observation = api.inspection().await;
    let png = photo(8, 8, ImageFormat::Png);
    let uploads = [(); 2].map(|()| api.stage_file(api.ana, &observation, MediaType::Png, &png));

    let [found, sent] = at_once(&pool, &api, &observation, uploads, 4).await;

    assert_eq!(sent.0, StatusCode::CREATED, "{}", sent.2);
    assert_eq!(found.0, StatusCode::OK, "{}", found.2);
    assert_eq!(found.2["data"]["id"], sent.2["data"]["id"]);
    assert_eq!(api.storage.keys().len(), 2);
    for upload in uploads {
        assert_eq!(api.uploads.state(upload), Some(StagedUploadState::Settled));
    }
}

#[sqlx::test(migrations = false)]
async fn an_upload_is_opened_by_what_the_observation_already_has(pool: PgPool) {
    let api = Api::new(&pool).await;
    let observation = api.inspection().await;
    for _ in 0..3 {
        let (status, answer) = api.upload(As::Owner, &observation, &mp4()).await;
        assert_eq!(status, StatusCode::CREATED, "{answer}");
    }
    let precheck = crate::observation_attachment_precheck(pool.clone());
    let author = Actor::user(None, api.ana, api.company_id, false, BTreeSet::new());
    let target = json!({ "observation_id": observation["id"] });

    let photo = precheck.check(&author, &target, 1).await.unwrap();
    let video = precheck.check(&author, &target, 11 * 1024 * 1024).await;

    assert_eq!(photo, observation_attachment_key(id_of(&observation)));
    assert!(matches!(
        video,
        Err(UseCaseError::Domain(DomainError::Rule {
            code: "attachment_limit",
            ..
        }))
    ));
}
