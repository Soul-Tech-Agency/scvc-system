use std::time::Duration;

use chrono::Utc;
use shared_kernel::events::{ActionPerformed, EventEnvelope, InboxEntry, PrintImageDeleted};
use shared_kernel::print_image::{ImagePurpose, PrintFormat};
use shared_kernel::{Actor, CONTENTION, PageRequest, RepositoryError};
use sqlx::PgPool;
use uuid::Uuid;

use super::image_repository::PgImageRepository;
use super::issued_form_repository::PgIssuedFormRepository;
use super::template_repository::PgTemplateRepository;
use super::template_repository_tests::stored_hash;
use crate::application::repositories::image_repository::{Added, Deletion, ImageRepository};
use crate::application::repositories::issued_form_repository::IssuedFormRepository;
use crate::application::repositories::template_repository::{
    Publication, TemplateRepository, Written,
};
use crate::enterprise::entities::template::{Template, TemplateName, TemplateVersion};
use crate::enterprise::entities::template_image::{ImageName, TemplateImage};
use crate::enterprise::services::fixtures::designed;
use crate::enterprise::value_objects::document_definition::{BodyBlock, DocumentDefinition};
use crate::enterprise::value_objects::document_design::HeaderLogo;
use crate::enterprise::value_objects::template_kind::TemplateKind;

const LOCK: &str =
    "SELECT pg_advisory_xact_lock(hashtextextended('printable_forms.logos:' || $1::text, 0))";

async fn repository(pool: &PgPool) -> PgImageRepository {
    let mut outbox = sqlx::migrate!("../../app/migrations");
    outbox.dangerous_set_table_name("outbox._sqlx_migrations");
    outbox.create_schema("outbox");
    outbox.run(pool).await.unwrap();
    crate::migrate(pool).await.unwrap();
    PgImageRepository::new(pool.clone())
}

fn company() -> Uuid {
    Uuid::from_u128(0xC0)
}

fn other_company() -> Uuid {
    Uuid::from_u128(0xC1)
}

fn image(company_id: Uuid, name: &str) -> TemplateImage {
    TemplateImage {
        id: Uuid::now_v7(),
        company_id,
        file_id: Uuid::now_v7(),
        name: ImageName::new(name).unwrap(),
        purpose: ImagePurpose::Image,
        format: PrintFormat::Jpeg,
        width_px: 1_600,
        height_px: 900,
        size_bytes: 1_234,
        sha256: vec![7; 32],
        uploaded_by: Uuid::from_u128(0xA0),
        uploaded_at: Utc::now(),
    }
}

fn action(image: &TemplateImage) -> ActionPerformed {
    ActionPerformed::new(
        &Actor::system(None, image.company_id),
        "printable_forms.image.upload",
        "template_image",
        image.id,
    )
}

async fn add(
    repository: &PgImageRepository,
    image: &TemplateImage,
) -> Result<Added, RepositoryError> {
    repository.add(image, &action(image)).await
}

async fn fill(pool: &PgPool, company_id: Uuid, images: i32) {
    sqlx::query(
        "INSERT INTO printable_forms.logos
           (id, company_id, file_id, media_type, width_px, height_px, size_bytes, sha256,
            uploaded_by, uploaded_at, name, purpose)
         SELECT gen_random_uuid(), $1, gen_random_uuid(), 'image/png', 1, 1, 1,
                decode(repeat('00', 32), 'hex'), $1, now(), 'Imagem ' || n, 'image'
         FROM generate_series(1, $2) n",
    )
    .bind(company_id)
    .bind(images)
    .execute(pool)
    .await
    .unwrap();
}

