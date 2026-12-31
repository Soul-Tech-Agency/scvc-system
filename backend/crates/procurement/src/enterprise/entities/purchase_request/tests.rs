use std::str::FromStr;

use chrono::Duration;

use super::*;
use crate::enterprise::entities::quote::QuoteDetails;
use crate::enterprise::value_objects::expense_link::ExpenseOrigin;

fn date(text: &str) -> NaiveDate {
    NaiveDate::from_str(text).unwrap()
}

fn today() -> NaiveDate {
    date("2026-10-14")
}

fn input() -> RequestInput {
    RequestInput {
        task_id: None,
        requested_on: None,
        item: Some("Cimento CP-II 50 kg".to_string()),
        product_id: None,
        quantity: Some(Decimal::from(10)),
        unit: Some("bag".to_string()),
        requested_by: Some("Zé (oficina)".to_string()),
        notes: None,
    }
}

fn request() -> PurchaseRequest {
    PurchaseRequest::new(
        Uuid::now_v7(),
        RequestNumber::new(2026, 12).unwrap(),
        input(),
        today(),
        Utc::now(),
    )
    .unwrap()
}

fn quote(store: &str, product: i64, service: i64) -> Quote {
    Quote::new(Some(store), product, service, Utc::now()).unwrap()
}

fn quoted() -> (PurchaseRequest, [Uuid; 3]) {
    let mut request = request();
    let a = quote("Loja A", 3_800, 500);
    let b = quote("Loja B", 4_100, 0);
    let c = quote("Loja C", 3_650, 800);
    let ids = [a.id(), b.id(), c.id()];
    request.add_quote(a).unwrap();
    request.add_quote(b).unwrap();
    request.add_quote(c).unwrap();
    (request, ids)
}

fn pick(quote_id: Uuid, reason: Option<&str>) -> Selection {
    Selection {
        quote_id: Some(quote_id),
        reason: reason.map(str::to_string),
        ..Selection::default()
    }
}

fn typed(store: &str, amount: i64) -> Selection {
    Selection {
        store_name: Some(store.to_string()),
        amount: Some(amount),
        ..Selection::default()
    }
}

fn purchase(selection: Selection) -> Purchase {
    Purchase {
        selection,
        bought_on: Some(today()),
        bought_by: Some("Marcelino".to_string()),
    }
}

fn code(error: DomainError) -> &'static str {
    match error {
        DomainError::Rule { code, .. } => code,
        other => panic!("unexpected {other:?}"),
    }
}

fn invalid_field(error: DomainError) -> (&'static str, String) {
    match error {
        DomainError::Invalid { field, message } => (field, message),
        other => panic!("unexpected {other:?}"),
    }
}

fn awaiting(request: &mut PurchaseRequest, selection: &Selection) {
    request
        .choose(selection, true, Some(Uuid::now_v7()), Utc::now())
        .unwrap();
}

#[test]
fn a_new_request_is_waiting_with_its_number_and_today() {
    let request = request();

    assert_eq!(request.number().to_string(), "012/2026");
    assert_eq!(request.requested_on(), today());
    assert_eq!(request.status(), Waiting);
    assert_eq!(request.unit(), PurchaseUnit::Bag);
    assert_eq!(request.version(), 0);
}

type Case = (fn(&mut RequestInput), &'static str, &'static str);

#[test]
fn a_new_request_needs_its_item_quantity_unit_and_who_asked() {
    let cases: [Case; 5] = [
        (
            |input| input.item = None,
            "item",
            "Informe o item ou o serviço.",
        ),
        (
            |input| input.quantity = Some(Decimal::ZERO),
            "quantity",
            "Informe uma quantidade maior que zero.",
        ),
        (
            |input| input.quantity = Some(Decimal::from_str("2.5555").unwrap()),
            "quantity",
            "Use no máximo 3 casas decimais.",
        ),
        (
            |input| input.requested_by = Some(" ".to_string()),
            "requested_by",
            "Informe quem pediu.",
        ),
        (
            |input| input.unit = Some("dozen".to_string()),
            "unit",
            "Escolha uma unidade da lista.",
        ),
    ];
    for (change, field, message) in cases {
        let mut data = input();
        change(&mut data);

        let error = PurchaseRequest::new(
            Uuid::now_v7(),
            RequestNumber::new(2026, 1).unwrap(),
            data,
            today(),
            Utc::now(),
        )
        .unwrap_err();

        assert_eq!(invalid_field(error), (field, message.to_string()));
    }
}

#[test]
fn a_request_dated_tomorrow_is_invalid() {
    let mut data = input();
    data.requested_on = Some(today() + Duration::days(1));

    let error = PurchaseRequest::new(
        Uuid::now_v7(),
        RequestNumber::new(2026, 1).unwrap(),
        data,
        today(),
        Utc::now(),
    )
    .unwrap_err();

    assert_eq!(
        invalid_field(error),
        (
            "requested_on",
            "A data do pedido não pode ser futura.".to_string()
        )
    );
}

#[test]
fn the_first_quote_moves_waiting_to_quoting() {
    let mut request = request();

    request
        .add_quote(quote("Casa do Construtor", 3_800, 500))
        .unwrap();

    assert_eq!(request.status(), Quoting);
    assert_eq!(request.total_of(&request.quotes()[0]), Some(43_000));
}

#[test]
fn only_the_cheapest_store_is_the_lowest() {
    let (request, [a, b, c]) = quoted();

    assert_eq!(request.lowest_total(), Some(41_000));
    assert!(!request.is_lowest(request.quote(a).unwrap()));
    assert!(request.is_lowest(request.quote(b).unwrap()));
    assert!(!request.is_lowest(request.quote(c).unwrap()));
}

#[test]
fn a_tie_marks_each_lowest_store() {
    let (mut request, _) = quoted();
    let tie = quote("Loja D", 4_000, 100);
    let tie_id = tie.id();
    request.add_quote(tie).unwrap();

    assert!(request.is_lowest(request.quote(tie_id).unwrap()));
    assert_eq!(
        request
            .quotes()
            .iter()
            .filter(|quote| request.is_lowest(quote))
            .count(),
        2
    );
}

#[test]
fn without_quotes_nothing_is_the_lowest() {
    assert_eq!(request().lowest_total(), None);
}

#[test]
fn removing_the_last_quote_brings_quoting_back_to_waiting() {
    let mut request = request();
    let only = quote("Loja A", 100, 0);
    let id = only.id();
    request.add_quote(only).unwrap();

    request.remove_quote(id).unwrap();

    assert_eq!(request.status(), Waiting);
}

