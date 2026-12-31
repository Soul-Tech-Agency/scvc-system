//! The company's grain that left without a buyer, against Postgres.
use shared_kernel::events::{ActionPerformed, BalanceChange, MovementRegistered};
use shared_kernel::value_objects::MovementKind;
use shared_kernel::{PageRequest, RepositoryError, UseCaseError};
use sqlx::PgPool;
use uuid::Uuid;

use super::company_data_repository::PgCompanyDataRepository;
use super::document_tests::Docs;
use crate::application::repositories::traits::company_withdrawal_repository::CompanyWithdrawalFilter;
use crate::application::repositories::traits::unit_of_work::{Changes, Stored};
use crate::application::usecases::company::purge::{
    PurgeCompanyFinanceRequest, PurgeCompanyFinanceUseCase,
};
use crate::application::usecases::company_withdrawal::TypedAnswer;
use crate::application::usecases::company_withdrawal::update::{
    UpdateCompanyWithdrawalRequest, UpdateCompanyWithdrawalUseCase,
};
use crate::application::usecases::fixtures::{date, inbox, moment, sacks};
use crate::application::usecases::forget_encontro_reasons::ForgetEncontroReasonsUseCase;
use crate::application::usecases::movement::apply::{
    ApplyMovementRequest, ApplyMovementUseCase, MovementOutcome,
};
use crate::application::usecases::sale::cancel::{CancelSaleRequest, CancelSaleUseCase};
use crate::enterprise::entities::board_price::BoardPrice;
use crate::enterprise::entities::company_withdrawal::{CompanyWithdrawal, WithdrawalAnswer};
use crate::enterprise::entities::purchase::{Purchase, PurchaseDraft, SpotPrice};
use crate::enterprise::entities::sale::Sale;
use crate::enterprise::value_objects::commercial_status::CommercialStatus;
use crate::enterprise::value_objects::company_withdrawal_status::CompanyWithdrawalStatus;
use crate::enterprise::value_objects::period::DatePeriod;

const WHY: &str = "Festa da comunidade";
const DOWN: &str =
    include_str!("../../../migrations/20270308100000_create_company_withdrawals.down.sql");
const BEFORE: &str = "20270307100000";

fn test_changes(docs: &Docs) -> Changes {
    Changes::audited(ActionPerformed::new(
        &docs.system(),
        "finance.test",
        "test",
        docs.company_id(),
    ))
}

async fn save(docs: &Docs, changes: Changes) {
    assert!(
        docs.repositories
            .unit_of_work
            .commit(changes)
            .await
            .unwrap()
    );
}

fn waiting(docs: &Docs, count: i64, day: &str) -> CompanyWithdrawal {
    let kit = &docs.kit;
    CompanyWithdrawal {
        id: Uuid::now_v7(),
        company_id: kit.company_id,
        movement_id: Uuid::now_v7(),
        ticket_id: None,
        product_id: kit.soybean.id,
        harvest_id: Some(kit.harvest.id),
        quantity: sacks(count),
        withdrawn_on: date(day),
        occurred_at: moment("2026-03-10T15:00:00Z"),
        status: CompanyWithdrawalStatus::Waiting,
        answer: None,
        version: 0,
        created_at: shared_kernel::now(),
    }
}

fn donated(row: CompanyWithdrawal, recipient_id: Uuid) -> CompanyWithdrawal {
    let answer =
        WithdrawalAnswer::new(Some("donation"), Some(WHY), Some(recipient_id), None).unwrap();
    CompanyWithdrawal {
        status: CompanyWithdrawalStatus::Answered,
        answer: Some(answer),
        ..row
    }
}

async fn stored(docs: &Docs, row: CompanyWithdrawal) -> CompanyWithdrawal {
    let mut changes = test_changes(docs);
    changes.company_withdrawals.push(Stored::New(row.clone()));
    save(docs, changes).await;
    row
}

