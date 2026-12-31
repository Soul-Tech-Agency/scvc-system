use shared_kernel::events::{InboxEntry, MovementRegistered, PurchaseRequestExpenseChanged};
use shared_kernel::value_objects::MovementKind;
use shared_kernel::{Actor, DomainError, UseCaseError};
use uuid::Uuid;

use crate::application::usecases::fixtures::{Kit, date};
use crate::application::usecases::input_purchase::get::{
    GetInputPurchaseRequest, GetInputPurchaseUseCase,
};
use crate::application::usecases::input_purchase::register::{
    InputItemInput, RegisterInputPurchaseRequest, RegisterInputPurchaseResponse,
    RegisterInputPurchaseUseCase,
};
use crate::application::usecases::movement::apply::{ApplyMovementRequest, ApplyMovementUseCase};
use crate::application::usecases::title::InstallmentInput;
use crate::application::usecases::title::list::{ListTitlesRequest, ListTitlesUseCase};
use crate::application::usecases::title::purge::{PurgeTitleRequest, PurgeTitleUseCase};
use crate::application::usecases::title::register::{
    RegisterTitleRequest, RegisterTitleResponse, RegisterTitleUseCase,
};
use crate::application::usecases::title::remove::{RemoveTitleRequest, RemoveTitleUseCase};
use crate::application::usecases::title::update::{UpdateTitleRequest, UpdateTitleUseCase};
use crate::enterprise::entities::category::Category;
use crate::enterprise::value_objects::category_kind::CategoryKind;
use crate::enterprise::value_objects::input_purchase_status::InputPurchaseStatus;
use crate::enterprise::value_objects::title_origin::TitleOrigin;

const TOTAL: i64 = 50_000;

fn installments(amount: i64) -> Vec<InstallmentInput> {
    vec![InstallmentInput {
        due_on: date("2026-04-10"),
        amount,
    }]
}

fn payable(kit: &Kit, request: Uuid) -> RegisterTitleRequest {
    RegisterTitleRequest {
        kind: "payable".to_string(),
        partner_id: Some(kit.supplier),
        description: "Cimento".to_string(),
        category_id: kit.expense().id(),
        installments: installments(TOTAL),
        planting_id: None,
        machine_id: None,
        purchase_request_id: Some(request),
        purchase_request_version: None,
        retry: None,
        confirm_duplicate: true,
    }
}

async fn register_title(
    kit: &Kit,
    actor: &Actor,
    request: RegisterTitleRequest,
) -> Result<RegisterTitleResponse, UseCaseError> {
    RegisterTitleUseCase::new(kit.repositories.clone(), kit.ports.clone())
        .handle(actor, request)
        .await
}

async fn titled(kit: &Kit, request: Uuid) -> Uuid {
    register_title(kit, &kit.owner(), payable(kit, request))
        .await
        .unwrap()
        .data
        .title
        .id()
}

async fn register_purchase(
    kit: &Kit,
    request: Uuid,
) -> Result<RegisterInputPurchaseResponse, UseCaseError> {
    register_purchase_in(kit, request, kit.category("Combustível").id()).await
}

async fn register_purchase_seen(
    kit: &Kit,
    request: Uuid,
    version: Option<i64>,
) -> Result<RegisterInputPurchaseResponse, UseCaseError> {
    register_purchase_with(kit, request, kit.category("Combustível").id(), version).await
}

async fn register_purchase_in(
    kit: &Kit,
    request: Uuid,
    category_id: Uuid,
) -> Result<RegisterInputPurchaseResponse, UseCaseError> {
    register_purchase_with(kit, request, category_id, None).await
}

async fn register_purchase_with(
    kit: &Kit,
    request: Uuid,
    category_id: Uuid,
    version: Option<i64>,
) -> Result<RegisterInputPurchaseResponse, UseCaseError> {
    RegisterInputPurchaseUseCase::new(kit.repositories.clone(), kit.ports.clone())
        .handle(
            &kit.member(&["input_purchase:create"]),
            RegisterInputPurchaseRequest {
                supplier_id: kit.supplier,
                invoice_number: None,
                purchased_on: date("2026-03-10"),
                category_id,
                items: vec![InputItemInput {
                    product_id: kit.diesel.id,
                    quantity: 1_000,
                    cost: TOTAL,
                }],
                installments: Some(installments(TOTAL)),
                paid_from: None,
                freight: None,
                purchase_request_id: Some(request),
                purchase_request_version: version,
                awaits_delivery: false,
                retry: None,
            },
        )
        .await
}