async fn until_waiting(pool: &PgPool, sessions: i64) {
    let waiting = "SELECT count(*) FROM pg_locks
                   WHERE locktype = 'advisory' AND NOT granted
                     AND database = (SELECT oid FROM pg_database
                                     WHERE datname = current_database())";
    while sqlx::query_scalar::<_, i64>(waiting)
        .fetch_one(pool)
        .await
        .unwrap()
        < sessions
    {
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}

async fn events(pool: &PgPool) -> i64 {
    sqlx::query_scalar("SELECT count(*) FROM outbox.events")
        .fetch_one(pool)
        .await
        .unwrap()
}

#[sqlx::test(migrations = false)]
async fn saves_the_image_with_its_event(pool: PgPool) {
    let repository = repository(&pool).await;
    let image = image(company(), "Fachada");

    assert_eq!(add(&repository, &image).await.unwrap(), Added::Saved);

    let row: (Uuid, String, i32, i32, i32, Vec<u8>, String, String) = sqlx::query_as(
        "SELECT file_id, media_type, width_px, height_px, size_bytes, sha256, name, purpose
         FROM printable_forms.logos WHERE company_id = $1 AND id = $2",
    )
    .bind(company())
    .bind(image.id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(
        row,
        (
            image.file_id,
            "image/jpeg".to_string(),
            1_600,
            900,
            1_234,
            vec![7; 32],
            "Fachada".to_string(),
            "image".to_string()
        )
    );
    assert_eq!(events(&pool).await, 1);
    assert!(repository.is_saved(company(), image.id).await.unwrap());
    assert!(
        !repository
            .is_saved(other_company(), image.id)
            .await
            .unwrap()
    );
}

#[sqlx::test(migrations = false)]
async fn the_same_image_is_the_one_already_there_even_at_the_limit(pool: PgPool) {
    let repository = repository(&pool).await;
    let first = image(company(), "Fachada");
    add(&repository, &first).await.unwrap();
    fill(&pool, company(), 199).await;

    let Added::Same(same) = add(&repository, &image(company(), "Fachada"))
        .await
        .unwrap()
    else {
        panic!("not the same");
    };

    assert_eq!((same.id, same.file_id), (first.id, first.file_id));
    assert_eq!(events(&pool).await, 1);
    for other in [
        image(company(), "Outro nome"),
        TemplateImage {
            purpose: ImagePurpose::Logo,
            ..image(company(), "Fachada")
        },
        TemplateImage {
            sha256: vec![8; 32],
            ..image(company(), "Fachada")
        },
    ] {
        assert_eq!(add(&repository, &other).await.unwrap(), Added::Full);
    }
    assert_eq!(
        add(&repository, &image(other_company(), "Fachada"))
            .await
            .unwrap(),
        Added::Saved
    );
}

#[sqlx::test(migrations = false)]
async fn two_images_sent_at_once_at_199_leave_200(pool: PgPool) {
    let repository = repository(&pool).await;
    fill(&pool, company(), 199).await;
    fill(&pool, other_company(), 30).await;
    let mut holder = pool.begin().await.unwrap();
    sqlx::query(LOCK)
        .bind(company())
        .execute(&mut *holder)
        .await
        .unwrap();
    let (first, second) = (image(company(), "Um"), image(company(), "Dois"));

    let (first, second, ()) =
        tokio::join!(add(&repository, &first), add(&repository, &second), async {
            until_waiting(&pool, 2).await;
            holder.commit().await.unwrap();
        });

    let mut answers = [first.unwrap(), second.unwrap()];
    answers.sort_by_key(|answer| *answer == Added::Full);
    assert_eq!(answers, [Added::Saved, Added::Full]);
    assert_eq!(repository.count(company()).await.unwrap(), 200);
    assert_eq!(repository.count(other_company()).await.unwrap(), 30);
}

#[sqlx::test(migrations = false)]
async fn a_lock_held_too_long_is_contention_and_only_for_its_company(pool: PgPool) {
    let repository = repository(&pool).await.with_lock_timeout(100);
    let mut holder = pool.begin().await.unwrap();
    sqlx::query(LOCK)
        .bind(company())
        .execute(&mut *holder)
        .await
        .unwrap();

    let refused = add(&repository, &image(company(), "Fachada")).await;

    assert!(matches!(refused, Err(RepositoryError::Conflict(what)) if what == CONTENTION));
    assert_eq!(
        add(&repository, &image(other_company(), "Fachada"))
            .await
            .unwrap(),
        Added::Saved
    );
}

async fn delete(
    repository: &PgImageRepository,
    company_id: Uuid,
    id: Uuid,
) -> Result<Deletion, RepositoryError> {
    let make = |image: &TemplateImage| {
        let event = PrintImageDeleted {
            company_id: image.company_id,
            file_id: image.file_id,
        };
        let actor = Actor::system(None, image.company_id);
        (action(image), EventEnvelope::new(&actor, &event))
    };
    repository.delete(company_id, id, &make).await
}

/// A definition whose only image is this one.
fn showing(image: &TemplateImage) -> DocumentDefinition {
    let mut definition = designed();
    if let Some(header) = definition
        .design
        .as_mut()
        .and_then(|design| design.header.as_mut())
    {
        header.logo = HeaderLogo::None;
    }
    for block in &mut definition.body {
        if let BodyBlock::Image(block) = block {
            block.image_id = image.id;
        }
    }
    definition
}

fn template(company_id: Uuid, name: &str) -> Template {
    Template::new(
        company_id,
        TemplateKind::Document,
        TemplateName::new(name).unwrap(),
        None,
        Uuid::nil(),
        Utc::now(),
    )
}

fn draft(definition: DocumentDefinition) -> TemplateVersion {
    TemplateVersion::draft(1, definition, Uuid::nil(), Utc::now())
}

fn templates(pool: &PgPool) -> PgTemplateRepository {
    PgTemplateRepository::new(pool.clone(), true)
}

async fn create(
    templates: &PgTemplateRepository,
    template: &Template,
    definition: DocumentDefinition,
) -> Result<Written, RepositoryError> {
    let action = ActionPerformed::new(
        &Actor::system(None, template.company_id()),
        "printable_forms.test",
        "template",
        template.id(),
    );
    templates
        .create(template, &draft(definition), &action)
        .await
}

fn missing(written: Written) -> Vec<String> {
    match written {
        Written::ImagesRefused(details) => details.into_iter().map(|detail| detail.path).collect(),
        Written::Saved => panic!("saved"),
    }
}

#[sqlx::test(migrations = false)]
async fn lists_the_images_of_the_company_newest_first(pool: PgPool) {
    let repository = repository(&pool).await;
    let first = image(company(), "Fachada");
    let logo = TemplateImage {
        purpose: ImagePurpose::Logo,
        format: PrintFormat::Png,
        uploaded_at: first.uploaded_at + chrono::TimeDelta::seconds(1),
        ..image(company(), "Marca")
    };
    let foreign = image(other_company(), "Alheia");
    for image in [&first, &logo, &foreign] {
        add(&repository, image).await.unwrap();
    }
    let page = |number| PageRequest::new(Some(number), Some(1)).unwrap();

    let newest = repository.list(company(), None, &page(1)).await.unwrap();
    let oldest = repository.list(company(), None, &page(2)).await.unwrap();
    let logos = repository
        .list(company(), Some(ImagePurpose::Logo), &page(1))
        .await
        .unwrap();

    assert_eq!((newest.items[0].id, newest.total), (logo.id, 2));
    assert_eq!(oldest.items[0].id, first.id);
    assert_eq!((logos.items[0].id, logos.total), (logo.id, 1));
    let found = repository.find(company(), logo.id).await.unwrap().unwrap();
    assert_eq!((found.purpose, found.format), (logo.purpose, logo.format));
    assert_eq!(repository.find(company(), foreign.id).await.unwrap(), None);
}

#[sqlx::test(migrations = false)]
async fn deletes_an_unused_image_with_its_event(pool: PgPool) {
    let repository = repository(&pool).await;
    let ours = image(company(), "Fachada");
    let foreign = image(other_company(), "Alheia");
    add(&repository, &ours).await.unwrap();
    add(&repository, &foreign).await.unwrap();

    assert_eq!(
        delete(&repository, company(), foreign.id).await.unwrap(),
        Deletion::NotFound
    );
    assert_eq!(
        delete(&repository, company(), ours.id).await.unwrap(),
        Deletion::Deleted
    );
    assert_eq!(
        delete(&repository, company(), ours.id).await.unwrap(),
        Deletion::NotFound
    );

    let published: Vec<serde_json::Value> = sqlx::query_scalar(
        "SELECT payload->'payload' FROM outbox.events WHERE event_type = 'PrintImageDeleted'",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(
        published,
        [serde_json::json!({ "company_id": company(), "file_id": ours.file_id })]
    );
    assert_eq!(repository.count(company()).await.unwrap(), 0);
    assert_eq!(repository.count(other_company()).await.unwrap(), 1);
}

#[sqlx::test(migrations = false)]
async fn an_image_of_a_draft_a_published_or_an_archived_template_stays(pool: PgPool) {
    let repository = repository(&pool).await;
    let templates = templates(&pool);
    let image = image(company(), "Fachada");
    add(&repository, &image).await.unwrap();
    let template = template(company(), "Contrato");
    create(&templates, &template, showing(&image))
        .await
        .unwrap();
    assert_eq!(
        delete(&repository, company(), image.id).await.unwrap(),
        Deletion::InUse
    );
    let action = action(&image);
    templates
        .publish(
            company(),
            template.id(),
            &Publication {
                number: 1,
                expected_row_version: 1,
                expected_hash: stored_hash(&templates, company(), template.id()).await,
                layout_revision: 2,
                published_by: Uuid::nil(),
                published_at: Utc::now(),
            },
            &action,
        )
        .await
        .unwrap();
    templates
        .archive(company(), template.id(), Utc::now(), &|_, _| action.clone())
        .await
        .unwrap();

    assert_eq!(
        delete(&repository, company(), image.id).await.unwrap(),
        Deletion::InUse
    );
    assert!(repository.is_saved(company(), image.id).await.unwrap());
}

#[sqlx::test(migrations = false)]
async fn a_draft_and_a_copy_take_only_the_images_of_the_company(pool: PgPool) {
    let repository = repository(&pool).await;
    let templates = templates(&pool);
    let ours = image(company(), "Fachada");
    let foreign = image(other_company(), "Alheia");
    let logo = TemplateImage {
        purpose: ImagePurpose::Logo,
        ..image(company(), "Marca")
    };
    for image in [&ours, &foreign, &logo] {
        add(&repository, image).await.unwrap();
    }
    let contract = template(company(), "Contrato");
    create(&templates, &contract, DocumentDefinition::empty())
        .await
        .unwrap();

    for refused in [&foreign, &logo] {
        let copy = create(&templates, &template(company(), "Copia"), showing(refused)).await;
        let saved = templates
            .save_draft(company(), contract.id(), &draft(showing(refused)), 1)
            .await;
        assert_eq!(missing(copy.unwrap()), ["body.0.image_id"]);
        assert_eq!(missing(saved.unwrap()), ["body.0.image_id"]);
    }
    assert_eq!(
        templates
            .save_draft(company(), contract.id(), &draft(showing(&ours)), 1)
            .await
            .unwrap(),
        Written::Saved
    );
    let stored: i64 = sqlx::query_scalar("SELECT count(*) FROM printable_forms.templates")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(stored, 1);
}

#[sqlx::test(migrations = false)]
async fn a_save_and_a_copy_that_wait_for_the_deletion_do_not_find_the_image(pool: PgPool) {
    let repository = repository(&pool).await;
    let templates = templates(&pool);
    let image = image(company(), "Fachada");
    add(&repository, &image).await.unwrap();
    let contract = template(company(), "Contrato");
    create(&templates, &contract, DocumentDefinition::empty())
        .await
        .unwrap();
    let mut deletion = pool.begin().await.unwrap();
    sqlx::query(LOCK)
        .bind(company())
        .execute(&mut *deletion)
        .await
        .unwrap();
    sqlx::query(
        "SELECT set_config('printable_forms.deleting_logo',
                           $1::text || ':' || $2::text || ':' || txid_current()::text, true)",
    )
    .bind(company())
    .bind(image.id)
    .execute(&mut *deletion)
    .await
    .unwrap();
    sqlx::query("DELETE FROM printable_forms.logos WHERE id = $1")
        .bind(image.id)
        .execute(&mut *deletion)
        .await
        .unwrap();

    let version = draft(showing(&image));
    let copied = template(company(), "Copia");
    let (saved, copy, ()) = tokio::join!(
        templates.save_draft(company(), contract.id(), &version, 1),
        create(&templates, &copied, showing(&image)),
        async {
            until_waiting(&pool, 2).await;
            deletion.commit().await.unwrap();
        }
    );

    assert_eq!(missing(saved.unwrap()), ["body.0.image_id"]);
    assert_eq!(missing(copy.unwrap()), ["body.0.image_id"]);
}

#[sqlx::test(migrations = false)]
async fn a_deletion_that_waits_for_a_save_finds_the_image_in_use(pool: PgPool) {
    let repository = repository(&pool).await;
    let templates = templates(&pool);
    let image = image(company(), "Fachada");
    add(&repository, &image).await.unwrap();
    let contract = template(company(), "Contrato");
    create(&templates, &contract, DocumentDefinition::empty())
        .await
        .unwrap();
    let mut row = pool.begin().await.unwrap();
    sqlx::query(
        "SELECT 1 FROM printable_forms.template_versions WHERE template_id = $1 FOR UPDATE",
    )
    .bind(contract.id())
    .execute(&mut *row)
    .await
    .unwrap();

    let version = draft(showing(&image));
    let (saved, deleted, ()) = tokio::join!(
        templates.save_draft(company(), contract.id(), &version, 1),
        async {
            while sqlx::query_scalar::<_, i64>(
                "SELECT count(*) FROM pg_locks WHERE locktype = 'advisory' AND granted
                   AND mode = 'ShareLock' AND database = (SELECT oid FROM pg_database
                                                          WHERE datname = current_database())",
            )
            .fetch_one(&pool)
            .await
            .unwrap()
                == 0
            {
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
            delete(&repository, company(), image.id).await
        },
        async {
            until_waiting(&pool, 1).await;
            row.commit().await.unwrap();
        }
    );

    assert_eq!(saved.unwrap(), Written::Saved);
    assert_eq!(deleted.unwrap(), Deletion::InUse);
    assert!(repository.is_saved(company(), image.id).await.unwrap());
}

#[sqlx::test(migrations = false)]
async fn a_save_or_a_deletion_that_waits_too_long_is_contention_and_changes_nothing(pool: PgPool) {
    let repository = repository(&pool).await.with_lock_timeout(100);
    let templates = templates(&pool).with_lock_timeout(100);
    let image = image(company(), "Fachada");
    add(&repository, &image).await.unwrap();
    let mut holder = pool.begin().await.unwrap();
    sqlx::query(LOCK)
        .bind(company())
        .execute(&mut *holder)
        .await
        .unwrap();

    let deleted = delete(&repository, company(), image.id).await;
    let copied = create(&templates, &template(company(), "Copia"), showing(&image)).await;
    let without_image = create(
        &templates,
        &template(company(), "Sem imagem"),
        DocumentDefinition::empty(),
    )
    .await;

    assert!(matches!(deleted, Err(RepositoryError::Conflict(what)) if what == CONTENTION));
    assert!(matches!(copied, Err(RepositoryError::Conflict(what)) if what == CONTENTION));
    assert_eq!(without_image.unwrap(), Written::Saved);
    holder.rollback().await.unwrap();
    assert!(repository.is_saved(company(), image.id).await.unwrap());
}

#[sqlx::test(migrations = false)]
async fn the_companys_purge_waits_for_a_sending_and_deletes_its_row(pool: PgPool) {
    let repository = repository(&pool).await;
    add(&repository, &image(company(), "Fachada"))
        .await
        .unwrap();
    add(&repository, &image(other_company(), "Alheia"))
        .await
        .unwrap();
    let mut sending = pool.begin().await.unwrap();
    sqlx::query(LOCK)
        .bind(company())
        .execute(&mut *sending)
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO printable_forms.logos
           (id, company_id, file_id, media_type, width_px, height_px, size_bytes, sha256,
            uploaded_by, uploaded_at, name, purpose)
         VALUES (gen_random_uuid(), $1, gen_random_uuid(), 'image/png', 1, 1, 1,
                 decode(repeat('00', 32), 'hex'), $1, now(), 'Em envio', 'image')",
    )
    .bind(company())
    .execute(&mut *sending)
    .await
    .unwrap();

    let forms = PgIssuedFormRepository::new(pool.clone());
    let entry = InboxEntry {
        event_id: Uuid::now_v7(),
        subscriber: "printable_forms.CompanyPurged",
    };
    let purged = ActionPerformed::new(
        &Actor::system(None, company()),
        "printable_forms.company_purged",
        "company",
        company(),
    );
    let (counts, ()) = tokio::join!(forms.purge_company(company(), &entry, &purged), async {
        until_waiting(&pool, 1).await;
        sending.commit().await.unwrap();
    });

    assert!(counts.unwrap().is_some());
    assert_eq!(repository.count(company()).await.unwrap(), 0);
    assert_eq!(repository.count(other_company()).await.unwrap(), 1);
}
