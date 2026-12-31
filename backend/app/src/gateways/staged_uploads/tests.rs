use std::collections::{BTreeMap, BTreeSet};

use shared_kernel::storage::InMemoryFileStorage;
use shared_kernel::{DetailedStatus, DomainError};

use super::*;

const PURPOSE: UploadPurpose = UploadPurpose::FinanceContractAttachment;
const TARGET: UploadTargetKey = UploadTargetKey([1; 32]);
const MEGABYTE: u64 = 1024 * 1024;

struct Staging {
    pool: PgPool,
    storage: Arc<InMemoryFileStorage>,
    uploads: PgStagedUploads,
    actor: Actor,
    owner: UploadOwner,
}

fn member(user_id: Uuid, company_id: Uuid) -> Actor {
    Actor::user(None, user_id, company_id, true, BTreeSet::new())
}

async fn staging(pool: PgPool) -> Staging {
    sqlx::migrate!().run(&pool).await.unwrap();
    let storage = Arc::new(InMemoryFileStorage::default());
    let uploads = PgStagedUploads::new(pool.clone(), storage.clone());
    let actor = member(Uuid::now_v7(), Uuid::now_v7());
    let owner = UploadOwner::of(&actor).unwrap();
    Staging {
        pool,
        storage,
        uploads,
        actor,
        owner,
    }
}

fn pdf(size: u64, fill: u8) -> Vec<u8> {
    let mut bytes = b"%PDF-1.7\n".to_vec();
    bytes.resize(usize::try_from(size).unwrap(), fill);
    bytes
}

fn digest(bytes: &[u8]) -> [u8; 32] {
    Sha256::digest(bytes).into()
}

fn upload_of(bytes: &[u8]) -> NewUpload {
    NewUpload {
        purpose: PURPOSE,
        target: TARGET,
        size_bytes: bytes.len() as u64,
        sha256: digest(bytes),
    }
}

fn declared(size_bytes: u64, sha256: [u8; 32]) -> NewUpload {
    NewUpload {
        purpose: PURPOSE,
        target: TARGET,
        size_bytes,
        sha256,
    }
}

fn part_of(bytes: &[u8], number: i32) -> UploadPart {
    let index = usize::try_from(number - 1).unwrap();
    let bytes = bytes.chunks(PART_SIZE as usize).nth(index).unwrap();
    UploadPart {
        number,
        sha256: digest(bytes),
        bytes: Bytes::copy_from_slice(bytes),
        media_type: (number == 1).then_some(MediaType::Pdf),
    }
}

fn fake_part(number: i32, bytes: &'static [u8]) -> UploadPart {
    UploadPart {
        number,
        sha256: digest(bytes),
        bytes: Bytes::from_static(bytes),
        media_type: (number == 1).then_some(MediaType::Pdf),
    }
}

fn session_of(opened: OpenedUpload) -> UploadSession {
    match opened {
        OpenedUpload::New(session) | OpenedUpload::Resumed(session) => session,
    }
}

fn is_new(opened: &OpenedUpload) -> bool {
    matches!(opened, OpenedUpload::New(_))
}

fn conflict(error: &UseCaseError) -> &'static str {
    match error {
        UseCaseError::Conflict { code, .. } | UseCaseError::RateLimited { code, .. } => code,
        other => panic!("expected a coded refusal, got {other:?}"),
    }
}

fn is_expired(error: &UseCaseError) -> bool {
    matches!(error, UseCaseError::Detailed(detailed)
        if detailed.status == DetailedStatus::Gone && detailed.code == "upload_expired")
}

fn is_not_found(error: &UseCaseError) -> bool {
    matches!(error, UseCaseError::Detailed(detailed)
        if detailed.status == DetailedStatus::NotFound
            && detailed.field.as_deref() == Some("upload_id"))
}

fn is_other_target(error: &UseCaseError) -> bool {
    matches!(
        error,
        UseCaseError::Domain(DomainError::Invalid {
            field: "upload_id",
            ..
        })
    )
}

fn is_corrupt(error: &UseCaseError) -> bool {
    matches!(
        error,
        UseCaseError::Domain(DomainError::Rule {
            code: "upload_corrupt",
            ..
        })
    )
}

async fn read(file: StagedFile) -> Result<Vec<u8>, UseCaseError> {
    let mut body = file.body;
    let mut bytes = Vec::new();
    while let Some(chunk) = body.next().await {
        bytes.extend_from_slice(&chunk?);
    }
    Ok(bytes)
}

impl Staging {
    async fn open(&self, upload: &NewUpload) -> OpenedUpload {
        self.uploads.open(self.owner, upload).await.unwrap()
    }

    async fn staged(&self, bytes: &[u8]) -> Uuid {
        let session = session_of(self.open(&upload_of(bytes)).await);
        for number in 1..=session.parts_total {
            self.uploads
                .store_part(self.owner, session.id, part_of(bytes, number))
                .await
                .unwrap();
        }
        session.id
    }

    async fn claim(&self, id: Uuid) -> Result<StagedFile, UseCaseError> {
        self.uploads.claim(&self.actor, id, PURPOSE, &TARGET).await
    }

    /// An upload of 60 MB with one part stored.
    async fn begun(&self, fill: u8) -> Uuid {
        let id = session_of(self.open(&declared(60 * MEGABYTE, [fill; 32])).await).id;
        self.uploads
            .store_part(self.owner, id, fake_part(1, b"one"))
            .await
            .unwrap();
        id
    }

    async fn refusal_of(&self, upload: &NewUpload) -> Option<&'static str> {
        let opened = self.uploads.open(self.owner, upload).await;
        opened.err().as_ref().map(conflict)
    }

    async fn state(&self, id: Uuid) -> String {
        sqlx::query_scalar("SELECT state FROM upload.sessions WHERE id = $1")
            .bind(id)
            .fetch_one(&self.pool)
            .await
            .unwrap()
    }

    async fn run(&self, statement: &'static str, id: Uuid) {
        let changed = sqlx::query(statement)
            .bind(id)
            .execute(&self.pool)
            .await
            .unwrap()
            .rows_affected();
        assert_eq!(changed, 1, "{statement}");
    }

    async fn pass_the_deadline(&self, id: Uuid) {
        self.run(
            "UPDATE upload.sessions SET expires_at = now() - interval '1 second' WHERE id = $1",
            id,
        )
        .await;
    }

    async fn run_out_the_lease(&self, id: Uuid) {
        self.run(
            "UPDATE upload.sessions SET leased_until = now() - interval '1 second' WHERE id = $1",
            id,
        )
        .await;
    }

    async fn sweep(&self) -> Result<crate::jobs::upload_sessions::Swept, UseCaseError> {
        let mut cursor = (DateTime::UNIX_EPOCH, Uuid::nil());
        let storage = self.storage.as_ref();
        crate::jobs::upload_sessions::sweep(&self.pool, storage, 200, &mut cursor).await
    }

    async fn sessions(&self) -> i64 {
        sqlx::query_scalar("SELECT count(*) FROM upload.sessions")
            .fetch_one(&self.pool)
            .await
            .unwrap()
    }

    fn key(&self, id: Uuid, number: i32) -> String {
        part_key(self.owner.company_id, id, number)
    }
}