#[test]
fn buying_the_lowest_quote_needs_no_reason() {
    let (mut request, [_, b, _]) = quoted();

    request
        .buy(&purchase(pick(b, None)), false, None, today(), Utc::now())
        .unwrap();

    assert_eq!(request.status(), BoughtStatus);
    let choice = request.choice().unwrap();
    assert_eq!(choice.store_name(), "Loja B");
    assert_eq!(choice.amount(), 41_000);
    assert_eq!(request.choice_is_lowest(), Some(true));
    assert_eq!(request.bought().unwrap().bought_by(), "Marcelino");
    assert!(request.pending_expense());
}

#[test]
fn buying_a_quote_above_the_lowest_needs_a_reason() {
    let (mut request, [_, _, c]) = quoted();

    let error = request
        .buy(&purchase(pick(c, None)), false, None, today(), Utc::now())
        .unwrap_err();

    assert_eq!(
        invalid_field(error),
        (
            "reason",
            "Informe por que não escolheu o menor preço.".to_string()
        )
    );
    request
        .buy(
            &purchase(pick(c, Some("Entrega no mesmo dia"))),
            false,
            None,
            today(),
            Utc::now(),
        )
        .unwrap();
    assert_eq!(
        request.choice().unwrap().reason(),
        Some("Entrega no mesmo dia")
    );
}

#[test]
fn a_single_quote_needs_no_reason() {
    let mut request = request();
    let only = quote("Loja C", 4_450, 0);
    let id = only.id();
    request.add_quote(only).unwrap();

    request
        .buy(&purchase(pick(id, None)), false, None, today(), Utc::now())
        .unwrap();

    assert_eq!(request.choice_is_lowest(), Some(true));
}

#[test]
fn buying_without_quotes_takes_the_store_and_value_typed() {
    let mut request = request();

    request
        .buy(
            &purchase(typed("Agropecuária São José", 38_000)),
            false,
            None,
            today(),
            Utc::now(),
        )
        .unwrap();

    let choice = request.choice().unwrap();
    assert_eq!(choice.quote_id(), None);
    assert_eq!(choice.store_name(), "Agropecuária São José");
    assert_eq!(choice.amount(), 38_000);
    assert_eq!(request.choice_is_lowest(), None);
}

#[test]
fn buying_without_quotes_needs_the_store_and_the_value() {
    let mut request = request();

    let missing_store = request
        .buy(
            &purchase(typed(" ", 38_000)),
            false,
            None,
            today(),
            Utc::now(),
        )
        .unwrap_err();
    let missing_value = request
        .buy(
            &purchase(Selection {
                store_name: Some("Agropecuária São José".to_string()),
                ..Selection::default()
            }),
            false,
            None,
            today(),
            Utc::now(),
        )
        .unwrap_err();

    assert_eq!(
        invalid_field(missing_store),
        ("store_name", "Informe a loja.".to_string())
    );
    assert_eq!(
        invalid_field(missing_value),
        ("amount", "Informe o valor da compra.".to_string())
    );
}

#[test]
fn with_quotes_a_typed_store_is_refused() {
    let (mut request, _) = quoted();

    let error = request
        .buy(
            &purchase(typed("Loja Z", 30_000)),
            false,
            None,
            today(),
            Utc::now(),
        )
        .unwrap_err();

    assert_eq!(
        invalid_field(error),
        (
            "quote_id",
            "Escolha uma das cotações do pedido.".to_string()
        )
    );
}

#[test]
fn a_purchase_dated_tomorrow_or_without_who_bought_is_invalid() {
    let (mut request, [_, b, _]) = quoted();
    let mut future = purchase(pick(b, None));
    future.bought_on = Some(today() + Duration::days(1));
    let mut nobody = purchase(pick(b, None));
    nobody.bought_by = None;

    assert_eq!(
        invalid_field(
            request
                .buy(&future, false, None, today(), Utc::now())
                .unwrap_err()
        ),
        (
            "bought_on",
            "A data da compra não pode ser futura.".to_string()
        )
    );
    assert_eq!(
        invalid_field(
            request
                .buy(&nobody, false, None, today(), Utc::now())
                .unwrap_err()
        ),
        ("bought_by", "Informe quem comprou.".to_string())
    );
}

#[test]
fn choosing_needs_the_company_to_require_approval() {
    let (mut request, [_, b, _]) = quoted();

    let error = request
        .choose(&pick(b, None), false, None, Utc::now())
        .unwrap_err();

    assert_eq!(code(error), "approval_not_required");
}

#[test]
fn buying_while_approval_is_required_is_refused() {
    let (mut request, [_, b, _]) = quoted();

    let error = request
        .buy(&purchase(pick(b, None)), true, None, today(), Utc::now())
        .unwrap_err();

    assert_eq!(code(error), "approval_required");
}

#[test]
fn choosing_sends_the_request_to_approval() {
    let (mut request, [_, _, c]) = quoted();
    let chooser = Uuid::now_v7();

    request
        .choose(
            &pick(c, Some("Entrega no mesmo dia")),
            true,
            Some(chooser),
            Utc::now(),
        )
        .unwrap();

    assert_eq!(request.status(), AwaitingApproval);
    assert_eq!(request.choice().unwrap().chosen_by(), Some(chooser));
    assert_eq!(request.choice_is_lowest(), Some(false));
}

#[test]
fn a_request_awaiting_approval_is_not_bought() {
    let (mut request, [_, b, _]) = quoted();
    awaiting(&mut request, &pick(b, None));

    let error = request
        .buy(&purchase(pick(b, None)), true, None, today(), Utc::now())
        .unwrap_err();

    assert_eq!(code(error), "purchase_request_awaiting_approval");
}

#[test]
fn an_approved_request_is_bought_only_from_the_approved_store() {
    let (mut request, [_, b, c]) = quoted();
    awaiting(&mut request, &pick(c, Some("Entrega no mesmo dia")));
    request.approve(None, Uuid::now_v7(), Utc::now()).unwrap();
    assert_eq!(request.status(), Approved);

    let other = request
        .buy(&purchase(pick(b, None)), true, None, today(), Utc::now())
        .unwrap_err();
    assert_eq!(code(other), "choice_not_approved");

    request
        .buy(
            &purchase(Selection::default()),
            true,
            None,
            today(),
            Utc::now(),
        )
        .unwrap();
    assert_eq!(request.status(), BoughtStatus);
    assert_eq!(request.choice().unwrap().store_name(), "Loja C");
    assert_eq!(
        request.approval().unwrap().decision(),
        ApprovalDecision::Approved
    );
}

#[test]
fn an_approved_purchase_without_quotes_refuses_another_store_or_value() {
    let mut request = request();
    awaiting(&mut request, &typed("Agropecuária São José", 38_000));
    request.approve(None, Uuid::now_v7(), Utc::now()).unwrap();

    for selection in [
        typed("Outra loja", 38_000),
        typed("Agropecuária São José", 39_000),
    ] {
        let error = request
            .buy(&purchase(selection), true, None, today(), Utc::now())
            .unwrap_err();
        assert_eq!(code(error), "choice_not_approved");
    }
    request
        .buy(
            &purchase(typed("Agropecuária São José", 38_000)),
            true,
            None,
            today(),
            Utc::now(),
        )
        .unwrap();
    assert_eq!(request.status(), BoughtStatus);
}

