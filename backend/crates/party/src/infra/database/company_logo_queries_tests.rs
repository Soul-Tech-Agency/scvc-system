use sqlx::PgPool;
use uuid::Uuid;

use crate::application::queries::company::CompanyLogo;
use crate::application::queries::partner::PartnerName;
use crate::infra::database::company_logo_repository::testing::{SHA256, insert_logo};
use crate::infra::database::queries::{find_company_logo, search_partner_names};
use crate::infra::database::testing::migrate;

async fn company(pool: &PgPool, document: &str, removed: bool) -> Uuid {
    let id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO party.companies (id, name, document, kind, version, created_at, deleted_at)
         VALUES ($1, 'Fazenda', $2, 'farm', 1, now(), CASE WHEN $3 THEN now() END)",
    )
    .bind(id)
    .bind(document)
    .bind(removed)
    .execute(pool)
    .await
    .unwrap();
    id
}

async fn partner(
    pool: &PgPool,
    company_id: Uuid,
    name: &str,
    normalized: &str,
    removed: bool,
) -> Uuid {
    let id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO party.partners
           (id, company_id, name, normalized_name, phone, person_kind, types, created_at,
            deleted_at)
         VALUES ($1, $2, $3, $4, '', 'individual', ARRAY['employee'], now(),
                 CASE WHEN $5 THEN now() END)",
    )
    .bind(id)
    .bind(company_id)
    .bind(name)
    .bind(normalized)
    .bind(removed)
    .execute(pool)
    .await
    .unwrap();
    id
}

#[sqlx::test(migrations = false)]
async fn finds_the_company_logo_with_its_key_and_digest(pool: PgPool) {
    migrate(&pool).await;
    let company_id = company(&pool, "11222333000181", false).await;
    let file_id = insert_logo(&pool, company_id, "image/jpeg", 1000).await;

    let logo = find_company_logo(&pool, company_id).await.unwrap();

    assert_eq!(
        logo,
        Some(CompanyLogo {
            file_key: format!("party/{company_id}/{file_id}"),
            media_type: "image/jpeg".to_string(),
            width_px: 600,
            height_px: 200,
            sha256: SHA256,
        })
    );
}

#[sqlx::test(migrations = false)]
async fn a_company_without_logo_a_removed_one_or_another_companys_logo_answer_none(pool: PgPool) {
    migrate(&pool).await;
    let without = company(&pool, "11222333000181", false).await;
    let removed = company(&pool, "11444777000161", true).await;
    let other = company(&pool, "34028316000103", false).await;
    insert_logo(&pool, removed, "image/png", 1000).await;
    insert_logo(&pool, other, "image/png", 1000).await;

    assert_eq!(find_company_logo(&pool, without).await.unwrap(), None);
    assert_eq!(find_company_logo(&pool, removed).await.unwrap(), None);
    assert!(find_company_logo(&pool, other).await.unwrap().is_some());
}

#[sqlx::test(migrations = false)]
async fn searches_names_among_the_given_partners_of_the_company_only(pool: PgPool) {
    migrate(&pool).await;
    let company_id = company(&pool, "11222333000181", false).await;
    let other_company = company(&pool, "11444777000161", false).await;
    let joao = partner(&pool, company_id, "João Silva", "joao silva", false).await;
    let joana = partner(&pool, company_id, "Joana Prado", "joana prado", false).await;
    let maria = partner(&pool, company_id, "Maria Joaquina", "maria joaquina", false).await;
    let removed = partner(&pool, company_id, "João Removido", "joao removido", true).await;
    let not_asked = partner(&pool, company_id, "João Fora", "joao fora", false).await;
    let foreign = partner(&pool, other_company, "João Outro", "joao outro", false).await;
    let ids = [joao, joana, maria, removed, foreign];

    let found = search_partner_names(&pool, company_id, &ids, "JOÃO", 10)
        .await
        .unwrap();

    assert_eq!(
        found,
        [PartnerName {
            id: joao,
            name: "João Silva".to_string(),
        }]
    );
    assert!(!ids.contains(&not_asked));
}

#[sqlx::test(migrations = false)]
async fn a_blank_search_lists_every_given_partner_by_name_up_to_the_limit(pool: PgPool) {
    migrate(&pool).await;
    let company_id = company(&pool, "11222333000181", false).await;
    let carla = partner(&pool, company_id, "Carla", "carla", false).await;
    let ana = partner(&pool, company_id, "Ana", "ana", false).await;
    let bruno = partner(&pool, company_id, "Bruno", "bruno", false).await;
    let ids = [carla, ana, bruno];

    let all = search_partner_names(&pool, company_id, &ids, " ,. ", 10)
        .await
        .unwrap();
    let first_two = search_partner_names(&pool, company_id, &ids, "", 2)
        .await
        .unwrap();

    assert_eq!(
        all.iter().map(|found| found.id).collect::<Vec<_>>(),
        [ana, bruno, carla]
    );
    assert_eq!(
        first_two.iter().map(|found| found.id).collect::<Vec<_>>(),
        [ana, bruno]
    );
}

#[sqlx::test(migrations = false)]
async fn like_wildcards_in_the_search_match_nothing_special(pool: PgPool) {
    migrate(&pool).await;
    let company_id = company(&pool, "11222333000181", false).await;
    let ana = partner(&pool, company_id, "Ana", "ana", false).await;

    let found = search_partner_names(&pool, company_id, &[ana], "%_x", 10)
        .await
        .unwrap();

    assert!(found.is_empty());
}