#[sqlx::test]
async fn the_table_takes_every_purpose(pool: PgPool) {
    let staging = staging(pool).await;

    for purpose in UploadPurpose::ALL.iter().copied() {
        let upload = NewUpload {
            purpose,
            ..declared(10, [3; 32])
        };
        let opened = staging.open(&upload).await;
        assert!(is_new(&opened), "{purpose}");
        assert_eq!(session_of(opened).purpose, purpose);
    }

    assert_eq!(staging.sessions().await as usize, UploadPurpose::ALL.len());
}

#[sqlx::test]
async fn the_table_takes_every_media_type(pool: PgPool) {
    let staging = staging(pool).await;
    let id = session_of(staging.open(&declared(10, [3; 32])).await).id;

    for media in STAGED_MEDIA {
        sqlx::query("UPDATE upload.sessions SET media_type = $2 WHERE id = $1")
            .bind(id)
            .bind(media.mime())
            .execute(&staging.pool)
            .await
            .unwrap();
        assert_eq!(media_type(media.mime()).unwrap(), *media);
    }
    for purpose in UploadPurpose::ALL {
        for media in purpose.media_types() {
            assert!(STAGED_MEDIA.contains(media));
        }
    }
}

#[sqlx::test]
async fn the_checks_refuse_a_session_that_breaks_its_state(pool: PgPool) {
    let staging = staging(pool).await;
    let id = session_of(staging.open(&declared(10, [3; 32])).await).id;

    for (change, constraint) in [
        ("purpose = 'fiscal_invoice'", "sessions_purpose_known"),
        ("target_key = '\\x01'", "sessions_target_key_length"),
        ("sha256 = '\\x01'", "sessions_sha256_length"),
        ("size_bytes = 0, parts_total = 0", "sessions_"),
        ("parts_total = 2", "sessions_parts_total_from_size"),
        ("media_type = 'text/html'", "sessions_media_type_known"),
        ("state = 'complete'", "sessions_media_type_when_staged"),
        (
            "state = 'claimed', media_type = 'application/pdf'",
            "sessions_lease_when_claimed",
        ),
        (
            "lease_id = gen_random_uuid(), leased_until = now()",
            "sessions_lease_when_claimed",
        ),
        ("state = 'expired'", "sessions_ended_when_final"),
        ("ended_at = now()", "sessions_ended_when_final"),
        ("state = 'lost'", "sessions_"),
    ] {
        let statement = format!("UPDATE upload.sessions SET {change} WHERE id = '{id}'");
        let error = sqlx::raw_sql(sqlx::AssertSqlSafe(statement))
            .execute(&staging.pool)
            .await
            .unwrap_err();
        let error = error.into_database_error().unwrap();
        assert!(
            error.constraint().unwrap().starts_with(constraint),
            "{change}: {error}"
        );
    }
}

#[sqlx::test]
async fn an_upload_opens_for_an_hour_and_for_a_day_from_its_opening_after_part_one(pool: PgPool) {
    let staging = staging(pool).await;
    let bytes = pdf(2 * MEGABYTE + 5, 7);
    let opened = session_of(staging.open(&upload_of(&bytes)).await);
    let created: DateTime<Utc> =
        sqlx::query_scalar("SELECT created_at FROM upload.sessions WHERE id = $1")
            .bind(opened.id)
            .fetch_one(&staging.pool)
            .await
            .unwrap();

    assert_eq!(opened.parts_total, 3);
    assert_eq!(opened.state, SessionState::Open);
    assert!(opened.received.is_empty());
    assert_eq!(opened.expires_at, created + chrono::Duration::hours(1));
    assert_eq!(opened.part_size(1), Some(PART_SIZE));
    assert_eq!(opened.part_size(3), Some(5));
    for outside in [i32::MIN, -1, 0, 4, i32::MAX] {
        assert_eq!(opened.part_size(outside), None);
    }

    for (number, state) in [
        (1, SessionState::Open),
        (3, SessionState::Open),
        (2, SessionState::Complete),
    ] {
        staging
            .uploads
            .store_part(staging.owner, opened.id, part_of(&bytes, number))
            .await
            .unwrap();
        let session = staging
            .uploads
            .find(staging.owner, opened.id)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(session.state, state);
        assert_eq!(session.expires_at, created + chrono::Duration::hours(24));
        assert!(session.first_part_passed());
    }
}

#[sqlx::test]
async fn the_same_file_on_the_same_target_resumes_and_any_other_opens(pool: PgPool) {
    let staging = staging(pool).await;
    let bytes = pdf(MEGABYTE + 1, 7);
    let first = session_of(staging.open(&upload_of(&bytes)).await);
    staging
        .uploads
        .store_part(staging.owner, first.id, part_of(&bytes, 1))
        .await
        .unwrap();

    let again = staging.open(&upload_of(&bytes)).await;
    assert!(!is_new(&again));
    let again = session_of(again);
    assert_eq!(again.id, first.id);
    assert_eq!(again.received, [1]);

    let same = || upload_of(&bytes);
    let others = [
        NewUpload {
            target: UploadTargetKey([2; 32]),
            ..same()
        },
        NewUpload {
            purpose: UploadPurpose::FinancePartnerContractAttachment,
            ..same()
        },
        NewUpload {
            sha256: [8; 32],
            ..same()
        },
        NewUpload {
            size_bytes: MEGABYTE + 2,
            ..same()
        },
    ];
    for other in &others {
        assert!(is_new(&staging.open(other).await));
    }
    for owner in [
        UploadOwner {
            company_id: Uuid::now_v7(),
            ..staging.owner
        },
        UploadOwner {
            user_id: Uuid::now_v7(),
            ..staging.owner
        },
    ] {
        let opened = staging.uploads.open(owner, &same()).await.unwrap();
        assert!(is_new(&opened));
    }
}

#[sqlx::test]
async fn a_complete_or_claimed_upload_is_resumed_as_it_is(pool: PgPool) {
    let staging = staging(pool).await;
    let bytes = pdf(100, 7);
    let id = staging.staged(&bytes).await;

    let complete = session_of(staging.open(&upload_of(&bytes)).await);
    assert_eq!((complete.id, complete.state), (id, SessionState::Complete));

    let _file = staging.claim(id).await.unwrap();
    let claimed = session_of(staging.open(&upload_of(&bytes)).await);
    assert_eq!((claimed.id, claimed.state), (id, SessionState::Claimed));
}