async fn reverse_entries(kit: &Kit, purchase: Uuid) {
    ApplyMovementUseCase::new(kit.repositories.clone(), kit.ports.clone())
        .handle(
            &kit.system(),
            ApplyMovementRequest {
                movement: MovementRegistered {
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
                    product_id: kit.diesel.id,
                    category: "fuel".to_string(),
                    kind: MovementKind::Reversal,
                    transfer_purpose: None,
                    counterparty_id: None,
                    source_ticket_id: None,
                    input_purchase_id: Some(purchase),
                    purchase_id: None,
                    reverses_id: None,
                    occurred_at: chrono::Utc::now(),
                    changes: Vec::new(),
                },
                inbox: InboxEntry {
                    event_id: Uuid::now_v7(),
                    subscriber: "finance.MovementRegistered",
                },
            },
        )
        .await
        .unwrap();
}

async fn update(kit: &Kit, title: Uuid, amount: Option<i64>, description: Option<&str>) {
    UpdateTitleUseCase::new(kit.repositories.clone(), kit.ports.clone())
        .handle(
            &kit.owner(),
            UpdateTitleRequest {
                id: title,
                version: None,
                description: description.map(str::to_string),
                category_id: None,
                installments: amount.map(installments),
                planting_id: None,
                machine_id: None,
                partner_id: None,
            },
        )
        .await
        .unwrap();
}

async fn remove(kit: &Kit, title: Uuid) {
    RemoveTitleUseCase::new(kit.repositories.clone(), kit.ports.clone())
        .handle(&kit.owner(), RemoveTitleRequest { id: title })
        .await
        .unwrap();
}

async fn purge(kit: &Kit, title: Uuid) {
    PurgeTitleUseCase::new(kit.repositories.clone(), kit.ports.clone())
        .handle(&kit.owner(), PurgeTitleRequest { id: title })
        .await
        .unwrap();
}

fn told(kit: &Kit) -> Vec<PurchaseRequestExpenseChanged> {
    kit.store
        .events()
        .iter()
        .filter(|event| event.event_type == "PurchaseRequestExpenseChanged")
        .map(|event| event.decode().unwrap())
        .collect()
}

fn event(
    kit: &Kit,
    request: Uuid,
    origin: &str,
    origin_id: Uuid,
    amount: i64,
    recorded: bool,
) -> PurchaseRequestExpenseChanged {
    PurchaseRequestExpenseChanged {
        company_id: kit.company_id,
        purchase_request_id: request,
        origin: origin.to_string(),
        origin_id,
        amount,
        recorded,
    }
}

fn refused(result: Result<impl Sized, UseCaseError>) -> (&'static str, String) {
    match result.err().unwrap() {
        UseCaseError::Domain(DomainError::Rule { code, message }) => (code, message),
        other => panic!("{other:?}"),
    }
}

fn has_expense() -> (&'static str, String) {
    (
        "purchase_request_has_expense",
        "O pedido 012/2026 já tem despesa lançada.".to_string(),
    )
}

#[tokio::test]
async fn a_payable_names_its_purchase_request_and_tells_procurement() {
    let kit = Kit::new();
    let request = kit.purchase_request("012/2026", "bought");

    let response = register_title(&kit, &kit.member(&["title:create"]), payable(&kit, request))
        .await
        .unwrap();

    let title = response.data.title;
    assert_eq!(title.purchase_request_id(), Some(request));
    assert_eq!(
        response.labels.purchase_request_number(request),
        Some("012/2026")
    );
    assert_eq!(
        told(&kit),
        [event(&kit, request, "title", title.id(), TOTAL, true)]
    );
    assert_eq!(
        kit.store.actions()[0].after.as_ref().unwrap()["purchase_request_id"],
        serde_json::json!(request)
    );
}

#[tokio::test]
async fn an_input_purchase_names_its_purchase_request_and_tells_procurement() {
    let kit = Kit::new();
    let request = kit.purchase_request("012/2026", "bought");

    let response = register_purchase(&kit, request).await.unwrap();

    assert_eq!(response.data.purchase_request_id(), Some(request));
    assert_eq!(
        response.labels.purchase_request_number(request),
        Some("012/2026")
    );
    assert_eq!(
        told(&kit),
        [event(
            &kit,
            request,
            "input_purchase",
            response.data.id(),
            TOTAL,
            true
        )]
    );
    assert_eq!(kit.store.titles()[0].purchase_request_id(), None);
    assert_eq!(
        kit.store.actions()[0].after.as_ref().unwrap()["input_purchase"]["purchase_request_id"],
        serde_json::json!(request)
    );
}