#[test]
fn rejecting_clears_the_choice_and_keeps_the_decision() {
    let (mut request, [_, _, c]) = quoted();
    awaiting(&mut request, &pick(c, Some("Entrega no mesmo dia")));

    request
        .reject(Some("Compre na Loja B"), Uuid::now_v7(), Utc::now())
        .unwrap();

    assert_eq!(request.status(), Rejected);
    assert!(request.choice().is_none());
    let approval = request.approval().unwrap();
    assert_eq!(approval.decision(), ApprovalDecision::Rejected);
    assert_eq!(approval.store_name(), "Loja C");
    assert_eq!(approval.amount(), 44_500);
    assert_eq!(approval.note(), Some("Compre na Loja B"));
}

#[test]
fn a_rejected_request_takes_quote_changes_and_a_new_choice() {
    let (mut request, [_, b, c]) = quoted();
    awaiting(&mut request, &pick(c, Some("Entrega no mesmo dia")));
    request.reject(None, Uuid::now_v7(), Utc::now()).unwrap();

    request.add_quote(quote("Loja D", 5_000, 0)).unwrap();
    assert_eq!(request.status(), Rejected);
    awaiting(&mut request, &pick(b, None));

    assert_eq!(request.status(), AwaitingApproval);
    assert!(request.approval().is_none());
}

#[test]
fn removing_the_last_quote_of_a_rejected_request_keeps_it_rejected() {
    let mut request = request();
    let only = quote("Loja A", 100, 0);
    let id = only.id();
    request.add_quote(only).unwrap();
    awaiting(&mut request, &pick(id, None));
    request.reject(None, Uuid::now_v7(), Utc::now()).unwrap();

    request.remove_quote(id).unwrap();

    assert_eq!(request.status(), Rejected);
}

#[test]
fn deciding_needs_a_request_awaiting_approval() {
    let (mut request, _) = quoted();

    assert_eq!(
        code(
            request
                .approve(None, Uuid::now_v7(), Utc::now())
                .unwrap_err()
        ),
        "purchase_request_not_awaiting_approval"
    );
    assert_eq!(
        code(
            request
                .reject(None, Uuid::now_v7(), Utc::now())
                .unwrap_err()
        ),
        "purchase_request_not_awaiting_approval"
    );
}

#[test]
fn undoing_the_choice_goes_back_to_quoting_or_waiting() {
    let (mut quoted_request, [_, b, _]) = quoted();
    awaiting(&mut quoted_request, &pick(b, None));
    quoted_request
        .approve(None, Uuid::now_v7(), Utc::now())
        .unwrap();
    let mut typed_request = request();
    awaiting(&mut typed_request, &typed("Agropecuária São José", 38_000));

    quoted_request.undo_choice().unwrap();
    typed_request.undo_choice().unwrap();

    assert_eq!(quoted_request.status(), Quoting);
    assert!(quoted_request.choice().is_none() && quoted_request.approval().is_none());
    assert_eq!(typed_request.status(), Waiting);
}

#[test]
fn undoing_a_choice_that_was_never_made_is_refused() {
    let (mut request, _) = quoted();

    assert_eq!(
        code(request.undo_choice().unwrap_err()),
        "purchase_request_no_choice"
    );
}

#[test]
fn a_chosen_request_refuses_quantity_and_quote_changes() {
    let (mut request, [a, b, _]) = quoted();
    awaiting(&mut request, &pick(b, None));

    let quantity = request
        .update(
            RequestChanges {
                quantity: Some(Decimal::from(12)),
                ..RequestChanges::default()
            },
            today(),
        )
        .unwrap_err();
    let quote = request
        .change_quote(
            a,
            &QuoteChanges {
                product_unit_price: Some(1),
                ..QuoteChanges::default()
            },
        )
        .unwrap_err();

    assert_eq!(code(quantity), "purchase_request_choice_made");
    assert_eq!(code(quote), "purchase_request_choice_made");
    assert_eq!(
        code(
            request
                .choose(&pick(b, None), true, None, Utc::now())
                .unwrap_err()
        ),
        "purchase_request_choice_made"
    );
}

#[test]
fn a_bought_request_refuses_quote_changes_but_takes_its_details() {
    let (mut request, [a, b, _]) = quoted();
    request
        .buy(&purchase(pick(b, None)), false, None, today(), Utc::now())
        .unwrap();

    assert_eq!(
        code(request.add_quote(quote("Loja D", 1, 0)).unwrap_err()),
        "purchase_request_bought"
    );
    assert_eq!(
        code(request.remove_quote(a).unwrap_err()),
        "purchase_request_bought"
    );
    let changed = request
        .update(
            RequestChanges {
                requested_by: Some("Zé".to_string()),
                notes: Some(Some("Urgente".to_string())),
                bought_on: Some(date("2026-10-13")),
                bought_by: Some("Magno".to_string()),
                ..RequestChanges::default()
            },
            today(),
        )
        .unwrap();

    assert!(changed);
    assert_eq!(request.requested_by(), "Zé");
    assert_eq!(request.bought().unwrap().bought_on(), date("2026-10-13"));
    assert_eq!(request.bought().unwrap().bought_by(), "Magno");
}

#[test]
fn the_purchase_fields_change_only_on_a_bought_request() {
    let mut request = request();

    let error = request
        .update(
            RequestChanges {
                bought_by: Some("Magno".to_string()),
                ..RequestChanges::default()
            },
            today(),
        )
        .unwrap_err();

    assert_eq!(code(error), "purchase_request_not_bought");
}

#[test]
fn an_update_that_changes_nothing_reports_it() {
    let mut request = request();

    let changed = request
        .update(
            RequestChanges {
                item: Some(" Cimento CP-II 50 kg ".to_string()),
                quantity: Some(Decimal::from_str("10.000").unwrap()),
                ..RequestChanges::default()
            },
            today(),
        )
        .unwrap();

    assert!(!changed);
}

#[test]
fn undoing_a_purchase_goes_back_to_approved_quoting_or_waiting() {
    let (mut approved, [_, b, _]) = quoted();
    awaiting(&mut approved, &pick(b, None));
    approved.approve(None, Uuid::now_v7(), Utc::now()).unwrap();
    approved
        .buy(
            &purchase(Selection::default()),
            true,
            None,
            today(),
            Utc::now(),
        )
        .unwrap();
    let (mut direct, [_, b2, _]) = quoted();
    direct
        .buy(&purchase(pick(b2, None)), false, None, today(), Utc::now())
        .unwrap();
    let mut typed_request = request();
    typed_request
        .buy(
            &purchase(typed("Agropecuária São José", 38_000)),
            false,
            None,
            today(),
            Utc::now(),
        )
        .unwrap();

    approved.undo_buy().unwrap();
    direct.undo_buy().unwrap();
    typed_request.undo_buy().unwrap();

    assert_eq!(approved.status(), Approved);
    assert!(approved.choice().is_some() && approved.bought().is_none());
    assert_eq!(direct.status(), Quoting);
    assert!(direct.choice().is_none());
    assert_eq!(typed_request.status(), Waiting);
}