#[sqlx::test]
async fn an_overdue_open_or_complete_upload_starts_from_zero(pool: PgPool) {
    let staging = staging(pool).await;
    let open = pdf(MEGABYTE + 1, 1);
    let open_id = session_of(staging.open(&upload_of(&open)).await).id;
    let complete = pdf(100, 2);
    let complete_id = staging.staged(&complete).await;

    for (bytes, id) in [(&open, open_id), (&complete, complete_id)] {
        staging.pass_the_deadline(id).await;
        let shown = staging.uploads.find(staging.owner, id).await.unwrap();
        assert_eq!(shown.unwrap().state, SessionState::Expired);

        let opened = staging.open(&upload_of(bytes)).await;

        assert!(is_new(&opened));
        let opened = session_of(opened);
        assert_ne!(opened.id, id);
        assert!(opened.received.is_empty());
        assert_eq!(staging.state(id).await, "expired");
    }
}

#[sqlx::test]
async fn an_overdue_claim_starts_from_zero_only_when_its_lease_ran_out(pool: PgPool) {
    let staging = staging(pool).await;
    let bytes = pdf(100, 7);
    let id = staging.staged(&bytes).await;
    let file = staging.claim(id).await.unwrap();
    staging.pass_the_deadline(id).await;

    let held = staging.open(&upload_of(&bytes)).await;
    assert!(!is_new(&held));
    let held = session_of(held);
    assert_eq!((held.id, held.state), (id, SessionState::Claimed));

    staging.run_out_the_lease(id).await;
    let opened = staging.open(&upload_of(&bytes)).await;
    assert!(is_new(&opened));
    assert_eq!(staging.state(id).await, "expired");
    let cleared: bool = sqlx::query_scalar(
        "SELECT lease_id IS NULL AND leased_until IS NULL FROM upload.sessions WHERE id = $1",
    )
    .bind(id)
    .fetch_one(&staging.pool)
    .await
    .unwrap();
    assert!(cleared);
    staging.uploads.settle(&file.claim).await.unwrap();
    assert_eq!(staging.state(id).await, "expired");
}

#[sqlx::test]
async fn an_overdue_upload_counts_in_the_budget_until_it_is_cleaned(pool: PgPool) {
    let staging = staging(pool).await;
    let largest = declared(60 * MEGABYTE, [1; 32]);
    let id = staging.begun(1).await;
    staging.pass_the_deadline(id).await;

    let refused = staging.uploads.open(staging.owner, &largest).await;
    assert_eq!(conflict(&refused.err().unwrap()), "upload_budget");

    staging
        .run(
            "UPDATE upload.sessions SET state = 'expired', ended_at = now(), cleaned_at = now()
             WHERE id = $1",
            id,
        )
        .await;
    assert!(is_new(&staging.open(&largest).await));
}

#[sqlx::test]
async fn two_opens_of_the_same_file_at_once_share_one_session(pool: PgPool) {
    let staging = staging(pool).await;
    let upload = declared(100, [1; 32]);

    let (one, other) = tokio::join!(staging.open(&upload), staging.open(&upload));
    assert_ne!(is_new(&one), is_new(&other));
    let id = session_of(one).id;
    assert_eq!(id, session_of(other).id);

    staging.pass_the_deadline(id).await;
    let (one, other) = tokio::join!(staging.open(&upload), staging.open(&upload));
    assert_ne!(is_new(&one), is_new(&other));
    let renewed = session_of(one).id;
    assert_eq!(renewed, session_of(other).id);
    assert_ne!(renewed, id);
    assert_eq!(staging.state(id).await, "expired");
    assert_eq!(staging.sessions().await, 2);
}

#[sqlx::test]
async fn a_second_live_session_of_the_same_file_is_refused_by_the_table(pool: PgPool) {
    let staging = staging(pool).await;
    let id = session_of(staging.open(&declared(100, [1; 32])).await).id;

    let copy = sqlx::query(
        "INSERT INTO upload.sessions
           (id, company_id, user_id, purpose, target_key, size_bytes, sha256, part_size,
            parts_total, state, created_at, expires_at)
         SELECT $2, company_id, user_id, purpose, target_key, size_bytes, sha256, part_size,
                parts_total, state, created_at, expires_at
         FROM upload.sessions WHERE id = $1",
    )
    .bind(id)
    .bind(Uuid::now_v7())
    .execute(&staging.pool)
    .await
    .unwrap_err()
    .into_database_error()
    .unwrap();

    assert_eq!(copy.constraint(), Some("sessions_live_file_key"));
}

#[sqlx::test]
async fn an_open_waits_five_seconds_for_the_members_lock_and_answers_busy(pool: PgPool) {
    let staging = staging(pool).await;
    let mut other = staging.pool.begin().await.unwrap();
    sqlx::query("SELECT pg_advisory_xact_lock($1, hashtext($2::text))")
        .bind(OPEN_LOCK)
        .bind(staging.owner.user_id.to_string())
        .execute(&mut *other)
        .await
        .unwrap();

    let started = std::time::Instant::now();
    let refused = staging
        .uploads
        .open(staging.owner, &declared(100, [1; 32]))
        .await
        .err()
        .unwrap();

    assert!((5..60).contains(&started.elapsed().as_secs()));
    assert!(matches!(
        &refused,
        UseCaseError::Detailed(detail)
            if detail.status == DetailedStatus::ServiceUnavailable && detail.code == "busy"
    ));
    assert_eq!(staging.sessions().await, 0);
    other.rollback().await.unwrap();
    assert!(is_new(&staging.open(&declared(100, [1; 32])).await));
}

#[sqlx::test]
async fn a_member_has_a_hundred_megabytes_in_flight_across_companies(pool: PgPool) {
    let staging = staging(pool).await;
    let elsewhere = UploadOwner {
        company_id: Uuid::now_v7(),
        ..staging.owner
    };
    let first = session_of(staging.open(&declared(60 * MEGABYTE, [1; 32])).await).id;
    let last = declared(40 * MEGABYTE, [2; 32]);
    let above = declared(40 * MEGABYTE + 1, [3; 32]);
    staging
        .uploads
        .store_part(staging.owner, first, fake_part(1, b"one"))
        .await
        .unwrap();

    let refused = staging.uploads.open(elsewhere, &above).await;
    assert_eq!(conflict(&refused.err().unwrap()), "upload_budget");
    let opened = staging.uploads.open(elsewhere, &last).await.unwrap();
    assert!(is_new(&opened));
    let one_byte = declared(1, [4; 32]);
    let refused = staging.uploads.open(staging.owner, &one_byte).await;
    assert_eq!(conflict(&refused.err().unwrap()), "upload_budget");
    let someone_else = UploadOwner {
        user_id: Uuid::now_v7(),
        ..staging.owner
    };
    assert!(staging.uploads.open(someone_else, &above).await.is_ok());

    for ended in ["failed", "canceled", "expired"] {
        sqlx::query("UPDATE upload.sessions SET state = $2, ended_at = now() WHERE id = $1")
            .bind(first)
            .bind(ended)
            .execute(&staging.pool)
            .await
            .unwrap();
        let refused = staging.uploads.open(staging.owner, &one_byte).await;
        assert_eq!(
            conflict(&refused.err().unwrap()),
            "upload_budget",
            "{ended}"
        );
    }
    staging
        .run(
            "UPDATE upload.sessions
             SET state = 'settled', media_type = 'application/pdf', settled_at = now()
             WHERE id = $1",
            first,
        )
        .await;
    assert!(is_new(&staging.open(&one_byte).await));
}

