use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, RepositoryError};
use sqlx::PgPool;
use uuid::Uuid;

use super::field_repository::PgFieldRepository;
use super::planting_repository::PgPlantingRepository;
use super::property_repository::PgPropertyRepository;
use super::testing::migrate;
use crate::application::repositories::traits::field_repository::FieldRepository;
use crate::application::repositories::traits::planting_repository::PlantingRepository;
use crate::application::repositories::traits::property_repository::PropertyRepository;
use crate::enterprise::entities::field::Field;
use crate::enterprise::entities::planting::{NewPlanting, Planting};
use crate::enterprise::entities::property::Property;
use crate::infra::database::export::export_company;
use crate::infra::database::queries::find_plantings;

fn action(company_id: Uuid, id: Uuid) -> ActionPerformed {
    ActionPerformed::new(&Actor::system(None, company_id), "farming.test", "test", id)
}

fn planting(field: &Field, harvest_id: Uuid) -> Planting {
    Planting::new(NewPlanting {
        field,
        harvest_id,
        planted_area_m2: Some(1_210_000),
        planted_on: Some("2025-10-15".parse().unwrap()),
        cultivar: Some("TMG 7063"),
    })
    .unwrap()
}

struct Seed {
    company_id: Uuid,
    property: Property,
    field: Field,
    loose: Field,
    planting: Planting,
}

async fn seed(pool: &PgPool) -> Seed {
    let company_id = Uuid::now_v7();
    let property = Property::new(company_id, "Paraúna").unwrap();
    let field = Field::new(company_id, Some(property.id()), "Talhão A", 2_420_000).unwrap();
    let loose = Field::new(company_id, None, "Talhão A", 12_345).unwrap();
    let planting = planting(&field, Uuid::now_v7());
    PgPropertyRepository::new(pool.clone())
        .register(&property, &action(company_id, property.id()))
        .await
        .unwrap();
    let fields = PgFieldRepository::new(pool.clone());
    for field in [&field, &loose] {
        fields
            .register(field, &action(company_id, field.id()))
            .await
            .unwrap();
    }
    PgPlantingRepository::new(pool.clone())
        .register(&planting, &action(company_id, planting.id()))
        .await
        .unwrap();
    Seed {
        company_id,
        property,
        field,
        loose,
        planting,
    }
}

async fn refused_by(pool: &PgPool, statement: &str) -> String {
    match sqlx::raw_sql(sqlx::AssertSqlSafe(statement.to_string()))
        .execute(pool)
        .await
    {
        Err(sqlx::Error::Database(error)) => error.constraint().unwrap_or("none").to_string(),
        Err(other) => panic!("expected a constraint, got {other:?}"),
        Ok(_) => "accepted".to_string(),
    }
}

#[sqlx::test(migrations = false)]
async fn the_schema_refuses_what_the_entities_refuse(pool: PgPool) {
    migrate(&pool).await;
    let s = seed(&pool).await;
    let (company, property, field) = (s.company_id, s.property.id(), s.field.id());
    let new_field = |property: &str, name: &str, area: i64| {
        format!(
            "INSERT INTO farming.fields (id, company_id, property_id, name, area_m2, created_at)
             VALUES ('{}', '{company}', {property}, '{name}', {area}, now())",
            Uuid::now_v7()
        )
    };
    let harvest = s.planting.harvest_id();

    let cases = [
        (
            new_field(&format!("'{property}'"), "Talhão A", 10),
            "fields_name_key",
        ),
        (new_field("NULL", "Talhão A", 10), "fields_name_key"),
        (new_field("NULL", "Talhão B", 0), "fields_area_m2_check"),
        (
            new_field(&format!("'{}'", Uuid::now_v7()), "Talhão C", 10),
            "fields_property_id_fkey",
        ),
        (
            format!(
                "INSERT INTO farming.properties (id, company_id, name, created_at)
                 VALUES ('{}', '{company}', 'Paraúna', now())",
                Uuid::now_v7()
            ),
            "properties_name_key",
        ),
        (
            format!(
                "INSERT INTO farming.plantings
                   (id, company_id, field_id, harvest_id, planted_area_m2, created_at)
                 VALUES ('{}', '{company}', '{field}', '{harvest}', 10, now())",
                Uuid::now_v7()
            ),
            "plantings_field_harvest_key",
        ),
        (
            format!(
                "INSERT INTO farming.plantings
                   (id, company_id, field_id, harvest_id, planted_area_m2, created_at)
                 VALUES ('{}', '{company}', '{field}', '{}', 0, now())",
                Uuid::now_v7(),
                Uuid::now_v7()
            ),
            "plantings_planted_area_m2_check",
        ),
    ];
    let mut found = Vec::new();
    for (statement, _) in &cases {
        found.push(refused_by(&pool, statement).await);
    }

    let expected: Vec<String> = cases.iter().map(|(_, name)| name.to_string()).collect();
    assert_eq!(found, expected);
}

