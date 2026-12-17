use std::sync::Arc;

use chrono::NaiveDate;
use rust_decimal::Decimal;
use shared_kernel::export::ExportEntry;
use shared_kernel::value_objects::PartnerType;
use shared_kernel::{Actor, DomainError, UseCaseError};
use sqlx::PgPool;
use uuid::Uuid;

use crate::application::repositories::traits::discount_alias_repository::DiscountAliasRepository;
use crate::application::repositories::traits::manual_discount_kind_repository::ManualDiscountKindRepository;
use crate::application::usecases::fixtures::{member, owner};
use crate::application::usecases::manual_discount_kind::get::{
    GetManualDiscountKindRequest, GetManualDiscountKindUseCase,
};
use crate::application::usecases::manual_discount_kind::list::{
    ListManualDiscountKindsRequest, ListManualDiscountKindsUseCase,
};
use crate::application::usecases::manual_discount_kind::register::{
    RegisterManualDiscountKindRequest, RegisterManualDiscountKindUseCase,
};
use crate::application::usecases::manual_discount_kind::remove::{
    RemoveManualDiscountKindRequest, RemoveManualDiscountKindUseCase,
};
use crate::application::usecases::manual_discount_kind::update::{
    UpdateManualDiscountKindRequest, UpdateManualDiscountKindUseCase,
};
use crate::application::usecases::ticket::get::{GetTicketRequest, GetTicketUseCase};
use crate::application::usecases::ticket::register_manual::{
    ManualDiscountChoice, RegisterManualTicketRequest, RegisterManualTicketUseCase,
};
use crate::application::usecases::ticket::update::{
    DiscountChoice, UpdateTicketRequest, UpdateTicketUseCase,
};
use crate::enterprise::entities::discount_alias::DiscountAlias;
use crate::enterprise::entities::ticket::Ticket;
use crate::infra::database::discount_alias_repository::PgDiscountAliasRepository;
use crate::infra::database::export::export_company;
use crate::infra::database::manual_discount_kind_repository::PgManualDiscountKindRepository;
use crate::infra::database::queries::{find_inbound_totals, find_service_tickets};
use crate::infra::database::testing::{PgWorld, action, actions};

const MOISTURE_VERSION: i64 = 20261217120000;

fn kinds(pool: &PgPool) -> Arc<PgManualDiscountKindRepository> {
    Arc::new(PgManualDiscountKindRepository::new(pool.clone()))
}

async fn kind(pg: &PgWorld, name: &str, moisture: bool) -> Uuid {
    RegisterManualDiscountKindUseCase::new(kinds(&pg.pool))
        .handle(
            &owner(pg.company_id()),
            RegisterManualDiscountKindRequest {
                name: name.to_string(),
                moisture,
                unit: None,
            },
        )
        .await
        .unwrap()
        .data
        .id()
}

async fn change_kind(pg: &PgWorld, id: Uuid, name: Option<&str>, moisture: Option<bool>) {
    UpdateManualDiscountKindUseCase::new(kinds(&pg.pool))
        .handle(
            &owner(pg.company_id()),
            UpdateManualDiscountKindRequest {
                id,
                name: name.map(str::to_string),
                moisture,
                unit: None,
            },
        )
        .await
        .unwrap();
}

fn discount(kind_id: Uuid, kg: i64, measured: i64) -> ManualDiscountChoice {
    ManualDiscountChoice {
        kind_id,
        measured_value: Some(Decimal::from(measured)),
        discount_percentage: None,
        weight_kg: Decimal::from(kg),
    }
}

fn manual(pg: &PgWorld, discounts: Vec<ManualDiscountChoice>) -> RegisterManualTicketRequest {
    RegisterManualTicketRequest {
        direction: "inbound".to_string(),
        product_id: pg.world.soybean,
        partners: vec![(PartnerType::Producer, pg.world.marco)],
        own_stock: false,
        gross_weight_kg: 45_000,
        tare_weight_kg: 15_000,
        first_weighing_at: None,
        second_weighing_at: "2026-10-13T09:20:00-03:00".parse().unwrap(),
        tractor_plate: None,
        trailer_plates: Vec::new(),
        harvest_id: None,
        reason: Some("paper_ticket".to_string()),
        reason_text: None,
        source_document: None,
        weight_confirmed: false,
        discounts,
    }
}

fn creator(pg: &PgWorld) -> Actor {
    member(pg.company_id(), &["manual_ticket:create"])
}

async fn create(
    pg: &PgWorld,
    discounts: Vec<ManualDiscountChoice>,
) -> Result<Ticket, UseCaseError> {
    RegisterManualTicketUseCase::new(pg.tickets(), pg.sources())
        .handle(&creator(pg), manual(pg, discounts))
        .await
        .map(|response| response.data)
}