#[sqlx::test]
async fn an_ended_upload_without_a_part_holds_no_room(pool: PgPool) {
    let staging = staging(pool).await;
    let largest = |fill| declared(60 * MEGABYTE, [fill; 32]);
    let refused = session_of(staging.open(&largest(1)).await).id;
    assert_eq!(staging.refusal_of(&largest(2)).await, Some("upload_budget"));

    staging
        .uploads
        .refuse_first_part(staging.owner, refused)
        .await
        .unwrap();

    assert_eq!(staging.refusal_of(&largest(2)).await, None);
}

#[sqlx::test]
async fn a_cancel_deletes_the_parts_and_frees_their_room_at_once(pool: PgPool) {
    let staging = staging(pool).await;
    let another = declared(60 * MEGABYTE, [2; 32]);
    let id = staging.begun(1).await;
    assert_eq!(staging.refusal_of(&another).await, Some("upload_budget"));

    staging.uploads.cancel(staging.owner, id).await.unwrap();

    assert!(staging.storage.keys().is_empty());
    assert_eq!(staging.refusal_of(&another).await, None);
    let deleted = staging.storage.deleted();
    staging.uploads.cancel(staging.owner, id).await.unwrap();
    assert_eq!(staging.storage.deleted(), deleted);
    let late = staging
        .uploads
        .store_part(staging.owner, id, fake_part(2, b"late"))
        .await;
    assert!(is_expired(&late.unwrap_err()));
    assert_eq!(staging.storage.keys(), [staging.key(id, 2)]);
    staging
        .run(
            "UPDATE upload.sessions SET ended_at = now() - interval '3 minutes' WHERE id = $1",
            id,
        )
        .await;
    assert_eq!(staging.sweep().await.unwrap().cleaned, 1);
    assert!(staging.storage.keys().is_empty());
}

#[sqlx::test]
async fn a_cancel_the_storage_fails_holds_the_room_until_another_or_the_sweep(pool: PgPool) {
    let staging = staging(pool).await;
    let another = declared(60 * MEGABYTE, [2; 32]);
    let id = staging.begun(1).await;
    staging.storage.fail_deletes(true);

    staging.uploads.cancel(staging.owner, id).await.unwrap();

    assert_eq!(staging.state(id).await, "canceled");
    assert_eq!(staging.storage.keys(), [staging.key(id, 1)]);
    assert_eq!(staging.refusal_of(&another).await, Some("upload_budget"));
    staging.storage.fail_deletes(false);
    staging.uploads.cancel(staging.owner, id).await.unwrap();
    assert!(staging.storage.keys().is_empty());
    assert_eq!(staging.refusal_of(&another).await, None);
}

#[sqlx::test]
async fn a_member_sees_the_live_uploads_of_the_company_and_the_room_of_all(pool: PgPool) {
    let staging = staging(pool).await;
    let begun = staging.begun(1).await;
    let small = declared(3 * MEGABYTE, [2; 32]);
    let untouched = session_of(staging.open(&small).await);
    let overdue = session_of(staging.open(&declared(4 * MEGABYTE, [3; 32])).await).id;
    staging.pass_the_deadline(overdue).await;
    let canceled = session_of(staging.open(&declared(5 * MEGABYTE, [4; 32])).await).id;
    staging
        .uploads
        .cancel(staging.owner, canceled)
        .await
        .unwrap();
    let elsewhere = UploadOwner {
        company_id: Uuid::now_v7(),
        ..staging.owner
    };
    let of_company = declared(7 * MEGABYTE, [5; 32]);
    let other = session_of(staging.uploads.open(elsewhere, &of_company).await.unwrap()).id;
    let someone_else = UploadOwner {
        user_id: Uuid::now_v7(),
        ..staging.owner
    };
    staging.uploads.open(someone_else, &small).await.unwrap();

    let (live, room) = staging.uploads.live(staging.owner).await.unwrap();

    let seen: Vec<_> = live
        .iter()
        .map(|upload| (upload.id, upload.size_bytes, upload.received_bytes))
        .collect();
    assert_eq!(
        seen,
        [(begun, 60 * MEGABYTE, 3), (untouched.id, 3 * MEGABYTE, 0),]
    );
    assert_eq!(live[1].expires_at, untouched.expires_at);
    let opened: DateTime<Utc> =
        sqlx::query_scalar("SELECT created_at FROM upload.sessions WHERE id = $1")
            .bind(untouched.id)
            .fetch_one(&staging.pool)
            .await
            .unwrap();
    assert_eq!(live[1].last_activity_at, opened);
    assert_eq!((room.here, room.elsewhere), (67 * MEGABYTE, 7 * MEGABYTE));
    let (live, room) = staging.uploads.live(elsewhere).await.unwrap();
    assert_eq!(
        live.iter().map(|upload| upload.id).collect::<Vec<_>>(),
        [other]
    );
    assert_eq!((room.here, room.elsewhere), (7 * MEGABYTE, 67 * MEGABYTE));
}

#[sqlx::test]
async fn opens_at_once_never_pass_the_hundred_megabytes_together(pool: PgPool) {
    let staging = staging(pool).await;
    let uploads: Vec<NewUpload> = (1..=4)
        .map(|fill| declared(40 * MEGABYTE, [fill; 32]))
        .collect();

    let opened =
        futures_util::future::join_all(uploads.iter().enumerate().map(|(index, upload)| {
            let owner = UploadOwner {
                company_id: if index % 2 == 0 {
                    staging.owner.company_id
                } else {
                    Uuid::now_v7()
                },
                ..staging.owner
            };
            staging.uploads.open(owner, upload)
        }))
        .await;

    assert_eq!(opened.iter().filter(|opened| opened.is_ok()).count(), 2);
    for refused in opened.into_iter().filter_map(Result::err) {
        assert_eq!(conflict(&refused), "upload_budget");
    }
    assert_eq!(staging.sessions().await, 2);
}

