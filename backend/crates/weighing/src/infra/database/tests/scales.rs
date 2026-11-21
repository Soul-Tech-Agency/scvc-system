use shared_kernel::PageRequest;
use sqlx::PgPool;
use uuid::Uuid;

use super::{action, outbox_types, registered, saved_scale};
use crate::application::repositories::{Outcome, Refusal, ScaleRepository};
use crate::enterprise::entities::Scale;
use crate::infra::database::PgScaleRepository;

#[sqlx::test(migrator = "crate::MIGRATOR", fixtures("outbox"))]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn registers_lists_by_name_and_keeps_names_unique_among_scales_not_removed(pool: PgPool) {
    let repository = PgScaleRepository::new(pool.clone());
    let company = Uuid::now_v7();
    let mut matriz = Scale::new(company, "Matriz", Uuid::now_v7()).unwrap();
    let filial = Scale::new(company, "Filial", Uuid::now_v7()).unwrap();
    for scale in [&matriz, &filial] {
        assert_eq!(
            repository
                .register(scale, &action(scale.id()))
                .await
                .unwrap(),
            Outcome::Done(())
        );
    }
    let twin = Scale::new(company, "Matriz", Uuid::now_v7()).unwrap();

    let taken = repository
        .register(&twin, &action(twin.id()))
        .await
        .unwrap();
    matriz.remove();
    repository
        .update(&matriz, &action(matriz.id()))
        .await
        .unwrap();
    let freed = repository
        .register(&twin, &action(twin.id()))
        .await
        .unwrap();
    let page = repository
        .list(company, &PageRequest::new(None, None).unwrap())
        .await
        .unwrap();

    assert_eq!(taken, Outcome::Refused(Refusal::ScaleNameInUse));
    assert_eq!(freed, Outcome::Done(()));
    let names: Vec<_> = page.items.iter().map(Scale::name).collect();
    assert_eq!(names, ["Filial", "Matriz"]);
    assert_eq!(page.total, 2);
    assert_eq!(
        repository.find_by_id(company, matriz.id()).await.unwrap(),
        None
    );
    assert_eq!(
        repository
            .find_including_removed(company, matriz.id())
            .await
            .unwrap(),
        Some(matriz.clone())
    );
    assert_eq!(
        repository
            .update(&matriz, &action(matriz.id()))
            .await
            .unwrap(),
        Outcome::Refused(Refusal::ScaleNotFound)
    );
    assert_eq!(outbox_types(&pool).await.len(), 4);
}

#[sqlx::test(migrator = "crate::MIGRATOR", fixtures("outbox"))]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn purge_refuses_a_scale_with_tickets_and_deletes_the_aliases_of_one_without(pool: PgPool) {
    let repository = PgScaleRepository::new(pool.clone());
    let company = Uuid::now_v7();
    let scale = saved_scale(&pool, company).await;
    let ticket = registered(&pool, company, scale.id(), "1").await;

    let refused = repository.purge(&scale, &action(scale.id())).await.unwrap();
    sqlx::query("DELETE FROM weighing.tickets WHERE id = $1")
        .bind(ticket.id())
        .execute(&pool)
        .await
        .unwrap();
    let purged = repository.purge(&scale, &action(scale.id())).await.unwrap();
    let aliases: i64 = sqlx::query_scalar(
        "SELECT (SELECT count(*) FROM weighing.product_aliases) + (SELECT count(*) FROM weighing.participant_aliases) + (SELECT count(*) FROM weighing.discount_aliases)",
    )
    .fetch_one(&pool)
    .await
    .unwrap();

    assert_eq!(refused, Outcome::Refused(Refusal::ScaleHasTickets));
    assert_eq!(purged, Outcome::Done(()));
    assert_eq!(aliases, 0);
    assert_eq!(
        repository
            .find_including_removed(company, scale.id())
            .await
            .unwrap(),
        None
    );
}