async fn stored_discounts(pool: &PgPool, ticket: Uuid) -> Vec<(Option<String>, Option<bool>)> {
    sqlx::query_as(
        "SELECT name, moisture FROM weighing.ticket_discounts WHERE ticket_id = $1
         ORDER BY position",
    )
    .bind(ticket)
    .fetch_all(pool)
    .await
    .unwrap()
}

fn day() -> NaiveDate {
    NaiveDate::from_ymd_opt(2026, 10, 13).unwrap()
}

fn file(entries: &[ExportEntry], path: &str) -> String {
    let entry = entries.iter().find(|entry| entry.path() == path).unwrap();
    String::from_utf8(entry.bytes().to_vec()).unwrap()
}

#[sqlx::test(migrations = false)]
async fn the_moisture_column_is_null_on_existing_discounts_and_the_scale_readers_answer_the_same(
    pool: PgPool,
) {
    let pg = PgWorld::new(pool.clone()).await;
    let ticket = pg.import(pg.request()).await;
    pg.link().await;
    sqlx::query("UPDATE weighing.ticket_discounts SET moisture = NULL")
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("UPDATE weighing.discount_aliases SET moisture = true")
        .execute(&pool)
        .await
        .unwrap();
    let service = find_service_tickets(&pool, pg.company_id(), &[ticket.id()])
        .await
        .unwrap();
    let totals = find_inbound_totals(&pool, pg.company_id(), day(), day())
        .await
        .unwrap();
    sqlx::migrate!()
        .undo(&pool, MOISTURE_VERSION - 1)
        .await
        .unwrap();

    crate::migrate(&pool).await.unwrap();

    let moisture: Vec<Option<bool>> =
        sqlx::query_scalar("SELECT moisture FROM weighing.ticket_discounts")
            .fetch_all(&pool)
            .await
            .unwrap();
    assert_eq!(moisture, [None]);
    assert_eq!(
        find_service_tickets(&pool, pg.company_id(), &[ticket.id()])
            .await
            .unwrap(),
        service
    );
    assert_eq!(service[0].moisture_values.len(), 1);
    assert_eq!(
        find_inbound_totals(&pool, pg.company_id(), day(), day())
            .await
            .unwrap(),
        totals
    );
    assert!(totals[0].final_kg_with_moisture > 0);
}

#[sqlx::test(migrations = false)]
async fn a_scale_discount_keeps_its_name_and_its_code_mark_when_saved(pool: PgPool) {
    let pg = PgWorld::new(pool.clone()).await;
    let ticket = pg.import(pg.request()).await;
    pg.link().await;

    assert_eq!(
        stored_discounts(&pool, ticket.id()).await,
        [(Some("Umidade".to_string()), Some(false))]
    );
    let aliases = PgDiscountAliasRepository::new(pool.clone());
    let code = ticket.discounts()[0].alias_id();
    aliases
        .update(pg.company_id(), code, &|current: &DiscountAlias| {
            let mut marked = current.clone();
            marked.mark_moisture(true);
            Ok(Some((marked, action(code))))
        })
        .await
        .unwrap();
    let service = find_service_tickets(&pool, pg.company_id(), &[ticket.id()])
        .await
        .unwrap();
    assert!(service[0].moisture_values.is_empty());
}

#[sqlx::test(migrations = false)]
async fn a_manual_discount_keeps_its_flag_and_shows_the_current_kind_name_everywhere(pool: PgPool) {
    let pg = PgWorld::new(pool.clone()).await;
    let umidade = kind(&pg, "Umidad", true).await;
    let before = create(&pg, vec![discount(umidade, 600, 18)]).await.unwrap();

    assert_eq!(
        stored_discounts(&pool, before.id()).await,
        [(None, Some(true))]
    );
    change_kind(&pg, umidade, Some("Umidade"), Some(false)).await;
    let after = create(&pg, vec![discount(umidade, 300, 14)]).await.unwrap();

    let read = GetTicketUseCase::new(pg.tickets(), pg.sources())
        .handle(
            &owner(pg.company_id()),
            GetTicketRequest { id: before.id() },
        )
        .await
        .unwrap()
        .data;
    assert_eq!(read.discounts()[0].name(), Some("Umidade"));
    assert_eq!(read.discounts()[0].moisture(), Some(true));
    assert_eq!(
        stored_discounts(&pool, after.id()).await,
        [(None, Some(false))]
    );
    let service = find_service_tickets(&pool, pg.company_id(), &[before.id(), after.id()])
        .await
        .unwrap();
    let values = |id: Uuid| {
        service
            .iter()
            .find(|summary| summary.id == id)
            .unwrap()
            .moisture_values
            .clone()
    };
    assert_eq!(values(before.id()), [Decimal::from(18)]);
    assert!(values(after.id()).is_empty());
    let totals = find_inbound_totals(&pool, pg.company_id(), day(), day())
        .await
        .unwrap();
    assert_eq!(totals[0].final_kg, 30_000 - 600 + 30_000 - 300);
    assert_eq!(totals[0].final_kg_with_moisture, 30_000 - 600);

    let files = export_company(&pool, pg.company_id()).await.unwrap();
    let discounts = file(&files, "balanca/descontos_dos_tickets.csv");
    assert!(discounts.contains(&format!("{};{umidade};Umidade;18;;600;Sim", before.id())));
    assert!(discounts.contains(&format!("{};{umidade};Umidade;14;;300;", after.id())));
}

