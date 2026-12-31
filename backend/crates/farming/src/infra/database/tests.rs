use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, RepositoryError};
use sqlx::PgPool;
use uuid::Uuid;

use super::company_data_repository::PgCompanyDataRepository;
use super::field_repository::PgFieldRepository;
use super::harvest_record_repository::PgHarvestRecordRepository;
use super::machine_repository::PgMachineRepository;
use super::planting_repository::PgPlantingRepository;
use super::property_repository::PgPropertyRepository;
use super::testing::migrate;
use crate::application::queries::machine::MachineSummary;
use crate::application::queries::planting::{PlantingCost, PlantingYield};
use crate::application::repositories::traits::company_data_repository::CompanyDataRepository;
use crate::application::repositories::traits::field_repository::FieldRepository;
use crate::application::repositories::traits::harvest_record_repository::{
    HarvestRecordFilter, HarvestRecordRepository, HarvestTotals,
};
use crate::application::repositories::traits::machine_repository::{
    MachineFilter, MachineRepository,
};
use crate::application::repositories::traits::planting_repository::PlantingRepository;
use crate::application::repositories::traits::property_repository::PropertyRepository;
use crate::enterprise::entities::field::Field;
use crate::enterprise::entities::harvest_record::{
    HarvestRecord, LinkedTicket, NewHarvestRecord, StoredHarvestRecord,
};
use crate::enterprise::entities::machine::Machine;
use crate::enterprise::entities::planting::{NewPlanting, Planting};
use crate::enterprise::entities::property::Property;
use crate::enterprise::value_objects::machine_kind::MachineKind;
use crate::infra::database::dashboard_queries::{
    find_harvested_by_month, find_planting_costs, find_planting_yields,
};
use crate::infra::database::export::export_company;
use crate::infra::database::queries::{find_machines, find_plantings};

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
        (
            format!(
                "INSERT INTO farming.harvest_records
                   (id, company_id, planting_id, harvested_on, net_grams, final_grams, created_at)
                 VALUES ('{}', '{company}', '{}', '2026-03-10', 10, 11, now())",
                Uuid::now_v7(),
                s.planting.id()
            ),
            "harvest_records_weights_check",
        ),
        (
            format!(
                "INSERT INTO farming.harvest_records
                   (id, company_id, planting_id, harvested_on, net_grams, final_grams, created_at)
                 VALUES ('{}', '{company}', '{}', '2026-03-10', 10, 0, now())",
                Uuid::now_v7(),
                s.planting.id()
            ),
            "harvest_records_weights_check",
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
async fn a_field_name_is_taken_without_regard_to_case_and_an_existing_pair_still_saves(
    pool: PgPool,
) {
    migrate(&pool).await;
    let s = seed(&pool).await;
    let fields = PgFieldRepository::new(pool.clone());
    let property = Some(s.property.id());

    for (company_id, property_id, name, except, taken) in [
        (s.company_id, property, "talhão a", None, true),
        (s.company_id, property, "TALHÃO A", None, true),
        (s.company_id, None, "TALHÃO A", None, true),
        (
            s.company_id,
            property,
            "TALHÃO A",
            Some(s.field.id()),
            false,
        ),
        (s.company_id, property, "Talhao A", None, false),
        (s.company_id, property, "Talhão  A", None, false),
        (s.company_id, Some(Uuid::now_v7()), "talhão a", None, false),
        (Uuid::now_v7(), property, "talhão a", None, false),
    ] {
        assert_eq!(
            fields
                .name_taken(company_id, property_id, name, except)
                .await
                .unwrap(),
            taken,
            "{name}"
        );
    }

    let mut pair = Field::new(s.company_id, property, "talhão a", 10_000).unwrap();
    fields
        .register(&pair, &action(s.company_id, pair.id()))
        .await
        .unwrap();
    pair.change_area(20_000).unwrap();
    fields
        .save(&pair, &action(s.company_id, pair.id()))
        .await
        .unwrap();
    let stored = fields.find(s.company_id, pair.id()).await.unwrap().unwrap();
    assert_eq!((stored.name(), stored.area_m2()), ("talhão a", 20_000));

    let removed = Field::new(s.company_id, None, "Talhão C", 10_000).unwrap();
    fields
        .register(&removed, &action(s.company_id, removed.id()))
        .await
        .unwrap();
    remove_field(&pool, &removed).await;
    assert!(
        !fields
            .name_taken(s.company_id, None, "talhão c", None)
            .await
            .unwrap()
    );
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
    let record = harvest_record(&s, 30_000_500, 28_500_000);
    PgHarvestRecordRepository::new(pool.clone())
        .register(&record, &action(s.company_id, record.id()), None)
        .await
        .unwrap();

    let machine = Machine::new(
        s.company_id,
        "Caminhão",
        MachineKind::Truck,
        Some("ABC1D23"),
    )
    .unwrap();
    PgMachineRepository::new(pool.clone())
        .register(&machine, &action(s.company_id, machine.id()))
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
            "lavoura/itens_das_aplicacoes.csv",
            "lavoura/colheitas.csv",
            "lavoura/maquinas.csv"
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
    assert!(text(5).contains(
        "Id;Id do plantio;Data da colheita;Peso líquido (kg);Peso final (kg);Id do destino;\
         Código do ticket;Observação;Criada em;Removida em\r\n"
    ));
    assert!(text(5).contains(&format!(
        "{};{};10/03/2026;30000,5;28500;;T-1;Úmida;",
        record.id(),
        s.planting.id()
    )));
    assert!(text(6).contains("Id;Nome;Tipo;Placa ou número de série;Ativa;Criada em"));
    assert!(text(6).contains(&format!("{};Caminhão;Caminhão;ABC1D23;Sim;", machine.id())));
    assert!(none.is_empty());
}

#[sqlx::test(migrations = false)]
async fn machines_are_filtered_versioned_and_keep_their_name_in_any_case(pool: PgPool) {
    migrate(&pool).await;
    let company_id = Uuid::now_v7();
    let machines = PgMachineRepository::new(pool.clone());
    let tractor = Machine::new(company_id, "Trator azul", MachineKind::Tractor, None).unwrap();
    let truck = Machine::new(company_id, "Caminhão", MachineKind::Truck, Some("ABC1D23")).unwrap();
    let elsewhere =
        Machine::new(Uuid::now_v7(), "Trator azul", MachineKind::Tractor, None).unwrap();
    for machine in [&tractor, &truck, &elsewhere] {
        machines
            .register(machine, &action(machine.company_id(), machine.id()))
            .await
            .unwrap();
    }
    let mut sold = truck.clone();
    sold.set_active(false);
    machines
        .save(&sold, &action(company_id, sold.id()))
        .await
        .unwrap();

    let listed = async |search: Option<&str>, active: Option<bool>| {
        let filter = MachineFilter {
            search: search.map(str::to_string),
            active,
        };
        let page = machines
            .list(
                company_id,
                &filter,
                &shared_kernel::PageRequest::new(None, None).unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(page.total, page.items.len() as i64);
        page.items.iter().map(Machine::id).collect::<Vec<_>>()
    };
    assert_eq!(listed(None, None).await, [truck.id(), tractor.id()]);
    assert_eq!(listed(None, Some(true)).await, [tractor.id()]);
    assert_eq!(listed(Some("abc1"), None).await, [truck.id()]);
    assert!(matches!(
        machines.save(&sold, &action(company_id, sold.id())).await,
        Err(RepositoryError::Conflict(_))
    ));
    let stored = machines.find(company_id, truck.id()).await.unwrap();
    assert_eq!(
        stored.map(|machine| (machine.is_active(), machine.version())),
        Some((false, 1))
    );
    assert_eq!(
        machines.find(company_id, elsewhere.id()).await.unwrap(),
        None
    );

    for (name, except, taken) in [
        ("TRATOR AZUL", None, true),
        ("Trator azul", Some(tractor.id()), false),
        ("caminhão", None, true),
        ("Grade", None, false),
    ] {
        assert_eq!(
            machines.name_taken(company_id, name, except).await.unwrap(),
            taken,
            "{name}"
        );
    }
    assert_eq!(
        find_machines(&pool, company_id, &[truck.id(), elsewhere.id()])
            .await
            .unwrap(),
        [MachineSummary {
            id: truck.id(),
            name: "Caminhão".to_string(),
            active: false,
        }]
    );
    let insert = |name: &str, kind: &str| {
        format!(
            "INSERT INTO farming.machines (id, company_id, name, kind, created_at)
             VALUES (gen_random_uuid(), '{company_id}', '{name}', '{kind}', now())"
        )
    };
    assert_eq!(
        refused_by(&pool, &insert("trator AZUL", "tractor")).await,
        "machines_name_key"
    );
    assert_eq!(
        refused_by(&pool, &insert("Grade", "plow")).await,
        "machines_kind_check"
    );
}

fn harvest_record(s: &Seed, net_grams: i64, final_grams: i64) -> HarvestRecord {
    HarvestRecord::new(NewHarvestRecord {
        planting: &s.planting,
        field: &s.field,
        today: "2026-04-30".parse().unwrap(),
        harvested_on: "2026-03-10".parse().unwrap(),
        net_grams,
        final_grams,
        destination_id: None,
        ticket_code: Some("T-1"),
        notes: Some("Úmida"),
    })
    .unwrap()
}

#[sqlx::test(migrations = false)]
async fn colheitas_are_listed_summed_versioned_purged_and_keep_their_plantio_in_use(pool: PgPool) {
    migrate(&pool).await;
    let s = seed(&pool).await;
    let records = PgHarvestRecordRepository::new(pool.clone());
    let plantings = PgPlantingRepository::new(pool.clone());
    let first = harvest_record(&s, 90_000_000, 87_120_000);
    let second = harvest_record(&s, 90_000_000, 87_120_000);
    let mut removed = harvest_record(&s, 1_000, 1_000);
    for record in [&first, &second, &removed] {
        records
            .register(record, &action(s.company_id, record.id()), None)
            .await
            .unwrap();
    }
    removed.remove(chrono::Utc::now());
    records
        .save(&removed, &action(s.company_id, removed.id()))
        .await
        .unwrap();
    let page = shared_kernel::PageRequest::new(None, None).unwrap();

    let all = records
        .list(s.company_id, &HarvestRecordFilter::default(), &page)
        .await
        .unwrap();
    let by_ticket = records
        .list(
            s.company_id,
            &HarvestRecordFilter {
                ticket_code: Some("T-1".to_string()),
                property_id: Some(s.property.id()),
                harvest_id: Some(s.planting.harvest_id()),
                ..HarvestRecordFilter::default()
            },
            &page,
        )
        .await
        .unwrap();
    let elsewhere = records
        .list(Uuid::now_v7(), &HarvestRecordFilter::default(), &page)
        .await
        .unwrap();
    let totals = records
        .totals(s.company_id, &[s.planting.id()])
        .await
        .unwrap();
    let foreign = records
        .totals(Uuid::now_v7(), &[s.planting.id()])
        .await
        .unwrap();

    assert_eq!(all.total, 2);
    assert_eq!(
        all.items.iter().map(HarvestRecord::id).collect::<Vec<_>>(),
        [second.id(), first.id()]
    );
    assert_eq!(by_ticket.total, 2);
    assert!(elsewhere.items.is_empty());
    assert_eq!(
        totals.get(&s.planting.id()),
        Some(&HarvestTotals {
            net_grams: 180_000_000,
            final_grams: 174_240_000,
        })
    );
    assert!(foreign.is_empty());
    assert!(
        records
            .find(Uuid::now_v7(), first.id())
            .await
            .unwrap()
            .is_none()
    );

    assert!(matches!(
        records
            .save(&removed, &action(s.company_id, removed.id()))
            .await,
        Err(RepositoryError::Conflict(_))
    ));
    let mut gone = s.planting.clone();
    gone.remove(chrono::Utc::now());
    assert!(matches!(
        plantings
            .save(&gone, &action(s.company_id, gone.id()))
            .await,
        Err(RepositoryError::Conflict(_))
    ));
    records
        .purge(&first, &action(s.company_id, first.id()))
        .await
        .unwrap();
    assert!(
        records
            .find(s.company_id, first.id())
            .await
            .unwrap()
            .is_none()
    );
}

#[sqlx::test(migrations = false)]
async fn a_colheita_on_a_plantio_removed_meanwhile_is_a_conflict_and_the_company_purge_deletes_it(
    pool: PgPool,
) {
    migrate(&pool).await;
    let s = seed(&pool).await;
    let records = PgHarvestRecordRepository::new(pool.clone());
    let kept = harvest_record(&s, 1_000, 900);
    records
        .register(&kept, &action(s.company_id, kept.id()), None)
        .await
        .unwrap();
    sqlx::query("UPDATE farming.plantings SET deleted_at = now() WHERE id = $1")
        .bind(s.planting.id())
        .execute(&pool)
        .await
        .unwrap();
    let late = harvest_record(&s, 1_000, 900);

    assert!(matches!(
        records
            .register(&late, &action(s.company_id, late.id()), None)
            .await,
        Err(RepositoryError::Conflict(what)) if what == "plantings_active"
    ));
    let companies = PgCompanyDataRepository::new(pool.clone());
    assert_eq!(
        companies.count(s.company_id).await.unwrap().harvest_records,
        1
    );
    let entry = shared_kernel::events::InboxEntry {
        event_id: Uuid::now_v7(),
        subscriber: "farming.CompanyPurged",
    };
    assert!(
        companies
            .purge(s.company_id, &action(s.company_id, s.company_id), &entry)
            .await
            .unwrap()
    );
    let left: i64 = sqlx::query_scalar("SELECT count(*) FROM farming.harvest_records")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(left, 0);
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

#[sqlx::test(migrations = false)]
async fn the_ticket_code_filter_takes_the_whole_code_in_any_case_and_the_period_is_inclusive(
    pool: PgPool,
) {
    migrate(&pool).await;
    let s = seed(&pool).await;
    let records = PgHarvestRecordRepository::new(pool.clone());
    let page = shared_kernel::PageRequest::new(None, None).unwrap();
    let on = |day: &str, code: &str| {
        HarvestRecord::new(NewHarvestRecord {
            planting: &s.planting,
            field: &s.field,
            today: "2026-04-30".parse().unwrap(),
            harvested_on: day.parse().unwrap(),
            net_grams: 2_000,
            final_grams: 1_000,
            destination_id: None,
            ticket_code: Some(code),
            notes: None,
        })
        .unwrap()
    };
    let exact = on("2026-03-10", "T-1");
    for record in [
        &exact,
        &on("2026-03-11", "T-10"),
        &on("2026-03-09", "t-1"),
        &on("2026-03-13", "XT-1"),
    ] {
        records
            .register(record, &action(s.company_id, record.id()), None)
            .await
            .unwrap();
    }
    let list = |filter: HarvestRecordFilter| {
        let records = &records;
        let page = &page;
        let company_id = s.company_id;
        async move { records.list(company_id, &filter, page).await.unwrap() }
    };

    let by_ticket = list(HarvestRecordFilter {
        ticket_code: Some(" t-1 ".to_string()),
        ..HarvestRecordFilter::default()
    })
    .await;
    let by_period = list(HarvestRecordFilter {
        harvested_from: Some("2026-03-10".parse().unwrap()),
        harvested_to: Some("2026-03-11".parse().unwrap()),
        ..HarvestRecordFilter::default()
    })
    .await;
    let wildcard = list(HarvestRecordFilter {
        ticket_code: Some("T-%".to_string()),
        ..HarvestRecordFilter::default()
    })
    .await;

    assert_eq!(by_ticket.total, 2);
    assert_eq!(by_ticket.items[0].id(), exact.id());
    assert_eq!(by_period.total, 2);
    assert_eq!(wildcard.total, 0);
}

#[sqlx::test(migrations = false)]
async fn a_repeated_ticket_code_is_found_ignoring_case_and_spaces_only_in_the_company(
    pool: PgPool,
) {
    migrate(&pool).await;
    let s = seed(&pool).await;
    let records = PgHarvestRecordRepository::new(pool.clone());
    let record = harvest_record(&s, 1_000, 900);
    records
        .register(&record, &action(s.company_id, record.id()), None)
        .await
        .unwrap();
    let id_of = async |company_id: Uuid, code: &str, except: Uuid| {
        records
            .find_by_ticket(company_id, code, None, except)
            .await
            .unwrap()
            .map(|found| found.id())
    };
    let other = Uuid::now_v7();

    let found = id_of(s.company_id, " t-1 ", other).await;
    let different = id_of(s.company_id, "T-10", other).await;
    let itself = id_of(s.company_id, "T-1", record.id()).await;
    let elsewhere = id_of(Uuid::now_v7(), "T-1", other).await;
    let mut removed = record.clone();
    removed.remove(chrono::Utc::now());
    records
        .save(&removed, &action(s.company_id, removed.id()))
        .await
        .unwrap();
    let after_removal = id_of(s.company_id, "T-1", other).await;

    assert_eq!(found, Some(record.id()));
    assert_eq!([different, itself, elsewhere, after_removal], [None; 4]);
}

#[sqlx::test(migrations = false)]
async fn the_ticket_of_the_grain_merchant_is_kept_changed_and_cleared(pool: PgPool) {
    migrate(&pool).await;
    let s = seed(&pool).await;
    let records = PgHarvestRecordRepository::new(pool.clone());
    let ticket = LinkedTicket {
        company_id: Uuid::now_v7(),
        id: Uuid::now_v7(),
        code: "4521".to_string(),
        weighed_on: "2026-03-09".parse().unwrap(),
        net_grams: 30_000,
        final_grams: 29_000,
    };
    let mut record = harvest_record(&s, 1_000, 900);
    record.link_ticket(Some(ticket.clone()));
    records
        .register(&record, &action(s.company_id, record.id()), None)
        .await
        .unwrap();
    let stored = async || {
        records
            .find(s.company_id, record.id())
            .await
            .unwrap()
            .unwrap()
    };
    let linked = async |company_id: Uuid| {
        records
            .linked_to_tickets(company_id, &[ticket.id, Uuid::now_v7()])
            .await
            .unwrap()
            .into_iter()
            .map(|found| found.id())
            .collect::<Vec<_>>()
    };

    let mut kept = stored().await;
    let repeated = records
        .find_by_ticket(s.company_id, "outro", Some(ticket.id), Uuid::now_v7())
        .await
        .unwrap();
    let (own, elsewhere) = (linked(s.company_id).await, linked(Uuid::now_v7()).await);
    assert_eq!(kept.ticket(), Some(&ticket));
    kept.link_ticket(None);
    records
        .save(&kept, &action(s.company_id, kept.id()))
        .await
        .unwrap();

    assert_eq!(repeated.map(|found| found.id()), Some(record.id()));
    assert_eq!(own, [record.id()]);
    assert!(elsewhere.is_empty());
    assert_eq!(stored().await.ticket(), None);
    assert!(linked(s.company_id).await.is_empty());
}

#[sqlx::test(migrations = false)]
async fn huge_weights_do_not_break_the_totals(pool: PgPool) {
    migrate(&pool).await;
    let s = seed(&pool).await;
    let records = PgHarvestRecordRepository::new(pool.clone());
    for _ in 0..2 {
        let record = HarvestRecord::restore(StoredHarvestRecord {
            id: Uuid::now_v7(),
            company_id: s.company_id,
            planting_id: s.planting.id(),
            harvested_on: "2026-03-10".parse().unwrap(),
            net_grams: i64::MAX - 1,
            final_grams: i64::MAX - 1,
            destination_id: None,
            ticket_code: None,
            ticket: None,
            notes: None,
            version: 0,
            created_at: chrono::Utc::now(),
            deleted_at: None,
        })
        .unwrap();
        records
            .register(&record, &action(s.company_id, record.id()), None)
            .await
            .unwrap();
    }

    let totals = records.totals(s.company_id, &[s.planting.id()]).await;

    assert!(
        !matches!(totals, Err(RepositoryError::Unexpected(_))),
        "{totals:?}"
    );
}

#[sqlx::test(migrations = false)]
async fn the_colheitas_down_migration_refuses_while_rows_exist_and_drops_the_table_when_empty(
    pool: PgPool,
) {
    migrate(&pool).await;
    let s = seed(&pool).await;
    let records = PgHarvestRecordRepository::new(pool.clone());
    let record = harvest_record(&s, 1_000, 900);
    records
        .register(&record, &action(s.company_id, record.id()), None)
        .await
        .unwrap();
    let down =
        include_str!("../../../migrations/20261027180000_create_farming_harvest_records.down.sql");
    let up =
        include_str!("../../../migrations/20261027180000_create_farming_harvest_records.up.sql");
    let table_exists = || async {
        sqlx::query_scalar::<_, bool>("SELECT to_regclass('farming.harvest_records') IS NOT NULL")
            .fetch_one(&pool)
            .await
            .unwrap()
    };

    let refused = sqlx::raw_sql(sqlx::AssertSqlSafe(down.to_string()))
        .execute(&pool)
        .await;
    assert!(refused.is_err());
    assert!(table_exists().await);

    sqlx::query("DELETE FROM farming.harvest_records")
        .execute(&pool)
        .await
        .unwrap();
    sqlx::raw_sql(sqlx::AssertSqlSafe(down.to_string()))
        .execute(&pool)
        .await
        .unwrap();
    assert!(!table_exists().await);
    sqlx::raw_sql(sqlx::AssertSqlSafe(up.to_string()))
        .execute(&pool)
        .await
        .unwrap();
    assert!(table_exists().await);
}

async fn remove_field(pool: &PgPool, field: &Field) {
    sqlx::query("UPDATE farming.fields SET deleted_at = now() WHERE id = $1")
        .bind(field.id())
        .execute(pool)
        .await
        .unwrap();
}

#[sqlx::test(migrations = false)]
async fn the_harvested_grams_equal_the_list_of_colheitas_even_on_a_removed_field(pool: PgPool) {
    migrate(&pool).await;
    let s = seed(&pool).await;
    let other = seed(&pool).await;
    let date = |text: &str| -> chrono::NaiveDate { text.parse().unwrap() };
    let (safra, second_safra) = (s.planting.harvest_id(), Uuid::now_v7());
    let second = planting(&s.field, second_safra);
    PgPlantingRepository::new(pool.clone())
        .register(&second, &action(s.company_id, second.id()))
        .await
        .unwrap();
    for (seed, planting_id, on, removed, final_grams) in [
        (&s, s.planting.id(), "2026-01-31", false, 9_000),
        (&s, s.planting.id(), "2026-02-01", false, 60_000),
        (&s, s.planting.id(), "2026-02-28", false, 1_500),
        (&s, s.planting.id(), "2026-04-30", false, 700),
        (&s, s.planting.id(), "2026-05-01", false, 9_000),
        (&s, s.planting.id(), "2026-02-10", true, 9_000),
        (&s, second.id(), "2026-02-10", false, 20),
        (&other, other.planting.id(), "2026-02-10", false, 9_000),
    ] {
        sqlx::query(
            "INSERT INTO farming.harvest_records
               (id, company_id, planting_id, harvested_on, net_grams, final_grams, created_at,
                deleted_at)
             VALUES (gen_random_uuid(), $1, $2, $3, 1000000, $4, now(),
                     CASE WHEN $5 THEN now() END)",
        )
        .bind(seed.company_id)
        .bind(planting_id)
        .bind(date(on))
        .bind(final_grams)
        .bind(removed)
        .execute(&pool)
        .await
        .unwrap();
    }
    remove_field(&pool, &s.field).await;
    let (from, until) = (date("2026-02-01"), date("2026-05-01"));
    let mut conn = pool.acquire().await.unwrap();

    let one = find_harvested_by_month(&mut conn, s.company_id, &[safra], from, until)
        .await
        .unwrap();
    let both = [safra, second_safra, other.planting.harvest_id()];
    let both = find_harvested_by_month(&mut conn, s.company_id, &both, from, until)
        .await
        .unwrap();
    let none = find_harvested_by_month(&mut conn, s.company_id, &[], from, until)
        .await
        .unwrap();

    assert_eq!(
        one,
        [(date("2026-02-01"), 61_500), (date("2026-04-01"), 700)]
    );
    assert_eq!(both[0].1, 61_520);
    assert!(none.is_empty());
    let listed = PgHarvestRecordRepository::new(pool.clone())
        .list(
            s.company_id,
            &HarvestRecordFilter {
                harvest_id: Some(safra),
                harvested_from: Some(from),
                harvested_to: Some(date("2026-04-30")),
                ..HarvestRecordFilter::default()
            },
            &shared_kernel::PageRequest::new(None, None).unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(
        one.iter().map(|(_, grams)| grams).sum::<i64>(),
        listed
            .items
            .iter()
            .map(HarvestRecord::final_grams)
            .sum::<i64>()
    );
}

#[sqlx::test(migrations = false)]
async fn the_planting_costs_are_of_the_posted_applications_even_on_a_removed_field(pool: PgPool) {
    migrate(&pool).await;
    let s = seed(&pool).await;
    let other = seed(&pool).await;
    for (seed, status, cost) in [
        (&s, "posted", Some(1_000)),
        (&s, "posted", Some(234)),
        (&s, "requested", None),
        (&s, "canceled", Some(9_000)),
        (&other, "posted", Some(9_000)),
    ] {
        sqlx::query(
            "WITH application AS (
               INSERT INTO farming.applications
                 (id, company_id, planting_id, started_on, applied_area_m2, stock_status, created_at)
               VALUES (gen_random_uuid(), $1, $2, '2026-01-10', 10000, $3, now()) RETURNING id
             )
             INSERT INTO farming.application_items
               (application_id, product_id, position, dose_per_area, dose_area_unit, quantity,
                movement_id, cost)
             SELECT id, gen_random_uuid(), 0, 1, 'hectare', 1,
                    CASE WHEN $4::bigint IS NOT NULL THEN gen_random_uuid() END, $4
             FROM application",
        )
        .bind(seed.company_id)
        .bind(seed.planting.id())
        .bind(status)
        .bind(cost)
        .execute(&pool)
        .await
        .unwrap();
    }
    let safra = s.planting.harvest_id();
    sqlx::query(
        "INSERT INTO farming.plantings
           (id, company_id, field_id, harvest_id, planted_area_m2, created_at, deleted_at)
         VALUES (gen_random_uuid(), $1, $2, $3, 10000, now(), now())",
    )
    .bind(s.company_id)
    .bind(s.loose.id())
    .bind(safra)
    .execute(&pool)
    .await
    .unwrap();
    remove_field(&pool, &s.field).await;
    let mut conn = pool.acquire().await.unwrap();

    let costs = find_planting_costs(&mut conn, s.company_id, safra)
        .await
        .unwrap();
    let elsewhere = find_planting_costs(&mut conn, other.company_id, safra)
        .await
        .unwrap();

    assert_eq!(
        costs,
        [PlantingCost {
            planting_id: s.planting.id(),
            field_name: "Talhão A".to_string(),
            property_name: Some("Paraúna".to_string()),
            planted_area_m2: 1_210_000,
            applications: 1_234,
        }]
    );
    assert!(elsewhere.is_empty());
}

#[sqlx::test(migrations = false)]
async fn the_planting_yields_leave_out_a_field_without_a_colheita(pool: PgPool) {
    migrate(&pool).await;
    let s = seed(&pool).await;
    let other = seed(&pool).await;
    let safra = s.planting.harvest_id();
    let unharvested = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO farming.plantings
           (id, company_id, field_id, harvest_id, planted_area_m2, created_at)
         VALUES ($1, $2, $3, $4, 10000, now())",
    )
    .bind(unharvested)
    .bind(s.company_id)
    .bind(s.loose.id())
    .bind(safra)
    .execute(&pool)
    .await
    .unwrap();
    let records = PgHarvestRecordRepository::new(pool.clone());
    for (seed, final_grams) in [(&s, 60_000), (&s, 1_500), (&other, 9_000)] {
        let record = harvest_record(seed, 1_000_000, final_grams);
        records
            .register(&record, &action(seed.company_id, record.id()), None)
            .await
            .unwrap();
    }
    sqlx::query(
        "INSERT INTO farming.harvest_records
           (id, company_id, planting_id, harvested_on, net_grams, final_grams, created_at,
            deleted_at)
         SELECT gen_random_uuid(), $1, planting_id, '2026-02-10', 9000, 9000, now(), now()
         FROM unnest(ARRAY[$2, $3]::uuid[]) planting_id",
    )
    .bind(s.company_id)
    .bind(s.planting.id())
    .bind(unharvested)
    .execute(&pool)
    .await
    .unwrap();
    remove_field(&pool, &s.field).await;
    let mut conn = pool.acquire().await.unwrap();

    let yields = find_planting_yields(&mut conn, s.company_id, safra)
        .await
        .unwrap();
    let elsewhere = find_planting_yields(&mut conn, other.company_id, safra)
        .await
        .unwrap();

    assert_eq!(
        yields,
        [PlantingYield {
            planting_id: s.planting.id(),
            field_name: "Talhão A".to_string(),
            property_name: Some("Paraúna".to_string()),
            planted_area_m2: 1_210_000,
            final_grams: 61_500,
        }]
    );
    assert!(elsewhere.is_empty());
}

#[sqlx::test(migrations = false)]
async fn the_down_migrations_refuse_to_erase_a_saved_machine_or_ticket(pool: PgPool) {
    migrate(&pool).await;
    let s = seed(&pool).await;
    let records = PgHarvestRecordRepository::new(pool.clone());
    let mut record = harvest_record(&s, 1_000, 900);
    record.link_ticket(Some(LinkedTicket {
        company_id: Uuid::now_v7(),
        id: Uuid::now_v7(),
        code: "4521".to_string(),
        weighed_on: "2026-03-09".parse().unwrap(),
        net_grams: 30_000,
        final_grams: 29_000,
    }));
    records
        .register(&record, &action(s.company_id, record.id()), None)
        .await
        .unwrap();
    let ticket =
        include_str!("../../../migrations/20270202110000_add_harvest_record_ticket.down.sql");
    let machine =
        include_str!("../../../migrations/20270202100000_add_application_machine.down.sql");
    let undo = async |down: &'static str| sqlx::raw_sql(down).execute(&pool).await;

    assert!(undo(ticket).await.is_err());
    sqlx::query("UPDATE farming.harvest_records SET deleted_at = now()")
        .execute(&pool)
        .await
        .unwrap();
    assert!(undo(ticket).await.is_err());
    sqlx::query("DELETE FROM farming.harvest_records")
        .execute(&pool)
        .await
        .unwrap();
    assert!(undo(ticket).await.is_ok());

    sqlx::raw_sql(sqlx::AssertSqlSafe(format!(
        "INSERT INTO farming.machines (id, company_id, name, kind, active, version, created_at)
         VALUES ('{0}', '{0}', 'Trator azul', 'tractor', true, 0, now());
         INSERT INTO farming.applications
           (id, company_id, planting_id, started_on, applied_area_m2, stock_status, created_at,
            machine_id)
         VALUES ('{0}', '{0}', '{1}', '2026-01-10', 10000, 'posted', now(), '{0}');",
        s.company_id,
        s.planting.id()
    )))
    .execute(&pool)
    .await
    .unwrap();
    assert!(undo(machine).await.is_err());
    sqlx::query("UPDATE farming.applications SET machine_id = NULL")
        .execute(&pool)
        .await
        .unwrap();
    assert!(undo(machine).await.is_ok());
}