#[test]
fn undoing_a_purchase_with_its_expense_recorded_is_refused() {
    let (mut request, [_, b, _]) = quoted();
    request
        .buy(&purchase(pick(b, None)), false, None, today(), Utc::now())
        .unwrap();
    request.record_expense(ExpenseLink::new(
        ExpenseOrigin::Title,
        Uuid::now_v7(),
        41_000,
        true,
        Utc::now(),
    ));

    assert_eq!(
        code(request.undo_buy().unwrap_err()),
        "purchase_request_has_expense"
    );
    assert!(!request.pending_expense());
}

#[test]
fn a_purchase_whose_expense_was_undone_can_be_undone() {
    let (mut request, [_, b, _]) = quoted();
    request
        .buy(&purchase(pick(b, None)), false, None, today(), Utc::now())
        .unwrap();
    request.record_expense(ExpenseLink::new(
        ExpenseOrigin::Title,
        Uuid::now_v7(),
        41_000,
        false,
        Utc::now(),
    ));

    assert!(request.pending_expense());
    request.undo_buy().unwrap();
    assert!(request.expense().is_some());
}

#[test]
fn undoing_a_purchase_that_was_never_made_is_refused() {
    assert_eq!(
        code(request().undo_buy().unwrap_err()),
        "purchase_request_not_bought"
    );
}

#[test]
fn canceling_needs_a_reason_and_keeps_the_quotes() {
    let (mut request, _) = quoted();

    let error = request.cancel(Some(" "), Utc::now()).unwrap_err();
    assert_eq!(
        invalid_field(error),
        ("reason", "Informe o motivo do cancelamento.".to_string())
    );
    request
        .cancel(Some("Não precisa mais"), Utc::now())
        .unwrap();

    assert_eq!(request.status(), Canceled);
    assert_eq!(request.quotes().len(), 3);
    assert_eq!(request.cancellation().unwrap().reason(), "Não precisa mais");
}

#[test]
fn a_canceled_request_refuses_every_change() {
    let (mut request, [a, b, _]) = quoted();
    request
        .cancel(Some("Não precisa mais"), Utc::now())
        .unwrap();

    let errors = [
        request
            .update(
                RequestChanges {
                    notes: Some(Some("x".to_string())),
                    ..RequestChanges::default()
                },
                today(),
            )
            .unwrap_err(),
        request.add_quote(quote("Loja D", 1, 0)).unwrap_err(),
        request.remove_quote(a).unwrap_err(),
        request
            .buy(&purchase(pick(b, None)), false, None, today(), Utc::now())
            .unwrap_err(),
        request
            .choose(&pick(b, None), true, None, Utc::now())
            .unwrap_err(),
        request.undo_choice().unwrap_err(),
        request.undo_buy().unwrap_err(),
        request
            .approve(None, Uuid::now_v7(), Utc::now())
            .unwrap_err(),
        request.cancel(Some("De novo"), Utc::now()).unwrap_err(),
    ];

    for error in errors {
        assert_eq!(code(error), "purchase_request_canceled");
    }
}

#[test]
fn a_bought_request_is_not_canceled() {
    let (mut request, [_, b, _]) = quoted();
    request
        .buy(&purchase(pick(b, None)), false, None, today(), Utc::now())
        .unwrap();

    assert_eq!(
        code(request.cancel(Some("x"), Utc::now()).unwrap_err()),
        "purchase_request_bought"
    );
}

#[test]
fn an_older_event_about_the_same_expense_is_ignored() {
    let mut request = request();
    let expense = Uuid::now_v7();
    let now = Utc::now();

    assert!(request.record_expense(ExpenseLink::new(
        ExpenseOrigin::Title,
        expense,
        41_000,
        false,
        now
    )));
    assert!(!request.record_expense(ExpenseLink::new(
        ExpenseOrigin::Title,
        expense,
        41_000,
        true,
        now - Duration::seconds(1)
    )));

    assert!(!request.expense().unwrap().recorded());
}

#[test]
fn restoring_a_status_that_does_not_match_its_data_fails() {
    let request = request();

    let error = PurchaseRequest::restore(RestoredPurchaseRequest {
        approval_refused: false,
        id: request.id(),
        company_id: request.company_id(),
        task_id: None,
        number: request.number(),
        requested_on: request.requested_on(),
        item: request.item().to_string(),
        product_id: None,
        quantity: request.quantity().value(),
        unit: request.unit(),
        requested_by: request.requested_by().to_string(),
        notes: None,
        status: BoughtStatus,
        quotes: Vec::new(),
        mark: None,
        choice: None,
        approval: None,
        bought: None,
        cancellation: None,
        expense: None,
        version: 3,
        created_at: request.created_at(),
    });

    assert!(error.is_err());
}

fn bought_through_a_quote() -> PurchaseRequest {
    let (mut request, [_, b, _]) = quoted();
    request
        .buy(&purchase(pick(b, None)), false, None, today(), Utc::now())
        .unwrap();
    request
}

fn failing(
    action: impl FnOnce(&mut PurchaseRequest) -> Result<(), DomainError>,
    mut request: PurchaseRequest,
) -> DomainError {
    action(&mut request).unwrap_err()
}

