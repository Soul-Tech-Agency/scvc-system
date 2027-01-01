//! What a broker was proposed to give back, confirmed or declined by a person.
use chrono::{Days, NaiveDate};
use shared_kernel::{Actor, DomainError, UseCaseError};
use uuid::Uuid;

use super::charge::{RETURNED, RETURNED_BESIDE};
use super::confirm::{ConfirmBrokerDebitRequest, ConfirmBrokerDebitUseCase};
use super::decline::{DeclineBrokerDebitRequest, DeclineBrokerDebitUseCase};
use super::get::GetBrokerDebitResponse;
use crate::application::usecases::broker_debit_tests::overpaid;
use crate::application::usecases::fixtures::{Kit, personal_values};
use crate::enterprise::entities::category::Category;
use crate::enterprise::value_objects::broker_debit::BrokerDebitStatus;
use crate::enterprise::value_objects::calendar::{first_of_month, today};
use crate::enterprise::value_objects::category_kind::CategoryKind;
use crate::enterprise::value_objects::title_kind::TitleKind;
use crate::enterprise::value_objects::title_origin::TitleOrigin;

const DECIDES: [&str; 3] = ["commission:read", "title:read", "title:create"];
const REASON: &str = "Combinado com o corretor.";

type Decided = Result<GetBrokerDebitResponse, UseCaseError>;

async fn confirm(
    kit: &Kit,
    actor: &Actor,
    id: Uuid,
    version: i64,
    due_on: Option<NaiveDate>,
) -> Decided {
    ConfirmBrokerDebitUseCase::new(kit.repositories.clone(), kit.ports.clone())
        .deciding_debits()
        .handle(
            actor,
            ConfirmBrokerDebitRequest {
                id,
                version,
                due_on,
            },
        )
        .await
}

async fn decline(kit: &Kit, actor: &Actor, id: Uuid, version: i64, reason: &str) -> Decided {
    DeclineBrokerDebitUseCase::new(kit.repositories.clone(), kit.ports.clone())
        .deciding_debits()
        .handle(
            actor,
            DeclineBrokerDebitRequest {
                id,
                version,
                reason: reason.to_string(),
            },
        )
        .await
}

fn first_debit(kit: &Kit) -> Uuid {
    kit.store.state().broker_debit_proposals[0].id()
}

fn refusal(result: Decided) -> String {
    match result.err().unwrap() {
        UseCaseError::Conflict { code, .. } => code.to_string(),
        UseCaseError::Domain(DomainError::Invalid { field, .. }) => field.to_string(),
        UseCaseError::NotFound(entity) => format!("no {entity}"),
        UseCaseError::Forbidden(permission) => permission.to_string(),
        UseCaseError::ForbiddenBecause { message, .. } => message,
        other => panic!("{other:?}"),
    }
}

fn bills(kit: &Kit) -> usize {
    let titles = kit.store.live_titles();
    let of_debit = |origin| matches!(origin, TitleOrigin::BrokerDebit(_));
    titles
        .iter()
        .filter(|title| of_debit(title.origin()))
        .count()
}

#[tokio::test]
async fn a_confirmed_debit_is_a_receivable_of_the_broker() {
    let (sold, _) = overpaid(&[10_000]).await;
    let kit = &sold.kit;
    let id = first_debit(kit);
    let due_on = today() + Days::new(10);

    let confirmed = confirm(kit, &kit.member(&DECIDES), id, 1, Some(due_on))
        .await
        .unwrap();

    assert_eq!(confirmed.data.status, BrokerDebitStatus::Confirmed);
    let titles = kit.store.live_titles();
    let bill = titles
        .iter()
        .find(|title| title.origin() == TitleOrigin::BrokerDebit(id))
        .unwrap();
    assert_eq!(confirmed.data.events[0].title_id, Some(bill.id()));
    assert_eq!(confirmed.data.events[0].amount, 4_000);
    assert_eq!(
        (bill.kind(), bill.partner_id(), bill.open_amount()),
        (TitleKind::Receivable, Some(kit.broker), 4_000)
    );
    assert_eq!(bill.installments()[0].due_on(), due_on);
    assert_eq!(
        bill.description(),
        format!(
            "Devolução de comissão: contrato de venda de {} ({})",
            kit.soybean.name, kit.harvest.name
        )
    );
    let actions = kit.store.actions();
    let action = actions
        .iter()
        .find(|action| action.action == "finance.broker_debit.confirm")
        .unwrap();
    assert_eq!(
        (action.entity.as_str(), action.entity_id),
        ("partner", kit.broker)
    );
    assert_eq!(action.read_permission.as_deref(), Some("commission:read"));
    let after = action.after.as_ref().unwrap();
    assert_eq!(after["amount"], 4_000);
    assert_eq!(after["title_id"], bill.id().to_string());
    assert_eq!(sold.debits().await, [4_000]);
}

