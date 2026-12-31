use chrono::{Duration, Utc};
use shared_kernel::events::{ActionPerformed, InboxEntry};
use shared_kernel::export::ExportEntry;
use shared_kernel::{Actor, PageRequest, RepositoryError};
use sqlx::{AssertSqlSafe, PgPool};
use uuid::Uuid;

use super::export::export_company_page;
use super::purchase_request_repository::{
    COUNT_OF_TASK, LIST_OF_TASK, PgPurchaseRequestRepository, load_company,
};
use super::queries::find_purchase_requests;
use super::settings_repository::PgSettingsRepository;
use super::testing::migrate;
use crate::application::repositories::traits::purchase_request_repository::{
    PurchaseRequestFilter, PurchaseRequestRepository, RequestSearch,
};
use crate::application::repositories::traits::settings_repository::SettingsRepository;
use crate::application::usecases::fixtures::{Kit, pick, year};
use crate::application::usecases::today;
use crate::enterprise::entities::purchase_request::{Purchase, PurchaseRequest, RequestChanges};
use crate::enterprise::entities::quote::{Quote, QuoteChanges, QuoteDetails};
use crate::enterprise::entities::settings::Settings;
use crate::enterprise::value_objects::expense_link::{ExpenseLink, ExpenseOrigin};
use crate::enterprise::value_objects::request_number::RequestNumber;
use crate::enterprise::value_objects::request_status::PurchaseRequestStatus;

fn action(actor: &Actor, id: Uuid) -> ActionPerformed {
    ActionPerformed::new(actor, "procurement.test", "purchase_request", id)
}