#[tokio::test]
async fn an_expense_without_a_request_tells_nothing_and_asks_nothing() {
    let kit = Kit::new();
    let mut request = payable(&kit, Uuid::now_v7());
    request.purchase_request_id = None;

    let title = register_title(&kit, &kit.owner(), request)
        .await
        .unwrap()
        .data
        .title;
    update(&kit, title.id(), Some(70_000), None).await;
    remove(&kit, title.id()).await;

    assert!(told(&kit).is_empty());
    assert!(kit.purchase_requests.calls().is_empty());
}

#[tokio::test]
async fn only_a_payable_takes_a_purchase_request() {
    let kit = Kit::new();
    let request = kit.purchase_request("012/2026", "bought");

    let refused = register_title(
        &kit,
        &kit.owner(),
        RegisterTitleRequest {
            kind: "receivable".to_string(),
            category_id: kit.income().id(),
            ..payable(&kit, request)
        },
    )
    .await;

    assert!(matches!(
        refused,
        Err(UseCaseError::Domain(DomainError::Invalid { field: "purchase_request_id", ref message }))
            if message == "Só uma conta a pagar lançada à mão pode ser a despesa de um pedido de compra."
    ));
    assert!(kit.store.titles().is_empty());
}

fn payroll_category(kit: &Kit) -> Uuid {
    let mut payroll =
        Category::new(kit.company_id, "Folha da fazenda", CategoryKind::Expense).unwrap();
    payroll.mark_payroll(true).unwrap();
    kit.store
        .seed(|state| state.categories.push(payroll.clone()));
    payroll.id()
}

fn refused_payroll(result: Result<impl Sized, UseCaseError>, expected: &str) {
    match result {
        Err(UseCaseError::Domain(DomainError::Invalid { field, message })) => {
            assert_eq!(field, expected);
            assert_eq!(
                message,
                "Uma conta da folha de pagamento não pode ser a despesa de um pedido de compra."
            );
        }
        Err(error) => panic!("{error:?}"),
        Ok(_) => panic!("accepted"),
    }
}

async fn categorize(kit: &Kit, title: Uuid, category_id: Uuid) -> Result<(), UseCaseError> {
    UpdateTitleUseCase::new(kit.repositories.clone(), kit.ports.clone())
        .handle(
            &kit.owner(),
            UpdateTitleRequest {
                id: title,
                version: None,
                description: None,
                category_id: Some(category_id),
                installments: None,
                planting_id: None,
                machine_id: None,
                partner_id: None,
            },
        )
        .await
        .map(|_| ())
}

#[tokio::test]
async fn neither_register_takes_a_request_with_a_payroll_category() {
    let kit = Kit::new();
    let payroll = payroll_category(&kit);
    let request = kit.purchase_request("012/2026", "bought");

    refused_payroll(
        register_title(
            &kit,
            &kit.owner(),
            RegisterTitleRequest {
                category_id: payroll,
                ..payable(&kit, request)
            },
        )
        .await,
        "purchase_request_id",
    );
    refused_payroll(
        register_purchase_in(&kit, request, payroll).await,
        "purchase_request_id",
    );
    assert!(kit.store.titles().is_empty());
    assert!(told(&kit).is_empty());

    register_title(
        &kit,
        &kit.owner(),
        RegisterTitleRequest {
            category_id: payroll,
            purchase_request_id: None,
            ..payable(&kit, request)
        },
    )
    .await
    .unwrap();
}

#[tokio::test]
async fn the_payable_of_a_request_never_moves_to_a_payroll_category() {
    let kit = Kit::new();
    let payroll = payroll_category(&kit);
    let title = titled(&kit, kit.purchase_request("012/2026", "bought")).await;
    let purchase = register_purchase(&kit, kit.purchase_request("013/2026", "bought"))
        .await
        .unwrap()
        .data
        .id();
    let generated = kit
        .store
        .titles()
        .iter()
        .find(|title| title.origin() == TitleOrigin::InputPurchase(purchase))
        .unwrap()
        .id();
    let unnamed = register_title(
        &kit,
        &kit.owner(),
        RegisterTitleRequest {
            purchase_request_id: None,
            ..payable(&kit, Uuid::now_v7())
        },
    )
    .await
    .unwrap()
    .data
    .title
    .id();

    refused_payroll(categorize(&kit, title, payroll).await, "category_id");
    refused_payroll(categorize(&kit, generated, payroll).await, "category_id");
    categorize(&kit, unnamed, payroll).await.unwrap();
    categorize(&kit, title, kit.category("Combustível").id())
        .await
        .unwrap();
}