#[tokio::test]
async fn a_declined_debit_charges_nothing_and_keeps_the_reason_as_personal_data() {
    let (sold, _) = overpaid(&[10_000]).await;
    let kit = &sold.kit;

    let declined = decline(kit, &kit.owner(), first_debit(kit), 1, REASON)
        .await
        .unwrap();

    assert_eq!(declined.data.status, BrokerDebitStatus::Declined);
    assert_eq!(declined.data.events[0].reason.as_deref(), Some(REASON));
    assert_eq!(bills(kit), 0);
    let action = kit.store.actions().pop().unwrap();
    assert_eq!(action.action, "finance.broker_debit.decline");
    assert_eq!(personal_values(&action), [REASON]);
}

#[tokio::test]
async fn the_category_is_reused_created_or_put_beside() {
    let (income, expense) = (CategoryKind::Income, CategoryKind::Expense);
    for (there, used) in [
        (vec![], Some(RETURNED)),
        (vec![(RETURNED, income)], Some(RETURNED)),
        (vec![(RETURNED, expense)], Some(RETURNED_BESIDE)),
        (
            vec![(RETURNED, expense), (RETURNED_BESIDE, income)],
            Some(RETURNED_BESIDE),
        ),
        (vec![(RETURNED, expense), (RETURNED_BESIDE, expense)], None),
    ] {
        let (sold, _) = overpaid(&[10_000]).await;
        let kit = &sold.kit;
        kit.store.seed(|state| {
            let named = there
                .iter()
                .map(|(name, kind)| Category::new(kit.company_id, name, *kind).unwrap());
            state.categories.extend(named);
        });

        let result = confirm(kit, &kit.owner(), first_debit(kit), 1, Some(today())).await;

        let Some(used) = used else {
            assert_eq!(refusal(result), "category_name_in_use");
            continue;
        };
        assert!(result.is_ok());
        let state = kit.store.state();
        let of_income: Vec<&Category> = state
            .categories
            .iter()
            .filter(|category| category.name() == used && category.kind() == income)
            .collect();
        assert_eq!(of_income.len(), 1, "{used}");
        assert!(state.titles.iter().any(|title| {
            matches!(title.origin(), TitleOrigin::BrokerDebit(_))
                && title.category_id() == of_income[0].id()
        }));
    }
}

#[tokio::test]
async fn only_a_person_who_may_charge_confirms_and_only_an_owner_declines() {
    let (sold, _) = overpaid(&[10_000]).await;
    let kit = &sold.kit;
    let id = first_debit(kit);
    let key = Actor::integration(
        Some(Uuid::now_v7()),
        Uuid::now_v7(),
        kit.company_id,
        DECIDES.map(str::to_string).into(),
    );
    let assistant = kit.owner().with_assistant_connection(Uuid::now_v7());
    let commits = kit.store.commits();

    let mut refused = vec![key, assistant];
    refused.extend((0..DECIDES.len()).map(|lacking| {
        let mut granted = DECIDES.to_vec();
        granted.remove(lacking);
        kit.member(&granted)
    }));
    for actor in &refused {
        let result = confirm(kit, actor, id, 1, Some(today())).await;
        assert!(matches!(
            result.err().unwrap(),
            UseCaseError::Forbidden(_) | UseCaseError::ForbiddenBecause { .. }
        ));
    }
    refused.push(kit.member(&DECIDES));
    for actor in &refused {
        let result = decline(kit, actor, id, 1, REASON).await;
        assert!(matches!(
            result.err().unwrap(),
            UseCaseError::Forbidden(_) | UseCaseError::ForbiddenBecause { .. }
        ));
    }

    assert_eq!(kit.store.commits(), commits);
}

#[tokio::test]
async fn a_debit_that_changed_or_was_decided_is_not_decided_again() {
    let changed = "broker_debit_changed";
    let (sold, paid) = overpaid(&[1_000, 9_000]).await;
    let (kit, owner) = (&sold.kit, sold.kit.owner());
    let id = first_debit(kit);
    sold.reverse(&paid[0]).await.unwrap();

    let old = confirm(kit, &owner, id, 1, Some(today())).await;
    assert_eq!(refusal(old), changed);
    assert_eq!(refusal(decline(kit, &owner, id, 1, REASON).await), changed);
    let confirmed = confirm(kit, &owner, id, 2, Some(today())).await.unwrap();
    assert_eq!(confirmed.data.events[1].amount, 3_000);
    for version in [2, 3] {
        let again = confirm(kit, &owner, id, version, Some(today())).await;
        assert_eq!(refusal(again), changed);
        let declined = decline(kit, &owner, id, version, REASON).await;
        assert_eq!(refusal(declined), changed);
    }
    assert_eq!(bills(kit), 1);

    let (sold, paid) = overpaid(&[10_000]).await;
    let id = first_debit(&sold.kit);
    sold.reverse(&paid[0]).await.unwrap();
    let left = confirm(&sold.kit, &sold.kit.owner(), id, 2, Some(today())).await;
    assert_eq!(refusal(left), changed);
}