#[sqlx::test]
async fn a_member_opens_two_hundred_uploads_an_hour_and_a_resume_does_not_count(pool: PgPool) {
    let staging = staging(pool).await;
    for number in 1..=200 {
        staging.open(&declared(1, [number; 32])).await;
    }

    assert!(!is_new(&staging.open(&declared(1, [200; 32])).await));
    let refused = staging
        .uploads
        .open(staging.owner, &declared(1, [201; 32]))
        .await;
    assert_eq!(conflict(&refused.err().unwrap()), "too_many_requests");

    sqlx::query(
        "UPDATE upload.sessions SET created_at = now() - interval '61 minutes' WHERE sha256 = $1",
    )
    .bind(&[1_u8; 32][..])
    .execute(&staging.pool)
    .await
    .unwrap();
    assert!(is_new(&staging.open(&declared(1, [201; 32])).await));
}

#[sqlx::test]
async fn the_same_part_again_changes_nothing_and_another_content_fails_the_upload(pool: PgPool) {
    let staging = staging(pool).await;
    let id = session_of(staging.open(&declared(3 * MEGABYTE, [1; 32])).await).id;
    let store = |part| staging.uploads.store_part(staging.owner, id, part);
    store(fake_part(1, b"one")).await.unwrap();
    store(fake_part(1, b"one")).await.unwrap();
    assert_eq!(staging.state(id).await, "open");

    let refused = store(fake_part(1, b"two")).await.unwrap_err();

    assert_eq!(conflict(&refused), "conflict");
    assert_eq!(staging.state(id).await, "failed");
    assert!(is_expired(&store(fake_part(2, b"one")).await.unwrap_err()));
}

#[sqlx::test]
async fn two_contents_racing_for_a_part_fail_the_upload(pool: PgPool) {
    let staging = staging(pool).await;
    let id = session_of(staging.open(&declared(3 * MEGABYTE, [1; 32])).await).id;
    staging
        .uploads
        .store_part(staging.owner, id, fake_part(1, b"one"))
        .await
        .unwrap();

    let (one, other) = tokio::join!(
        staging
            .uploads
            .store_part(staging.owner, id, fake_part(2, b"two")),
        staging
            .uploads
            .store_part(staging.owner, id, fake_part(2, b"six")),
    );

    assert_ne!(one.is_ok(), other.is_ok());
    assert_eq!(conflict(&one.and(other).unwrap_err()), "conflict");
    assert_eq!(staging.state(id).await, "failed");
}

#[sqlx::test]
async fn a_part_with_other_content_never_changes_a_claimed_upload(pool: PgPool) {
    let staging = staging(pool).await;
    let bytes = pdf(100, 7);
    let id = staging.staged(&bytes).await;
    let file = staging.claim(id).await.unwrap();

    let refused = staging
        .uploads
        .store_part(staging.owner, id, fake_part(1, b"other"))
        .await
        .unwrap_err();

    assert_eq!(conflict(&refused), "conflict");
    assert_eq!(staging.state(id).await, "claimed");
    assert!(is_corrupt(&read(file).await.unwrap_err()));
    assert_eq!(staging.state(id).await, "failed");
}

#[sqlx::test]
async fn a_part_of_an_upload_that_ended_meanwhile_is_left_to_the_sweep(pool: PgPool) {
    let staging = staging(pool).await;
    let canceled = session_of(staging.open(&declared(100, [1; 32])).await).id;
    staging
        .uploads
        .cancel(staging.owner, canceled)
        .await
        .unwrap();
    let overdue = session_of(staging.open(&declared(100, [2; 32])).await).id;
    staging.pass_the_deadline(overdue).await;

    for (id, kept) in [(canceled, true), (overdue, true), (Uuid::now_v7(), false)] {
        let refused = staging
            .uploads
            .store_part(staging.owner, id, fake_part(1, b"late"))
            .await
            .unwrap_err();
        assert!(is_expired(&refused));
        let object = staging.storage.object(&staging.key(id, 1));
        assert_eq!(object.is_some(), kept);
        assert_eq!(staging.uploads.part_digest(id, 1).await.unwrap(), None);
    }
    sqlx::query(
        "UPDATE upload.sessions SET state = 'canceled', ended_at = now() - interval '3 minutes'",
    )
    .execute(&staging.pool)
    .await
    .unwrap();
    staging.sweep().await.unwrap();
    assert!(staging.storage.keys().is_empty());
}

async fn fail_commits_on(pool: &PgPool, table: &str, change: &str) {
    let trigger = format!(
        "CREATE FUNCTION upload.refuse() RETURNS trigger LANGUAGE plpgsql AS
           $$ BEGIN RAISE EXCEPTION 'refused at commit'; END $$;
         CREATE CONSTRAINT TRIGGER refuse AFTER {change} ON upload.{table}
           DEFERRABLE INITIALLY DEFERRED FOR EACH ROW EXECUTE FUNCTION upload.refuse();"
    );
    sqlx::raw_sql(sqlx::AssertSqlSafe(trigger))
        .execute(pool)
        .await
        .unwrap();
}

#[sqlx::test]
async fn a_failed_commit_leaves_the_object_and_the_same_part_is_sent_again(pool: PgPool) {
    let staging = staging(pool).await;
    let id = session_of(staging.open(&declared(100, [1; 32])).await).id;
    fail_commits_on(&staging.pool, "parts", "INSERT").await;

    let failed = staging
        .uploads
        .store_part(staging.owner, id, fake_part(1, b"one"))
        .await;

    assert!(matches!(failed, Err(UseCaseError::Repository(_))));
    assert!(staging.storage.object(&staging.key(id, 1)).is_some());
    assert_eq!(staging.uploads.part_digest(id, 1).await.unwrap(), None);
    assert_eq!(staging.state(id).await, "open");
    sqlx::raw_sql("DROP TRIGGER refuse ON upload.parts")
        .execute(&staging.pool)
        .await
        .unwrap();
    let again = staging
        .uploads
        .store_part(staging.owner, id, fake_part(1, b"one"))
        .await;
    assert!(again.is_ok());
}

#[sqlx::test]
async fn a_part_whose_upload_could_not_be_checked_is_kept_with_a_warning(pool: PgPool) {
    let staging = staging(pool).await;
    let id = session_of(staging.open(&declared(100, [1; 32])).await).id;
    staging.pool.close().await;
    let log = Log::default();
    let logging = log.start();

    let failed = staging
        .uploads
        .store_part(staging.owner, id, fake_part(1, b"one"))
        .await;

    drop(logging);
    assert!(matches!(failed, Err(UseCaseError::Repository(_))));
    assert!(staging.storage.object(&staging.key(id, 1)).is_some());
    let text = log.text();
    assert!(text.contains("could not tell whether a part's upload still exists"));
    assert!(!text.contains(&id.to_string()));
}