#[sqlx::test(migrations = false)]
async fn a_correction_keeps_the_flag_of_a_kept_kind_and_writes_no_name(pool: PgPool) {
    let pg = PgWorld::new(pool.clone()).await;
    let umidade = kind(&pg, "Umidade", true).await;
    let impureza = kind(&pg, "Impureza", false).await;
    let ticket = create(&pg, vec![discount(umidade, 600, 18)]).await.unwrap();
    sqlx::query(
        "UPDATE weighing.ticket_stock SET stock_status = 'rejected',
                stock_rejection = 'insufficient_stock'
         WHERE ticket_id = $1",
    )
    .bind(ticket.id())
    .execute(&pool)
    .await
    .unwrap();
    change_kind(&pg, umidade, None, Some(false)).await;
    change_kind(&pg, impureza, None, Some(true)).await;
    let choice = |kind_id: Uuid, kg: i64| DiscountChoice {
        alias_id: None,
        kind_id: Some(kind_id),
        measured_value: None,
        discount_percentage: None,
        weight_kg: Decimal::from(kg),
    };

    UpdateTicketUseCase::new(pg.tickets(), pg.sources())
        .handle(
            &member(pg.company_id(), &["ticket:update"]),
            UpdateTicketRequest {
                discounts: Some(vec![choice(umidade, 500), choice(impureza, 50)]),
                ..UpdateTicketRequest::new(ticket.id(), "Peso do desconto errado")
            },
        )
        .await
        .unwrap();

    assert_eq!(
        stored_discounts(&pool, ticket.id()).await,
        [(None, Some(true)), (None, Some(true))]
    );
}

#[sqlx::test(migrations = false)]
async fn in_use_counts_removed_tickets_and_blocks_the_removal(pool: PgPool) {
    let pg = PgWorld::new(pool.clone()).await;
    let umidade = kind(&pg, "Umidade", true).await;
    let unused = kind(&pg, "Impureza", false).await;
    let ticket = create(&pg, vec![discount(umidade, 600, 18)]).await.unwrap();
    sqlx::query("UPDATE weighing.tickets SET deleted_at = now() WHERE id = $1")
        .bind(ticket.id())
        .execute(&pool)
        .await
        .unwrap();

    let listed = ListManualDiscountKindsUseCase::new(kinds(&pool))
        .handle(
            &member(pg.company_id(), &["ticket:read"]),
            ListManualDiscountKindsRequest::default(),
        )
        .await
        .unwrap();
    let in_use: Vec<(Option<&str>, bool)> = listed
        .data
        .iter()
        .map(|view| (view.kind.name(), view.in_use))
        .collect();
    assert_eq!(in_use, [(Some("Impureza"), false), (Some("Umidade"), true)]);
    assert_eq!(listed.meta.total, 2);

    let removal = RemoveManualDiscountKindUseCase::new(kinds(&pool));
    let remover = owner(pg.company_id());
    assert!(matches!(
        removal
            .handle(&remover, RemoveManualDiscountKindRequest { id: umidade })
            .await,
        Err(UseCaseError::Domain(DomainError::Rule {
            code: "manual_discount_kind_in_use",
            ..
        }))
    ));
    removal
        .handle(&remover, RemoveManualDiscountKindRequest { id: unused })
        .await
        .unwrap();
    assert!(matches!(
        GetManualDiscountKindUseCase::new(kinds(&pool))
            .handle(
                &owner(pg.company_id()),
                GetManualDiscountKindRequest { id: unused }
            )
            .await,
        Err(UseCaseError::NotFound("manual_discount_kind"))
    ));
}

#[sqlx::test(migrations = false)]
async fn the_kinds_hide_the_scale_codes_and_another_company(pool: PgPool) {
    let pg = PgWorld::new(pool.clone()).await;
    let ticket = pg.import(pg.request()).await;
    let scale_code = ticket.discounts()[0].alias_id();
    let other = PgWorld::new(pool.clone()).await;
    let elsewhere = kind(&other, "Umidade", true).await;
    kind(&pg, "Umidade", true).await;

    for id in [scale_code, elsewhere] {
        assert!(
            kinds(&pool)
                .find(pg.company_id(), id)
                .await
                .unwrap()
                .is_none()
        );
        assert!(matches!(
            create(&pg, vec![discount(id, 10, 1)]).await,
            Err(UseCaseError::NotFound("manual_discount_kind"))
        ));
    }
}