async fn read(docs: &Docs, id: Uuid) -> CompanyWithdrawal {
    docs.repositories
        .company_withdrawals
        .find(docs.company_id(), id)
        .await
        .unwrap()
        .unwrap()
}

fn bought(docs: &Docs, count: i64, price: Option<&BoardPrice>) -> Purchase {
    let kit = &docs.kit;
    let mut purchase = Purchase::new(PurchaseDraft {
        company_id: kit.company_id,
        producer_id: kit.producer,
        product_id: kit.soybean.id,
        quantity: sacks(count),
        purchased_on: date("2026-03-01"),
        purchased_at: None,
        harvest_id: Some(kit.harvest.id),
    })
    .unwrap();
    if let Some(price) = price {
        purchase
            .price_at_spot(SpotPrice::new(price.id(), price.price_per_sack(), 0).unwrap())
            .unwrap();
    }
    purchase
}

async fn answer(
    docs: &Docs,
    row: &CompanyWithdrawal,
    reason: &str,
) -> Result<CompanyWithdrawal, UseCaseError> {
    UpdateCompanyWithdrawalUseCase::new(docs.repositories.clone(), docs.kit.ports.clone())
        .handle(
            &docs.owner(),
            UpdateCompanyWithdrawalRequest {
                id: row.id,
                version: row.version,
                answer: TypedAnswer {
                    purpose: Some("other".to_string()),
                    reason: Some(reason.to_string()),
                    recipient_id: None,
                },
            },
        )
        .await
        .map(|response| response.data.withdrawal)
}

#[sqlx::test(migrations = false)]
async fn the_list_and_the_totals_equal_the_fakes(pool: PgPool) {
    let docs = Docs::new(&pool).await;
    let kit = &docs.kit;
    let prices = [
        kit.board_price(kit.soybean.id, "2026-02-01T12:00:00Z", 10_000),
        kit.board_price(kit.soybean.id, "2026-02-02T12:00:00Z", 11_001),
    ];
    let mut undone_purchase = bought(&docs, 40, Some(&prices[1]));
    undone_purchase.undo(false, None);
    let purchases = [
        bought(&docs, 100, Some(&prices[0])),
        bought(&docs, 50, Some(&prices[1])),
        bought(&docs, 30, None),
        undone_purchase,
    ];
    let first = waiting(&docs, 7, "2026-03-10");
    let other_harvest = CompanyWithdrawal {
        harvest_id: None,
        ticket_id: Some(Uuid::now_v7()),
        ..donated(waiting(&docs, 3, "2026-03-12"), kit.producer)
    };
    let sold = CompanyWithdrawal {
        status: CompanyWithdrawalStatus::Sold,
        ..waiting(&docs, 11, "2026-03-11")
    };
    let undone = CompanyWithdrawal {
        status: CompanyWithdrawalStatus::Undone,
        quantity: sacks(5) + 1,
        ..donated(waiting(&docs, 5, "2026-03-11"), kit.producer)
    };
    let strangers = CompanyWithdrawal {
        company_id: Uuid::now_v7(),
        ..waiting(&docs, 90, "2026-03-11")
    };
    let rows = [
        first.clone(),
        other_harvest.clone(),
        sold,
        undone,
        strangers,
    ];
    kit.store.seed(|state| {
        state.purchases.extend(purchases.clone());
        state.company_withdrawals.extend(rows.clone());
    });
    let mut changes = test_changes(&docs);
    changes.board_prices.extend(prices);
    changes.purchases.extend(purchases.map(Stored::New));
    changes.company_withdrawals.extend(rows.map(Stored::New));
    save(&docs, changes).await;

    let every = CompanyWithdrawalFilter::default;
    for filter in [
        every(),
        CompanyWithdrawalFilter {
            product_id: Some(kit.corn.id),
            ..every()
        },
        CompanyWithdrawalFilter {
            harvest_id: Some(kit.harvest.id),
            ..every()
        },
        CompanyWithdrawalFilter {
            status: Some(CompanyWithdrawalStatus::Undone),
            ..every()
        },
        CompanyWithdrawalFilter {
            period: DatePeriod::new(Some(date("2026-03-11")), Some(date("2026-03-11"))).unwrap(),
            ..every()
        },
        CompanyWithdrawalFilter {
            ticket_id: other_harvest.ticket_id,
            ..every()
        },
        CompanyWithdrawalFilter {
            movement_id: Some(first.movement_id),
            ..every()
        },
    ] {
        for (page, per_page) in [(1, 100), (2, 1)] {
            let page = PageRequest::new(Some(page), Some(per_page)).unwrap();
            let real = &docs.repositories.company_withdrawals;
            let fake = &kit.repositories.company_withdrawals;
            assert_eq!(
                real.list(kit.company_id, &filter, &page).await.unwrap(),
                fake.list(kit.company_id, &filter, &page).await.unwrap(),
                "{filter:?}"
            );
        }
        assert_eq!(
            docs.repositories
                .company_withdrawals
                .groups(kit.company_id, &filter)
                .await
                .unwrap(),
            kit.repositories
                .company_withdrawals
                .groups(kit.company_id, &filter)
                .await
                .unwrap(),
            "{filter:?}"
        );
    }
    let groups = docs
        .repositories
        .company_withdrawals
        .groups(kit.company_id, &every())
        .await
        .unwrap();
    assert_eq!(groups[0].average_price, Some(10_334));
    assert_eq!(groups[0].quantity, sacks(7));
    assert_eq!(groups[0].cost, Some(72_338));
    assert_eq!((groups[1].quantity, groups[1].cost), (sacks(3), None));
}