async fn registered(
    repository: &PgPurchaseRequestRepository,
    kit: &Kit,
    request: &PurchaseRequest,
) {
    let owner = kit.owner();
    let saved = repository
        .register(request, None, &|numbered: &PurchaseRequest| {
            action(&owner, numbered.id())
        })
        .await
        .unwrap()
        .unwrap();
    assert_eq!(saved.number(), request.number());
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
                bought_by: Some("Marcelino".to_string()),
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
async fn registering_takes_the_next_number_of_the_company_and_year(pool: PgPool) {
    migrate(&pool).await;
    let kit = Kit::new();
    let other = Kit::new();
    let repository = PgPurchaseRequestRepository::new(pool.clone());
    let owner = kit.owner();
    let audit = |numbered: &PurchaseRequest| action(&owner, numbered.id());
    registered(&repository, &kit, &kit.new_request(1, "Areia")).await;
    registered(&repository, &other, &other.new_request(1, "Areia")).await;
    let mut last_year = kit.new_request(1, "Cimento");
    last_year.renumber(RequestNumber::new(year() - 1, 1).unwrap());

    let next = repository
        .register(&kit.new_request(1, "Prego"), None, &audit)
        .await
        .unwrap()
        .unwrap();
    let older = repository
        .register(&last_year, None, &audit)
        .await
        .unwrap()
        .unwrap();

    assert_eq!(next.number(), RequestNumber::new(year(), 2).unwrap());
    assert_eq!(older.number(), RequestNumber::new(year() - 1, 1).unwrap());
    let stored = repository
        .find(kit.company_id, next.id())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(stored.number(), next.number());
    let audited: String = sqlx::query_scalar(
        "SELECT payload->'payload'->>'entity_id' FROM outbox.events
         WHERE payload->'payload'->>'entity_id' = $1",
    )
    .bind(next.id().to_string())
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(audited, next.id().to_string());
}

#[sqlx::test(migrations = false)]
async fn twelve_registrations_at_once_get_consecutive_numbers(pool: PgPool) {
    migrate(&pool).await;
    let kit = Kit::new();
    let repository = std::sync::Arc::new(PgPurchaseRequestRepository::new(pool.clone()));
    let mut tasks = tokio::task::JoinSet::new();
    for _ in 0..12 {
        let repository = repository.clone();
        let owner = kit.owner();
        let request = kit.new_request(1, "Prego");
        tasks.spawn(async move {
            repository
                .register(&request, None, &|numbered: &PurchaseRequest| {
                    action(&owner, numbered.id())
                })
                .await
        });
    }

    let mut sequences = Vec::new();
    while let Some(result) = tasks.join_next().await {
        sequences.push(result.unwrap().unwrap().unwrap().number().sequence());
    }
    sequences.sort();

    assert_eq!(sequences, (1..=12).collect::<Vec<_>>());
}

#[sqlx::test(migrations = false)]
async fn the_number_stays_unique_per_company_and_year(pool: PgPool) {
    migrate(&pool).await;
    let kit = Kit::new();
    let repository = PgPurchaseRequestRepository::new(pool.clone());
    let first = kit.new_request(1, "Areia");
    registered(&repository, &kit, &first).await;

    let duplicate = sqlx::query(
        "INSERT INTO procurement.purchase_requests
           (id, company_id, year, sequence, requested_on, item, quantity, unit, requested_by,
            status, created_at)
         VALUES ($1, $2, $3, 1, CURRENT_DATE, 'Prego', 1, 'unit', 'Zé', 'waiting', now())",
    )
    .bind(Uuid::now_v7())
    .bind(kit.company_id)
    .bind(year())
    .execute(&pool)
    .await;

    assert!(matches!(
        duplicate.map_err(RepositoryError::from),
        Err(RepositoryError::Conflict(_))
    ));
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
            &Settings::restore(kit.company_id, true, Some(50_000)),
            &action(&kit.owner(), kit.company_id),
        )
        .await
        .unwrap();
    let written = repository.get(kit.company_id).await.unwrap();
    repository
        .save(
            &Settings::restore(kit.company_id, false, None),
            &action(&kit.owner(), kit.company_id),
        )
        .await
        .unwrap();

    assert!(!default.approval_required());
    assert_eq!(
        written,
        Settings::restore(kit.company_id, true, Some(50_000))
    );
    assert_eq!(
        repository.get(kit.company_id).await.unwrap(),
        Settings::restore(kit.company_id, false, None)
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
    assert_eq!(found[0].version, mine.version());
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

    let (entries, _) = export_company_page(&pool, kit.company_id, 1).await.unwrap();

    let paths: Vec<&str> = entries.iter().map(|entry| entry.path()).collect();
    assert_eq!(
        paths,
        [
            "compras_internas/pedidos_de_compra.csv",
            "compras_internas/cotacoes.csv",
            "compras_internas/configuracoes.csv",
            "compras_internas/arquivos.csv",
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
    assert!(row.contains(";Marcelino;;;Compra de insumos;"), "{row}");
    assert!(row.ends_with(";110,00;Lançada;;;;;"), "{row}");
    let quotes = file(&entries, "compras_internas/cotacoes.csv");
    assert_eq!(quotes.lines().count(), 4);
    assert!(
        quotes.contains(";Loja B;41,00;0,00;102,50;;;0,00;;;\r"),
        "{quotes}"
    );
    let settings = file(&entries, "compras_internas/configuracoes.csv");
    assert!(
        settings.ends_with("Exige aprovação;Aprovação a partir de\r\nNão;\r\n"),
        "{settings}"
    );
}

#[sqlx::test(migrations = false)]
async fn the_export_of_a_company_without_requests_has_the_headers_only(pool: PgPool) {
    migrate(&pool).await;

    let (entries, more) = export_company_page(&pool, Uuid::now_v7(), 1).await.unwrap();

    assert_eq!(entries.len(), 4);
    assert!(!more);
    assert_eq!(
        file(&entries, "compras_internas/pedidos_de_compra.csv")
            .lines()
            .count(),
        1
    );
}

fn typed_purchase(store: &str, amount: i64) -> Purchase {
    Purchase {
        selection: crate::enterprise::entities::purchase_request::Selection {
            store_name: Some(store.to_string()),
            amount: Some(amount),
            ..Default::default()
        },
        bought_on: None,
        bought_by: Some("Marcelino".to_string()),
    }
}

async fn numbers(
    repository: &PgPurchaseRequestRepository,
    company_id: Uuid,
    filter: PurchaseRequestFilter,
) -> Vec<String> {
    repository
        .list(
            company_id,
            &filter,
            &PageRequest::new(Some(1), Some(100)).unwrap(),
        )
        .await
        .unwrap()
        .items
        .iter()
        .map(|request| request.number().to_string())
        .collect()
}

fn number_of(sequence: i32, year: i32) -> String {
    RequestNumber::new(year, sequence).unwrap().to_string()
}

fn search(text: &str) -> Option<RequestSearch> {
    Some(RequestSearch {
        text: text.to_string(),
        number: RequestNumber::parse(text),
    })
}

#[sqlx::test(migrations = false)]
async fn the_list_filters_orders_and_counts_in_sql(pool: PgPool) {
    migrate(&pool).await;
    let kit = Kit::new();
    let other = Kit::new();
    let repository = PgPurchaseRequestRepository::new(pool.clone());
    let mut last_year = kit.new_request(1, "Cimento CP-II");
    last_year.renumber(RequestNumber::new(year() - 1, 1).unwrap());
    let mut oil = kit.new_request(1, "Óleo 15W40");
    oil.update(
        RequestChanges {
            product_id: Some(Some(kit.oil)),
            requested_by: Some("Zé".to_string()),
            requested_on: Some(today() - Duration::days(5)),
            ..RequestChanges::default()
        },
        today(),
    )
    .unwrap();
    let mut nails = kit.new_request(2, "Prego 100%");
    nails
        .buy(
            &typed_purchase("Agropecuária São José", 1_000),
            false,
            None,
            today(),
            Utc::now(),
        )
        .unwrap();
    let mut bolts = kit.new_request(3, "Parafuso_M8");
    bolts.cancel(Some("Não precisa"), Utc::now()).unwrap();
    for request in [&last_year, &oil, &nails, &bolts] {
        registered(&repository, &kit, request).await;
    }
    registered(&repository, &other, &other.new_request(1, "Óleo 15W40")).await;
    let this_year = year();

    let all = numbers(
        &repository,
        kit.company_id,
        PurchaseRequestFilter::default(),
    )
    .await;
    let statuses = numbers(
        &repository,
        kit.company_id,
        PurchaseRequestFilter {
            statuses: vec![
                PurchaseRequestStatus::Bought,
                PurchaseRequestStatus::Canceled,
            ],
            ..PurchaseRequestFilter::default()
        },
    )
    .await;
    let pending = numbers(
        &repository,
        kit.company_id,
        PurchaseRequestFilter {
            pending_expense: Some(true),
            ..PurchaseRequestFilter::default()
        },
    )
    .await;
    let not_pending = numbers(
        &repository,
        kit.company_id,
        PurchaseRequestFilter {
            pending_expense: Some(false),
            ..PurchaseRequestFilter::default()
        },
    )
    .await;
    let period = numbers(
        &repository,
        kit.company_id,
        PurchaseRequestFilter {
            from: Some(today() - Duration::days(5)),
            to: Some(today() - Duration::days(5)),
            ..PurchaseRequestFilter::default()
        },
    )
    .await;
    let asked = numbers(
        &repository,
        kit.company_id,
        PurchaseRequestFilter {
            requested_by: Some("Zé".to_string()),
            ..PurchaseRequestFilter::default()
        },
    )
    .await;
    let asked_without_accent = numbers(
        &repository,
        kit.company_id,
        PurchaseRequestFilter {
            requested_by: Some("Ze".to_string()),
            ..PurchaseRequestFilter::default()
        },
    )
    .await;
    let product = numbers(
        &repository,
        kit.company_id,
        PurchaseRequestFilter {
            product_id: Some(kit.oil),
            ..PurchaseRequestFilter::default()
        },
    )
    .await;

    assert_eq!(
        all,
        [
            number_of(3, this_year),
            number_of(2, this_year),
            number_of(1, this_year),
            number_of(1, this_year - 1),
        ]
    );
    assert_eq!(statuses, [number_of(3, this_year), number_of(2, this_year)]);
    assert_eq!(pending, [number_of(2, this_year)]);
    assert_eq!(
        not_pending,
        [
            number_of(3, this_year),
            number_of(1, this_year),
            number_of(1, this_year - 1),
        ]
    );
    assert_eq!(period, [number_of(1, this_year)]);
    assert_eq!(asked, [number_of(1, this_year)]);
    assert!(asked_without_accent.is_empty());
    assert_eq!(product, [number_of(1, this_year)]);
}

#[sqlx::test(migrations = false)]
async fn the_search_compares_without_case_or_accents_and_takes_wildcards_literally(pool: PgPool) {
    migrate(&pool).await;
    let kit = Kit::new();
    let repository = PgPurchaseRequestRepository::new(pool.clone());
    for (sequence, item) in [
        (1, "Óleo 15W40"),
        (2, "Prego 100%"),
        (3, "Parafuso_M8"),
        (4, "Tinta branca"),
    ] {
        registered(&repository, &kit, &kit.new_request(sequence, item)).await;
    }
    let this_year = year();
    let find = |text: String| {
        let repository = &repository;
        let company_id = kit.company_id;
        async move {
            numbers(
                repository,
                company_id,
                PurchaseRequestFilter {
                    search: search(&text),
                    ..PurchaseRequestFilter::default()
                },
            )
            .await
        }
    };

    assert_eq!(find("OLEO".to_string()).await, [number_of(1, this_year)]);
    assert_eq!(
        find("óleo 15w".to_string()).await,
        [number_of(1, this_year)]
    );
    assert_eq!(find("%".to_string()).await, [number_of(2, this_year)]);
    assert_eq!(find("_".to_string()).await, [number_of(3, this_year)]);
    assert_eq!(find("100%".to_string()).await, [number_of(2, this_year)]);
    assert_eq!(
        find(format!("2/{this_year}")).await,
        [number_of(2, this_year)]
    );
    assert_eq!(
        find(format!("002/{this_year}")).await,
        [number_of(2, this_year)]
    );
    assert!(find("inexistente".to_string()).await.is_empty());
}

#[sqlx::test(migrations = false)]
async fn the_list_pages_count_the_whole_filter(pool: PgPool) {
    migrate(&pool).await;
    let kit = Kit::new();
    let repository = PgPurchaseRequestRepository::new(pool.clone());
    for sequence in 1..=5 {
        registered(&repository, &kit, &kit.new_request(sequence, "Prego")).await;
    }

    let mut pages = Vec::new();
    for page in 1..=3 {
        let listed = repository
            .list(
                kit.company_id,
                &PurchaseRequestFilter::default(),
                &PageRequest::new(Some(page), Some(2)).unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(listed.total, 5);
        pages.push(
            listed
                .items
                .iter()
                .map(|request| request.number().sequence())
                .collect::<Vec<_>>(),
        );
    }

    assert_eq!(pages, [vec![5, 4], vec![3, 2], vec![1]]);
}

#[sqlx::test(migrations = false)]
async fn the_name_suggestions_come_from_sql_without_case_or_accents(pool: PgPool) {
    migrate(&pool).await;
    let kit = Kit::new();
    let other = Kit::new();
    let repository = PgPurchaseRequestRepository::new(pool.clone());
    let mut quoted = kit.new_request(1, "Cimento");
    for number in 1..=25 {
        quoted
            .add_quote(
                Quote::new(Some(&format!("Loja {number:02}")), 1_000, 0, Utc::now()).unwrap(),
            )
            .unwrap();
    }
    quoted
        .add_quote(Quote::new(Some("Casa do Construtor"), 1_000, 0, Utc::now()).unwrap())
        .unwrap();
    let mut bought = kit.new_request(2, "Areia");
    bought
        .update(
            RequestChanges {
                requested_by: Some("José Marques".to_string()),
                ..RequestChanges::default()
            },
            today(),
        )
        .unwrap();
    bought
        .buy(
            &typed_purchase("Agropecuária São José", 38_000),
            false,
            None,
            today(),
            Utc::now(),
        )
        .unwrap();
    registered(&repository, &kit, &quoted).await;
    registered(&repository, &kit, &bought).await;
    let mut foreign = other.new_request(1, "Cimento");
    foreign
        .add_quote(Quote::new(Some("Loja do Vizinho"), 1_000, 0, Utc::now()).unwrap())
        .unwrap();
    registered(&repository, &other, &foreign).await;

    let all = repository
        .store_names(kit.company_id, None, 20)
        .await
        .unwrap();
    let constru = repository
        .store_names(kit.company_id, Some("CONSTRU"), 20)
        .await
        .unwrap();
    let typed = repository
        .store_names(kit.company_id, Some("sao jose"), 20)
        .await
        .unwrap();
    let vizinho = repository
        .store_names(kit.company_id, Some("vizinho"), 20)
        .await
        .unwrap();
    let people = repository
        .person_names(kit.company_id, Some("jose"), 20)
        .await
        .unwrap();
    let everyone = repository
        .person_names(kit.company_id, None, 20)
        .await
        .unwrap();

    assert_eq!(all.len(), 20);
    assert_eq!(all[0], "Agropecuária São José");
    assert_eq!(all[1], "Casa do Construtor");
    assert_eq!(all[2], "Loja 01");
    assert_eq!(constru, ["Casa do Construtor"]);
    assert_eq!(typed, ["Agropecuária São José"]);
    assert!(vizinho.is_empty());
    assert_eq!(people, ["José Marques"]);
    assert_eq!(everyone, ["José Marques", "Marcelino", "Zé (oficina)"]);
}

#[sqlx::test(migrations = false)]
async fn the_tables_enforce_the_constraints_the_doc_lists(pool: PgPool) {
    migrate(&pool).await;
    let kit = Kit::new();
    let repository = PgPurchaseRequestRepository::new(pool.clone());
    let request = kit.new_request(1, "Areia");
    registered(&repository, &kit, &request).await;
    let (id, company) = (request.id(), kit.company_id);

    let request_row = |quantity: &'static str, unit: &'static str, status: &'static str| {
        let pool = pool.clone();
        async move {
            sqlx::query(
                "INSERT INTO procurement.purchase_requests
                   (id, company_id, year, sequence, requested_on, item, quantity, unit,
                    requested_by, status, created_at)
                 VALUES ($1, $2, 2026, 2, '2026-10-01', 'x', $3::numeric, $4, 'z', $5, now())",
            )
            .bind(Uuid::now_v7())
            .bind(company)
            .bind(quantity)
            .bind(unit)
            .bind(status)
            .execute(&pool)
            .await
        }
    };
    let quote_row = |product: i64, service: i64| {
        let pool = pool.clone();
        async move {
            sqlx::query(
                "INSERT INTO procurement.quotes
                   (id, request_id, company_id, store_name, product_unit_price, service_unit_price,
                    created_at)
                 VALUES ($1, $2, $3, 'Loja', $4, $5, now())",
            )
            .bind(Uuid::now_v7())
            .bind(id)
            .bind(company)
            .bind(product)
            .bind(service)
            .execute(&pool)
            .await
        }
    };

    assert!(request_row("0", "bag", "waiting").await.is_err());
    assert!(request_row("-1", "bag", "waiting").await.is_err());
    assert!(request_row("1", "dozen", "waiting").await.is_err());
    assert!(request_row("1", "bag", "shipped").await.is_err());
    assert!(
        request_row("1000000000000", "bag", "waiting")
            .await
            .is_err()
    );
    assert!(request_row("2.5", "bag", "waiting").await.is_ok());
    assert!(quote_row(-1, 100).await.is_err());
    assert!(quote_row(100, -1).await.is_err());
    assert!(quote_row(0, 0).await.is_err());
    assert!(quote_row(0, 100).await.is_ok());
    assert!(
        sqlx::query(
            "INSERT INTO procurement.request_choices
               (request_id, store_name, amount, chosen_at) VALUES ($1, 'Loja', 0, now())",
        )
        .bind(id)
        .execute(&pool)
        .await
        .is_err()
    );
    assert!(
        sqlx::query(
            "INSERT INTO procurement.request_approvals
               (request_id, decision, store_name, amount, decided_by, decided_at)
             VALUES ($1, 'maybe', 'Loja', 100, $2, now())",
        )
        .bind(id)
        .bind(Uuid::now_v7())
        .execute(&pool)
        .await
        .is_err()
    );
    assert!(
        sqlx::query(
            "INSERT INTO procurement.request_expenses
               (request_id, origin, origin_id, amount, recorded, changed_at)
             VALUES ($1, 'sale', $2, 100, true, now())",
        )
        .bind(id)
        .bind(Uuid::now_v7())
        .execute(&pool)
        .await
        .is_err()
    );
}

#[sqlx::test(migrations = false)]
async fn requests_registered_at_the_same_time_get_consecutive_numbers(pool: PgPool) {
    migrate(&pool).await;
    let kit = Kit::new();
    let usecase = crate::application::usecases::purchase_request::register::RegisterPurchaseRequestUseCase::new(
        super::repositories(&pool),
        kit.ports.clone(),
    );
    let owner = kit.owner();
    let register = |item: &str| {
        usecase.handle(
            &owner,
            crate::application::usecases::purchase_request::register::RegisterPurchaseRequestRequest {
                task_id: None,
                requested_on: None,
                item: Some(item.to_string()),
                product_id: None,
                quantity: Some(rust_decimal::Decimal::from(1)),
                unit: Some("unit".to_string()),
                requested_by: Some("Zé".to_string()),
                notes: None,
                quote: None,
                retry: None,
            },
        )
    };

    let (first, second, third, fourth) = tokio::join!(
        register("Item 1"),
        register("Item 2"),
        register("Item 3"),
        register("Item 4"),
    );

    let mut sequences: Vec<i32> = [first, second, third, fourth]
        .into_iter()
        .map(|result| result.unwrap().data.number().sequence())
        .collect();
    sequences.sort();
    assert_eq!(sequences, [1, 2, 3, 4]);
}

#[sqlx::test(migrations = false)]
async fn the_export_shows_a_purchase_without_a_quote_a_rejection_a_cancellation_and_an_undone_expense(
    pool: PgPool,
) {
    migrate(&pool).await;
    let kit = Kit::new();
    let repository = PgPurchaseRequestRepository::new(pool.clone());
    let mut typed = kit.new_request(1, "Areia");
    typed
        .buy(
            &typed_purchase("Agropecuária São José", 38_000),
            false,
            None,
            today(),
            Utc::now(),
        )
        .unwrap();
    typed.record_expense(ExpenseLink::new(
        ExpenseOrigin::Title,
        Uuid::now_v7(),
        37_500,
        false,
        Utc::now(),
    ));
    let (mut rejected, [_, _, c]) = kit.quoted_request();
    rejected.renumber(RequestNumber::new(year(), 2).unwrap());
    rejected
        .choose(
            &pick(c, Some("Entrega")),
            true,
            Some(kit.owner_id),
            Utc::now(),
        )
        .unwrap();
    rejected
        .reject(Some("Compre na Loja B"), kit.owner_id, Utc::now())
        .unwrap();
    let mut canceled = kit.new_request(3, "Prego");
    canceled
        .cancel(Some("Não precisa mais"), Utc::now())
        .unwrap();
    for request in [&typed, &rejected, &canceled] {
        registered(&repository, &kit, request).await;
    }
    PgSettingsRepository::new(pool.clone())
        .save(
            &Settings::restore(kit.company_id, true, Some(50_000)),
            &action(&kit.owner(), kit.company_id),
        )
        .await
        .unwrap();

    let (entries, _) = export_company_page(&pool, kit.company_id, 1).await.unwrap();

    let requests = file(&entries, "compras_internas/pedidos_de_compra.csv");
    let rows: Vec<&str> = requests.lines().skip(1).collect();
    assert_eq!(rows.len(), 3);
    assert!(rows[0].contains(";Areia;"), "{}", rows[0]);
    assert!(
        rows[0].contains(";Comprado;Zé (oficina);;;Agropecuária São José;380,00;;"),
        "{}",
        rows[0]
    );
    assert!(
        rows[0].ends_with(";Conta a pagar;") || rows[0].contains(";Conta a pagar;"),
        "{}",
        rows[0]
    );
    assert!(rows[0].ends_with(";375,00;Desfeita;;;;;"), "{}", rows[0]);
    assert!(
        rows[1].contains(";Não aprovado;Loja C;445,00;Compre na Loja B;"),
        "{}",
        rows[1]
    );
    assert!(rows[2].contains(";Cancelado;"), "{}", rows[2]);
    assert!(rows[2].contains(";Não precisa mais;"), "{}", rows[2]);
    let settings = file(&entries, "compras_internas/configuracoes.csv");
    assert!(
        settings.ends_with("Exige aprovação;Aprovação a partir de\r\nSim;500,00\r\n"),
        "{settings}"
    );
}

#[sqlx::test(migrations = false)]
async fn a_conflict_while_recording_an_event_leaves_it_to_be_delivered_again(pool: PgPool) {
    migrate(&pool).await;
    let kit = Kit::new();
    let repository = PgPurchaseRequestRepository::new(pool.clone());
    let request = kit.new_request(1, "Areia");
    registered(&repository, &kit, &request).await;
    let entry = InboxEntry {
        event_id: Uuid::now_v7(),
        subscriber: "procurement.PurchaseRequestExpenseChanged",
    };
    let mut stale = request.clone();
    stale.record_expense(ExpenseLink::new(
        ExpenseOrigin::Title,
        Uuid::now_v7(),
        100,
        true,
        Utc::now(),
    ));
    let mut moved_on = request.clone();
    moved_on.cancel(Some("Não precisa"), Utc::now()).unwrap();
    repository
        .save(&moved_on, &action(&kit.owner(), request.id()), &[])
        .await
        .unwrap();

    let result = repository
        .save_received(&stale, &action(&kit.system(), request.id()), &entry)
        .await;

    assert!(matches!(result, Err(RepositoryError::Conflict(_))));
    let found = repository
        .find(kit.company_id, request.id())
        .await
        .unwrap()
        .unwrap();
    assert!(found.expense().is_none());
    assert!(repository.receive(&entry).await.unwrap());
}

#[sqlx::test(migrations = false)]
async fn a_request_saved_under_another_company_changes_nothing(pool: PgPool) {
    migrate(&pool).await;
    let kit = Kit::new();
    let other = Kit::new();
    let repository = PgPurchaseRequestRepository::new(pool.clone());
    let request = kit.new_request(1, "Areia");
    registered(&repository, &kit, &request).await;
    let hijacked = PurchaseRequest::restore(
        crate::enterprise::entities::purchase_request::RestoredPurchaseRequest {
            approval_refused: false,
            id: request.id(),
            company_id: other.company_id,
            task_id: None,
            number: request.number(),
            requested_on: request.requested_on(),
            item: "Invadido".to_string(),
            product_id: None,
            quantity: request.quantity().value(),
            unit: request.unit(),
            requested_by: request.requested_by().to_string(),
            notes: None,
            status: request.status(),
            quotes: Vec::new(),
            mark: None,
            choice: None,
            approval: None,
            bought: None,
            cancellation: None,
            expense: None,
            version: request.version(),
            created_at: request.created_at(),
        },
    )
    .unwrap();

    let result = repository
        .save(&hijacked, &action(&other.owner(), request.id()), &[])
        .await;

    assert!(matches!(result, Err(RepositoryError::Conflict(_))));
    let found = repository
        .find(kit.company_id, request.id())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(found.item(), "Areia");
}

#[sqlx::test(migrations = false)]
async fn the_quote_price_check_never_overflows(pool: PgPool) {
    migrate(&pool).await;
    let kit = Kit::new();
    let repository = PgPurchaseRequestRepository::new(pool.clone());
    let request = kit.new_request(1, "Areia");
    registered(&repository, &kit, &request).await;
    let insert = |product: i64, service: i64| {
        sqlx::query(
            "INSERT INTO procurement.quotes
               (id, request_id, company_id, store_name, product_unit_price, service_unit_price,
                created_at)
             VALUES ($1, $2, $3, 'Loja', $4, $5, now())",
        )
        .bind(Uuid::now_v7())
        .bind(request.id())
        .bind(kit.company_id)
        .bind(product)
        .bind(service)
        .execute(&pool)
    };

    let largest = insert(i64::MAX, i64::MAX).await;
    let zero = insert(0, 0).await;

    assert!(largest.is_ok(), "{largest:?}");
    assert!(matches!(
        zero.map_err(RepositoryError::from),
        Err(RepositoryError::Unexpected(_))
    ));
}

fn detailed_and_marked(kit: &Kit) -> PurchaseRequest {
    let mut request = kit.new_request(1, "Câmera externa");
    let quote = Quote::new(Some("Loja A"), 25_000, 0, Utc::now())
        .unwrap()
        .with_details(QuoteDetails {
            link: Some("https://loja-a.example/modelo-1".to_string()),
            model: Some("Modelo 1".to_string()),
            quantity: Some(rust_decimal::Decimal::new(25, 1)),
            freight: Some(8_000),
            notes: Some("Entrega em 5 dias\nGarantia de 1 ano".to_string()),
        })
        .unwrap()
        .with_registered_by(Some(kit.owner_id));
    let id = quote.id();
    request.add_quote(quote).unwrap();
    request
        .add_quote(Quote::new(Some("Loja B"), 30_000, 0, Utc::now()).unwrap())
        .unwrap();
    request
        .mark_quote(id, Some("Melhor imagem"), Some(kit.owner_id), Utc::now())
        .unwrap();
    request
}

#[sqlx::test(migrations = false)]
async fn the_quote_details_and_the_mark_round_trip_and_clear(pool: PgPool) {
    migrate(&pool).await;
    let kit = Kit::new();
    let repository = PgPurchaseRequestRepository::new(pool.clone());
    let request = detailed_and_marked(&kit);
    registered(&repository, &kit, &request).await;

    let mut found = repository
        .find(kit.company_id, request.id())
        .await
        .unwrap()
        .unwrap();

    let quote = &found.quotes()[0];
    assert_eq!(quote.link(), Some("https://loja-a.example/modelo-1"));
    assert_eq!(quote.model(), Some("Modelo 1"));
    assert_eq!(quote.quantity().unwrap().value().to_string(), "2.5");
    assert_eq!(quote.freight(), 8_000);
    assert_eq!(quote.notes(), Some("Entrega em 5 dias\nGarantia de 1 ano"));
    assert_eq!(found.total_of(quote), Some(70_500));
    assert_eq!(quote.registered_by(), Some(kit.owner_id));
    assert_eq!(found.quotes()[1].quantity(), None);
    assert_eq!(found.quotes()[1].registered_by(), None);
    let mark = found.mark().unwrap();
    assert_eq!(mark.quote_id(), quote.id());
    assert_eq!(mark.reason(), Some("Melhor imagem"));
    assert_eq!(mark.marked_by(), Some(kit.owner_id));

    let id = quote.id();
    found
        .change_quote(
            id,
            &QuoteChanges {
                link: Some(None),
                model: Some(None),
                quantity: Some(None),
                freight: Some(0),
                notes: Some(None),
                ..QuoteChanges::default()
            },
        )
        .unwrap();
    repository
        .save(&found, &action(&kit.owner(), found.id()), &[])
        .await
        .unwrap();
    let cleared = repository
        .find(kit.company_id, request.id())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(cleared.quotes(), found.quotes());
    assert!(cleared.mark().is_none());
}

#[sqlx::test(migrations = false)]
async fn removing_the_marked_quote_deletes_its_mark_before_the_quote(pool: PgPool) {
    migrate(&pool).await;
    let kit = Kit::new();
    let repository = PgPurchaseRequestRepository::new(pool.clone());
    let mut request = detailed_and_marked(&kit);
    registered(&repository, &kit, &request).await;
    let marked = request.mark().unwrap().quote_id();

    request.remove_quote(marked).unwrap();
    repository
        .save(&request, &action(&kit.owner(), request.id()), &[])
        .await
        .unwrap();

    let (marks, quotes): (i64, i64) = sqlx::query_as(
        "SELECT (SELECT COUNT(*) FROM procurement.request_marks),
                (SELECT COUNT(*) FROM procurement.quotes)",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!((marks, quotes), (0, 1));
}

#[sqlx::test(migrations = false)]
async fn a_mark_whose_quote_is_not_the_requests_reads_as_no_mark(pool: PgPool) {
    migrate(&pool).await;
    let kit = Kit::new();
    let repository = PgPurchaseRequestRepository::new(pool.clone());
    let marked = detailed_and_marked(&kit);
    let mut other = detailed_and_marked(&kit);
    other.renumber(RequestNumber::following(
        marked.number().sequence(),
        marked.number().year(),
    ));
    registered(&repository, &kit, &marked).await;
    registered(&repository, &kit, &other).await;
    sqlx::query("UPDATE procurement.request_marks SET quote_id = $2 WHERE request_id = $1")
        .bind(marked.id())
        .bind(other.quotes()[0].id())
        .execute(&pool)
        .await
        .unwrap();

    let found = repository
        .find(kit.company_id, marked.id())
        .await
        .unwrap()
        .unwrap();

    assert!(found.mark().is_none());
    assert_eq!(found.quotes().len(), marked.quotes().len());
}

#[sqlx::test(migrations = false)]
async fn saving_a_request_keeps_the_task_the_database_has(pool: PgPool) {
    migrate(&pool).await;
    let kit = Kit::new();
    let repository = PgPurchaseRequestRepository::new(pool.clone());
    let mut request = detailed_and_marked(&kit);
    registered(&repository, &kit, &request).await;
    let task_id = Uuid::now_v7();
    sqlx::query("UPDATE procurement.purchase_requests SET task_id = $1")
        .bind(task_id)
        .execute(&pool)
        .await
        .unwrap();

    request.unmark().unwrap();
    repository
        .save(&request, &action(&kit.owner(), request.id()), &[])
        .await
        .unwrap();

    let stored: Option<Uuid> =
        sqlx::query_scalar("SELECT task_id FROM procurement.purchase_requests")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(stored, Some(task_id));
}

#[sqlx::test(migrations = false)]
async fn the_export_writes_the_quote_details_and_the_mark(pool: PgPool) {
    migrate(&pool).await;
    let kit = Kit::new();
    let repository = PgPurchaseRequestRepository::new(pool.clone());
    let request = detailed_and_marked(&kit);
    registered(&repository, &kit, &request).await;

    let (entries, _) = export_company_page(&pool, kit.company_id, 1).await.unwrap();

    let quotes = file(&entries, "compras_internas/cotacoes.csv");
    assert!(
        quotes.lines().next().unwrap().ends_with(
            "Total;Produto ou modelo;Quantidade nesta loja;Frete;Link;Anotação;Registrada por"
        ),
        "{quotes}"
    );
    assert!(
        quotes.contains(";705,00;Modelo 1;2,5;80,00;https://loja-a.example/modelo-1;"),
        "{quotes}"
    );
    assert!(quotes.contains("Garantia de 1 ano"), "{quotes}");
    assert!(
        quotes.contains(&format!("Garantia de 1 ano\";{}\r", kit.owner_id)),
        "{quotes}"
    );
    let requests = file(&entries, "compras_internas/pedidos_de_compra.csv");
    assert!(
        requests.contains(&format!(
            ";{};Melhor imagem;{};",
            request.quotes()[0].id(),
            kit.owner_id
        )),
        "{requests}"
    );
}

#[sqlx::test(migrations = false)]
async fn the_new_columns_and_the_mark_enforce_their_constraints(pool: PgPool) {
    migrate(&pool).await;
    let kit = Kit::new();
    let repository = PgPurchaseRequestRepository::new(pool.clone());
    let request = detailed_and_marked(&kit);
    registered(&repository, &kit, &request).await;

    for statement in [
        "UPDATE procurement.quotes SET quantity = 0",
        "UPDATE procurement.quotes SET freight = -1",
        "UPDATE procurement.quotes SET freight = NULL",
        "UPDATE procurement.request_marks SET quote_id = NULL",
        "UPDATE procurement.request_marks SET quote_id = gen_random_uuid()",
    ] {
        assert!(
            sqlx::query(statement).execute(&pool).await.is_err(),
            "{statement}"
        );
    }
    let index: String = sqlx::query_scalar(
        "SELECT indexdef FROM pg_indexes WHERE indexname = 'purchase_requests_task_idx'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert!(
        index.ends_with("(company_id, task_id) WHERE (task_id IS NOT NULL)"),
        "{index}"
    );
}

#[sqlx::test(migrations = false)]
async fn rows_from_before_the_quote_details_keep_every_total(pool: PgPool) {
    const BEFORE: i64 = 20_261_224_150_000;
    sqlx::query("CREATE SCHEMA procurement")
        .execute(&pool)
        .await
        .unwrap();
    let migrator = sqlx::migrate!();
    for migration in migrator
        .iter()
        .filter(|migration| migration.migration_type.is_up_migration())
        .filter(|migration| migration.version < BEFORE)
    {
        let mut tx = pool.begin().await.unwrap();
        sqlx::raw_sql(migration.sql.clone())
            .execute(&mut *tx)
            .await
            .unwrap();
        tx.commit().await.unwrap();
    }
    let company_id = Uuid::now_v7();
    let cases = [
        (
            "10",
            vec![
                (3_800_i64, 500_i64, 43_000_i64),
                (4_100, 0, 41_000),
                (3_650, 800, 44_500),
            ],
        ),
        ("2.5", vec![(3_333, 0, 8_333), (0, 15_000, 37_500)]),
        (
            "100000000",
            vec![(9_999_999_999, 9_999_999_999, 1_999_999_999_800_000_000)],
        ),
    ];
    let mut expected = Vec::new();
    for (sequence, (quantity, quotes)) in (1..).zip(cases) {
        let request_id = Uuid::now_v7();
        sqlx::query(
            "INSERT INTO procurement.purchase_requests
               (id, company_id, year, sequence, requested_on, item, quantity, unit, requested_by,
                status, version, created_at)
             VALUES ($1, $2, 2026, $3, '2026-10-01', 'Item', $4::numeric, 'bag', 'Ana', 'quoting',
                     $5, now())",
        )
        .bind(request_id)
        .bind(company_id)
        .bind(sequence)
        .bind(quantity)
        .bind(quotes.len() as i64)
        .execute(&pool)
        .await
        .unwrap();
        for (product, service, total) in quotes {
            let id = Uuid::now_v7();
            sqlx::query(
                "INSERT INTO procurement.quotes
                   (id, request_id, company_id, store_name, product_unit_price,
                    service_unit_price, created_at)
                 VALUES ($1, $2, $3, 'Loja', $4, $5, now())",
            )
            .bind(id)
            .bind(request_id)
            .bind(company_id)
            .bind(product)
            .bind(service)
            .execute(&pool)
            .await
            .unwrap();
            expected.push((id, total));
        }
    }

    for migration in migrator
        .iter()
        .filter(|migration| migration.migration_type.is_up_migration())
        .filter(|migration| migration.version >= BEFORE)
    {
        let mut tx = pool.begin().await.unwrap();
        sqlx::raw_sql(migration.sql.clone())
            .execute(&mut *tx)
            .await
            .unwrap();
        tx.commit().await.unwrap();
    }

    let mut conn = pool.acquire().await.unwrap();
    let requests = load_company(&mut conn, company_id).await.unwrap();
    let totals: Vec<(Uuid, i64)> = requests
        .iter()
        .flat_map(|request| request.quote_totals())
        .map(|(quote, total)| (quote.id(), total))
        .collect();
    assert_eq!(totals, expected);
    assert_eq!(requests[0].lowest_total(), Some(41_000));
    for request in &requests {
        assert!(request.mark().is_none());
        for quote in request.quotes() {
            assert_eq!(quote.freight(), 0);
            assert!(quote.link().is_none() && quote.model().is_none());
            assert!(quote.quantity().is_none() && quote.notes().is_none());
        }
    }
}

async fn sequences_of_task(
    repository: &PgPurchaseRequestRepository,
    company_id: Uuid,
    task_id: Uuid,
    filter: PurchaseRequestFilter,
    page: PageRequest,
) -> (Vec<String>, i64) {
    let found = repository
        .list_of_task(company_id, task_id, &filter, &page)
        .await
        .unwrap();
    let numbers = found
        .items
        .iter()
        .map(|request| request.number().to_string())
        .collect();
    (numbers, found.total)
}

#[sqlx::test(migrations = false)]
async fn the_list_of_a_task_is_ascending_filtered_paged_and_of_its_company(pool: PgPool) {
    migrate(&pool).await;
    let kit = Kit::new();
    let other = Kit::new();
    let repository = PgPurchaseRequestRepository::new(pool.clone());
    let task_id = Uuid::now_v7();
    let mut last_year = kit.new_request_of(task_id, 1);
    last_year.renumber(RequestNumber::new(year() - 1, 1).unwrap());
    let mut canceled = kit.new_request_of(task_id, 3);
    canceled.cancel(Some("Não precisa"), Utc::now()).unwrap();
    for request in [
        &kit.new_request_of(task_id, 1),
        &kit.new_request_of(Uuid::now_v7(), 2),
        &canceled,
        &kit.new_request(4, "Areia"),
        &last_year,
    ] {
        registered(&repository, &kit, request).await;
    }
    registered(&repository, &other, &other.new_request_of(task_id, 1)).await;
    let all = || PageRequest::new(None, None).unwrap();
    let list = |filter, page| sequences_of_task(&repository, kit.company_id, task_id, filter, page);

    assert_eq!(
        list(PurchaseRequestFilter::default(), all()).await,
        (
            vec![
                number_of(1, year() - 1),
                number_of(1, year()),
                number_of(3, year())
            ],
            3
        )
    );
    assert_eq!(
        list(
            PurchaseRequestFilter {
                statuses: vec![PurchaseRequestStatus::Canceled],
                ..PurchaseRequestFilter::default()
            },
            all()
        )
        .await,
        (vec![number_of(3, year())], 1)
    );
    assert_eq!(
        list(
            PurchaseRequestFilter::default(),
            PageRequest::new(Some(2), Some(2)).unwrap()
        )
        .await,
        (vec![number_of(3, year())], 3)
    );
    let found = repository
        .find(kit.company_id, canceled.id())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(found.task_id(), Some(task_id));
}

#[sqlx::test(migrations = false)]
async fn the_list_of_a_task_uses_its_index_under_a_generic_plan(pool: PgPool) {
    migrate(&pool).await;
    let company_id = Uuid::now_v7();
    sqlx::query(
        "WITH tasks AS (
           SELECT ARRAY(SELECT gen_random_uuid() FROM generate_series(1, 200)) AS ids
         )
         INSERT INTO procurement.purchase_requests
           (id, company_id, year, sequence, requested_on, item, quantity, unit, requested_by,
            status, version, created_at, task_id)
         SELECT gen_random_uuid(), $1, 2026, n, '2026-10-14', 'Prego', 1, 'unit', 'Ana',
                'waiting', 0, now(), CASE WHEN n % 10 = 0 THEN ids[1 + (n / 10) % 200] END
         FROM tasks, generate_series(1, 20000) n",
    )
    .bind(company_id)
    .execute(&pool)
    .await
    .unwrap();
    let mut conn = pool.acquire().await.unwrap();
    sqlx::raw_sql(
        "ANALYZE procurement.purchase_requests; SET plan_cache_mode = force_generic_plan",
    )
    .execute(&mut *conn)
    .await
    .unwrap();
    let task_id: Uuid = sqlx::query_scalar(
        "SELECT task_id FROM procurement.purchase_requests WHERE task_id IS NOT NULL LIMIT 1",
    )
    .fetch_one(&mut *conn)
    .await
    .unwrap();

    for (name, statement, types, values) in [
        ("list_of_task", LIST_OF_TASK, ", bigint, bigint", ", 100, 0"),
        ("count_of_task", COUNT_OF_TASK, "", ""),
    ] {
        let prepare = format!(
            "PREPARE {name} (uuid, text[], boolean, date, date, text, uuid, text, int, int, uuid{types}) AS {statement}"
        );
        sqlx::raw_sql(AssertSqlSafe(prepare))
            .execute(&mut *conn)
            .await
            .unwrap();
        let nulls = ["NULL"; 9].join(", ");
        let explain =
            format!("EXPLAIN EXECUTE {name} ('{company_id}', {nulls}, '{task_id}'{values})");
        let rows = sqlx::raw_sql(AssertSqlSafe(explain))
            .fetch_all(&mut *conn)
            .await
            .unwrap();
        let plan = rows
            .iter()
            .map(|row| sqlx::Row::get::<String, _>(row, 0))
            .collect::<Vec<_>>()
            .join("\n");
        println!("{name}\n{plan}\n");
        assert!(plan.contains("purchase_requests_task_idx"), "{plan}");
        assert!(!plan.contains("Seq Scan on purchase_requests"), "{plan}");
    }
}

#[sqlx::test(migrations = false)]
async fn two_registers_at_once_with_nineteen_requests_leave_twenty(pool: PgPool) {
    migrate(&pool).await;
    for years in [[0, 0], [0, 1]] {
        let kit = Kit::new();
        let repository = std::sync::Arc::new(PgPurchaseRequestRepository::new(pool.clone()));
        let task_id = Uuid::now_v7();
        for sequence in 1..=19 {
            registered(&repository, &kit, &kit.new_request_of(task_id, sequence)).await;
        }
        let mut registering = tokio::task::JoinSet::new();
        for back in years {
            let repository = repository.clone();
            let owner = kit.owner();
            let mut request = kit.new_request_of(task_id, 1);
            request.renumber(RequestNumber::new(year() - back, 1).unwrap());
            registering.spawn(async move {
                repository
                    .register(&request, Some(20), &|numbered: &PurchaseRequest| {
                        action(&owner, numbered.id())
                    })
                    .await
                    .unwrap()
            });
        }
        let saved = registering
            .join_all()
            .await
            .into_iter()
            .filter(Option::is_some)
            .count();

        let stored: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM procurement.purchase_requests
             WHERE company_id = $1 AND task_id = $2",
        )
        .bind(kit.company_id)
        .bind(task_id)
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!((saved, stored), (1, 20), "{years:?}");
    }
}

#[sqlx::test(migrations = false)]
async fn a_limited_register_waits_for_the_lock_of_its_task(pool: PgPool) {
    migrate(&pool).await;
    let kit = Kit::new();
    let repository = PgPurchaseRequestRepository::new(pool.clone());
    let task_id = Uuid::now_v7();
    let owner = kit.owner();
    let audit = |numbered: &PurchaseRequest| action(&owner, numbered.id());
    let mut holder = pool.begin().await.unwrap();
    sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1, 0))")
        .bind(format!(
            "procurement.purchase_requests:{}:task:{task_id}",
            kit.company_id
        ))
        .execute(&mut *holder)
        .await
        .unwrap();
    let request = kit.new_request_of(task_id, 1);

    let release_once_waiting = async {
        tokio::time::timeout(std::time::Duration::from_secs(10), async {
            loop {
                let waiting: bool = sqlx::query_scalar(
                    "SELECT EXISTS (SELECT 1 FROM pg_locks
                     WHERE locktype = 'advisory' AND NOT granted
                       AND database = (SELECT oid FROM pg_database
                                       WHERE datname = current_database()))",
                )
                .fetch_one(&pool)
                .await
                .unwrap();
                if waiting {
                    return;
                }
                tokio::time::sleep(std::time::Duration::from_millis(20)).await;
            }
        })
        .await
        .expect("the register never waited for the lock of its task");
        holder.rollback().await.unwrap();
    };
    let (saved, ()) = tokio::join!(
        repository.register(&request, Some(20), &audit),
        release_once_waiting,
    );

    assert!(saved.unwrap().is_some());
}