#[sqlx::test(migrations = false)]
async fn two_creates_of_the_same_name_at_once_save_one_and_answer_409_to_the_other(pool: PgPool) {
    let pg = PgWorld::new(pool.clone()).await;
    let register = |name: &'static str| {
        let pool = pool.clone();
        let company_id = pg.company_id();
        tokio::spawn(async move {
            RegisterManualDiscountKindUseCase::new(kinds(&pool))
                .handle(
                    &owner(company_id),
                    RegisterManualDiscountKindRequest {
                        name: name.to_string(),
                        moisture: true,
                        unit: None,
                    },
                )
                .await
        })
    };

    let (first, second) = tokio::join!(register("Umidade"), register("umidade"));
    let results = [first.unwrap(), second.unwrap()];

    assert_eq!(results.iter().filter(|result| result.is_ok()).count(), 1);
    assert!(results.iter().any(|result| matches!(
        result,
        Err(UseCaseError::Conflict {
            code: "manual_discount_kind_name_in_use",
            ..
        })
    )));
    let count: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM weighing.discount_aliases a
         JOIN weighing.scales s ON s.id = a.scale_id AND s.kind = 'manual'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(count, 1);
}

#[sqlx::test(migrations = false)]
async fn a_delete_racing_a_create_never_writes_both_and_never_fails_unexpectedly(pool: PgPool) {
    let pg = Arc::new(PgWorld::new(pool.clone()).await);
    for _ in 0..10 {
        let umidade = kind(&pg, &format!("Umidade {}", Uuid::now_v7()), true).await;
        let creating = {
            let pg = pg.clone();
            tokio::spawn(async move { create(&pg, vec![discount(umidade, 10, 1)]).await })
        };
        let deleting = {
            let pool = pool.clone();
            let company_id = pg.company_id();
            tokio::spawn(async move {
                RemoveManualDiscountKindUseCase::new(kinds(&pool))
                    .handle(
                        &owner(company_id),
                        RemoveManualDiscountKindRequest { id: umidade },
                    )
                    .await
            })
        };
        let (created, deleted) = tokio::join!(creating, deleting);
        match (created.unwrap(), deleted.unwrap()) {
            (Ok(ticket), Err(UseCaseError::Domain(DomainError::Rule { code, .. }))) => {
                assert_eq!(code, "manual_discount_kind_in_use");
                assert_eq!(ticket.discounts()[0].alias_id(), umidade);
            }
            (Err(UseCaseError::NotFound("manual_discount_kind")), Ok(_)) => {}
            (created, deleted) => panic!(
                "unexpected outcome: create {:?}, delete {:?}",
                created.err(),
                deleted.err()
            ),
        }
    }
}

struct StaleKinds(Vec<DiscountAlias>);

#[async_trait::async_trait]
impl DiscountAliasRepository for StaleKinds {
    async fn find_scale_alias(
        &self,
        _company_id: Uuid,
        _id: Uuid,
    ) -> Result<Option<DiscountAlias>, shared_kernel::RepositoryError> {
        Ok(None)
    }