#[tokio::test]
async fn an_unknown_or_foreign_request_is_not_found() {
    let kit = Kit::new();
    let other = Kit::new();
    kit.purchase_requests.set(
        other.company_id,
        crate::application::ports::purchase_request_directory::PurchaseRequestInfo {
            id: other.company_id,
            number: "001/2026".to_string(),
            status: "bought".to_string(),
            item: "Prego".to_string(),
            version: 3,
        },
    );

    for request in [Uuid::now_v7(), other.company_id] {
        assert!(matches!(
            register_title(&kit, &kit.owner(), payable(&kit, request)).await,
            Err(UseCaseError::NotFound("purchase_request"))
        ));
        assert!(matches!(
            register_purchase(&kit, request).await,
            Err(UseCaseError::NotFound("purchase_request"))
        ));
    }
}

#[tokio::test]
async fn a_request_not_bought_is_refused_by_both_registers() {
    let kit = Kit::new();
    let request = kit.purchase_request("012/2026", "approved");
    let expected = (
        "purchase_request_not_bought",
        "O pedido 012/2026 ainda não foi comprado.".to_string(),
    );

    assert_eq!(
        refused(register_title(&kit, &kit.owner(), payable(&kit, request)).await),
        expected
    );
    assert_eq!(refused(register_purchase(&kit, request).await), expected);
    assert_eq!(kit.store.commits(), 0);
}

#[tokio::test]
async fn a_request_changed_since_the_version_sent_is_refused_by_both_registers() {
    let kit = Kit::new();
    let request = kit.purchase_request("012/2026", "bought");
    let waiting = kit.purchase_request("013/2026", "approved");
    let title = |request, version| RegisterTitleRequest {
        purchase_request_version: version,
        ..payable(&kit, request)
    };
    let expected = (
        "purchase_request_changed",
        "Atualize o pedido e tente de novo.".to_string(),
    );

    for stale in [2, 4] {
        assert_eq!(
            refused(register_title(&kit, &kit.owner(), title(request, Some(stale))).await),
            expected
        );
        assert_eq!(
            refused(register_purchase_seen(&kit, request, Some(stale)).await),
            expected
        );
    }
    assert_eq!(
        refused(register_title(&kit, &kit.owner(), title(waiting, Some(2))).await).0,
        "purchase_request_not_bought"
    );
    assert_eq!(kit.store.commits(), 0);

    register_title(&kit, &kit.owner(), title(request, Some(3)))
        .await
        .unwrap();
    register_purchase_seen(&kit, kit.purchase_request("014/2026", "bought"), Some(3))
        .await
        .unwrap();
}

#[tokio::test]
async fn a_live_expense_of_either_kind_refuses_another_of_either_kind() {
    let kit = Kit::new();
    let (first, second) = (
        kit.purchase_request("012/2026", "bought"),
        kit.purchase_request("012/2026", "bought"),
    );
    titled(&kit, first).await;
    register_purchase(&kit, second).await.unwrap();

    for request in [first, second] {
        assert_eq!(
            refused(register_title(&kit, &kit.owner(), payable(&kit, request)).await),
            has_expense()
        );
        assert_eq!(
            refused(register_purchase(&kit, request).await),
            has_expense()
        );
    }
    assert_eq!(told(&kit).len(), 2);
}

#[tokio::test]
async fn only_a_changed_total_of_the_payable_is_told() {
    let kit = Kit::new();
    let request = kit.purchase_request("012/2026", "bought");
    let title = titled(&kit, request).await;

    update(&kit, title, None, Some("Cimento e areia")).await;
    update(&kit, title, Some(TOTAL), None).await;
    assert_eq!(told(&kit).len(), 1);
    update(&kit, title, Some(70_000), None).await;

    assert_eq!(
        told(&kit)[1..],
        [event(&kit, request, "title", title, 70_000, true)]
    );
    assert_eq!(kit.store.titles()[0].purchase_request_id(), Some(request));
}