#[sqlx::test]
async fn a_failed_commit_after_a_conflict_leaves_the_other_requests_object(pool: PgPool) {
    let staging = staging(pool).await;
    let id = session_of(staging.open(&declared(3 * MEGABYTE, [1; 32])).await).id;
    let store = |part| staging.uploads.store_part(staging.owner, id, part);
    store(fake_part(1, b"one")).await.unwrap();
    fail_commits_on(&staging.pool, "sessions", "UPDATE").await;

    let failed = store(fake_part(1, b"two")).await;

    assert!(matches!(failed, Err(UseCaseError::Repository(_))));
    assert!(staging.storage.object(&staging.key(id, 1)).is_some());
}

#[sqlx::test]
async fn a_storage_failure_records_no_part(pool: PgPool) {
    let staging = staging(pool).await;
    let id = session_of(staging.open(&declared(100, [1; 32])).await).id;
    staging.storage.fail_puts(true);

    let failed = staging
        .uploads
        .store_part(staging.owner, id, fake_part(1, b"one"))
        .await;

    assert!(matches!(failed, Err(UseCaseError::Gateway { .. })));
    assert_eq!(staging.uploads.part_digest(id, 1).await.unwrap(), None);
}

#[sqlx::test]
async fn a_refused_first_part_ends_only_an_upload_without_one(pool: PgPool) {
    let staging = staging(pool).await;
    let id = session_of(staging.open(&declared(2 * MEGABYTE, [1; 32])).await).id;
    let stranger = UploadOwner {
        user_id: Uuid::now_v7(),
        ..staging.owner
    };
    staging
        .uploads
        .refuse_first_part(stranger, id)
        .await
        .unwrap();
    assert_eq!(staging.state(id).await, "open");
    staging
        .uploads
        .store_part(staging.owner, id, fake_part(1, b"one"))
        .await
        .unwrap();
    staging
        .uploads
        .refuse_first_part(staging.owner, id)
        .await
        .unwrap();
    assert_eq!(staging.state(id).await, "open");

    let other = session_of(staging.open(&declared(2 * MEGABYTE, [2; 32])).await).id;
    staging
        .uploads
        .refuse_first_part(staging.owner, other)
        .await
        .unwrap();
    assert_eq!(staging.state(other).await, "failed");
}

#[sqlx::test]
async fn a_claimed_file_is_the_file_sent_and_settles_once(pool: PgPool) {
    let staging = staging(pool).await;
    let bytes = pdf(2 * MEGABYTE + 5, 7);
    let id = staging.staged(&bytes).await;

    let file = staging.claim(id).await.unwrap();

    assert_eq!(file.size_bytes, bytes.len() as u64);
    assert_eq!(file.sha256, digest(&bytes));
    assert_eq!(file.media_type, MediaType::Pdf);
    assert_eq!(file.claim.upload_id, id);
    let minutes: f64 = sqlx::query_scalar(
        "SELECT (extract(epoch FROM leased_until - now()) / 60)::float8
         FROM upload.sessions WHERE id = $1",
    )
    .bind(id)
    .fetch_one(&staging.pool)
    .await
    .unwrap();
    assert!((14.0..=15.0).contains(&minutes));
    let claim = file.claim;
    assert!(read(file).await.unwrap() == bytes);
    staging.uploads.settle(&claim).await.unwrap();
    assert_eq!(staging.state(id).await, "settled");
    assert!(is_expired(&staging.claim(id).await.unwrap_err()));
    staging.uploads.release(&claim).await.unwrap();
    assert_eq!(staging.state(id).await, "settled");
}

#[sqlx::test]
async fn only_its_member_company_purpose_and_target_claim_an_upload(pool: PgPool) {
    let staging = staging(pool).await;
    let id = staging.staged(&pdf(100, 7)).await;
    let (user_id, company_id) = (staging.owner.user_id, staging.owner.company_id);

    for actor in [
        member(Uuid::now_v7(), company_id),
        member(user_id, Uuid::now_v7()),
    ] {
        let refused = staging.uploads.claim(&actor, id, PURPOSE, &TARGET).await;
        assert!(is_not_found(&refused.unwrap_err()));
        let owner = UploadOwner::of(&actor).unwrap();
        assert!(staging.uploads.find(owner, id).await.unwrap().is_none());
        assert!(matches!(
            staging.uploads.cancel(owner, id).await,
            Err(UseCaseError::NotFound(_))
        ));
        let part = staging
            .uploads
            .store_part(owner, id, fake_part(1, b"other"))
            .await;
        assert!(is_expired(&part.unwrap_err()));
    }
    assert!(is_not_found(
        &staging.claim(Uuid::now_v7()).await.unwrap_err()
    ));
    for refused in [
        staging
            .uploads
            .claim(&staging.actor, id, UploadPurpose::FinanceDocument, &TARGET)
            .await,
        staging
            .uploads
            .claim(&staging.actor, id, PURPOSE, &UploadTargetKey([2; 32]))
            .await,
    ] {
        assert!(is_other_target(&refused.unwrap_err()));
    }
    for actor in [
        staging
            .actor
            .clone()
            .with_assistant_connection(Uuid::now_v7()),
        Actor::integration(None, Uuid::now_v7(), company_id, BTreeSet::new()),
        Actor::system(None, company_id),
    ] {
        assert!(matches!(
            staging.uploads.claim(&actor, id, PURPOSE, &TARGET).await,
            Err(UseCaseError::Forbidden("user"))
        ));
    }
    assert_eq!(staging.state(id).await, "complete");
}

#[sqlx::test]
async fn a_claim_answers_why_it_is_refused(pool: PgPool) {
    let staging = staging(pool).await;
    let open = session_of(staging.open(&declared(100, [1; 32])).await).id;
    assert_eq!(
        conflict(&staging.claim(open).await.unwrap_err()),
        "upload_incomplete"
    );
    staging.pass_the_deadline(open).await;
    assert!(is_expired(&staging.claim(open).await.unwrap_err()));

    let id = staging.staged(&pdf(100, 7)).await;
    let _file = staging.claim(id).await.unwrap();
    assert_eq!(
        conflict(&staging.claim(id).await.unwrap_err()),
        "upload_in_use"
    );
    for state in ["settled", "expired", "canceled", "failed"] {
        sqlx::query(
            "UPDATE upload.sessions
             SET state = $2, ended_at = now(), lease_id = NULL, leased_until = NULL WHERE id = $1",
        )
        .bind(id)
        .bind(state)
        .execute(&staging.pool)
        .await
        .unwrap();
        assert!(is_expired(&staging.claim(id).await.unwrap_err()), "{state}");
    }
}