#[test]
fn every_rule_answers_with_the_code_and_the_message_the_doc_fixes() {
    let (quoting, [_, b, _]) = quoted();
    let (mut chosen, [_, chosen_b, _]) = quoted();
    awaiting(&mut chosen, &pick(chosen_b, None));
    let (mut approved, [_, approved_b, _]) = quoted();
    awaiting(&mut approved, &pick(approved_b, None));
    approved.approve(None, Uuid::now_v7(), Utc::now()).unwrap();
    let mut expensive = bought_through_a_quote();
    expensive.record_expense(ExpenseLink::new(
        ExpenseOrigin::Title,
        Uuid::now_v7(),
        41_000,
        true,
        Utc::now(),
    ));
    let mut canceled = request();
    canceled
        .cancel(Some("Não precisa mais"), Utc::now())
        .unwrap();
    let new_quote = || quote("Loja D", 1, 0);

    let cases: Vec<(DomainError, &str, &str)> = vec![
        (
            rule(PRODUCT_IS_GRAIN),
            "product_is_grain",
            "Um pedido de compra não leva grão: a compra de grão do produtor é registrada em Compras.",
        ),
        (
            failing(|request| request.add_quote(new_quote()), chosen.clone()),
            "purchase_request_choice_made",
            "A loja já foi escolhida. Desfaça a escolha antes.",
        ),
        (
            failing(
                |request| request.add_quote(new_quote()),
                bought_through_a_quote(),
            ),
            "purchase_request_bought",
            "O pedido já foi comprado. Desfaça a compra antes.",
        ),
        (
            failing(|request| request.add_quote(new_quote()), canceled),
            "purchase_request_canceled",
            "O pedido está cancelado.",
        ),
        (
            failing(
                |request| {
                    request
                        .update(
                            RequestChanges {
                                bought_by: Some("Marcelino".to_string()),
                                ..RequestChanges::default()
                            },
                            today(),
                        )
                        .map(|_| ())
                },
                request(),
            ),
            "purchase_request_not_bought",
            "O pedido ainda não foi comprado.",
        ),
        (
            failing(
                |request| request.buy(&purchase(pick(b, None)), true, None, today(), Utc::now()),
                quoting.clone(),
            ),
            "approval_required",
            "A companhia exige aprovação antes da compra. Escolha a loja e envie para aprovação.",
        ),
        (
            failing(
                |request| request.choose(&pick(b, None), false, None, Utc::now()),
                quoting.clone(),
            ),
            "approval_not_required",
            "A companhia não exige aprovação para esta compra. Marque a compra direto.",
        ),
        (
            failing(
                |request| {
                    request.buy(
                        &purchase(Selection::default()),
                        true,
                        None,
                        today(),
                        Utc::now(),
                    )
                },
                chosen,
            ),
            "purchase_request_awaiting_approval",
            "O pedido aguarda aprovação.",
        ),
        (
            failing(
                |request| {
                    request
                        .approve(None, Uuid::now_v7(), Utc::now())
                        .map(|_| ())
                },
                quoting.clone(),
            ),
            "purchase_request_not_awaiting_approval",
            "O pedido não está aguardando aprovação.",
        ),
        (
            failing(|request| request.undo_choice(), quoting.clone()),
            "purchase_request_no_choice",
            "O pedido não tem loja escolhida.",
        ),
        (
            failing(
                |request| request.buy(&purchase(pick(b, None)), true, None, today(), Utc::now()),
                approved,
            ),
            "choice_not_approved",
            "Compre na loja aprovada, ou desfaça a escolha antes.",
        ),
        (
            failing(|request| request.undo_buy(), expensive),
            "purchase_request_has_expense",
            "O pedido já tem despesa lançada. Desfaça a despesa antes.",
        ),
    ];

    for (error, expected_code, expected_message) in cases {
        match error {
            DomainError::Rule { code, message } => {
                assert_eq!(code, expected_code);
                assert_eq!(message, expected_message, "{expected_code}");
            }
            other => panic!("{expected_code}: unexpected {other:?}"),
        }
    }
}

#[test]
fn a_canceled_request_cannot_be_rejected() {
    let (mut request, [_, b, _]) = quoted();
    awaiting(&mut request, &pick(b, Some("Entrega")));
    request
        .cancel(Some("Não precisa mais"), Utc::now())
        .unwrap();

    let error = request
        .reject(None, Uuid::now_v7(), Utc::now())
        .unwrap_err();

    assert_eq!(code(error), "purchase_request_canceled");
}

#[test]
fn a_request_can_be_canceled_from_every_status_but_bought_and_keeps_what_it_had() {
    let waiting = request();
    let (quoting, _) = quoted();
    let (mut awaiting_approval, [_, b, _]) = quoted();
    awaiting(&mut awaiting_approval, &pick(b, Some("Entrega")));
    let mut approved = awaiting_approval.clone();
    approved.approve(None, Uuid::now_v7(), Utc::now()).unwrap();
    let mut rejected = awaiting_approval.clone();
    rejected.reject(None, Uuid::now_v7(), Utc::now()).unwrap();

    for mut request in [waiting, quoting, awaiting_approval, approved, rejected] {
        let (quotes, choice, approval) = (
            request.quotes().len(),
            request.choice().cloned(),
            request.approval().cloned(),
        );

        request
            .cancel(Some("Não precisa mais"), Utc::now())
            .unwrap();

        assert_eq!(request.status(), Canceled);
        assert_eq!(request.quotes().len(), quotes);
        assert_eq!(request.choice().cloned(), choice);
        assert_eq!(request.approval().cloned(), approval);
        assert_eq!(request.cancellation().unwrap().reason(), "Não precisa mais");
    }
}

#[test]
fn a_rejected_request_takes_item_quantity_and_unit_changes() {
    let (mut request, [_, b, _]) = quoted();
    awaiting(&mut request, &pick(b, None));
    request.reject(None, Uuid::now_v7(), Utc::now()).unwrap();

    let changed = request
        .update(
            RequestChanges {
                item: Some("Cimento CP-III".to_string()),
                quantity: Some(Decimal::from(12)),
                unit: Some("box".to_string()),
                ..RequestChanges::default()
            },
            today(),
        )
        .unwrap();

    assert!(changed);
    assert_eq!(request.status(), Rejected);
    assert_eq!(request.item(), "Cimento CP-III");
    assert_eq!(request.unit(), PurchaseUnit::Box);
}

#[test]
fn buying_a_rejected_request_clears_the_old_rejection() {
    let (mut request, [_, b, c]) = quoted();
    awaiting(&mut request, &pick(c, Some("Entrega")));
    request
        .reject(Some("Compre na Loja B"), Uuid::now_v7(), Utc::now())
        .unwrap();
    assert!(request.approval().is_some());

    request
        .buy(&purchase(pick(b, None)), false, None, today(), Utc::now())
        .unwrap();

    assert_eq!(request.status(), BoughtStatus);
    assert!(request.approval().is_none());
    assert_eq!(request.choice().unwrap().store_name(), "Loja B");
}

#[test]
fn an_update_validates_every_field_like_the_registration() {
    type Change = fn(&mut RequestChanges);
    let cases: [(Change, &str, Option<&str>); 7] = [
        (
            |changes| changes.item = Some(" ".to_string()),
            "item",
            Some("Informe o item ou o serviço."),
        ),
        (
            |changes| changes.quantity = Some(Decimal::ZERO),
            "quantity",
            Some("Informe uma quantidade maior que zero."),
        ),
        (
            |changes| changes.quantity = Some(Decimal::from_str("1.0001").unwrap()),
            "quantity",
            Some("Use no máximo 3 casas decimais."),
        ),
        (
            |changes| changes.unit = Some("dozen".to_string()),
            "unit",
            None,
        ),
        (
            |changes| changes.requested_by = Some(String::new()),
            "requested_by",
            Some("Informe quem pediu."),
        ),
        (
            |changes| changes.requested_on = Some(today() + Duration::days(1)),
            "requested_on",
            Some("A data do pedido não pode ser futura."),
        ),
        (
            |changes| changes.notes = Some(Some("a".repeat(10_001))),
            "notes",
            None,
        ),
    ];
    for (change, field, message) in cases {
        let mut request = request();
        let mut changes = RequestChanges::default();
        change(&mut changes);

        let error = request.update(changes, today()).unwrap_err();

        let (found_field, found_message) = invalid_field(error);
        assert_eq!(found_field, field);
        if let Some(message) = message {
            assert_eq!(found_message, message);
        }
        assert_eq!(request.item(), "Cimento CP-II 50 kg");
    }
}

