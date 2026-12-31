//! A staged object whose save answers an error goes only when the database has no record of it.
use std::time::Duration;

use super::lost_answers::{Lost, LostAnswers};
use super::*;
use crate::application::usecases::import::jobs::release_pending;
use crate::enterprise::entities::invoice_import::object_key;

fn losing(world: &World, answers: &[Lost], check_fails: bool) -> World {
    let deps = &world.deps;
    World {
        pool: world.pool.clone(),
        company_id: world.company_id,
        actor: world.actor.clone(),
        storage: world.storage.clone(),
        keys: world.keys.clone(),
        deps: Arc::new(ImportDeps {
            imports: Arc::new(LostAnswers::new(deps.imports.clone(), answers, check_fails)),
            invoices: deps.invoices.clone(),
            storage: deps.storage.clone(),
            reader: deps.reader.clone(),
            companies: deps.companies.clone(),
            partners: deps.partners.clone(),
            finance: deps.finance.clone(),
            documents: deps.documents.clone(),
            keys: deps.keys.clone(),
        }),
    }
}

async fn staged_zip(world: &World) -> Uuid {
    let id = world.batch().await;
    let archive = zip_of(&[("a.xml", received_xml(81).1), ("b.xml", received_xml(82).1)]);
    world.upload(id, "notas.zip", archive).await.unwrap();
    id
}

async fn xml_keys(world: &World) -> Vec<String> {
    let mut keys: Vec<String> = sqlx::query_scalar(
        "SELECT 'fiscal/' || company_id || '/' || id FROM fiscal.invoice_import_files
         WHERE media = 'xml'",
    )
    .fetch_all(&world.pool)
    .await
    .unwrap();
    keys.sort();
    keys
}

fn has_all(world: &World, keys: &[String]) -> bool {
    let stored = world.storage.keys();
    keys.iter().all(|key| stored.contains(key))
}

#[sqlx::test(migrations = false)]
async fn an_upload_saved_with_a_lost_answer_keeps_its_file(pool: PgPool) {
    let world = world(&pool).await;
    let id = world.batch().await;
    let (_, bytes) = received_xml(80);

    let answer = losing(&world, &[Lost::Saved], false)
        .upload(id, "n.xml", bytes.clone())
        .await;

    assert!(answer.is_err());
    let keys = xml_keys(&world).await;
    assert_eq!(keys.len(), 1);
    assert_eq!(world.storage.keys(), keys);
    let (again, _) = world.upload(id, "n.xml", bytes).await.unwrap();
    assert_eq!(again, UploadAnswer::SameBytes);
    assert_eq!(world.storage.keys(), keys);
}

#[sqlx::test(migrations = false)]
async fn an_upload_that_was_not_saved_leaves_no_file(pool: PgPool) {
    let world = world(&pool).await;
    let id = world.batch().await;

    let answer = losing(&world, &[Lost::NotSaved], false)
        .upload(id, "n.xml", received_xml(80).1)
        .await;

    assert!(answer.is_err());
    assert!(xml_keys(&world).await.is_empty());
    assert!(world.storage.keys().is_empty());
}

#[sqlx::test(migrations = false)]
async fn an_upload_that_cannot_be_confirmed_keeps_its_file(pool: PgPool) {
    let world = world(&pool).await;
    let id = world.batch().await;

    let answer = losing(&world, &[Lost::NotSaved], true)
        .upload(id, "n.xml", received_xml(80).1)
        .await;

    assert!(answer.is_err());
    assert_eq!(world.storage.keys().len(), 1);
}

#[sqlx::test(migrations = false)]
async fn an_expansion_saved_with_a_lost_answer_keeps_its_files(pool: PgPool) {
    let world = world(&pool).await;
    staged_zip(&world).await;

    let expanded = expand_zips(&losing(&world, &[Lost::Saved], false).deps).await;

    assert_eq!(expanded.unwrap(), 0);
    let keys = xml_keys(&world).await;
    assert_eq!(keys.len(), 2);
    assert!(has_all(&world, &keys));
    release_pending(&world.deps).await.unwrap();
    assert!(has_all(&world, &keys));
    assert_eq!(world.storage.keys().len(), 2);
}

#[sqlx::test(migrations = false)]
async fn a_saved_expansion_keeps_its_files_when_the_cleanup_fails_too(pool: PgPool) {
    let world = world(&pool).await;
    staged_zip(&world).await;

    expand_zips(&losing(&world, &[Lost::Saved, Lost::NotSaved], false).deps)
        .await
        .unwrap();

    let keys = xml_keys(&world).await;
    assert_eq!(keys.len(), 2);
    assert!(has_all(&world, &keys));
}