#[sqlx::test(migrations = false)]
async fn a_planting_on_a_field_removed_meanwhile_is_a_conflict_and_stale_versions_too(
    pool: PgPool,
) {
    migrate(&pool).await;
    let s = seed(&pool).await;
    let fields = PgFieldRepository::new(pool.clone());
    let plantings = PgPlantingRepository::new(pool.clone());
    let late = Planting::new(NewPlanting {
        field: &s.loose,
        harvest_id: Uuid::now_v7(),
        planted_area_m2: None,
        planted_on: None,
        cultivar: None,
    })
    .unwrap();
    let mut removed = s.loose.clone();
    removed.remove(chrono::Utc::now());
    fields
        .save(&removed, &action(s.company_id, removed.id()))
        .await
        .unwrap();

    assert!(matches!(
        plantings
            .register(&late, &action(s.company_id, late.id()))
            .await,
        Err(RepositoryError::Conflict(what)) if what == "fields_active"
    ));
    let mut changed = s.planting.clone();
    changed.change_cultivar(Some("DKB 255")).unwrap();
    plantings
        .save(&changed, &action(s.company_id, changed.id()))
        .await
        .unwrap();
    assert!(matches!(
        plantings
            .save(&changed, &action(s.company_id, changed.id()))
            .await,
        Err(RepositoryError::Conflict(_))
    ));
    let stored = plantings
        .find(s.company_id, s.planting.id())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(stored.version(), 1);
    assert_eq!(stored.cultivar(), Some("DKB 255"));
}

#[sqlx::test(migrations = false)]
async fn lists_fields_by_property_name_with_none_first_and_finds_plantings_for_finance(
    pool: PgPool,
) {
    migrate(&pool).await;
    let s = seed(&pool).await;

    let page = PgFieldRepository::new(pool.clone())
        .list(
            s.company_id,
            &Default::default(),
            &shared_kernel::PageRequest::new(None, None).unwrap(),
        )
        .await
        .unwrap();
    let summaries = find_plantings(&pool, s.company_id, &[s.planting.id()])
        .await
        .unwrap();
    let elsewhere = find_plantings(&pool, Uuid::now_v7(), &[s.planting.id()])
        .await
        .unwrap();

    let ids: Vec<Uuid> = page.items.iter().map(Field::id).collect();
    assert_eq!(ids, [s.loose.id(), s.field.id()]);
    assert_eq!(summaries.len(), 1);
    assert_eq!(summaries[0].field_name, "Talhão A");
    assert_eq!(summaries[0].property_name.as_deref(), Some("Paraúna"));
    assert_eq!(summaries[0].harvest_id, s.planting.harvest_id());
    assert!(!summaries[0].removed);
    assert!(elsewhere.is_empty());

    sqlx::query("UPDATE farming.plantings SET deleted_at = now() WHERE id = $1")
        .bind(s.planting.id())
        .execute(&pool)
        .await
        .unwrap();
    let removed = find_plantings(&pool, s.company_id, &[s.planting.id()])
        .await
        .unwrap();
    assert_eq!(removed.len(), 1);
    assert!(removed[0].removed);
    assert_eq!(removed[0].field_name, "Talhão A");
}

