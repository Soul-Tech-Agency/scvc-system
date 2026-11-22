use chrono::Utc;
use shared_kernel::events::{EventEnvelope, PartnerPurged};
use shared_kernel::value_objects::PartnerType;
use shared_kernel::{Caller, PageRequest};
use sqlx::PgPool;
use uuid::Uuid;

use super::{action, ana, create_outbox, outbox_types, registered_company};
use crate::application::repositories::{PartnerFilter, PartnerRepository};
use crate::enterprise::entities::company::tests::company;
use crate::enterprise::entities::partner::tests::{address, fields, fields_with_document};
use crate::enterprise::entities::{Partner, PartnerFields};
use crate::infra::database::PgPartnerRepository;

async fn company_id(pool: &PgPool) -> Uuid {
    let owner = ana(pool).await;
    let company = company(owner.id());
    registered_company(pool, &company).await;
    company.id()
}

async fn saved(repository: &PgPartnerRepository, partner: Partner) -> Partner {
    repository
        .register(&partner, &action(partner.id()))
        .await
        .unwrap();
    partner
}

fn page() -> PageRequest {
    PageRequest::new(None, None).unwrap()
}

#[sqlx::test(migrator = "crate::MIGRATOR")]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn register_saves_the_partner_with_its_address(pool: PgPool) {
    create_outbox(&pool).await;
    let repository = PgPartnerRepository::new(pool.clone());
    let company_id = company_id(&pool).await;
    let partner = Partner::new(
        company_id,
        PartnerFields {
            types: vec![PartnerType::Producer, PartnerType::GrainMerchant],
            state_registration: Some("ISENTO".into()),
            address: Some(address()),
            ..fields()
        },
    )
    .unwrap();

    saved(&repository, partner.clone()).await;

    let found = repository
        .find_by_id(company_id, partner.id())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(found.fields(), partner.fields());
    assert_eq!(found.normalized_name(), "joao da silva");
    assert!(
        repository
            .find_by_id(Uuid::now_v7(), partner.id())
            .await
            .unwrap()
            .is_none()
    );
}

#[sqlx::test(migrator = "crate::MIGRATOR")]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn update_clears_the_address(pool: PgPool) {
    create_outbox(&pool).await;
    let repository = PgPartnerRepository::new(pool.clone());
    let company_id = company_id(&pool).await;
    let mut partner = saved(
        &repository,
        Partner::new(
            company_id,
            PartnerFields {
                address: Some(address()),
                ..fields()
            },
        )
        .unwrap(),
    )
    .await;

    partner
        .update(PartnerFields {
            address: None,
            name: "Novo Nome".into(),
            ..partner.fields()
        })
        .unwrap();
    repository
        .update(&partner, &action(partner.id()))
        .await
        .unwrap();

    let found = repository
        .find_by_id(company_id, partner.id())
        .await
        .unwrap()
        .unwrap();
    assert!(found.address().is_none());
    assert_eq!(found.name(), "Novo Nome");
}

#[sqlx::test(migrator = "crate::MIGRATOR")]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn a_removed_partner_frees_its_document(pool: PgPool) {
    create_outbox(&pool).await;
    let repository = PgPartnerRepository::new(pool.clone());
    let company_id = company_id(&pool).await;
    let mut partner = saved(&repository, Partner::new(company_id, fields()).unwrap()).await;

    assert!(
        repository
            .exists_document(company_id, partner.document(), None)
            .await
            .unwrap()
    );
    assert!(
        !repository
            .exists_document(company_id, partner.document(), Some(partner.id()))
            .await
            .unwrap()
    );

    partner.remove(Utc::now());
    repository
        .update(&partner, &action(partner.id()))
        .await
        .unwrap();

    assert!(
        !repository
            .exists_document(company_id, partner.document(), None)
            .await
            .unwrap()
    );
    assert!(
        repository
            .find_by_id(company_id, partner.id())
            .await
            .unwrap()
            .is_none()
    );
    assert!(
        repository
            .find_including_removed(company_id, partner.id())
            .await
            .unwrap()
            .is_some()
    );
}

