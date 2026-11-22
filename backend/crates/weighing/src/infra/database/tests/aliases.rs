use serde_json::json;
use shared_kernel::PageRequest;
use shared_kernel::events::InboxEntry;
use shared_kernel::value_objects::PartnerType;
use sqlx::PgPool;
use uuid::Uuid;

use super::{action, aliases, registered, saved_scale};
use crate::application::repositories::{
    AliasRepository, DiscountAliasFilter, ParticipantAliasFilter, ProductAliasFilter,
};

#[sqlx::test(migrator = "crate::MIGRATOR", fixtures("outbox"))]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn lists_updates_and_searches_the_aliases(pool: PgPool) {
    let company = Uuid::now_v7();
    let scale = saved_scale(&pool, company).await;
    registered(&pool, company, scale.id(), "1").await;
    let repository = aliases(&pool);
    let page = PageRequest::new(None, None).unwrap();
    let mut participant = repository
        .list_participants(company, &ParticipantAliasFilter::default(), &page)
        .await
        .unwrap()
        .items
        .remove(0);
    let mut product = repository
        .list_products(company, &ProductAliasFilter::default(), &page)
        .await
        .unwrap()
        .items
        .remove(0);
    let (partner, product_id) = (Uuid::now_v7(), Uuid::now_v7());

    participant.link(Some(partner), false).unwrap();
    product.link(Some(product_id));
    assert!(
        repository
            .update_participant(&participant, &action(participant.id()))
            .await
            .unwrap()
    );
    assert!(
        repository
            .update_product(&product, &action(product.id()))
            .await
            .unwrap()
    );

    let linked = repository
        .list_participants(
            company,
            &ParticipantAliasFilter {
                partner_type: Some(PartnerType::Producer),
                linked: Some(true),
                partner_id: Some(partner),
                search: Some("marco".into()),
                scale_id: Some(scale.id()),
            },
            &page,
        )
        .await
        .unwrap();
    let unlinked = repository
        .list_products(
            company,
            &ProductAliasFilter {
                linked: Some(false),
                ..ProductAliasFilter::default()
            },
            &page,
        )
        .await
        .unwrap();
    let by_product = repository
        .list_products(
            company,
            &ProductAliasFilter {
                product_id: Some(product_id),
                search: Some("milho".into()),
                ..ProductAliasFilter::default()
            },
            &page,
        )
        .await
        .unwrap();
    let discounts = repository
        .list_discounts(
            company,
            &DiscountAliasFilter {
                scale_id: Some(scale.id()),
                search: Some("umid".into()),
            },
            &page,
        )
        .await
        .unwrap();

    assert_eq!(linked.total, 1);
    assert_eq!(linked.items[0], participant);
    assert_eq!(unlinked.total, 0);
    assert_eq!(by_product.items, vec![product.clone()]);
    assert_eq!(discounts.total, 1);
    assert_eq!(
        repository
            .find_discount(company, discounts.items[0].id())
            .await
            .unwrap(),
        Some(discounts.items[0].clone())
    );
    assert_eq!(
        repository
            .find_participant(Uuid::now_v7(), participant.id())
            .await
            .unwrap(),
        None
    );
    assert_eq!(
        repository
            .find_product(company, product.id())
            .await
            .unwrap(),
        Some(product)
    );
}

#[sqlx::test(migrator = "crate::MIGRATOR", fixtures("outbox"))]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn a_purged_partner_or_product_is_unlinked_once_per_event(pool: PgPool) {
    let company = Uuid::now_v7();
    let scale = saved_scale(&pool, company).await;
    registered(&pool, company, scale.id(), "1").await;
    let (partner, product) = (Uuid::now_v7(), Uuid::now_v7());
    super::link(&pool, scale.id(), Some(product), Some(partner), false).await;
    let repository = aliases(&pool);
    let entry = InboxEntry {
        event_id: Uuid::now_v7(),
        subscriber: "weighing.PartnerPurged",
    };
    let count_action = |id| -> crate::application::repositories::CountAction {
        Box::new(move |count| action(id).after(json!({ "count": count })))
    };

    let first = repository
        .unlink_partner(company, partner, count_action(partner), &entry)
        .await
        .unwrap();
    let replay = repository
        .unlink_partner(company, partner, count_action(partner), &entry)
        .await
        .unwrap();
    let products = repository
        .unlink_product(
            company,
            product,
            count_action(product),
            &InboxEntry {
                event_id: Uuid::now_v7(),
                subscriber: "weighing.ProductPurged",
            },
        )
        .await
        .unwrap();
    let linked: i64 = sqlx::query_scalar(
        "SELECT (SELECT count(*) FROM weighing.participant_aliases WHERE partner_id IS NOT NULL)
              + (SELECT count(*) FROM weighing.product_aliases WHERE product_id IS NOT NULL)",
    )
    .fetch_one(&pool)
    .await
    .unwrap();

    assert_eq!((first, replay, products), (Some(1), None, Some(1)));
    assert_eq!(linked, 0);
}