#[sqlx::test(migrations = false)]
async fn exports_the_lavoura_folder_with_areas_in_hectares_and_nothing_without_fields(
    pool: PgPool,
) {
    migrate(&pool).await;
    let s = seed(&pool).await;
    let (application, product, movement) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
    sqlx::query(
        "INSERT INTO farming.applications
           (id, company_id, planting_id, started_on, applied_area_m2, area_per_pump_m2,
            operation, notes, stock_status, created_at)
         VALUES ($1, $2, $3, '2025-11-10', 1210000, 242000, 'spraying', 'Vento fraco', 'posted', now())",
    )
    .bind(application)
    .bind(s.company_id)
    .bind(s.planting.id())
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO farming.application_items
           (application_id, product_id, position, dose_per_area, dose_area_unit, quantity,
            movement_id, cost)
         VALUES ($1, $2, 0, 100, 'alqueire_paulista', 10000, $3, 50000)",
    )
    .bind(application)
    .bind(product)
    .bind(movement)
    .execute(&pool)
    .await
    .unwrap();

    let files = export_company(&pool, s.company_id).await.unwrap();
    let none = export_company(&pool, Uuid::now_v7()).await.unwrap();

    let paths: Vec<&str> = files.iter().map(|file| file.path()).collect();
    assert_eq!(
        paths,
        [
            "lavoura/propriedades.csv",
            "lavoura/talhoes.csv",
            "lavoura/plantios.csv",
            "lavoura/aplicacoes.csv",
            "lavoura/itens_das_aplicacoes.csv"
        ]
    );
    let text = |index: usize| String::from_utf8_lossy(files[index].bytes()).to_string();
    assert!(text(0).contains("Id;Nome;Criada em;Removida em"));
    assert!(text(1).contains("Id;Id da propriedade;Nome;Área (ha);Criado em;Removido em"));
    assert!(text(1).contains(&format!(
        "{};{};Talhão A;242,0000;",
        s.field.id(),
        s.property.id()
    )));
    assert!(text(1).contains(&format!("{};;Talhão A;1,2345;", s.loose.id())));
    assert!(text(2).contains(&format!(
        "{};{};{};121,0000;15/10/2025;TMG 7063;",
        s.planting.id(),
        s.field.id(),
        s.planting.harvest_id()
    )));
    assert!(text(3).contains(&format!(
        "{application};{};10/11/2025;;121,0000;24,2000;Pulverização;Vento fraco;Lançada no estoque;;",
        s.planting.id()
    )));
    assert!(text(4).contains(&format!(
        "{application};{product};100;alq. paulista;10000;{movement};500,00"
    )));
    assert!(none.is_empty());
}

#[sqlx::test(migrations = false)]
async fn a_planting_never_shows_another_companys_field_or_property_name(pool: PgPool) {
    migrate(&pool).await;
    let s = seed(&pool).await;
    let other = Uuid::now_v7();
    let (stray_field, stray_planting, mine_on_stray) =
        (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
    sqlx::query(
        "INSERT INTO farming.fields (id, company_id, property_id, name, area_m2, created_at)
         VALUES ($1, $2, $3, 'Alheio', 1000, now())",
    )
    .bind(stray_field)
    .bind(other)
    .bind(s.property.id())
    .execute(&pool)
    .await
    .unwrap();
    for (planting, company, field) in [
        (stray_planting, other, s.field.id()),
        (mine_on_stray, s.company_id, stray_field),
    ] {
        sqlx::query(
            "INSERT INTO farming.plantings (id, company_id, field_id, harvest_id, planted_area_m2, created_at)
             VALUES ($1, $2, $3, $4, 1000, now())",
        )
        .bind(planting)
        .bind(company)
        .bind(field)
        .bind(Uuid::now_v7())
        .execute(&pool)
        .await
        .unwrap();
    }

    let ids = [s.planting.id(), stray_planting, mine_on_stray];
    let mine = find_plantings(&pool, s.company_id, &ids).await.unwrap();
    let theirs = find_plantings(&pool, other, &ids).await.unwrap();
    let listed = PgPlantingRepository::new(pool.clone())
        .list(s.company_id, &Default::default())
        .await
        .unwrap();

    assert_eq!(mine.len(), 1);
    assert_eq!(mine[0].id, s.planting.id());
    assert!(theirs.is_empty());
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].id(), s.planting.id());
}