#[sqlx::test]
async fn an_overdue_upload_is_not_claimed_before_the_sweep(pool: PgPool) {
    let staging = staging(pool).await;
    let id = staging.staged(&pdf(100, 7)).await;
    staging.pass_the_deadline(id).await;

    assert!(is_expired(&staging.claim(id).await.unwrap_err()));
    assert_eq!(staging.state(id).await, "complete");

    let other = staging.staged(&pdf(100, 8)).await;
    let _file = staging.claim(other).await.unwrap();
    staging.pass_the_deadline(other).await;
    assert_eq!(
        conflict(&staging.claim(other).await.unwrap_err()),
        "upload_in_use"
    );
    staging.run_out_the_lease(other).await;
    assert!(is_expired(&staging.claim(other).await.unwrap_err()));
}

#[sqlx::test]
async fn of_two_claims_at_once_one_wins(pool: PgPool) {
    let staging = staging(pool).await;
    for fill in 0..10 {
        let id = staging.staged(&pdf(100, fill)).await;

        let claims = futures_util::future::join_all((0..4).map(|_| staging.claim(id))).await;

        assert_eq!(claims.iter().filter(|claim| claim.is_ok()).count(), 1);
        for refused in claims.into_iter().filter_map(Result::err) {
            assert_eq!(conflict(&refused), "upload_in_use");
        }
    }
}

#[sqlx::test]
async fn a_claim_and_the_sweep_at_once_leave_one_winner(pool: PgPool) {
    let staging = staging(pool).await;
    for fill in 0..10 {
        let id = staging.staged(&pdf(100, fill)).await;
        staging
            .run(
                "UPDATE upload.sessions SET expires_at = now() + interval '3 milliseconds'
                 WHERE id = $1",
                id,
            )
            .await;

        let (claim, swept) = tokio::join!(staging.claim(id), async {
            tokio::time::sleep(std::time::Duration::from_millis(3)).await;
            staging.sweep().await
        });

        swept.unwrap();
        let state = staging.state(id).await;
        match claim {
            Ok(_) => assert_eq!(state, "claimed"),
            Err(refused) => {
                assert!(is_expired(&refused));
                assert_eq!(state, "expired");
            }
        }
    }
}

#[sqlx::test]
async fn a_claim_waiting_for_the_expiry_of_its_row_is_refused(pool: PgPool) {
    let staging = staging(pool).await;
    let id = staging.staged(&pdf(100, 7)).await;
    let mut sweeping = staging.pool.begin().await.unwrap();
    sqlx::query("UPDATE upload.sessions SET state = 'expired', ended_at = now() WHERE id = $1")
        .bind(id)
        .execute(&mut *sweeping)
        .await
        .unwrap();

    let (claim, ()) = tokio::join!(staging.claim(id), async {
        tokio::time::sleep(std::time::Duration::from_millis(200)).await;
        sweeping.commit().await.unwrap();
    });

    assert!(is_expired(&claim.unwrap_err()));
}

#[sqlx::test]
async fn a_lost_lease_neither_settles_releases_nor_fails(pool: PgPool) {
    let staging = staging(pool).await;
    let id = staging.staged(&pdf(100, 7)).await;
    let first = staging.claim(id).await.unwrap().claim;
    staging.run_out_the_lease(id).await;
    let second = staging.claim(id).await.unwrap().claim;
    assert!(first.lease_id != second.lease_id);
    let log = Log::default();
    let logging = log.start();

    staging.uploads.settle(&first).await.unwrap();
    staging.uploads.release(&first).await.unwrap();
    staging.uploads.fail_claim(&first).await;

    drop(logging);
    let text = log.text();
    for warning in ["a settled upload had", "a released upload had"] {
        assert_eq!(text.matches(warning).count(), 1, "{text}");
    }
    for hidden in [id, first.lease_id, second.lease_id] {
        assert!(!text.contains(&hidden.to_string()));
    }

    assert_eq!(staging.state(id).await, "claimed");
    staging.uploads.release(&second).await.unwrap();
    assert_eq!(staging.state(id).await, "complete");
    assert!(staging.claim(id).await.is_ok());
}

async fn on_claim(pool: &PgPool, body: &str, level: &str) {
    let trigger = format!(
        "CREATE FUNCTION upload.meddle() RETURNS trigger LANGUAGE plpgsql AS $$ {body} $$;
         CREATE TRIGGER meddle {level} EXECUTE FUNCTION upload.meddle();"
    );
    sqlx::raw_sql(sqlx::AssertSqlSafe(trigger))
        .execute(pool)
        .await
        .unwrap();
}

#[sqlx::test]
async fn an_upload_released_between_the_claim_and_its_reason_is_claimed_again(pool: PgPool) {
    let staging = staging(pool).await;
    let id = staging.staged(&pdf(100, 7)).await;
    let first = staging.claim(id).await.unwrap().claim;
    on_claim(
        &staging.pool,
        "BEGIN
           IF pg_trigger_depth() = 1 THEN
             UPDATE upload.sessions SET state = 'complete', lease_id = NULL, leased_until = NULL
             WHERE state = 'claimed' AND created_at = expires_at - interval '24 hours'
               AND NOT EXISTS (SELECT 1 FROM upload.inbox);
             INSERT INTO upload.inbox (event_id, subscriber)
             VALUES (gen_random_uuid(), 'released');
           END IF;
           RETURN NULL;
         END",
        "AFTER UPDATE ON upload.sessions FOR EACH STATEMENT",
    )
    .await;

    let second = staging.claim(id).await.unwrap().claim;

    assert!(first.lease_id != second.lease_id);
    assert_eq!(staging.state(id).await, "claimed");
}

#[sqlx::test]
async fn an_upload_lost_twice_while_it_looks_free_is_in_use(pool: PgPool) {
    let staging = staging(pool).await;
    let id = staging.staged(&pdf(100, 7)).await;
    sqlx::query("CREATE SEQUENCE upload.tries")
        .execute(&staging.pool)
        .await
        .unwrap();
    on_claim(
        &staging.pool,
        "BEGIN PERFORM nextval('upload.tries'); RETURN NULL; END",
        "BEFORE UPDATE ON upload.sessions FOR EACH ROW",
    )
    .await;

    let refused = staging.claim(id).await.unwrap_err();

    assert_eq!(conflict(&refused), "upload_in_use");
    let tries: i64 = sqlx::query_scalar("SELECT last_value FROM upload.tries")
        .fetch_one(&staging.pool)
        .await
        .unwrap();
    assert_eq!(tries, 2);
}

