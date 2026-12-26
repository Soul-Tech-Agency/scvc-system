use std::time::Duration;

use chrono::Utc;
use shared_kernel::events::ActionPerformed;
use shared_kernel::print_image::{ImagePurpose, PrintFormat};
use shared_kernel::{Actor, CONTENTION, RepositoryError};
use sqlx::PgPool;
use uuid::Uuid;

use super::image_repository::PgImageRepository;
use crate::application::repositories::image_repository::{Added, ImageRepository};
use crate::enterprise::entities::template_image::{ImageName, TemplateImage};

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
            let waiting = "SELECT count(*) FROM pg_locks
                           WHERE locktype = 'advisory' AND NOT granted
                             AND database = (SELECT oid FROM pg_database
                                             WHERE datname = current_database())";
            while sqlx::query_scalar::<_, i64>(waiting)
                .fetch_one(&pool)
                .await
                .unwrap()
                < 2
            {
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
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