#[test]
fn the_bought_fields_are_validated_when_fixing_a_purchase() {
    let mut request = bought_through_a_quote();

    let future = request
        .update(
            RequestChanges {
                bought_on: Some(today() + Duration::days(1)),
                ..RequestChanges::default()
            },
            today(),
        )
        .unwrap_err();
    let nobody = request
        .update(
            RequestChanges {
                bought_by: Some(" ".to_string()),
                ..RequestChanges::default()
            },
            today(),
        )
        .unwrap_err();

    assert_eq!(
        invalid_field(future),
        (
            "bought_on",
            "A data da compra não pode ser futura.".to_string()
        )
    );
    assert_eq!(
        invalid_field(nobody),
        ("bought_by", "Informe quem comprou.".to_string())
    );
    assert_eq!(request.bought().unwrap().bought_by(), "Marcelino");
}

fn request_of(quantity: &str) -> PurchaseRequest {
    let mut data = input();
    data.quantity = Some(Decimal::from_str(quantity).unwrap());
    PurchaseRequest::new(
        Uuid::now_v7(),
        RequestNumber::new(2026, 1).unwrap(),
        data,
        today(),
        Utc::now(),
    )
    .unwrap()
}

const TOO_LARGE: &str = "O total desta cotação passa do limite. Confira a quantidade e os preços.";
const ZERO: &str = "O total desta cotação fica em R$ 0,00. Confira a quantidade e os preços.";

#[test]
fn a_quote_whose_total_does_not_fit_in_cents_is_refused() {
    let mut request = request_of("999999999999");

    let error = request
        .add_quote(quote("Loja A", 9_999_999_999, 0))
        .unwrap_err();

    assert_eq!(
        invalid_field(error),
        ("product_unit_price", TOO_LARGE.to_string())
    );
    assert!(request.quotes().is_empty());
    assert_eq!(request.status(), Waiting);
}

#[test]
fn a_quote_whose_total_rounds_to_zero_cents_is_refused() {
    let mut request = request_of("0.001");

    let error = request.add_quote(quote("Loja A", 1, 0)).unwrap_err();

    assert_eq!(
        invalid_field(error),
        ("product_unit_price", ZERO.to_string())
    );
    assert!(request.add_quote(quote("Loja B", 500, 0)).is_ok());
    assert_eq!(request.lowest_total(), Some(1));
}

#[test]
fn changing_a_quote_to_a_total_out_of_cents_or_of_zero_is_refused() {
    let mut large = request_of("1000000000");
    let only = quote("Loja A", 100, 0);
    let id = only.id();
    large.add_quote(only).unwrap();
    let mut small = request_of("0.001");
    let cheap = quote("Loja B", 500, 0);
    let cheap_id = cheap.id();
    small.add_quote(cheap).unwrap();

    let too_large = large
        .change_quote(
            id,
            &QuoteChanges {
                product_unit_price: Some(9_999_999_999),
                ..QuoteChanges::default()
            },
        )
        .unwrap_err();
    let zero = small
        .change_quote(
            cheap_id,
            &QuoteChanges {
                product_unit_price: Some(1),
                ..QuoteChanges::default()
            },
        )
        .unwrap_err();

    assert_eq!(
        invalid_field(too_large),
        ("product_unit_price", TOO_LARGE.to_string())
    );
    assert_eq!(
        invalid_field(zero),
        ("product_unit_price", ZERO.to_string())
    );
    assert_eq!(large.quotes()[0].product_unit_price(), 100);
    assert_eq!(large.total_of(&large.quotes()[0]), Some(100_000_000_000));
}

#[test]
fn a_quantity_that_takes_a_quote_total_out_of_cents_or_to_zero_is_refused() {
    let mut request = request_of("10");
    request
        .add_quote(quote("Loja A", 9_999_999_999, 0))
        .unwrap();
    request.add_quote(quote("Loja B", 1, 0)).unwrap();

    let too_large = request
        .update(
            RequestChanges {
                quantity: Some(Decimal::from(1_000_000_000)),
                ..RequestChanges::default()
            },
            today(),
        )
        .unwrap_err();
    let zero = request
        .update(
            RequestChanges {
                quantity: Some(Decimal::from_str("0.001").unwrap()),
                ..RequestChanges::default()
            },
            today(),
        )
        .unwrap_err();

    assert_eq!(
        invalid_field(too_large),
        (
            "quantity",
            "Com essa quantidade, o total de uma cotação passa do limite. Confira a quantidade e os preços."
                .to_string()
        )
    );
    assert_eq!(
        invalid_field(zero),
        (
            "quantity",
            "Com essa quantidade, o total de uma cotação fica em R$ 0,00. Confira a quantidade e os preços."
                .to_string()
        )
    );
    assert_eq!(request.quantity().value(), Decimal::from(10));
    assert_eq!(request.lowest_total(), Some(10));
}

#[test]
fn a_new_quantity_moves_every_quote_total() {
    let (mut request, [a, b, c]) = quoted();

    request
        .update(
            RequestChanges {
                quantity: Some(Decimal::from_str("2.5").unwrap()),
                ..RequestChanges::default()
            },
            today(),
        )
        .unwrap();

    let totals: Vec<Option<i64>> = [a, b, c]
        .iter()
        .map(|id| request.total_of(request.quote(*id).unwrap()))
        .collect();
    assert_eq!(totals, [Some(10_750), Some(10_250), Some(11_125)]);
    assert_eq!(request.lowest_total(), Some(10_250));
}

#[test]
fn a_canceled_request_refuses_even_an_update_with_the_same_values() {
    let mut request = request();
    request
        .cancel(Some("Não precisa mais"), Utc::now())
        .unwrap();

    let same = request
        .update(
            RequestChanges {
                item: Some(request.item().to_string()),
                ..RequestChanges::default()
            },
            today(),
        )
        .unwrap_err();
    let empty = request
        .update(RequestChanges::default(), today())
        .unwrap_err();

    assert_eq!(code(same), "purchase_request_canceled");
    assert_eq!(code(empty), "purchase_request_canceled");
}