#[sqlx::test(migrations = false)]
async fn an_expansion_that_was_not_saved_leaves_only_the_zip(pool: PgPool) {
    let world = world(&pool).await;
    staged_zip(&world).await;
    let before = world.storage.keys();

    for answers in [&[Lost::NotSaved][..], &[Lost::NotSaved, Lost::NotSaved]] {
        expand_zips(&losing(&world, answers, false).deps)
            .await
            .unwrap();

        assert!(xml_keys(&world).await.is_empty());
        assert_eq!(world.storage.keys(), before);
        sqlx::query(
            "UPDATE fiscal.invoice_import_files SET created_at = created_at - interval '1 hour'",
        )
        .execute(&pool)
        .await
        .unwrap();
    }
}

#[sqlx::test(migrations = false)]
async fn a_cleanup_saved_with_a_lost_answer_is_finished_by_the_job(pool: PgPool) {
    let world = world(&pool).await;
    staged_zip(&world).await;
    let before = world.storage.keys();

    expand_zips(&losing(&world, &[Lost::NotSaved, Lost::Saved], false).deps)
        .await
        .unwrap();

    assert_eq!(world.storage.keys().len(), 3);
    assert_eq!(release_pending(&world.deps).await.unwrap(), 2);
    assert_eq!(world.storage.keys(), before);
}

#[sqlx::test(migrations = false)]
async fn an_expansion_that_cannot_be_confirmed_keeps_its_files(pool: PgPool) {
    let world = world(&pool).await;
    staged_zip(&world).await;

    expand_zips(&losing(&world, &[Lost::NotSaved, Lost::NotSaved], true).deps)
        .await
        .unwrap();

    assert_eq!(world.storage.keys().len(), 3);
}

#[sqlx::test(migrations = false)]
async fn a_commit_in_progress_is_waited_for_before_its_file_is_judged(pool: PgPool) {
    let world = world(&pool).await;
    let id = world.batch().await;
    for commits in [true, false] {
        let file_id = Uuid::now_v7();
        let key = object_key(world.company_id, file_id);
        let mut saving = pool.begin().await.unwrap();
        sqlx::query("SELECT 1 FROM fiscal.invoice_imports WHERE id = $1 FOR UPDATE")
            .bind(id)
            .execute(&mut *saving)
            .await
            .unwrap();
        sqlx::query(
            "INSERT INTO fiscal.pending_object_deletions
               (storage_key, company_id, reason, import_id, created_at)
             VALUES ($1, $2, 'batch_expiry', $3, now())",
        )
        .bind(&key)
        .bind(world.company_id)
        .bind(id)
        .execute(&mut *saving)
        .await
        .unwrap();
        let (imports, company_id, asked) =
            (world.deps.imports.clone(), world.company_id, key.clone());
        let check =
            tokio::spawn(async move { imports.unrecorded_objects(company_id, id, &[asked]).await });
        tokio::time::sleep(Duration::from_millis(300)).await;
        assert!(!check.is_finished());

        if commits {
            saving.commit().await.unwrap();
        } else {
            saving.rollback().await.unwrap();
        }

        let expected = if commits { Vec::new() } else { vec![key] };
        assert_eq!(check.await.unwrap().unwrap(), expected);
    }
}

#[sqlx::test(migrations = false)]
async fn a_save_that_outlasts_the_wait_answers_unknown(pool: PgPool) {
    let world = world(&pool).await;
    let id = world.batch().await;
    let mut saving = pool.begin().await.unwrap();
    sqlx::query("SELECT 1 FROM fiscal.invoice_imports WHERE id = $1 FOR UPDATE")
        .bind(id)
        .execute(&mut *saving)
        .await
        .unwrap();

    let checked = world
        .deps
        .imports
        .unrecorded_objects(world.company_id, id, &["fiscal/a/b".to_string()])
        .await;

    assert!(checked.is_err());
}