#[sqlx::test(migrations = false)]
async fn of_two_people_who_answer_at_once_one_is_told_to_read_again(pool: PgPool) {
    let docs = Docs::new(&pool).await;
    let row = stored(&docs, waiting(&docs, 10, "2026-03-10")).await;

    let (one, other) = tokio::join!(
        answer(&docs, &row, "Ração do gado"),
        answer(&docs, &row, "Semente")
    );

    let (kept, refused) = match (one, other) {
        (Ok(kept), Err(refused)) | (Err(refused), Ok(kept)) => (kept, refused),
        both => panic!("{both:?}"),
    };
    assert!(
        matches!(
            &refused,
            UseCaseError::Conflict { code: "conflict", message }
                if message == "Outra pessoa já respondeu. Atualize a página."
        ),
        "{refused:?}"
    );
    assert_eq!(kept.version, 1);
    assert_eq!(read(&docs, row.id).await, kept);
}

async fn exit(docs: &Docs) -> (MovementRegistered, Sale) {
    let kit = &docs.kit;
    let sale = kit.sale_without_buyer(10, "2026-03-10T15:00:00Z");
    let mut changes = test_changes(docs);
    changes.sales.push(Stored::New(sale.clone()));
    save(docs, changes).await;
    let undone = MovementRegistered {
        origin: None,
        grain_debt_action_id: None,
        price_per_sack: None,
        due_on: None,
        residue_of_ticket_id: None,
        reverses_transfer_purpose: None,
        actor_user_id: None,
        covered_quantity: None,
        movement_id: Uuid::now_v7(),
        company_id: kit.company_id,
        product_id: kit.soybean.id,
        category: "grain".to_string(),
        kind: MovementKind::Reversal,
        transfer_purpose: None,
        counterparty_id: None,
        source_ticket_id: None,
        input_purchase_id: None,
        purchase_id: None,
        reverses_id: Some(sale.movement_id()),
        occurred_at: moment("2026-03-11T15:00:00Z"),
        changes: vec![BalanceChange {
            company_id: kit.company_id,
            product_id: kit.soybean.id,
            owner_id: None,
            harvest_id: Some(kit.harvest.id),
            delta: sale.quantity(),
        }],
    };
    (undone, sale)
}

