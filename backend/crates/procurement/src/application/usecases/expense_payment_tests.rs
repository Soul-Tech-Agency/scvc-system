use chrono::Utc;
use shared_kernel::Actor;
use uuid::Uuid;

use super::fixtures::Kit;
use super::purchase_request::list::{
    ListPurchaseRequestsRequest, ListPurchaseRequestsResponse, ListPurchaseRequestsUseCase,
};
use super::{Labels, labels};
use crate::application::ports::expense_payment_directory::{ExpensePayment, ExpenseRef};
use crate::enterprise::entities::purchase_request::PurchaseRequest;
use crate::enterprise::value_objects::expense_link::{ExpenseLink, ExpenseOrigin};

fn with_expense(
    kit: &Kit,
    task_id: Uuid,
    sequence: i32,
    origin: ExpenseOrigin,
    recorded: bool,
) -> (PurchaseRequest, ExpenseRef) {
    let (mut request, _) = kit.quoted_of(task_id, sequence);
    let origin_id = Uuid::now_v7();
    assert!(request.record_expense(ExpenseLink::new(
        origin,
        origin_id,
        200_000,
        recorded,
        Utc::now(),
    )));
    kit.store.seed(|state| {
        state.requests.retain(|stored| stored.id() != request.id());
        state.requests.push(request.clone());
    });
    (request, ExpenseRef { origin, origin_id })
}

async fn list(kit: &Kit, actor: &Actor, task_id: Option<Uuid>) -> ListPurchaseRequestsResponse {
    ListPurchaseRequestsUseCase::new(kit.repositories.clone(), kit.ports.clone())
        .handle(
            actor,
            ListPurchaseRequestsRequest {
                task_id,
                page: None,
                per_page: None,
                statuses: Vec::new(),
                pending_expense: None,
                from: None,
                to: None,
                requested_by: None,
                product_id: None,
                search: None,
            },
        )
        .await
        .unwrap()
}

async fn labels_of(kit: &Kit, actor: &Actor, requests: &[&PurchaseRequest]) -> Labels {
    labels(&kit.ports, actor, requests).await.unwrap()
}

#[tokio::test]
async fn both_lists_ask_once_for_every_expense_of_the_answer() {
    let kit = Kit::new();
    let (_, task_id) = kit.own_task();
    let (title, title_ref) = with_expense(&kit, task_id, 1, ExpenseOrigin::Title, true);
    let (bought, bought_ref) = with_expense(&kit, task_id, 2, ExpenseOrigin::InputPurchase, true);
    kit.expense_payments
        .set(kit.company_id, title_ref, ExpensePayment::Paid);
    kit.expense_payments
        .set(kit.company_id, bought_ref, ExpensePayment::Partial);

    for filter in [None, Some(task_id)] {
        let before = kit.expense_payments.calls().len();
        let listed = list(&kit, &kit.owner(), filter).await;

        let calls = kit.expense_payments.calls();
        assert_eq!(calls.len(), before + 1);
        assert_eq!(calls[before].len(), 2);
        assert_eq!(
            listed.labels.expense_payment(&title),
            Some(ExpensePayment::Paid)
        );
        assert_eq!(
            listed.labels.expense_payment(&bought),
            Some(ExpensePayment::Partial)
        );
    }
}

#[tokio::test]
async fn finance_is_asked_only_about_the_requests_whose_prices_the_caller_sees() {
    let kit = Kit::new();
    let (joao, task_id) = kit.own_task();
    let other_task = kit.tasks.task(kit.company_id, "Trocar a lona");
    let (own, own_ref) = with_expense(&kit, task_id, 1, ExpenseOrigin::Title, true);
    let (other, other_ref) = with_expense(&kit, other_task, 2, ExpenseOrigin::Title, true);
    for expense in [own_ref, other_ref] {
        kit.expense_payments
            .set(kit.company_id, expense, ExpensePayment::Open);
    }
    let responsible = kit.user(joao, &["purchase_request:read"]);

    let general = list(&kit, &responsible, None).await;
    let reader = labels_of(
        &kit,
        &kit.member(&["purchase_request:read"]),
        &[&own, &other],
    )
    .await;
    assert!(kit.expense_payments.calls().is_empty());
    assert_eq!(general.labels.expense_payment(&own), None);
    assert_eq!(reader.expense_payment(&own), None);

    let mixed = labels_of(&kit, &responsible, &[&own, &other]).await;

    assert_eq!(kit.expense_payments.calls(), [vec![own_ref]]);
    assert_eq!(mixed.expense_payment(&own), Some(ExpensePayment::Open));
    assert_eq!(mixed.expense_payment(&other), None);
}

#[tokio::test]
async fn an_undone_expense_is_not_asked_about_and_has_no_payment() {
    let kit = Kit::new();
    let (_, task_id) = kit.own_task();
    let (undone, expense) = with_expense(&kit, task_id, 1, ExpenseOrigin::Title, false);
    let (without, _) = kit.quoted_of(task_id, 2);
    kit.expense_payments
        .set(kit.company_id, expense, ExpensePayment::Paid);

    let labels = labels_of(&kit, &kit.owner(), &[&undone, &without]).await;

    assert!(kit.expense_payments.calls().is_empty());
    assert_eq!(labels.expense_payment(&undone), None);
    assert_eq!(labels.expense_payment(&without), None);
}

#[tokio::test]
async fn an_expense_finance_does_not_find_in_the_company_has_no_payment() {
    let kit = Kit::new();
    let (_, task_id) = kit.own_task();
    let (request, expense) = with_expense(&kit, task_id, 1, ExpenseOrigin::Title, true);
    kit.expense_payments
        .set(Uuid::now_v7(), expense, ExpensePayment::Paid);

    let labels = labels_of(&kit, &kit.owner(), &[&request]).await;

    assert_eq!(kit.expense_payments.calls().len(), 1);
    assert_eq!(labels.expense_payment(&request), None);
}