#[sqlx::test(migrator = "crate::MIGRATOR")]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn list_filters_by_type_and_search(pool: PgPool) {
    create_outbox(&pool).await;
    let repository = PgPartnerRepository::new(pool.clone());
    let company_id = company_id(&pool).await;
    saved(
        &repository,
        Partner::new(
            company_id,
            PartnerFields {
                name: "JOÃO Pereira".into(),
                ..fields_with_document("52998224725")
            },
        )
        .unwrap(),
    )
    .await;
    saved(
        &repository,
        Partner::new(
            company_id,
            PartnerFields {
                name: "Transportes Rápidos".into(),
                types: vec![PartnerType::Carrier],
                ..fields_with_document("11222333000181")
            },
        )
        .unwrap(),
    )
    .await;

    let names = |filter: PartnerFilter| {
        let repository = &repository;
        async move {
            repository
                .list(company_id, &filter, &page())
                .await
                .unwrap()
                .items
                .iter()
                .map(|p| p.name().to_string())
                .collect::<Vec<_>>()
        }
    };

    assert_eq!(names(PartnerFilter::default()).await.len(), 2);
    assert_eq!(
        names(PartnerFilter {
            name: Some("joao".into()),
            document_prefix: Some("JOAO".into()),
            ..PartnerFilter::default()
        })
        .await,
        vec!["JOÃO Pereira".to_string()]
    );
    assert_eq!(
        names(PartnerFilter {
            name: Some("11222333".into()),
            document_prefix: Some("11222333".into()),
            ..PartnerFilter::default()
        })
        .await,
        vec!["Transportes Rápidos".to_string()]
    );
    for wildcard in ["%", "_", "1122233300018_"] {
        assert!(
            names(PartnerFilter {
                name: Some(wildcard.into()),
                document_prefix: Some(wildcard.into()),
                ..PartnerFilter::default()
            })
            .await
            .is_empty()
        );
    }
    assert_eq!(
        names(PartnerFilter {
            partner_type: Some(PartnerType::Carrier),
            ..PartnerFilter::default()
        })
        .await,
        vec!["Transportes Rápidos".to_string()]
    );
    let total = repository
        .list(
            company_id,
            &PartnerFilter {
                partner_type: Some(PartnerType::Driver),
                ..PartnerFilter::default()
            },
            &page(),
        )
        .await
        .unwrap()
        .total;
    assert_eq!(total, 0);
}

#[sqlx::test(migrator = "crate::MIGRATOR")]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn list_by_ids_returns_removed_partners_of_the_company(pool: PgPool) {
    create_outbox(&pool).await;
    let repository = PgPartnerRepository::new(pool.clone());
    let company_id = company_id(&pool).await;
    let active = saved(
        &repository,
        Partner::new(
            company_id,
            PartnerFields {
                name: "JOÃO Pereira".into(),
                ..fields_with_document("52998224725")
            },
        )
        .unwrap(),
    )
    .await;
    let mut removed = saved(
        &repository,
        Partner::new(
            company_id,
            PartnerFields {
                name: "Transportes Rápidos".into(),
                types: vec![PartnerType::Carrier],
                ..fields_with_document("11222333000181")
            },
        )
        .unwrap(),
    )
    .await;
    removed.remove(Utc::now());
    repository
        .update(&removed, &action(removed.id()))
        .await
        .unwrap();
    let ids = vec![active.id(), removed.id(), Uuid::now_v7()];

    let by_ids = repository
        .list(
            company_id,
            &PartnerFilter {
                ids: Some(ids.clone()),
                ..PartnerFilter::default()
            },
            &page(),
        )
        .await
        .unwrap();
    let carriers = repository
        .list(
            company_id,
            &PartnerFilter {
                ids: Some(ids.clone()),
                partner_type: Some(PartnerType::Carrier),
                ..PartnerFilter::default()
            },
            &page(),
        )
        .await
        .unwrap();
    let elsewhere = repository
        .list(
            Uuid::now_v7(),
            &PartnerFilter {
                ids: Some(ids),
                ..PartnerFilter::default()
            },
            &page(),
        )
        .await
        .unwrap();
    let without_ids = repository
        .list(company_id, &PartnerFilter::default(), &page())
        .await
        .unwrap();

    assert_eq!(by_ids.total, 2);
    assert_eq!(
        by_ids.items.iter().map(Partner::id).collect::<Vec<_>>(),
        vec![removed.id(), active.id()]
    );
    assert!(by_ids.items[0].deleted_at().is_some());
    assert_eq!(carriers.total, 1);
    assert_eq!(carriers.items[0].id(), removed.id());
    assert_eq!(elsewhere.total, 0);
    assert_eq!(
        without_ids
            .items
            .iter()
            .map(Partner::id)
            .collect::<Vec<_>>(),
        vec![active.id()]
    );
}