#[test]
fn restoring_a_quote_whose_total_does_not_fit_fails() {
    let restored = |quantity: &str| RestoredPurchaseRequest {
        approval_refused: false,
        id: Uuid::now_v7(),
        company_id: Uuid::now_v7(),
        task_id: None,
        number: RequestNumber::new(2026, 1).unwrap(),
        requested_on: today(),
        item: "Cimento".to_string(),
        product_id: None,
        quantity: Decimal::from_str(quantity).unwrap(),
        unit: PurchaseUnit::Bag,
        requested_by: "Zé".to_string(),
        notes: None,
        status: Quoting,
        quotes: vec![quote("Loja A", 9_999_999_999, 0)],
        mark: None,
        choice: None,
        approval: None,
        bought: None,
        cancellation: None,
        expense: None,
        version: 1,
        created_at: Utc::now(),
    };

    assert!(PurchaseRequest::restore(restored("999999999999")).is_err());
    assert!(PurchaseRequest::restore(restored("10")).is_ok());
}

fn marked(reason: Option<&str>) -> (PurchaseRequest, [Uuid; 3]) {
    let (mut request, ids) = quoted();
    assert!(
        request
            .mark_quote(ids[1], reason, Some(Uuid::now_v7()), Utc::now())
            .unwrap()
    );
    (request, ids)
}

fn quantity_change(quantity: i64) -> RequestChanges {
    RequestChanges {
        quantity: Some(Decimal::from(quantity)),
        ..RequestChanges::default()
    }
}

#[test]
fn the_mark_changes_no_status_and_needs_no_reason_above_the_lowest() {
    let (mut request, [a, b, _]) = marked(None);

    assert_eq!(request.status(), Quoting);
    assert!(request.choice().is_none());
    assert_eq!(request.mark().unwrap().quote_id(), b);
    assert!(request.mark_quote(a, None, None, Utc::now()).unwrap());
    let mark = request.mark().unwrap();
    assert_eq!((mark.quote_id(), mark.reason()), (a, None));
    assert_eq!(mark.marked_by(), None);
}

#[test]
fn the_same_mark_changes_nothing_and_another_reason_changes_it() {
    let (mut request, [_, b, _]) = marked(Some("Entrega"));
    let before = request.clone();

    assert!(
        !request
            .mark_quote(b, Some(" Entrega "), None, Utc::now())
            .unwrap()
    );
    assert_eq!(request, before);
    assert!(request.mark_quote(b, None, None, Utc::now()).unwrap());
    assert_eq!(request.mark().unwrap().reason(), None);
}

#[test]
fn a_quote_of_another_request_is_not_marked() {
    let (mut request, _) = quoted();
    let (_, [foreign, ..]) = quoted();

    assert!(request.mark_quote(foreign, None, None, Utc::now()).is_err());
    assert!(request.mark().is_none());
}

#[test]
fn unmarking_takes_the_mark_off_once() {
    let (mut request, _) = marked(None);

    assert!(request.unmark().unwrap());
    assert!(request.mark().is_none());
    assert!(!request.unmark().unwrap());
}

#[test]
fn only_an_open_request_is_marked_or_unmarked() {
    let (mut request, [a, b, _]) = marked(None);
    awaiting(&mut request, &pick(b, None));
    for expected in [
        "purchase_request_choice_made",
        "purchase_request_choice_made",
        "purchase_request_bought",
    ] {
        assert_eq!(
            code(request.mark_quote(a, None, None, Utc::now()).unwrap_err()),
            expected
        );
        assert_eq!(code(request.unmark().unwrap_err()), expected);
        match request.status() {
            AwaitingApproval => {
                request.approve(None, Uuid::now_v7(), Utc::now()).unwrap();
            }
            Approved => request
                .buy(&purchase(pick(b, None)), true, None, today(), Utc::now())
                .unwrap(),
            _ => {}
        }
    }
    let (mut canceled, [a, ..]) = marked(None);
    canceled.cancel(Some("Desistiu"), Utc::now()).unwrap();
    assert_eq!(
        code(canceled.mark_quote(a, None, None, Utc::now()).unwrap_err()),
        "purchase_request_canceled"
    );
    assert_eq!(
        code(canceled.unmark().unwrap_err()),
        "purchase_request_canceled"
    );
}

#[test]
fn the_mark_falls_when_its_quotes_store_or_total_changes() {
    let changes = [
        QuoteChanges {
            store_name: Some("Loja Z".to_string()),
            ..QuoteChanges::default()
        },
        QuoteChanges {
            product_unit_price: Some(4_000),
            ..QuoteChanges::default()
        },
        QuoteChanges {
            service_unit_price: Some(1),
            ..QuoteChanges::default()
        },
        QuoteChanges {
            freight: Some(1),
            ..QuoteChanges::default()
        },
        QuoteChanges {
            quantity: Some(Some(Decimal::from(9))),
            ..QuoteChanges::default()
        },
    ];

    for change in changes {
        let (mut request, [_, b, _]) = marked(None);
        assert!(request.change_quote(b, &change).unwrap());
        assert!(request.mark().is_none());
        assert_eq!(request.status(), Quoting);
    }
}

#[test]
fn the_mark_stays_when_the_store_and_the_total_do_not_change() {
    let (mut request, [a, b, c]) = marked(None);
    let details = QuoteChanges {
        link: Some(Some("https://loja-b.example/".to_string())),
        model: Some(Some("Modelo 2".to_string())),
        quantity: Some(Some(Decimal::from(10))),
        notes: Some(Some("Entrega em 5 dias".to_string())),
        ..QuoteChanges::default()
    };

    assert!(request.change_quote(b, &details).unwrap());
    assert!(request.mark().is_some());
    request
        .change_quote(
            a,
            &QuoteChanges {
                product_unit_price: Some(1),
                ..QuoteChanges::default()
            },
        )
        .unwrap();
    request.remove_quote(c).unwrap();
    assert_eq!(request.mark().unwrap().quote_id(), b);
}

#[test]
fn a_refused_quote_change_keeps_the_mark() {
    let (mut request, [_, b, _]) = marked(None);

    let result = request.change_quote(
        b,
        &QuoteChanges {
            freight: Some(-1),
            ..QuoteChanges::default()
        },
    );

    assert!(result.is_err());
    assert!(request.mark().is_some());
}

#[test]
fn removing_the_marked_quote_takes_the_mark_off() {
    let (mut request, [_, b, _]) = marked(None);

    request.remove_quote(b).unwrap();

    assert!(request.mark().is_none());
}

#[test]
fn the_requests_quantity_moves_the_mark_only_with_the_marked_total() {
    let (mut follows, _) = marked(None);
    assert!(follows.update(quantity_change(12), today()).unwrap());
    assert!(follows.mark().is_none());

    let (mut own, [_, b, _]) = quoted();
    own.change_quote(
        b,
        &QuoteChanges {
            quantity: Some(Some(Decimal::from(2))),
            ..QuoteChanges::default()
        },
    )
    .unwrap();
    own.mark_quote(b, None, None, Utc::now()).unwrap();
    assert!(own.update(quantity_change(12), today()).unwrap());
    assert_eq!(own.total_of(&own.quotes()[1]), Some(8_200));
    assert!(own.mark().is_some());
}