    async fn find_many(
        &self,
        _company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<Vec<DiscountAlias>, shared_kernel::RepositoryError> {
        Ok(self
            .0
            .iter()
            .filter(|kind| ids.contains(&kind.id()))
            .cloned()
            .collect())
    }

    async fn list(
        &self,
        _company_id: Uuid,
        _filter: &crate::application::repositories::traits::discount_alias_repository::DiscountAliasFilter,
        _page: &shared_kernel::PageRequest,
    ) -> Result<shared_kernel::Page<DiscountAlias>, shared_kernel::RepositoryError> {
        Ok(shared_kernel::Page {
            items: Vec::new(),
            total: 0,
        })
    }

    async fn update(
        &self,
        _company_id: Uuid,
        _id: Uuid,
        _apply: &crate::application::repositories::traits::discount_alias_repository::ApplyAlias<
            '_,
        >,
    ) -> Result<Option<DiscountAlias>, shared_kernel::RepositoryError> {
        Ok(None)
    }
}

async fn out_of_the_stock(pool: &PgPool, ticket: Uuid) {
    sqlx::query(
        "UPDATE weighing.ticket_stock SET stock_status = 'rejected',
                stock_rejection = 'insufficient_stock'
         WHERE ticket_id = $1",
    )
    .bind(ticket)
    .execute(pool)
    .await
    .unwrap();
}

#[sqlx::test(migrations = false)]
async fn a_mark_changed_after_posting_never_moves_drying_or_the_fee_in_either_direction(
    pool: PgPool,
) {
    let pg = PgWorld::new(pool.clone()).await;
    let umidade = kind(&pg, "Umidade", false).await;
    let unmarked = create(&pg, vec![discount(umidade, 600, 18)]).await.unwrap();
    change_kind(&pg, umidade, None, Some(true)).await;
    let marked = create(&pg, vec![discount(umidade, 300, 14)]).await.unwrap();
    change_kind(&pg, umidade, None, Some(false)).await;
    change_kind(&pg, umidade, None, Some(true)).await;
    change_kind(&pg, umidade, None, Some(false)).await;

    let totals = find_inbound_totals(&pool, pg.company_id(), day(), day())
        .await
        .unwrap();
    let service = find_service_tickets(&pool, pg.company_id(), &[unmarked.id(), marked.id()])
        .await
        .unwrap();

    assert_eq!(totals[0].final_kg, 30_000 - 600 + 30_000 - 300);
    assert_eq!(totals[0].final_kg_with_moisture, 30_000 - 300);
    let values = |id: Uuid| {
        service
            .iter()
            .find(|summary| summary.id == id)
            .unwrap()
            .moisture_values
            .clone()
    };
    assert!(values(unmarked.id()).is_empty());
    assert_eq!(values(marked.id()), [Decimal::from(14)]);
    assert_eq!(
        stored_discounts(&pool, unmarked.id()).await,
        [(None, Some(false))]
    );
    assert_eq!(
        stored_discounts(&pool, marked.id()).await,
        [(None, Some(true))]
    );
}

#[sqlx::test(migrations = false)]
async fn a_moisture_discount_without_kilograms_never_counts_for_drying(pool: PgPool) {
    let pg = PgWorld::new(pool.clone()).await;
    let umidade = kind(&pg, "Umidade", true).await;
    create(&pg, vec![discount(umidade, 0, 12)]).await.unwrap();

    let totals = find_inbound_totals(&pool, pg.company_id(), day(), day())
        .await
        .unwrap();

    assert_eq!(totals[0].final_kg, 30_000);
    assert_eq!(totals[0].final_kg_with_moisture, 0);
}

#[sqlx::test(migrations = false)]
async fn a_scale_ticket_and_a_manual_one_in_the_same_day_each_follow_their_own_mark(pool: PgPool) {
    let pg = PgWorld::new(pool.clone()).await;
    let scale_ticket = pg.import(pg.request()).await;
    pg.link().await;
    let umidade = kind(&pg, "Umidade", true).await;
    let manual_ticket = create(&pg, vec![discount(umidade, 300, 14)]).await.unwrap();
    sqlx::query("UPDATE weighing.discount_aliases SET moisture = false")
        .execute(&pool)
        .await
        .unwrap();

    let service = find_service_tickets(
        &pool,
        pg.company_id(),
        &[scale_ticket.id(), manual_ticket.id()],
    )
    .await
    .unwrap();

    let values = |id: Uuid| {
        service
            .iter()
            .find(|summary| summary.id == id)
            .unwrap()
            .moisture_values
            .clone()
    };
    assert!(values(scale_ticket.id()).is_empty());
    assert_eq!(values(manual_ticket.id()), [Decimal::from(14)]);
}

#[sqlx::test(migrations = false)]
async fn a_kind_in_use_is_renamed_and_marked_but_never_removed_and_says_why(pool: PgPool) {
    let pg = PgWorld::new(pool.clone()).await;
    let umidade = kind(&pg, "Umidad", true).await;
    create(&pg, vec![discount(umidade, 600, 18)]).await.unwrap();

    change_kind(&pg, umidade, Some("Umidade"), Some(false)).await;
    let removed = RemoveManualDiscountKindUseCase::new(kinds(&pool))
        .handle(
            &member(pg.company_id(), &["discount_alias:update"]),
            RemoveManualDiscountKindRequest { id: umidade },
        )
        .await;

    match removed {
        Err(UseCaseError::Domain(DomainError::Rule { code, message })) => {
            assert_eq!(code, "manual_discount_kind_in_use");
            assert_eq!(
                message,
                "Este tipo de desconto está em tickets e não pode ser removido."
            );
        }
        other => panic!("{:?}", other.err()),
    }
    let found = kinds(&pool)
        .find(pg.company_id(), umidade)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(found.kind.name(), Some("Umidade"));
    assert!(!found.kind.moisture());
    assert!(found.in_use);
}

#[sqlx::test(migrations = false)]
async fn a_kind_whose_tickets_were_purged_is_in_use_no_more_and_can_be_removed(pool: PgPool) {
    let pg = PgWorld::new(pool.clone()).await;
    let umidade = kind(&pg, "Umidade", true).await;
    let ticket = create(&pg, vec![discount(umidade, 600, 18)]).await.unwrap();
    sqlx::query("DELETE FROM weighing.tickets WHERE id = $1")
        .bind(ticket.id())
        .execute(&pool)
        .await
        .unwrap();

    let found = kinds(&pool)
        .find(pg.company_id(), umidade)
        .await
        .unwrap()
        .unwrap();
    let removed = RemoveManualDiscountKindUseCase::new(kinds(&pool))
        .handle(
            &owner(pg.company_id()),
            RemoveManualDiscountKindRequest { id: umidade },
        )
        .await;

    assert!(!found.in_use);
    assert!(removed.is_ok());
}

#[sqlx::test(migrations = false)]
async fn the_repository_refuses_to_delete_a_kind_a_ticket_took_after_the_usecase_looked(
    pool: PgPool,
) {
    let pg = PgWorld::new(pool.clone()).await;
    let umidade = kind(&pg, "Umidade", true).await;
    let stale = kinds(&pool)
        .find(pg.company_id(), umidade)
        .await
        .unwrap()
        .unwrap();
    assert!(!stale.in_use);
    create(&pg, vec![discount(umidade, 10, 1)]).await.unwrap();

    let removal = kinds(&pool)
        .remove(pg.company_id(), stale.kind.id(), &|_: &DiscountAlias| {
            action(umidade)
        })
        .await
        .unwrap();

    assert!(matches!(
        removal,
        crate::application::repositories::traits::manual_discount_kind_repository::KindRemoval::InUse
    ));
    assert!(
        kinds(&pool)
            .find(pg.company_id(), umidade)
            .await
            .unwrap()
            .is_some()
    );
}

#[sqlx::test(migrations = false)]
async fn a_create_after_the_kind_was_deleted_is_not_found_and_writes_no_ticket(pool: PgPool) {
    let pg = PgWorld::new(pool.clone()).await;
    let umidade = kind(&pg, "Umidade", true).await;
    RemoveManualDiscountKindUseCase::new(kinds(&pool))
        .handle(
            &owner(pg.company_id()),
            RemoveManualDiscountKindRequest { id: umidade },
        )
        .await
        .unwrap();

    let result = create(&pg, vec![discount(umidade, 10, 1)]).await;

    assert!(matches!(
        result,
        Err(UseCaseError::NotFound("manual_discount_kind"))
    ));
    let tickets: i64 = sqlx::query_scalar("SELECT count(*) FROM weighing.manual_tickets")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(tickets, 0);
}

#[sqlx::test(migrations = false)]
async fn a_correction_whose_kind_is_deleted_after_its_check_is_not_found_and_changes_nothing(
    pool: PgPool,
) {
    let pg = PgWorld::new(pool.clone()).await;
    let umidade = kind(&pg, "Umidade", true).await;
    let stale = kinds(&pool)
        .find(pg.company_id(), umidade)
        .await
        .unwrap()
        .unwrap()
        .kind;
    let ticket = create(&pg, Vec::new()).await.unwrap();
    out_of_the_stock(&pool, ticket.id()).await;
    RemoveManualDiscountKindUseCase::new(kinds(&pool))
        .handle(
            &owner(pg.company_id()),
            RemoveManualDiscountKindRequest { id: umidade },
        )
        .await
        .unwrap();
    let mut sources = pg.sources();
    sources.aliases.discounts = Arc::new(StaleKinds(vec![stale]));

    let result = UpdateTicketUseCase::new(pg.tickets(), sources)
        .handle(
            &member(pg.company_id(), &["ticket:update"]),
            UpdateTicketRequest {
                discounts: Some(vec![DiscountChoice {
                    alias_id: None,
                    kind_id: Some(umidade),
                    measured_value: None,
                    discount_percentage: None,
                    weight_kg: Decimal::from(10),
                }]),
                ..UpdateTicketRequest::new(ticket.id(), "Faltou o desconto")
            },
        )
        .await;

    assert!(matches!(
        result,
        Err(UseCaseError::NotFound("manual_discount_kind"))
    ));
    assert!(stored_discounts(&pool, ticket.id()).await.is_empty());
    let corrections: i64 = sqlx::query_scalar("SELECT count(*) FROM weighing.ticket_corrections")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(corrections, 0);
}

#[sqlx::test(migrations = false)]
async fn the_audit_json_of_a_manual_ticket_names_the_kinds_current_name_and_stored_flag(
    pool: PgPool,
) {
    let pg = PgWorld::new(pool.clone()).await;
    let umidade = kind(&pg, "Umidad", true).await;
    let ticket = create(&pg, vec![discount(umidade, 600, 18)]).await.unwrap();
    change_kind(&pg, umidade, Some("Umidade"), Some(false)).await;
    out_of_the_stock(&pool, ticket.id()).await;

    UpdateTicketUseCase::new(pg.tickets(), pg.sources())
        .handle(
            &member(pg.company_id(), &["ticket:update"]),
            UpdateTicketRequest {
                tractor_plate: Some(Some("XYZ9A87".to_string())),
                ..UpdateTicketRequest::new(ticket.id(), "Placa digitada errada")
            },
        )
        .await
        .unwrap();

    let records = actions(&pool, "weighing.ticket.update").await;
    let after = &records[0]["after"]["discounts"][0];
    assert_eq!(after["kind_id"], serde_json::json!(umidade));
    assert_eq!(after["moisture"], true);
}

#[sqlx::test(migrations = false)]
async fn two_changes_of_a_kind_at_once_both_survive(pool: PgPool) {
    let pg = PgWorld::new(pool.clone()).await;
    let umidade = kind(&pg, "Umidad", false).await;
    let change = |name: Option<&'static str>, moisture: Option<bool>| {
        let pool = pool.clone();
        let company_id = pg.company_id();
        tokio::spawn(async move {
            UpdateManualDiscountKindUseCase::new(kinds(&pool))
                .handle(
                    &owner(company_id),
                    UpdateManualDiscountKindRequest {
                        id: umidade,
                        name: name.map(str::to_string),
                        moisture,
                        unit: None,
                    },
                )
                .await
        })
    };