#[sqlx::test(migrator = "crate::MIGRATOR")]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn purge_deletes_the_partner_and_its_address(pool: PgPool) {
    create_outbox(&pool).await;
    let repository = PgPartnerRepository::new(pool.clone());
    let company_id = company_id(&pool).await;
    let partner = saved(
        &repository,
        Partner::new(
            company_id,
            PartnerFields {
                address: Some(address()),
                ..fields()
            },
        )
        .unwrap(),
    )
    .await;
    let event = EventEnvelope::new(
        &Caller::system(None),
        &PartnerPurged {
            partner_id: partner.id(),
            company_id,
        },
    );

    repository
        .purge(&partner, &action(partner.id()), &[event])
        .await
        .unwrap();

    assert!(
        repository
            .find_including_removed(company_id, partner.id())
            .await
            .unwrap()
            .is_none()
    );
    let addresses: i64 = sqlx::query_scalar("SELECT count(*) FROM party.partner_addresses")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(addresses, 0);
    assert!(
        outbox_types(&pool)
            .await
            .contains(&"PartnerPurged".to_string())
    );
}

#[sqlx::test(migrator = "crate::MIGRATOR")]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn list_orders_newest_first_and_pages(pool: PgPool) {
    create_outbox(&pool).await;
    let repository = PgPartnerRepository::new(pool.clone());
    let company_id = company_id(&pool).await;
    let first = saved(
        &repository,
        Partner::new(company_id, fields_with_document("52998224725")).unwrap(),
    )
    .await;
    let second = saved(
        &repository,
        Partner::new(company_id, fields_with_document("11222333000181")).unwrap(),
    )
    .await;
    let third = saved(
        &repository,
        Partner::new(company_id, fields_with_document("12ABC34501DE35")).unwrap(),
    )
    .await;

    let first_page = repository
        .list(
            company_id,
            &PartnerFilter::default(),
            &PageRequest::new(Some(1), Some(2)).unwrap(),
        )
        .await
        .unwrap();
    let second_page = repository
        .list(
            company_id,
            &PartnerFilter::default(),
            &PageRequest::new(Some(2), Some(2)).unwrap(),
        )
        .await
        .unwrap();

    let ids = |page: &shared_kernel::Page<Partner>| {
        page.items.iter().map(Partner::id).collect::<Vec<_>>()
    };
    assert_eq!(ids(&first_page), vec![third.id(), second.id()]);
    assert_eq!(ids(&second_page), vec![first.id()]);
    assert_eq!(first_page.total, 3);
    assert_eq!(second_page.total, 3);
}

#[sqlx::test(migrator = "crate::MIGRATOR")]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn a_partner_of_another_company_is_not_found(pool: PgPool) {
    create_outbox(&pool).await;
    let repository = PgPartnerRepository::new(pool.clone());
    let company_id = company_id(&pool).await;
    let partner = saved(&repository, Partner::new(company_id, fields()).unwrap()).await;

    let other = Uuid::now_v7();

    assert!(
        repository
            .find_by_id(other, partner.id())
            .await
            .unwrap()
            .is_none()
    );
    assert!(
        repository
            .find_including_removed(other, partner.id())
            .await
            .unwrap()
            .is_none()
    );
    assert!(
        repository
            .list(other, &PartnerFilter::default(), &page())
            .await
            .unwrap()
            .items
            .is_empty()
    );
    assert!(
        !repository
            .exists_document(other, partner.document(), None)
            .await
            .unwrap()
    );
}

#[sqlx::test(migrator = "crate::MIGRATOR")]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn update_never_brings_back_a_removed_partner(pool: PgPool) {
    create_outbox(&pool).await;
    let repository = PgPartnerRepository::new(pool.clone());
    let company_id = company_id(&pool).await;
    let mut partner = saved(&repository, Partner::new(company_id, fields()).unwrap()).await;
    let stale = partner.clone();
    partner.remove(Utc::now());
    repository
        .update(&partner, &action(partner.id()))
        .await
        .unwrap();

    let result = repository.update(&stale, &action(stale.id())).await;

    assert!(matches!(
        result,
        Err(shared_kernel::RepositoryError::Conflict(_))
    ));
    assert!(
        repository
            .find_by_id(company_id, partner.id())
            .await
            .unwrap()
            .is_none()
    );
}

#[sqlx::test(migrator = "crate::MIGRATOR")]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn purge_of_a_purged_partner_enqueues_nothing(pool: PgPool) {
    create_outbox(&pool).await;
    let repository = PgPartnerRepository::new(pool.clone());
    let company_id = company_id(&pool).await;
    let partner = saved(&repository, Partner::new(company_id, fields()).unwrap()).await;
    let event = || {
        EventEnvelope::new(
            &Caller::system(None),
            &PartnerPurged {
                partner_id: partner.id(),
                company_id,
            },
        )
    };
    repository
        .purge(&partner, &action(partner.id()), &[event()])
        .await
        .unwrap();

    repository
        .purge(&partner, &action(partner.id()), &[event()])
        .await
        .unwrap();

    assert_eq!(
        outbox_types(&pool)
            .await
            .iter()
            .filter(|t| *t == "PartnerPurged")
            .count(),
        1
    );
}