#[tokio::test]
async fn a_removed_payable_is_told_and_frees_the_request() {
    let kit = Kit::new();
    let request = kit.purchase_request("012/2026", "bought");
    let title = titled(&kit, request).await;

    remove(&kit, title).await;

    assert_eq!(
        told(&kit)[1..],
        [event(&kit, request, "title", title, TOTAL, false)]
    );
    register_purchase(&kit, request).await.unwrap();
}

#[tokio::test]
async fn a_purged_payable_is_told_and_frees_the_request() {
    let kit = Kit::new();
    let request = kit.purchase_request("012/2026", "bought");
    let title = titled(&kit, request).await;

    purge(&kit, title).await;

    assert_eq!(
        told(&kit)[1..],
        [event(&kit, request, "title", title, TOTAL, false)]
    );
    titled(&kit, request).await;
}

#[tokio::test]
async fn purging_a_removed_payable_tells_nothing_more() {
    let kit = Kit::new();
    let request = kit.purchase_request("012/2026", "bought");
    let first = titled(&kit, request).await;
    remove(&kit, first).await;
    let second = titled(&kit, request).await;

    purge(&kit, first).await;

    assert_eq!(
        told(&kit),
        [
            event(&kit, request, "title", first, TOTAL, true),
            event(&kit, request, "title", first, TOTAL, false),
            event(&kit, request, "title", second, TOTAL, true),
        ]
    );
}

#[tokio::test]
async fn a_canceled_input_purchase_is_told_and_frees_the_request() {
    let kit = Kit::new();
    let request = kit.purchase_request("012/2026", "bought");
    let purchase = register_purchase(&kit, request).await.unwrap().data.id();

    reverse_entries(&kit, purchase).await;

    assert_eq!(
        kit.store.state().input_purchases[0].status(),
        InputPurchaseStatus::Canceled
    );
    assert_eq!(
        told(&kit)[1..],
        [event(
            &kit,
            request,
            "input_purchase",
            purchase,
            TOTAL,
            false
        )]
    );
    titled(&kit, request).await;
}

#[tokio::test]
async fn a_reverted_input_purchase_tells_nothing_and_stays_the_expense() {
    let kit = Kit::new();
    let request = kit.purchase_request("012/2026", "bought");
    let purchase = register_purchase(&kit, request).await.unwrap().data.id();
    let mut paid = kit.store.titles()[0].clone();
    paid.settle(1, 10_000).unwrap();
    kit.store_title(&paid);

    reverse_entries(&kit, purchase).await;

    assert_eq!(
        kit.store.state().input_purchases[0].status(),
        InputPurchaseStatus::Reverted
    );
    assert_eq!(told(&kit).len(), 1);
    assert_eq!(
        refused(register_title(&kit, &kit.owner(), payable(&kit, request)).await),
        has_expense()
    );
}

#[tokio::test]
async fn a_list_asks_for_every_number_at_once() {
    let kit = Kit::new();
    let requests = [
        kit.purchase_request("012/2026", "bought"),
        kit.purchase_request("013/2026", "bought"),
    ];
    for request in requests {
        titled(&kit, request).await;
    }
    let before = kit.purchase_requests.calls().len();

    let labels = ListTitlesUseCase::new(kit.repositories.clone(), kit.ports.clone())
        .handle(&kit.owner(), ListTitlesRequest::default())
        .await
        .unwrap()
        .labels;

    assert_eq!(
        labels.purchase_request_number(requests[0]),
        Some("012/2026")
    );
    assert_eq!(
        labels.purchase_request_number(requests[1]),
        Some("013/2026")
    );
    let calls = kit.purchase_requests.calls();
    assert_eq!(calls.len(), before + 1);
    assert_eq!(calls[before].len(), 2);
}

#[tokio::test]
async fn a_number_procurement_no_longer_gives_is_absent_and_never_fails_the_read() {
    let kit = Kit::new();
    let request = kit.purchase_request("012/2026", "bought");
    let purchase = register_purchase(&kit, request).await.unwrap().data.id();
    let get = async || {
        GetInputPurchaseUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(&kit.owner(), GetInputPurchaseRequest { id: purchase })
            .await
            .unwrap()
    };

    kit.purchase_requests.forget(request);
    let forgotten = get().await;
    kit.purchase_requests.fail();
    let failed = get().await;

    for response in [forgotten, failed] {
        assert_eq!(response.data.purchase_request_id(), Some(request));
        assert_eq!(response.labels.purchase_request_number(request), None);
    }
}