#[test]
fn choosing_or_buying_another_quote_takes_the_mark_off() {
    let (mut chosen, [a, ..]) = marked(None);
    awaiting(&mut chosen, &pick(a, Some("Entrega")));
    assert!(chosen.mark().is_none());

    let (mut bought, [a, ..]) = marked(None);
    bought
        .buy(
            &purchase(pick(a, Some("Entrega"))),
            false,
            None,
            today(),
            Utc::now(),
        )
        .unwrap();
    assert!(bought.mark().is_none());
}

#[test]
fn a_mark_that_remained_counts_again_after_an_undo_or_a_rejection() {
    let (mut request, [_, b, _]) = marked(None);
    awaiting(&mut request, &pick(b, None));
    assert!(request.mark().is_some());
    request.undo_choice().unwrap();
    assert_eq!(request.mark().unwrap().quote_id(), b);

    awaiting(&mut request, &pick(b, None));
    request.reject(None, Uuid::now_v7(), Utc::now()).unwrap();
    assert_eq!(request.status(), Rejected);
    assert!(request.mark().is_some());
    assert!(request.unmark().unwrap());
    assert!(request.mark_quote(b, None, None, Utc::now()).unwrap());

    request
        .buy(&purchase(pick(b, None)), false, None, today(), Utc::now())
        .unwrap();
    request.undo_buy().unwrap();
    assert!(request.mark().is_some());
}

#[test]
fn buying_the_marked_quote_above_the_lowest_of_any_model_still_needs_a_reason() {
    let mut request = request();
    let cheap = quote("Loja A", 100, 0)
        .with_details(QuoteDetails {
            model: Some("Modelo 1".to_string()),
            ..QuoteDetails::default()
        })
        .unwrap();
    let dear = quote("Loja B", 200, 0)
        .with_details(QuoteDetails {
            model: Some("Modelo 2".to_string()),
            ..QuoteDetails::default()
        })
        .unwrap();
    let id = dear.id();
    request.add_quote(cheap).unwrap();
    request.add_quote(dear).unwrap();
    request
        .mark_quote(id, Some("Melhor imagem"), None, Utc::now())
        .unwrap();

    let refused = request
        .buy(&purchase(pick(id, None)), false, None, today(), Utc::now())
        .unwrap_err();

    assert_eq!(
        invalid_field(refused),
        (
            "reason",
            "Informe por que não escolheu o menor preço.".to_string()
        )
    );
    assert!(request.mark().is_some());
}

#[test]
fn the_freight_decides_the_lowest_and_is_what_is_bought() {
    let mut request = request_of("8");
    let far = quote("Loja A", 25_000, 0)
        .with_details(QuoteDetails {
            freight: Some(8_000),
            ..QuoteDetails::default()
        })
        .unwrap();
    let near = quote("Loja B", 25_500, 0);
    let (far_id, near_id) = (far.id(), near.id());
    request.add_quote(far).unwrap();
    request.add_quote(near).unwrap();

    assert_eq!(request.lowest_total(), Some(204_000));
    assert!(request.is_lowest(request.quote(near_id).unwrap()));
    request
        .buy(
            &purchase(pick(far_id, Some("Garantia"))),
            false,
            None,
            today(),
            Utc::now(),
        )
        .unwrap();
    assert_eq!(request.choice().unwrap().amount(), 208_000);
}

#[test]
fn freight_alone_is_not_a_quote_and_the_sum_must_fit() {
    let mut small = request_of("0.001");
    let mut large = request_of("1000000000");
    let with_freight = |product: i64| {
        quote("Loja A", product, 0)
            .with_details(QuoteDetails {
                freight: Some(9_999_999_999),
                ..QuoteDetails::default()
            })
            .unwrap()
    };

    assert_eq!(
        invalid_field(small.add_quote(with_freight(1)).unwrap_err()),
        ("product_unit_price", ZERO.to_string())
    );
    assert_eq!(
        invalid_field(large.add_quote(with_freight(9_223_372_036)).unwrap_err()),
        ("product_unit_price", TOO_LARGE.to_string())
    );
}

#[test]
fn restoring_a_mark_of_a_quote_that_is_not_the_requests_fails() {
    let (request, _) = quoted();
    let restored = |quote_id: Uuid| {
        PurchaseRequest::restore(RestoredPurchaseRequest {
            approval_refused: false,
            id: request.id(),
            company_id: request.company_id(),
            task_id: None,
            number: request.number(),
            requested_on: request.requested_on(),
            item: request.item().to_string(),
            product_id: None,
            quantity: request.quantity().value(),
            unit: request.unit(),
            requested_by: request.requested_by().to_string(),
            notes: None,
            status: Quoting,
            quotes: request.quotes().to_vec(),
            mark: Some(Mark::new(quote_id, None, None, Utc::now())),
            choice: None,
            approval: None,
            bought: None,
            cancellation: None,
            expense: None,
            version: 3,
            created_at: request.created_at(),
        })
    };

    assert!(restored(request.quotes()[0].id()).is_ok());
    assert!(restored(Uuid::now_v7()).is_err());
}

#[test]
fn choosing_and_buying_take_the_total_of_the_quotes_own_quantity_and_freight() {
    let mut chosen = request();
    let own = quote("Loja A", 25_000, 0)
        .with_details(QuoteDetails {
            quantity: Some(Decimal::from(2)),
            freight: Some(8_000),
            ..QuoteDetails::default()
        })
        .unwrap();
    let id = own.id();
    chosen.add_quote(own).unwrap();
    assert_ne!(chosen.quantity().value(), Decimal::from(2));
    let mut bought = chosen.clone();

    chosen
        .choose(&pick(id, None), true, None, Utc::now())
        .unwrap();
    bought
        .buy(&purchase(pick(id, None)), false, None, today(), Utc::now())
        .unwrap();

    assert_eq!(chosen.choice().unwrap().amount(), 58_000);
    assert_eq!(bought.choice().unwrap().amount(), 58_000);
}

#[test]
fn a_refused_request_needs_approval_whatever_the_value() {
    let (mut request, [a, b, _]) = quoted();
    let by = Uuid::now_v7();
    request
        .choose(&pick(a, Some("Entrega")), true, None, Utc::now())
        .unwrap();
    assert!(request.amount_to_approve(&pick(b, None)).is_some());
    request.reject(None, by, Utc::now()).unwrap();
    assert_eq!(request.amount_to_approve(&pick(b, None)), None);
    request
        .choose(&pick(a, Some("Entrega")), true, None, Utc::now())
        .unwrap();
    request.undo_choice().unwrap();
    assert_eq!(request.status(), PurchaseRequestStatus::Quoting);
    assert_eq!(request.amount_to_approve(&pick(b, None)), None);
}
