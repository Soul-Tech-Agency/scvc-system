use chrono::{Duration, Utc};
use shared_kernel::events::{ActionPerformed, InboxEntry};
use shared_kernel::export::ExportEntry;
use shared_kernel::{Actor, RepositoryError};
use sqlx::PgPool;
use uuid::Uuid;

use super::export::export_company;
use super::purchase_request_repository::PgPurchaseRequestRepository;
use super::queries::find_purchase_requests;
use super::settings_repository::PgSettingsRepository;
use super::testing::migrate;
use crate::application::repositories::traits::purchase_request_repository::PurchaseRequestRepository;
use crate::application::repositories::traits::settings_repository::SettingsRepository;
use crate::application::usecases::fixtures::{Kit, pick, year};
use crate::application::usecases::today;
use crate::enterprise::entities::purchase_request::{Purchase, PurchaseRequest, RequestChanges};
use crate::enterprise::entities::settings::Settings;
use crate::enterprise::value_objects::expense_link::{ExpenseLink, ExpenseOrigin};
use crate::enterprise::value_objects::request_number::RequestNumber;

fn action(actor: &Actor, id: Uuid) -> ActionPerformed {
    ActionPerformed::new(actor, "procurement.test", "purchase_request", id)
}

async fn registered(
    repository: &PgPurchaseRequestRepository,
    kit: &Kit,
    request: &PurchaseRequest,
) {
    repository
        .register(request, &action(&kit.owner(), request.id()))
        .await
        .unwrap();
}

fn bought_with_everything(kit: &Kit) -> PurchaseRequest {
    let (mut request, [_, _, c]) = kit.quoted_request();
    request.renumber(RequestNumber::new(year(), 1).unwrap());
    request
        .update(
            RequestChanges {
                product_id: Some(Some(kit.oil)),
                quantity: Some(rust_decimal::Decimal::new(25, 1)),
                notes: Some(Some("Urgente".to_string())),
                ..RequestChanges::default()
            },
            today(),
        )
        .unwrap();
    request
        .choose(
            &pick(c, Some("Entrega no mesmo dia")),
            true,
            Some(kit.owner_id),
            Utc::now(),
        )
        .unwrap();
    request
        .approve(Some("Pode comprar"), kit.owner_id, Utc::now())
        .unwrap();
    request
        .buy(
            &Purchase {
                selection: Default::default(),
                bought_on: Some(today()),
                bought_by: Some("Marquinho".to_string()),
            },
            true,
            None,
            today(),
            Utc::now(),
        )
        .unwrap();
    request.record_expense(ExpenseLink::new(
        ExpenseOrigin::InputPurchase,
        Uuid::now_v7(),
        11_000,
        true,
        Utc::now() - Duration::seconds(1),
    ));
    request
}

#[sqlx::test(migrations = false)]
async fn a_request_round_trips_with_every_part(pool: PgPool) {
    migrate(&pool).await;
    let kit = Kit::new();
    let repository = PgPurchaseRequestRepository::new(pool.clone());
    let mut request = bought_with_everything(&kit);
    registered(&repository, &kit, &request).await;
    request
        .update(
            RequestChanges {
                notes: Some(None),
                ..RequestChanges::default()
            },
            today(),
        )
        .unwrap();

    repository
        .save(&request, &action(&kit.owner(), request.id()), &[])
        .await
        .unwrap();
    let found = repository
        .find(kit.company_id, request.id())
        .await
        .unwrap()
        .unwrap();

    let names: Vec<&str> = found
        .quotes()
        .iter()
        .map(|quote| quote.store_name())
        .collect();
    assert_eq!(names, ["Loja A", "Loja B", "Loja C"]);
    assert_eq!(found.status(), request.status());
    assert_eq!(found.product_id(), Some(kit.oil));
    assert_eq!(found.notes(), None);
    assert_eq!(found.quantity().value().to_string(), "2.5");
    let choice = found.choice().unwrap();
    assert_eq!(choice.store_name(), "Loja C");
    assert_eq!(choice.amount(), 11_125);
    assert_eq!(choice.reason(), Some("Entrega no mesmo dia"));
    assert_eq!(choice.chosen_by(), Some(kit.owner_id));
    let approval = found.approval().unwrap();
    assert_eq!(approval.note(), Some("Pode comprar"));
    assert_eq!(approval.decided_by(), kit.owner_id);
    assert_eq!(found.bought(), request.bought());
    let expense = found.expense().unwrap();
    assert_eq!(expense.origin(), ExpenseOrigin::InputPurchase);
    assert_eq!(expense.amount(), 11_000);
    assert!(expense.recorded());
    assert_eq!(found.version(), 1);
}