    let (renamed, marked) = tokio::join!(change(Some("Umidade"), None), change(None, Some(true)));
    renamed.unwrap().unwrap();
    marked.unwrap().unwrap();

    let stored = kinds(&pool)
        .find(pg.company_id(), umidade)
        .await
        .unwrap()
        .unwrap()
        .kind;
    assert_eq!(stored.name(), Some("Umidade"));
    assert!(stored.moisture());
}

#[sqlx::test(migrations = false)]
async fn a_name_a_mark_and_a_unit_changed_at_once_all_survive(pool: PgPool) {
    let pg = PgWorld::new(pool.clone()).await;
    let umidade = kind(&pg, "Umidad", false).await;
    let change =
        |name: Option<&'static str>, moisture: Option<bool>, unit: Option<&'static str>| {
            let pool = pool.clone();
            let company_id = pg.company_id();
            tokio::spawn(async move {
                UpdateManualDiscountKindUseCase::new(kinds(&pool))
                    .handle(
                        &owner(company_id),
                        UpdateManualDiscountKindRequest {
                            id: umidade,
                            name: name.map(str::to_string),
                            moisture,
                            unit: unit.map(|unit| Some(unit.to_string())),
                        },
                    )
                    .await
            })
        };

    let (renamed, marked, united) = tokio::join!(
        change(Some("Umidade"), None, None),
        change(None, Some(true), None),
        change(None, None, Some("%"))
    );
    renamed.unwrap().unwrap();
    marked.unwrap().unwrap();
    united.unwrap().unwrap();

    let stored = kinds(&pool)
        .find(pg.company_id(), umidade)
        .await
        .unwrap()
        .unwrap()
        .kind;
    assert_eq!(stored.name(), Some("Umidade"));
    assert!(stored.moisture());
    assert_eq!(stored.unit(), Some("%"));
    let updates = actions(&pool, "weighing.manual_discount_kind.update").await;
    assert_eq!(updates.len(), 3);
}