#[sqlx::test]
async fn a_body_that_is_not_the_declared_file_ends_corrupt_and_fails_the_upload(pool: PgPool) {
    let staging = staging(pool).await;
    let bytes = pdf(MEGABYTE + 10, 7);
    let mut changed = bytes[MEGABYTE as usize..].to_vec();
    changed[3] ^= 1;
    let mut longer = changed.clone();
    longer.push(0);
    let tampered: BTreeMap<&str, Option<Vec<u8>>> = BTreeMap::from([
        ("changed", Some(changed.clone())),
        ("longer", Some(longer)),
        ("shorter", Some(changed[..5].to_vec())),
        ("missing", None),
    ]);

    for (case, content) in tampered {
        let id = staging.staged(&bytes).await;
        let key = staging.key(id, 2);
        match content {
            Some(content) => staging.storage.insert(&key, &content),
            None => staging.storage.delete(&key).await.unwrap(),
        }
        let file = staging.claim(id).await.unwrap();
        let claim = file.claim;

        assert!(is_corrupt(&read(file).await.unwrap_err()), "{case}");

        assert_eq!(staging.state(id).await, "failed", "{case}");
        staging.uploads.release(&claim).await.unwrap();
        staging.uploads.settle(&claim).await.unwrap();
        assert_eq!(staging.state(id).await, "failed", "{case}");
        assert!(is_expired(&staging.claim(id).await.unwrap_err()));
    }
}

#[sqlx::test]
async fn a_wrong_declared_digest_is_corrupt(pool: PgPool) {
    let staging = staging(pool).await;
    let bytes = pdf(100, 7);
    let id = session_of(staging.open(&declared(100, [9; 32])).await).id;
    staging
        .uploads
        .store_part(staging.owner, id, part_of(&bytes, 1))
        .await
        .unwrap();

    let file = staging.claim(id).await.unwrap();

    assert!(is_corrupt(&read(file).await.unwrap_err()));
    assert_eq!(staging.state(id).await, "failed");
}

#[sqlx::test]
async fn a_storage_failure_while_reading_leaves_the_claim_to_be_released(pool: PgPool) {
    let staging = staging(pool).await;
    let bytes = pdf(100, 7);
    let id = staging.staged(&bytes).await;
    let file = staging.claim(id).await.unwrap();
    let claim = file.claim;
    staging.storage.fail_gets(true);

    assert!(matches!(
        read(file).await,
        Err(UseCaseError::Gateway { .. })
    ));

    assert_eq!(staging.state(id).await, "claimed");
    staging.uploads.release(&claim).await.unwrap();
    staging.storage.fail_gets(false);
    assert!(read(staging.claim(id).await.unwrap()).await.unwrap() == bytes);
}

#[sqlx::test]
async fn a_cancel_ends_an_open_or_complete_upload_and_not_a_claimed_one(pool: PgPool) {
    let staging = staging(pool).await;
    let open = session_of(staging.open(&declared(100, [1; 32])).await).id;
    let complete = staging.staged(&pdf(100, 7)).await;
    for id in [open, complete, open] {
        staging.uploads.cancel(staging.owner, id).await.unwrap();
        assert_eq!(staging.state(id).await, "canceled");
    }
    assert!(staging.storage.keys().is_empty());

    let claimed = staging.staged(&pdf(100, 8)).await;
    let _file = staging.claim(claimed).await.unwrap();
    let refused = staging.uploads.cancel(staging.owner, claimed).await;
    assert_eq!(conflict(&refused.unwrap_err()), "upload_in_use");
    assert_eq!(staging.state(claimed).await, "claimed");
    assert_eq!(staging.storage.keys(), [staging.key(claimed, 1)]);
}

#[derive(Clone, Default)]
struct Log(Arc<std::sync::Mutex<Vec<u8>>>);

impl Log {
    fn start(&self) -> tracing::subscriber::DefaultGuard {
        let writer = self.clone();
        tracing::subscriber::set_default(
            tracing_subscriber::fmt()
                .with_max_level(tracing::Level::TRACE)
                .with_writer(move || writer.clone())
                .finish(),
        )
    }

    fn text(&self) -> String {
        String::from_utf8(self.0.lock().unwrap().clone()).unwrap()
    }
}

impl std::io::Write for Log {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

#[sqlx::test]
async fn neither_the_upload_nor_the_lease_id_reaches_the_log(pool: PgPool) {
    let staging = staging(pool).await;
    let log = Log::default();
    let _logging = log.start();

    let bytes = pdf(100, 7);
    let id = staging.staged(&bytes).await;
    let file = staging.claim(id).await.unwrap();
    let claim = file.claim;
    tracing::info!(file = ?file, claim = ?claim, "the log is on");
    staging.storage.insert(&staging.key(id, 1), b"corrupt");
    let corrupt = read(file).await.unwrap_err();
    tracing::info!(error = %corrupt, debug = ?corrupt, "refused");
    let ended = staging.begun(1).await;
    staging.storage.fail_deletes(true);
    staging.uploads.cancel(staging.owner, ended).await.unwrap();
    let late = staging
        .uploads
        .store_part(staging.owner, ended, fake_part(1, b"late"))
        .await;
    assert!(is_expired(&late.unwrap_err()));
    let unknown = Uuid::now_v7();
    let gone = staging
        .uploads
        .store_part(staging.owner, unknown, fake_part(1, b"gone"))
        .await;
    assert!(is_expired(&gone.unwrap_err()));
    staging
        .run(
            "UPDATE upload.sessions SET ended_at = now() - interval '3 minutes' WHERE id = $1",
            id,
        )
        .await;
    staging.sweep().await.unwrap();

    let log = log.text();
    assert!(log.contains("the log is on"));
    assert!(log.contains("the parts of a canceled upload were left to the sweep"));
    assert!(log.contains("a part of an upload that no longer exists was not deleted"));
    assert!(log.contains("the parts of an ended upload were not deleted"));
    for hidden in [id, claim.lease_id, ended, unknown] {
        assert!(!log.contains(&hidden.to_string()));
        assert!(!log.contains(&hidden.simple().to_string()));
    }
}

#[test]
fn the_fake_never_reaches_the_binary() {
    fn sources(folder: &std::path::Path, found: &mut Vec<std::path::PathBuf>) {
        for entry in std::fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                sources(&path, found);
            } else if path.extension().is_some_and(|extension| extension == "rs") {
                found.push(path);
            }
        }
    }
    let mut found = Vec::new();
    sources(
        &std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src"),
        &mut found,
    );
    assert!(found.len() > 100);
    for path in found {
        if path.ends_with("gateways/staged_uploads/tests.rs") {
            continue;
        }
        let source = std::fs::read_to_string(&path).unwrap();
        assert!(!source.contains("InMemoryStagedUploads"), "{path:?}");
    }
}