async fn cancel(docs: &Docs, sale: &Sale) -> Result<Sale, UseCaseError> {
    CancelSaleUseCase::new(docs.repositories.clone())
        .answering(
            docs.kit.ports.clone(),
            TypedAnswer {
                purpose: Some("donation".to_string()),
                reason: Some(WHY.to_string()),
                recipient_id: Some(docs.kit.producer),
            },
        )
        .handle(&docs.owner(), CancelSaleRequest { id: sale.id() })
        .await
        .map(|response| response.data)
}

async fn undo(docs: &Docs, movement: &MovementRegistered) -> Result<MovementOutcome, UseCaseError> {
    ApplyMovementUseCase::new(docs.repositories.clone(), docs.kit.ports.clone())
        .handle(
            &docs.system(),
            ApplyMovementRequest {
                movement: movement.clone(),
                inbox: inbox("finance.MovementRegistered"),
            },
        )
        .await
        .map(|response| response.data)
}

async fn of_movement(docs: &Docs, sale: &Sale) -> Option<CompanyWithdrawal> {
    docs.repositories
        .company_withdrawals
        .by_movement(docs.company_id(), sale.movement_id())
        .await
        .unwrap()
}

#[sqlx::test(migrations = false)]
async fn a_canceled_sale_becomes_a_withdrawal_and_undoing_the_exit_ends_it(pool: PgPool) {
    let docs = Docs::new(&pool).await;
    let (movement, sale) = exit(&docs).await;

    cancel(&docs, &sale).await.unwrap();
    let row = of_movement(&docs, &sale).await.unwrap();
    assert_eq!(row.status, CompanyWithdrawalStatus::Answered);
    assert_eq!(row.answer.as_ref().unwrap().reason, WHY);
    assert_eq!(row.occurred_at, sale.occurred_at());

    assert_eq!(
        undo(&docs, &movement).await.unwrap(),
        MovementOutcome::CompanyWithdrawalUndone(row.id)
    );
    let ended = read(&docs, row.id).await;
    assert_eq!(ended.status, CompanyWithdrawalStatus::Undone);
    assert_eq!(ended.answer, row.answer);
    assert_eq!(
        undo(&docs, &movement).await.unwrap(),
        MovementOutcome::Ignored
    );
    assert_eq!(read(&docs, row.id).await, ended);
}

#[sqlx::test(migrations = false)]
async fn an_exit_undone_while_its_sale_is_canceled_leaves_no_withdrawal_standing(pool: PgPool) {
    let docs = Docs::new(&pool).await;
    for _ in 0..5 {
        let (movement, sale) = exit(&docs).await;

        let (canceled, undone) = tokio::join!(cancel(&docs, &sale), undo(&docs, &movement));

        assert!(
            canceled.is_ok() || undone.is_ok(),
            "{canceled:?} {undone:?}"
        );
        if let Err(refused) = &undone {
            assert!(
                matches!(
                    refused,
                    UseCaseError::Repository(RepositoryError::Conflict(_))
                ),
                "{refused:?}"
            );
            undo(&docs, &movement).await.unwrap();
        }
        let row = of_movement(&docs, &sale).await;
        assert_eq!(row.is_some(), canceled.is_ok());
        assert!(row.is_none_or(|row| row.status == CompanyWithdrawalStatus::Undone));
        let sale = docs
            .repositories
            .sales
            .find(docs.company_id(), sale.id())
            .await
            .unwrap()
            .unwrap();
        assert_eq!(sale.status(), CommercialStatus::Canceled);
    }
}