#[sqlx::test(migrations = false)]
async fn two_kinds_renamed_to_the_same_name_at_once_save_one_and_conflict_the_other(pool: PgPool) {
    let pg = PgWorld::new(pool.clone()).await;
    let alfa = kind(&pg, "Alfa", false).await;
    let beta = kind(&pg, "Beta", false).await;
    let rename = |id: Uuid| {
        let pool = pool.clone();
        let company_id = pg.company_id();
        tokio::spawn(async move {
            UpdateManualDiscountKindUseCase::new(kinds(&pool))
                .handle(
                    &owner(company_id),
                    UpdateManualDiscountKindRequest {
                        id,
                        name: Some("Gama".to_string()),
                        moisture: None,
                        unit: None,
                    },
                )
                .await
        })
    };

    let (first, second) = tokio::join!(rename(alfa), rename(beta));
    let results = [first.unwrap(), second.unwrap()];

    assert_eq!(results.iter().filter(|result| result.is_ok()).count(), 1);
    assert!(results.iter().any(|result| matches!(
        result,
        Err(UseCaseError::Conflict {
            code: "manual_discount_kind_name_in_use",
            ..
        })
    )));
    let named: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM weighing.discount_aliases WHERE normalized_name = 'gama'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(named, 1);
}

#[sqlx::test(migrations = false)]
async fn a_unit_of_10_accented_characters_is_stored_and_exported_beside_a_codes_unit(pool: PgPool) {
    let pg = PgWorld::new(pool.clone()).await;
    pg.import(pg.request()).await;
    let ten = "ççççççççìì";
    let created = RegisterManualDiscountKindUseCase::new(kinds(&pool))
        .handle(
            &owner(pg.company_id()),
            RegisterManualDiscountKindRequest {
                name: "Umidade".to_string(),
                moisture: true,
                unit: Some(format!(" {ten} ")),
            },
        )
        .await
        .unwrap()
        .data;
    sqlx::query("UPDATE weighing.discount_aliases SET unit = 'g/L' WHERE id <> $1")
        .bind(created.id())
        .execute(&pool)
        .await
        .unwrap();

    let files = export_company(&pool, pg.company_id()).await.unwrap();
    let codes = file(&files, "balanca/codigos_da_balanca.csv");

    assert_eq!(created.unit(), Some(ten));
    assert!(codes.lines().next().unwrap().ends_with(";Unidade"));
    let kind_line = codes
        .lines()
        .find(|line| line.starts_with(&created.id().to_string()))
        .unwrap();
    assert!(kind_line.ends_with(&format!(";{ten}")));
    let code_line = codes
        .lines()
        .find(|line| line.contains(";Desconto;"))
        .unwrap();
    assert!(code_line.ends_with(";g/L"));
}

