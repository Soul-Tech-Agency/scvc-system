use shared_kernel::{Actor, DomainError, UseCaseError};
use uuid::Uuid;

use super::TypedAnswer;
use super::list::{
    CompanyWithdrawalTotals, ListCompanyWithdrawalsRequest, ListCompanyWithdrawalsResponse,
    ListCompanyWithdrawalsUseCase,
};
use super::update::{
    UpdateCompanyWithdrawalRequest, UpdateCompanyWithdrawalResponse, UpdateCompanyWithdrawalUseCase,
};
use crate::application::usecases::fixtures::{
    Kit, assert_typed_text_is_personal, date, moment, sacks,
};
use crate::application::usecases::harvest_position::{
    HarvestPositionRequest, HarvestPositionUseCase,
};
use crate::enterprise::entities::company_withdrawal::{CompanyWithdrawal, WithdrawalAnswer};
use crate::enterprise::entities::purchase::{Purchase, PurchaseDraft, SpotPrice};
use crate::enterprise::value_objects::company_withdrawal_status::CompanyWithdrawalStatus;
use crate::enterprise::value_objects::money::value_of;

const WHY: &str = "Festa da comunidade";

/// Grain of the kit's harvest that left without a buyer, waiting for why.
fn left(kit: &Kit, count: i64, day: &str) -> CompanyWithdrawal {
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

fn stored(kit: &Kit, row: CompanyWithdrawal) -> CompanyWithdrawal {
    kit.store
        .seed(|state| state.company_withdrawals.push(row.clone()));
    row
}

fn donated(kit: &Kit, row: CompanyWithdrawal) -> CompanyWithdrawal {
    let mut row = row;
    row.answer(
        WithdrawalAnswer::new(Some("donation"), Some(WHY), Some(kit.producer), None).unwrap(),
    )
    .unwrap();
    row
}

fn bought(kit: &Kit, count: i64, price: i64) {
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
    purchase
        .price_at_spot(SpotPrice::new(Uuid::now_v7(), price, 0).unwrap())
        .unwrap();
    kit.store.seed(|state| state.purchases.push(purchase));
}

async fn list(
    kit: &Kit,
    actor: &Actor,
    request: ListCompanyWithdrawalsRequest,
) -> Result<ListCompanyWithdrawalsResponse, UseCaseError> {
    ListCompanyWithdrawalsUseCase::new(kit.repositories.clone(), kit.ports.clone())
        .handle(actor, request)
        .await
}

async fn answer(
    kit: &Kit,
    actor: &Actor,
    id: Uuid,
    version: i64,
    (purpose, reason, recipient_id): (&str, &str, Option<Uuid>),
) -> Result<UpdateCompanyWithdrawalResponse, UseCaseError> {
    UpdateCompanyWithdrawalUseCase::new(kit.repositories.clone(), kit.ports.clone())
        .handle(
            actor,
            UpdateCompanyWithdrawalRequest {
                id,
                version,
                answer: TypedAnswer {
                    purpose: Some(purpose.to_string()),
                    reason: Some(reason.to_string()),
                    recipient_id,
                },
            },
        )
        .await
}

#[tokio::test]
async fn an_answer_ends_the_wait_and_its_correction_keeps_the_old_one_in_the_history() {
    let kit = Kit::new();
    let row = stored(&kit, left(&kit, 100, "2026-03-10"));
    let person = kit.member(&["sale:update"]);

    let first = answer(
        &kit,
        &person,
        row.id,
        0,
        ("donation", WHY, Some(kit.producer)),
    )
    .await
    .unwrap();
    let answered = &first.data.withdrawal;
    assert_eq!(answered.status, CompanyWithdrawalStatus::Answered);
    assert_eq!(answered.version, 1);
    assert_eq!(
        answered.answer.as_ref().unwrap().answered_by,
        person.user_id()
    );
    assert_eq!(first.labels.partner(kit.producer), Some("João da Silva"));

    let second = answer(&kit, &person, row.id, 1, ("sample", "Prova da carga", None))
        .await
        .unwrap();

    assert_eq!(
        kit.store.state().company_withdrawals,
        [second.data.withdrawal]
    );
    assert!(kit.store.titles().is_empty());
    assert_eq!(
        kit.store.action_names(),
        ["finance.company_withdrawal.update"; 2]
    );
    let corrected = &kit.store.actions()[1];
    assert_typed_text_is_personal(corrected, &[WHY, "Prova da carga"]);
    assert_eq!(corrected.read_permission.as_deref(), Some("sale:read"));
    assert_eq!(corrected.before.as_ref().unwrap()["purpose"], "donation");
    assert_eq!(corrected.after.as_ref().unwrap()["purpose"], "sample");
    assert_eq!(corrected.subject_ids, [kit.producer]);
}

#[tokio::test]
async fn a_refused_answer_changes_nothing() {
    let kit = Kit::new();
    let row = stored(&kit, left(&kit, 100, "2026-03-10"));
    let other = stored(
        &kit,
        CompanyWithdrawal {
            company_id: Uuid::now_v7(),
            ..left(&kit, 5, "2026-03-10")
        },
    );
    let mut undone = donated(&kit, left(&kit, 7, "2026-03-10"));
    undone.undo().unwrap();
    let undone = stored(&kit, undone);
    let before = kit.store.state().company_withdrawals.clone();
    let owner = kit.owner();
    let fine = ("donation", WHY, None);

    assert!(matches!(
        answer(&kit, &kit.member(&["sale:read"]), row.id, 0, fine).await,
        Err(UseCaseError::Forbidden("sale:update"))
    ));
    for missing in [other.id, Uuid::now_v7()] {
        assert!(matches!(
            answer(&kit, &owner, missing, 0, fine).await,
            Err(UseCaseError::NotFound("company_withdrawal"))
        ));
    }
    assert!(matches!(
        answer(&kit, &owner, undone.id, 0, fine).await,
        Err(UseCaseError::Domain(DomainError::Rule {
            code: "company_withdrawal_ended",
            ..
        }))
    ));
    assert!(matches!(
        answer(&kit, &owner, row.id, 1, fine).await,
        Err(UseCaseError::Conflict {
            code: "conflict",
            ..
        })
    ));
    for (typed, wrong) in [
        (("gift", WHY, None), "purpose"),
        (("sample", " ", None), "reason"),
    ] {
        assert!(matches!(
            answer(&kit, &owner, row.id, 0, typed).await,
            Err(UseCaseError::Domain(DomainError::Invalid { field, .. })) if field == wrong
        ));
    }
    assert!(matches!(
        answer(
            &kit,
            &owner,
            row.id,
            0,
            ("donation", WHY, Some(Uuid::now_v7()))
        )
        .await,
        Err(UseCaseError::NotFound("partner"))
    ));

    assert_eq!(kit.store.commits(), 0);
    assert_eq!(kit.store.state().company_withdrawals, before);
}

#[tokio::test]
async fn an_answer_changes_no_value_so_a_closed_month_takes_it() {
    let kit = Kit::new();
    let row = stored(&kit, left(&kit, 100, "2026-03-10"));
    kit.store.close_month(kit.company_id, date("2026-03-01"));

    assert!(
        answer(&kit, &kit.owner(), row.id, 0, ("own_use", "Ração", None))
            .await
            .is_ok()
    );
}

#[tokio::test]
async fn the_cost_is_the_quantity_at_the_harvest_positions_average() {
    let kit = Kit::new();
    bought(&kit, 100, 10_000);
    bought(&kit, 50, 11_001);
    let priced = stored(&kit, left(&kit, 7, "2026-03-11"));
    stored(
        &kit,
        CompanyWithdrawal {
            harvest_id: Some(kit.old_harvest.id),
            ..left(&kit, 3, "2026-03-10")
        },
    );
    let position = HarvestPositionUseCase::new(kit.repositories.clone(), kit.ports.clone())
        .handle(
            &kit.owner(),
            HarvestPositionRequest {
                harvest_id: Some(kit.harvest.id),
            },
        )
        .await
        .unwrap();
    let average = position.products[0].position.bought.average_price();
    let cost = value_of(priced.quantity, average.unwrap()).unwrap();
    let costs = |response: &ListCompanyWithdrawalsResponse| -> Vec<Option<i64>> {
        response.data.iter().map(|view| view.cost).collect()
    };

    for actor in [
        kit.owner(),
        kit.member(&["sale:read", "finance_report:read"]),
    ] {
        let seen = list(&kit, &actor, Default::default()).await.unwrap();
        assert_eq!(costs(&seen), [Some(cost), None]);
        assert_eq!(
            seen.totals,
            CompanyWithdrawalTotals {
                quantity: sacks(10),
                cost: Some(cost),
                quantity_without_cost: sacks(3),
            }
        );
    }
    let seen = list(&kit, &kit.member(&["sale:read"]), Default::default())
        .await
        .unwrap();
    assert_eq!(costs(&seen), [None, None]);
    assert_eq!(
        seen.totals,
        CompanyWithdrawalTotals {
            quantity: sacks(10),
            cost: None,
            quantity_without_cost: sacks(10),
        }
    );
}

#[tokio::test]
async fn the_totals_count_what_was_sold_or_undone_only_when_asked() {
    let kit = Kit::new();
    bought(&kit, 100, 12_000);
    stored(&kit, left(&kit, 10, "2026-03-10"));
    for (status, count) in [
        (CompanyWithdrawalStatus::Sold, 4),
        (CompanyWithdrawalStatus::Undone, 5),
    ] {
        stored(
            &kit,
            CompanyWithdrawal {
                status,
                ..left(&kit, count, "2026-03-10")
            },
        );
    }

    for (status, rows, count) in [(None, 3, 10), (Some("sold"), 1, 4), (Some("undone"), 1, 5)] {
        let seen = list(
            &kit,
            &kit.owner(),
            ListCompanyWithdrawalsRequest {
                status: status.map(str::to_string),
                ..Default::default()
            },
        )
        .await
        .unwrap();

        assert_eq!(seen.meta.total, rows, "{status:?}");
        assert_eq!(
            seen.totals,
            CompanyWithdrawalTotals {
                quantity: sacks(count),
                cost: Some(count * 12_000),
                quantity_without_cost: 0,
            },
            "{status:?}"
        );
    }
}

#[tokio::test]
async fn each_filter_narrows_the_companys_list_newest_first() {
    let kit = Kit::new();
    let first = stored(&kit, left(&kit, 10, "2026-03-10"));
    let last = stored(
        &kit,
        CompanyWithdrawal {
            ticket_id: Some(Uuid::now_v7()),
            product_id: kit.corn.id,
            harvest_id: Some(kit.corn_harvest.id),
            ..donated(&kit, left(&kit, 20, "2026-03-12"))
        },
    );
    stored(
        &kit,
        CompanyWithdrawal {
            company_id: Uuid::now_v7(),
            ..left(&kit, 30, "2026-03-11")
        },
    );
    let ids = async |request| -> Vec<Uuid> {
        list(&kit, &kit.owner(), request)
            .await
            .unwrap()
            .data
            .iter()
            .map(|view| view.withdrawal.id)
            .collect()
    };
    let all = ListCompanyWithdrawalsRequest::default;

    assert_eq!(ids(all()).await, [last.id, first.id]);
    for request in [
        ListCompanyWithdrawalsRequest {
            product_id: Some(kit.corn.id),
            ..all()
        },
        ListCompanyWithdrawalsRequest {
            harvest_id: Some(kit.corn_harvest.id),
            ..all()
        },
        ListCompanyWithdrawalsRequest {
            status: Some("answered".to_string()),
            ..all()
        },
        ListCompanyWithdrawalsRequest {
            from: Some(date("2026-03-11")),
            ..all()
        },
        ListCompanyWithdrawalsRequest {
            ticket_id: last.ticket_id,
            ..all()
        },
        ListCompanyWithdrawalsRequest {
            movement_id: Some(last.movement_id),
            ..all()
        },
    ] {
        assert_eq!(ids(request).await, [last.id]);
    }
    let until = ListCompanyWithdrawalsRequest {
        to: Some(date("2026-03-11")),
        ..all()
    };
    assert_eq!(ids(until).await, [first.id]);
    assert!(matches!(
        list(&kit, &kit.member(&["withdrawal:read"]), all()).await,
        Err(UseCaseError::Forbidden("sale:read"))
    ));
}

#[tokio::test]
async fn a_key_and_the_assistant_read_the_grain_without_who_nor_why() {
    let kit = Kit::new();
    stored(&kit, donated(&kit, left(&kit, 10, "2026-03-10")));
    let key = Actor::integration(
        None,
        Uuid::now_v7(),
        kit.company_id,
        ["sale:read".to_string()].into(),
    );
    let assistant = kit.owner().with_assistant_connection(Uuid::now_v7());

    for (actor, shown) in [(key, false), (assistant, false), (kit.owner(), true)] {
        let seen = list(&kit, &actor, Default::default()).await.unwrap();

        assert_eq!(seen.data[0].shows_answer, shown);
        assert_eq!(seen.labels.partner(kit.producer).is_some(), shown);
    }
}