/// The payment was undone by a version that lowers the broker's bill and not his debit.
#[tokio::test]
async fn a_confirmation_that_finds_another_amount_saves_it_and_refuses() {
    let (sold, paid) = overpaid(&[1_000, 9_000]).await;
    let (kit, owner) = (&sold.kit, sold.kit.owner());
    let id = first_debit(kit);
    sold.reverse(&paid[0]).await.unwrap();
    kit.store.seed(|state| state.broker_debit_events.clear());
    assert_eq!(sold.debits().await, [4_000]);

    let found = confirm(kit, &owner, id, 1, Some(today())).await;

    assert_eq!(refusal(found), "broker_debit_changed");
    assert_eq!(sold.debits().await, [3_000]);
    assert_eq!(bills(kit), 0);
    let action = kit.store.actions().pop().unwrap();
    assert_eq!(action.action, "finance.broker_debit.recount");
    confirm(kit, &owner, id, 2, Some(today())).await.unwrap();
    assert_eq!(sold.debits().await, [3_000]);
    assert_eq!(bills(kit), 1);
}

#[tokio::test]
async fn a_removed_broker_is_refused_and_never_confirmed() {
    let (sold, _) = overpaid(&[10_000]).await;
    let (kit, owner) = (&sold.kit, sold.kit.owner());
    let id = first_debit(kit);
    kit.partners.remove(kit.company_id, kit.broker);

    let confirmed = confirm(kit, &owner, id, 1, Some(today())).await;

    assert_eq!(refusal(confirmed), "no partner");
    let declined = decline(kit, &owner, id, 1, REASON).await.unwrap();
    assert_eq!(declined.data.status, BrokerDebitStatus::Declined);
}

#[tokio::test]
async fn a_debit_is_not_confirmed_into_a_closed_month() {
    let (sold, _) = overpaid(&[10_000]).await;
    let kit = &sold.kit;
    kit.store
        .close_month(kit.company_id, first_of_month(today()));

    let result = confirm(kit, &kit.owner(), first_debit(kit), 1, Some(today())).await;

    assert!(matches!(
        result.err(),
        Some(UseCaseError::PeriodClosed { .. })
    ));
    assert_eq!(bills(kit), 0);
}

#[tokio::test]
async fn the_due_date_and_the_reason_are_checked() {
    let (sold, _) = overpaid(&[10_000]).await;
    let (kit, owner) = (&sold.kit, sold.kit.owner());
    let id = first_debit(kit);

    for due_on in [None, Some(today() - Days::new(1))] {
        let result = confirm(kit, &owner, id, 1, due_on).await;
        assert_eq!(refusal(result), "due_on");
    }
    for reason in ["Acertado", &"a".repeat(201)] {
        let result = decline(kit, &owner, id, 1, reason).await;
        assert_eq!(refusal(result), "reason");
    }
}

#[tokio::test]
async fn a_debit_of_another_company_and_any_while_off_are_not_found() {
    let (sold, _) = overpaid(&[10_000]).await;
    let (kit, owner) = (&sold.kit, sold.kit.owner());
    let (id, stranger) = (first_debit(kit), Kit::new().owner());

    let off = ConfirmBrokerDebitUseCase::new(kit.repositories.clone(), kit.ports.clone())
        .handle(
            &owner,
            ConfirmBrokerDebitRequest {
                id,
                version: 1,
                due_on: Some(today()),
            },
        )
        .await;
    let off_too = DeclineBrokerDebitUseCase::new(kit.repositories.clone(), kit.ports.clone())
        .handle(
            &owner,
            DeclineBrokerDebitRequest {
                id,
                version: 1,
                reason: REASON.to_string(),
            },
        )
        .await;

    for result in [
        off,
        off_too,
        confirm(kit, &stranger, id, 1, Some(today())).await,
        decline(kit, &stranger, id, 1, REASON).await,
    ] {
        assert_eq!(refusal(result), "no broker_debit");
    }
}