#[sqlx::test(migrations = false)]
async fn the_code_update_never_reaches_a_manual_kind_or_another_companys_code(pool: PgPool) {
    let pg = PgWorld::new(pool.clone()).await;
    let ticket = pg.import(pg.request()).await;
    let code = ticket.discounts()[0].alias_id();
    let manual_kind = kind(&pg, "Umidade", false).await;
    let aliases = PgDiscountAliasRepository::new(pool.clone());
    let mark = |id: Uuid| {
        move |current: &DiscountAlias| {
            let mut marked = current.clone();
            marked.mark_moisture(true);
            Ok(Some((marked, action(id))))
        }
    };

    let on_kind = aliases
        .update(pg.company_id(), manual_kind, &mark(manual_kind))
        .await
        .unwrap();
    let elsewhere = aliases
        .update(Uuid::now_v7(), code, &mark(code))
        .await
        .unwrap();
    let unchanged = aliases
        .update(pg.company_id(), code, &|_: &DiscountAlias| Ok(None))
        .await
        .unwrap();

    assert!(on_kind.is_none());
    assert!(elsewhere.is_none());
    assert!(!unchanged.unwrap().moisture());
    let marked: i64 =
        sqlx::query_scalar("SELECT count(*) FROM weighing.discount_aliases WHERE moisture")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(marked, 0);
}

#[sqlx::test(migrations = false)]
async fn a_removal_records_and_answers_the_kind_as_it_is_when_deleted(pool: PgPool) {
    let pg = PgWorld::new(pool.clone()).await;
    let umidade = kind(&pg, "Umidad", false).await;
    let stale = kinds(&pool)
        .find(pg.company_id(), umidade)
        .await
        .unwrap()
        .unwrap();
    change_kind(&pg, umidade, Some("Umidade"), Some(true)).await;

    let removed = RemoveManualDiscountKindUseCase::new(kinds(&pool))
        .handle(
            &owner(pg.company_id()),
            RemoveManualDiscountKindRequest {
                id: stale.kind.id(),
            },
        )
        .await
        .unwrap()
        .data;

    assert_eq!(removed.kind.name(), Some("Umidade"));
    assert!(removed.kind.moisture());
    let records = actions(&pool, "weighing.manual_discount_kind.remove").await;
    assert_eq!(records.len(), 1);
    assert_eq!(records[0]["before"]["name"], "Umidade");
    assert_eq!(records[0]["before"]["moisture"], true);
}

#[sqlx::test(migrations = false)]
async fn the_moisture_down_refuses_while_a_snapshot_is_set(pool: PgPool) {
    let pg = PgWorld::new(pool.clone()).await;
    pg.import(pg.request()).await;

    let refused = sqlx::migrate!().undo(&pool, MOISTURE_VERSION - 1).await;

    assert!(
        refused
            .unwrap_err()
            .to_string()
            .contains("moisture snapshots are set: roll forward")
    );
    let column: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM information_schema.columns
         WHERE table_schema = 'weighing' AND table_name = 'ticket_discounts'
           AND column_name = 'moisture'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(column, 1);
    sqlx::query("UPDATE weighing.ticket_discounts SET moisture = NULL")
        .execute(&pool)
        .await
        .unwrap();
    sqlx::migrate!()
        .undo(&pool, MOISTURE_VERSION - 1)
        .await
        .unwrap();
}

#[sqlx::test(migrations = false)]
async fn the_repository_answers_not_found_for_a_gone_kind_or_one_of_another_company(pool: PgPool) {
    use crate::application::repositories::traits::manual_discount_kind_repository::KindRemoval;
    let pg = PgWorld::new(pool.clone()).await;
    let umidade = kind(&pg, "Umidade", true).await;

    let other_company = kinds(&pool)
        .remove(Uuid::from_u128(0xdead), umidade, &|_: &DiscountAlias| {
            action(umidade)
        })
        .await
        .unwrap();
    let first = kinds(&pool)
        .remove(pg.company_id(), umidade, &|_: &DiscountAlias| {
            action(umidade)
        })
        .await
        .unwrap();
    let second = kinds(&pool)
        .remove(pg.company_id(), umidade, &|_: &DiscountAlias| {
            action(umidade)
        })
        .await
        .unwrap();

    assert!(matches!(other_company, KindRemoval::NotFound));
    assert!(matches!(first, KindRemoval::Removed(_)));
    assert!(matches!(second, KindRemoval::NotFound));
    assert_eq!(actions(&pool, "weighing.test").await.len(), 2);
}