#[sqlx::test(migrations = false)]
async fn a_forgotten_partner_loses_the_reason_of_what_he_received_only(pool: PgPool) {
    let docs = Docs::new(&pool).await;
    let kit = &docs.kit;
    let his = stored(
        &docs,
        donated(waiting(&docs, 10, "2026-03-10"), kit.producer),
    )
    .await;
    let anothers = stored(&docs, donated(waiting(&docs, 5, "2026-03-10"), kit.buyer)).await;

    ForgetEncontroReasonsUseCase::new(docs.repositories.clone())
        .handle(&docs.system(), kit.producer, inbox("finance.PartnerPurged"))
        .await
        .unwrap();

    let forgotten = read(&docs, his.id).await;
    assert_eq!(
        forgotten.answer.unwrap().reason,
        "Removido a pedido do titular"
    );
    assert_eq!(read(&docs, anothers.id).await, anothers);
    assert!(matches!(
        answer(&docs, &his, "Texto lido antes de apagar").await,
        Err(UseCaseError::Conflict { .. })
    ));
}

#[sqlx::test(migrations = false)]
async fn the_companys_purge_takes_its_withdrawals_and_no_other(pool: PgPool) {
    let docs = Docs::new(&pool).await;
    stored(&docs, waiting(&docs, 10, "2026-03-10")).await;
    let strangers = CompanyWithdrawal {
        company_id: Uuid::now_v7(),
        ..waiting(&docs, 90, "2026-03-11")
    };
    stored(&docs, strangers.clone()).await;

    PurgeCompanyFinanceUseCase::new(
        std::sync::Arc::new(PgCompanyDataRepository::new(pool.clone())),
        docs.repositories.unit_of_work.clone(),
        docs.kit.storage.clone(),
    )
    .handle(
        &docs.system(),
        PurgeCompanyFinanceRequest {
            inbox: inbox("finance.CompanyPurged"),
        },
    )
    .await
    .unwrap();

    let kept: Vec<Uuid> = sqlx::query_scalar("SELECT id FROM finance.company_withdrawals")
        .fetch_all(&pool)
        .await
        .unwrap();
    assert_eq!(kept, [strangers.id]);
}

#[sqlx::test(migrations = false)]
async fn a_movement_has_one_withdrawal_and_an_answer_is_whole(pool: PgPool) {
    let docs = Docs::new(&pool).await;
    let row = stored(
        &docs,
        donated(waiting(&docs, 10, "2026-03-10"), docs.kit.producer),
    )
    .await;
    let mut twice = test_changes(&docs);
    twice
        .company_withdrawals
        .push(Stored::New(CompanyWithdrawal {
            movement_id: row.movement_id,
            ..waiting(&docs, 10, "2026-03-10")
        }));

    assert!(matches!(
        docs.repositories.unit_of_work.commit(twice).await,
        Err(RepositoryError::Conflict(name)) if name == "company_withdrawals_movement_key"
    ));
    for (change, check) in [
        ("reason = NULL", "company_withdrawals_answer_check"),
        ("answered_at = NULL", "company_withdrawals_answer_check"),
        ("status = 'waiting'", "company_withdrawals_answer_check"),
        ("purpose = 'gift'", "company_withdrawals_purpose_check"),
        ("status = 'lost'", "company_withdrawals_status_check"),
        ("quantity = 0", "company_withdrawals_quantity_check"),
        (
            "reason = repeat('a', 10001)",
            "company_withdrawals_reason_check",
        ),
    ] {
        let refused = sqlx::query(sqlx::AssertSqlSafe(format!(
            "UPDATE finance.company_withdrawals SET {change}"
        )))
        .execute(&pool)
        .await
        .unwrap_err();
        assert_eq!(
            refused.as_database_error().unwrap().constraint(),
            Some(check),
            "{change}"
        );
    }
}

#[sqlx::test(migrations = false)]
async fn the_migration_is_taken_back_only_while_no_withdrawal_exists(pool: PgPool) {
    let docs = Docs::new(&pool).await;
    super::testing::revert_after(&pool, BEFORE).await;
    super::testing::reapply_after(&pool, BEFORE).await;
    let row = stored(&docs, waiting(&docs, 10, "2026-03-10")).await;

    let refused = sqlx::raw_sql(DOWN).execute(&pool).await.unwrap_err();

    assert!(
        refused.to_string().contains("undoing would lose it"),
        "{refused}"
    );
    assert_eq!(read(&docs, row.id).await, row);
}