#[sqlx::test(migrations = false)]
async fn a_stale_version_writes_nothing(pool: PgPool) {
    migrate(&pool).await;
    let kit = Kit::new();
    let repository = PgPurchaseRequestRepository::new(pool.clone());
    let request = kit.new_request(1, "Areia");
    registered(&repository, &kit, &request).await;
    let mut first = request.clone();
    first.cancel(Some("Não precisa"), Utc::now()).unwrap();
    repository
        .save(&first, &action(&kit.owner(), first.id()), &[])
        .await
        .unwrap();
    let mut stale = request.clone();
    stale
        .update(
            RequestChanges {
                notes: Some(Some("x".to_string())),
                ..RequestChanges::default()
            },
            today(),
        )
        .unwrap();

    let result = repository
        .save(&stale, &action(&kit.owner(), stale.id()), &[])
        .await;

    assert!(matches!(result, Err(RepositoryError::Conflict(_))));
    let found = repository
        .find(kit.company_id, request.id())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(found.notes(), None);
    assert!(found.cancellation().is_some());
}

#[sqlx::test(migrations = false)]
async fn registering_a_number_already_taken_is_a_conflict(pool: PgPool) {
    migrate(&pool).await;
    let kit = Kit::new();
    let repository = PgPurchaseRequestRepository::new(pool.clone());
    registered(&repository, &kit, &kit.new_request(1, "Areia")).await;

    let again = repository
        .register(
            &kit.new_request(1, "Prego"),
            &action(&kit.owner(), Uuid::now_v7()),
        )
        .await;
    let skipped = repository
        .register(
            &kit.new_request(3, "Prego"),
            &action(&kit.owner(), Uuid::now_v7()),
        )
        .await;

    assert!(matches!(again, Err(RepositoryError::Conflict(_))));
    assert!(matches!(skipped, Err(RepositoryError::Conflict(_))));
    assert_eq!(
        repository
            .highest_sequence(kit.company_id, year())
            .await
            .unwrap(),
        1
    );
}

#[sqlx::test(migrations = false)]
async fn an_event_already_received_writes_nothing(pool: PgPool) {
    migrate(&pool).await;
    let kit = Kit::new();
    let repository = PgPurchaseRequestRepository::new(pool.clone());
    let request = kit.new_request(1, "Areia");
    registered(&repository, &kit, &request).await;
    let entry = InboxEntry {
        event_id: Uuid::now_v7(),
        subscriber: "procurement.PurchaseRequestExpenseChanged",
    };
    let mut changed = request.clone();
    changed.record_expense(ExpenseLink::new(
        ExpenseOrigin::Title,
        Uuid::now_v7(),
        100,
        true,
        Utc::now(),
    ));

    let first = repository
        .save_received(&changed, &action(&kit.system(), request.id()), &entry)
        .await
        .unwrap();
    let again = repository
        .save_received(&changed, &action(&kit.system(), request.id()), &entry)
        .await
        .unwrap();
    let received = repository.receive(&entry).await.unwrap();

    assert!(first);
    assert!(!again);
    assert!(!received);
}