#[sqlx::test(migrations = false)]
async fn the_export_ends_each_request_with_its_task(pool: PgPool) {
    migrate(&pool).await;
    let kit = Kit::new();
    let repository = PgPurchaseRequestRepository::new(pool.clone());
    let task_id = Uuid::now_v7();
    registered(&repository, &kit, &kit.new_request_of(task_id, 1)).await;
    registered(&repository, &kit, &kit.new_request(2, "Areia")).await;

    let (entries, _) = export_company_page(&pool, kit.company_id, 1).await.unwrap();

    let requests = file(&entries, "compras_internas/pedidos_de_compra.csv");
    let lines: Vec<&str> = requests.lines().collect();
    assert!(
        lines[0].ends_with(";Escolhida em;Id da tarefa"),
        "{requests}"
    );
    assert!(lines[1].ends_with(&format!(";{task_id}")), "{requests}");
    let task_column = lines[0].split(';').position(|name| name == "Id da tarefa");
    let without_task: Vec<&str> = lines[2].split(';').collect();
    assert_eq!(Some(without_task.len() - 1), task_column, "{requests}");
    assert_eq!(without_task.last(), Some(&""), "{requests}");
}

#[sqlx::test(migrations = false)]
async fn a_canceled_request_counts_against_the_limit_of_its_task(pool: PgPool) {
    migrate(&pool).await;
    let kit = Kit::new();
    let repository = PgPurchaseRequestRepository::new(pool.clone());
    let task_id = Uuid::now_v7();
    let owner = kit.owner();
    let mut canceled = kit.new_request_of(task_id, 1);
    canceled.cancel(Some("Não precisa"), Utc::now()).unwrap();
    registered(&repository, &kit, &canceled).await;

    let saved = repository
        .register(
            &kit.new_request_of(task_id, 2),
            Some(1),
            &|numbered: &PurchaseRequest| action(&owner, numbered.id()),
        )
        .await
        .unwrap();

    assert!(saved.is_none());
}