async fn until(mut met: impl AsyncFnMut() -> bool) {
    for _ in 0..500 {
        if met().await {
            return;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    panic!("the condition was not met in time");
}

fn uploading(world: &World, id: Uuid, key: Option<Uuid>) -> tokio::task::JoinHandle<()> {
    let world = losing(world, &[], false);
    tokio::spawn(async move {
        let _ = world
            .upload_keyed(id, "n.xml", received_xml(83).1, key)
            .await;
    })
}

#[sqlx::test(migrations = false)]
async fn an_error_before_the_save_leaves_no_file(pool: PgPool) {
    let world = world(&pool).await;
    let id = world.batch().await;
    sqlx::query("ALTER TABLE fiscal.invoice_import_idempotency RENAME TO unavailable")
        .execute(&pool)
        .await
        .unwrap();

    let answer = world
        .upload_keyed(id, "n.xml", received_xml(83).1, Some(Uuid::now_v7()))
        .await;

    assert!(answer.is_err());
    until(async || world.storage.keys().is_empty()).await;
}

#[sqlx::test(migrations = false)]
async fn an_analysis_that_fails_leaves_no_file(pool: PgPool) {
    let mut world = world(&pool).await;
    let id = world.batch().await;
    world.deps = losing(&world, &[], false).deps;
    Arc::get_mut(&mut world.deps).unwrap().documents =
        Arc::new(FakeDocumentDirectory::default().failing_for(world.company_id));

    let answer = world.upload(id, "n.xml", received_xml(83).1).await;

    assert!(answer.is_err());
    until(async || world.storage.keys().is_empty()).await;
}

#[sqlx::test(migrations = false)]
async fn a_request_interrupted_before_the_save_leaves_no_file(pool: PgPool) {
    let world = world(&pool).await;
    let id = world.batch().await;
    let mut admin = pool.begin().await.unwrap();
    sqlx::query("LOCK TABLE fiscal.invoice_import_idempotency IN ACCESS EXCLUSIVE MODE")
        .execute(&mut *admin)
        .await
        .unwrap();
    let request = uploading(&world, id, Some(Uuid::now_v7()));
    until(async || world.storage.keys().len() == 1).await;

    request.abort();

    until(async || world.storage.keys().is_empty()).await;
    admin.rollback().await.unwrap();
    assert!(xml_keys(&world).await.is_empty());
}

/// Holds the COMMIT of a new row until the advisory lock is free; then it is saved or refused.
async fn gate_commits(pool: &PgPool, refused: bool) {
    let end = if refused {
        "RAISE EXCEPTION 'refused';"
    } else {
        "RETURN NULL;"
    };
    sqlx::raw_sql(sqlx::AssertSqlSafe(format!(
        "CREATE FUNCTION public.gate_commit() RETURNS trigger LANGUAGE plpgsql AS
         $$ BEGIN PERFORM pg_advisory_xact_lock(4021); {end} END $$;
         CREATE CONSTRAINT TRIGGER gate_commit AFTER INSERT ON fiscal.invoice_import_files
         DEFERRABLE INITIALLY DEFERRED FOR EACH ROW EXECUTE FUNCTION public.gate_commit();"
    )))
    .execute(pool)
    .await
    .unwrap();
}

async fn interrupted_in_the_commit(world: &World, refused: bool) {
    let id = world.batch().await;
    gate_commits(&world.pool, refused).await;
    let mut admin = world.pool.begin().await.unwrap();
    sqlx::query("SELECT pg_advisory_xact_lock(4021)")
        .execute(&mut *admin)
        .await
        .unwrap();
    let request = uploading(world, id, None);
    until(async || {
        world
            .scalar(
                "SELECT count(*) FROM pg_locks
                 WHERE locktype = 'advisory' AND objid = 4021 AND NOT granted
                   AND database = (SELECT oid FROM pg_database WHERE datname = current_database())",
            )
            .await
            == 1
    })
    .await;

    request.abort();
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(world.storage.keys().len(), 1);
    admin.rollback().await.unwrap();
}

#[sqlx::test(migrations = false)]
async fn a_request_interrupted_in_its_commit_keeps_the_saved_file(pool: PgPool) {
    let world = world(&pool).await;

    interrupted_in_the_commit(&world, false).await;

    until(async || xml_keys(&world).await.len() == 1).await;
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert_eq!(world.storage.keys(), xml_keys(&world).await);
}

#[sqlx::test(migrations = false)]
async fn a_request_interrupted_in_a_refused_commit_leaves_no_file(pool: PgPool) {
    let world = world(&pool).await;

    interrupted_in_the_commit(&world, true).await;

    until(async || world.storage.keys().is_empty()).await;
    assert!(xml_keys(&world).await.is_empty());
}