#[sqlx::test(migrations = false)]
async fn the_settings_are_written_on_the_first_change(pool: PgPool) {
    migrate(&pool).await;
    let kit = Kit::new();
    let repository = PgSettingsRepository::new(pool.clone());

    let default = repository.get(kit.company_id).await.unwrap();
    repository
        .save(
            &Settings::restore(kit.company_id, true),
            &action(&kit.owner(), kit.company_id),
        )
        .await
        .unwrap();
    repository
        .save(
            &Settings::restore(kit.company_id, false),
            &action(&kit.owner(), kit.company_id),
        )
        .await
        .unwrap();

    assert!(!default.approval_required());
    assert!(
        !repository
            .get(kit.company_id)
            .await
            .unwrap()
            .approval_required()
    );
    let rows: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM procurement.settings")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(rows, 1);
}

#[sqlx::test(migrations = false)]
async fn finance_finds_the_companys_requests_by_id(pool: PgPool) {
    migrate(&pool).await;
    let kit = Kit::new();
    let other = Kit::new();
    let repository = PgPurchaseRequestRepository::new(pool.clone());
    let mine = kit.new_request(12, "Cimento");
    let mut first = kit.new_request(1, "Areia");
    first.renumber(RequestNumber::new(year(), 1).unwrap());
    registered(&repository, &kit, &first).await;
    for sequence in 2..=11 {
        registered(&repository, &kit, &kit.new_request(sequence, "Prego")).await;
    }
    registered(&repository, &kit, &mine).await;
    let foreign = other.new_request(1, "Areia");
    registered(&repository, &other, &foreign).await;

    let found = find_purchase_requests(&pool, kit.company_id, &[mine.id(), foreign.id()])
        .await
        .unwrap();

    assert_eq!(found.len(), 1);
    assert_eq!(found[0].id, mine.id());
    assert_eq!(found[0].number, format!("012/{}", year()));
    assert_eq!(found[0].status, "waiting");
    assert_eq!(found[0].item, "Cimento");
}

fn file(entries: &[ExportEntry], path: &str) -> String {
    let entry = entries.iter().find(|entry| entry.path() == path).unwrap();
    String::from_utf8(entry.bytes().to_vec()).unwrap()
}

#[sqlx::test(migrations = false)]
async fn the_export_writes_the_requests_quotes_and_settings(pool: PgPool) {
    migrate(&pool).await;
    let kit = Kit::new();
    let repository = PgPurchaseRequestRepository::new(pool.clone());
    let request = bought_with_everything(&kit);
    registered(&repository, &kit, &request).await;

    let entries = export_company(&pool, kit.company_id).await.unwrap();

    let paths: Vec<&str> = entries.iter().map(|entry| entry.path()).collect();
    assert_eq!(
        paths,
        [
            "compras_internas/pedidos_de_compra.csv",
            "compras_internas/cotacoes.csv",
            "compras_internas/configuracoes.csv",
        ]
    );
    let requests = file(&entries, "compras_internas/pedidos_de_compra.csv");
    let row = requests.lines().nth(1).unwrap();
    assert!(row.contains(&format!("001/{}", year())), "{row}");
    assert!(
        row.contains(";2,5;Saco;Comprado;Zé (oficina);Urgente;"),
        "{row}"
    );
    assert!(
        row.contains(";Loja C;111,25;Entrega no mesmo dia;Aprovado;Loja C;111,25;Pode comprar;"),
        "{row}"
    );
    assert!(row.contains(";Marquinho;;;Compra de insumos;"), "{row}");
    assert!(row.ends_with(";110,00;Lançada"), "{row}");
    let quotes = file(&entries, "compras_internas/cotacoes.csv");
    assert_eq!(quotes.lines().count(), 4);
    assert!(quotes.contains(";Loja B;41,00;0,00;102,50\r"), "{quotes}");
    let settings = file(&entries, "compras_internas/configuracoes.csv");
    assert!(
        settings.ends_with("Exige aprovação\r\nNão\r\n"),
        "{settings}"
    );
}

#[sqlx::test(migrations = false)]
async fn the_export_of_a_company_without_requests_has_the_headers_only(pool: PgPool) {
    migrate(&pool).await;

    let entries = export_company(&pool, Uuid::now_v7()).await.unwrap();

    assert_eq!(entries.len(), 3);
    assert_eq!(
        file(&entries, "compras_internas/pedidos_de_compra.csv")
            .lines()
            .count(),
        1
    );
}
