use std::collections::BTreeSet;

use chrono::Utc;
use rust_decimal::Decimal;
use shared_kernel::{Actor, AssistantReach, DomainError, RepositoryError, UseCaseError};
use uuid::Uuid;

use super::fixtures::{Kit, year};
use super::purchase_request::buy::{BuyPurchaseRequestRequest, BuyPurchaseRequestUseCase};
use super::purchase_request::cancel::{CancelPurchaseRequestRequest, CancelPurchaseRequestUseCase};
use super::purchase_request::choose::{ChoosePurchaseRequestRequest, ChoosePurchaseRequestUseCase};
use super::purchase_request::get::{
    GetPurchaseRequestRequest, GetPurchaseRequestResponse, GetPurchaseRequestUseCase,
};
use super::purchase_request::list::{
    ListPurchaseRequestsRequest, ListPurchaseRequestsResponse, ListPurchaseRequestsUseCase,
};
use super::purchase_request::mark::{MarkQuoteRequest, MarkQuoteUseCase};
use super::purchase_request::register::{
    FirstQuote, RegisterPurchaseRequestRequest, RegisterPurchaseRequestResponse,
    RegisterPurchaseRequestUseCase,
};
use super::purchase_request::unmark::{UnmarkQuoteRequest, UnmarkQuoteUseCase};
use super::purchase_request::update::{UpdatePurchaseRequestRequest, UpdatePurchaseRequestUseCase};
use super::quote::register::{RegisterQuoteRequest, RegisterQuoteUseCase};
use super::quote::remove::{RemoveQuoteRequest, RemoveQuoteUseCase};
use super::quote::store_names::{StoreNamesRequest, StoreNamesUseCase};
use super::quote::update::{UpdateQuoteRequest, UpdateQuoteUseCase};
use crate::enterprise::entities::purchase_request::PurchaseRequest;
use crate::enterprise::entities::quote::Quote;

const OPENED: [&str; 7] = [
    "purchase_request:read",
    "purchase_request:read",
    "purchase_request:create",
    "quote:create",
    "quote:update",
    "quote:update",
    "quote:update",
];

fn first_quote() -> FirstQuote {
    FirstQuote {
        store_name: Some("Loja A".to_string()),
        product_unit_price: 25_000,
        service_unit_price: 0,
        details: Default::default(),
    }
}

async fn register(
    kit: &Kit,
    actor: &Actor,
    task_id: Option<Uuid>,
    quote: Option<FirstQuote>,
) -> Result<RegisterPurchaseRequestResponse, UseCaseError> {
    RegisterPurchaseRequestUseCase::new(kit.repositories.clone(), kit.ports.clone())
        .handle(
            actor,
            RegisterPurchaseRequestRequest {
                task_id,
                requested_on: None,
                item: Some("Câmera externa".to_string()),
                product_id: None,
                quantity: Some(Decimal::from(8)),
                unit: Some("unit".to_string()),
                requested_by: Some("João".to_string()),
                notes: None,
                quote,
                retry: None,
            },
        )
        .await
}

async fn get(
    kit: &Kit,
    actor: &Actor,
    id: Uuid,
) -> Result<GetPurchaseRequestResponse, UseCaseError> {
    GetPurchaseRequestUseCase::new(kit.repositories.clone(), kit.ports.clone())
        .handle(actor, GetPurchaseRequestRequest { id })
        .await
}

async fn list(
    kit: &Kit,
    actor: &Actor,
    task_id: Option<Uuid>,
) -> Result<ListPurchaseRequestsResponse, UseCaseError> {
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
}

async fn quote(
    kit: &Kit,
    actor: &Actor,
    request_id: Uuid,
    version: Option<i64>,
) -> Result<PurchaseRequest, UseCaseError> {
    RegisterQuoteUseCase::new(kit.repositories.clone(), kit.ports.clone())
        .handle(
            actor,
            RegisterQuoteRequest {
                request_id,
                version,
                store_name: Some("Loja C".to_string()),
                product_unit_price: 26_000,
                service_unit_price: 0,
                details: Default::default(),
                retry: None,
            },
        )
        .await
        .map(|response| response.data)
}

async fn reprice(
    kit: &Kit,
    actor: &Actor,
    request_id: Uuid,
    quote_id: Uuid,
) -> Result<PurchaseRequest, UseCaseError> {
    UpdateQuoteUseCase::new(kit.repositories.clone(), kit.ports.clone())
        .handle(
            actor,
            UpdateQuoteRequest {
                request_id,
                quote_id,
                version: None,
                store_name: None,
                product_unit_price: Some(24_000),
                service_unit_price: None,
                link: None,
                model: None,
                quantity: None,
                freight: None,
                notes: None,
            },
        )
        .await
        .map(|response| response.data)
}

async fn mark(
    kit: &Kit,
    actor: &Actor,
    id: Uuid,
    quote_id: Uuid,
) -> Result<PurchaseRequest, UseCaseError> {
    MarkQuoteUseCase::new(kit.repositories.clone(), kit.ports.clone())
        .handle(
            actor,
            MarkQuoteRequest {
                id,
                version: None,
                quote_id,
                reason: None,
            },
        )
        .await
        .map(|response| response.data)
}

async fn unmark(kit: &Kit, actor: &Actor, id: Uuid) -> Result<PurchaseRequest, UseCaseError> {
    UnmarkQuoteUseCase::new(kit.repositories.clone(), kit.ports.clone())
        .handle(actor, UnmarkQuoteRequest { id, version: None })
        .await
        .map(|response| response.data)
}

async fn choose(
    kit: &Kit,
    actor: &Actor,
    id: Uuid,
    quote_id: Uuid,
    version: Option<i64>,
) -> Result<PurchaseRequest, UseCaseError> {
    ChoosePurchaseRequestUseCase::new(kit.repositories.clone(), kit.ports.clone())
        .handle(
            actor,
            ChoosePurchaseRequestRequest {
                id,
                version,
                quote_id: Some(quote_id),
                store_name: None,
                amount: None,
                reason: None,
            },
        )
        .await
        .map(|response| response.data)
}

async fn buy(
    kit: &Kit,
    actor: &Actor,
    id: Uuid,
    quote_id: Uuid,
    version: Option<i64>,
) -> Result<PurchaseRequest, UseCaseError> {
    BuyPurchaseRequestUseCase::new(kit.repositories.clone(), kit.ports.clone())
        .handle(
            actor,
            BuyPurchaseRequestRequest {
                id,
                version,
                quote_id: Some(quote_id),
                store_name: None,
                amount: None,
                reason: None,
                bought_on: None,
                bought_by: Some("Marquinho".to_string()),
            },
        )
        .await
        .map(|response| response.data)
}

async fn refusals(
    kit: &Kit,
    actor: &Actor,
    task_id: Uuid,
    request_id: Uuid,
    quote_id: Uuid,
) -> [Option<&'static str>; 7] {
    fn permission<T>(result: Result<T, UseCaseError>) -> Option<&'static str> {
        match result {
            Ok(_) => None,
            Err(UseCaseError::Forbidden(permission)) => Some(permission),
            Err(other) => panic!("expected a 403, got {other:?}"),
        }
    }
    [
        permission(get(kit, actor, request_id).await),
        permission(list(kit, actor, Some(task_id)).await),
        permission(register(kit, actor, Some(task_id), Some(first_quote())).await),
        permission(quote(kit, actor, request_id, None).await),
        permission(reprice(kit, actor, request_id, quote_id).await),
        permission(mark(kit, actor, request_id, quote_id).await),
        permission(unmark(kit, actor, request_id).await),
    ]
}

fn scope(permissions: &[&str]) -> AssistantReach {
    AssistantReach::Only(permissions.iter().map(|code| code.to_string()).collect())
}

fn rule_code<T>(result: Result<T, UseCaseError>) -> &'static str {
    match result {
        Err(UseCaseError::Domain(DomainError::Rule { code, .. })) => code,
        Err(other) => panic!("expected a rule, got {other:?}"),
        Ok(_) => panic!("expected a rule, got an answer"),
    }
}

#[tokio::test]
async fn a_responsible_reads_and_quotes_the_requests_of_his_task_without_permissions() {
    let kit = Kit::new();
    let (joao, task_id) = kit.own_task();
    let actor = kit.user(joao, &[]);

    let registered = register(&kit, &actor, Some(task_id), Some(first_quote()))
        .await
        .unwrap();
    let id = registered.data.id();
    let first = registered.data.quotes()[0].id();
    assert_eq!(registered.data.task_id(), Some(task_id));
    assert!(registered.labels.shows_prices(&registered.data));
    let task = registered.labels.task(task_id).unwrap();
    assert_eq!(
        (task.number(), task.title()),
        (1, Some("Cotação das câmeras"))
    );

    let quoted = quote(&kit, &actor, id, Some(0)).await.unwrap();
    assert_eq!(quoted.quotes().len(), 2);
    let repriced = reprice(&kit, &actor, id, first).await.unwrap();
    assert_eq!(repriced.quotes()[0].product_unit_price(), 24_000);
    let marked = mark(&kit, &actor, id, first).await.unwrap();
    assert_eq!(marked.mark().unwrap().marked_by(), Some(joao));
    let read = get(&kit, &actor, id).await.unwrap();
    assert!(read.labels.shows_prices(&read.data));
    let listed = list(&kit, &actor, Some(task_id)).await.unwrap();
    assert_eq!(listed.meta.total, 1);
    assert!(listed.labels.shows_prices(&listed.data[0]));
    assert!(unmark(&kit, &actor, id).await.unwrap().mark().is_none());
    assert_eq!(
        kit.store.actions()[0].after.as_ref().unwrap()["task_id"],
        task_id.to_string()
    );
}

#[tokio::test]
async fn a_responsible_without_permissions_does_nothing_else() {
    let kit = Kit::new();
    let (joao, task_id) = kit.own_task();
    let actor = kit.user(joao, &[]);
    let (request, [a, _]) = kit.quoted_of(task_id, 1);
    let id = request.id();
    let version = Some(request.version());
    let (repositories, ports) = (kit.repositories.clone(), kit.ports.clone());

    let refused = [
        list(&kit, &actor, None).await.err(),
        choose(&kit, &actor, id, a, version).await.err(),
        buy(&kit, &actor, id, a, version).await.err(),
        RemoveQuoteUseCase::new(
            repositories.clone(),
            ports.clone(),
            std::sync::Arc::new(shared_kernel::storage::InMemoryFileStorage::default()),
        )
        .handle(
            &actor,
            RemoveQuoteRequest {
                request_id: id,
                quote_id: a,
                version,
            },
        )
        .await
        .err(),
        CancelPurchaseRequestUseCase::new(repositories.clone(), ports.clone())
            .handle(
                &actor,
                CancelPurchaseRequestRequest {
                    id,
                    version,
                    reason: Some("Não precisa".to_string()),
                },
            )
            .await
            .err(),
        UpdatePurchaseRequestUseCase::new(repositories.clone(), ports)
            .handle(
                &actor,
                UpdatePurchaseRequestRequest {
                    id,
                    version,
                    requested_on: None,
                    item: Some("Outra".to_string()),
                    product_id: None,
                    quantity: None,
                    unit: None,
                    requested_by: None,
                    notes: None,
                    bought_on: None,
                    bought_by: None,
                },
            )
            .await
            .err(),
        StoreNamesUseCase::new(repositories)
            .handle(&actor, StoreNamesRequest { search: None })
            .await
            .err(),
        register(&kit, &actor, None, Some(first_quote()))
            .await
            .err(),
    ];

    let permissions: Vec<&str> = refused
        .into_iter()
        .map(|error| match error {
            Some(UseCaseError::Forbidden(permission)) => permission,
            other => panic!("expected a 403, got {other:?}"),
        })
        .collect();
    assert_eq!(
        permissions,
        [
            "purchase_request:read",
            "quote:update",
            "quote:update",
            "quote:delete",
            "purchase_request:delete",
            "purchase_request:update",
            "quote:read",
            "purchase_request:create",
        ]
    );
    assert!(kit.store.actions().is_empty());
}

#[tokio::test]
async fn whoever_is_not_a_responsible_now_is_refused_as_for_an_unknown_request() {
    let kit = Kit::new();
    let (joao, task_id) = kit.own_task();
    let (request, [a, _]) = kit.quoted_of(task_id, 1);
    let bia = Uuid::now_v7();
    let other_task = kit.tasks.task(kit.company_id, "Trocar a lona");
    kit.tasks.give(other_task, bia);
    let elsewhere = Actor::user(None, joao, Uuid::now_v7(), false, BTreeSet::new());
    let key = kit.integration(&[]);
    let all = OPENED.map(Some);

    for actor in [kit.user(bia, &[]), elsewhere, key] {
        assert_eq!(
            refusals(&kit, &actor, task_id, request.id(), a).await,
            all,
            "{actor:?}"
        );
        assert_eq!(
            refusals(&kit, &actor, Uuid::now_v7(), Uuid::now_v7(), a).await,
            all,
            "{actor:?}"
        );
    }

    let joao_here = kit.user(joao, &[]);
    assert!(get(&kit, &joao_here, request.id()).await.is_ok());
    kit.tasks.take(task_id, joao);
    assert_eq!(
        refusals(&kit, &joao_here, task_id, request.id(), a).await,
        all
    );
    assert!(kit.store.actions().is_empty());
}

#[tokio::test]
async fn a_request_without_a_task_opens_to_no_responsible() {
    let kit = Kit::new();
    let (joao, _) = kit.own_task();
    let (request, _) = kit.quoted();

    for id in [request.id(), Uuid::now_v7()] {
        assert!(matches!(
            get(&kit, &kit.user(joao, &[]), id).await,
            Err(UseCaseError::Forbidden("purchase_request:read"))
        ));
    }
}

#[tokio::test]
async fn a_quote_of_another_request_is_not_found_under_his_own() {
    let kit = Kit::new();
    let (joao, task_id) = kit.own_task();
    let actor = kit.user(joao, &[]);
    let (own, _) = kit.quoted_of(task_id, 1);
    let other_task = kit.tasks.task(kit.company_id, "Trocar a lona");
    let (_, [foreign, _]) = kit.quoted_of(other_task, 2);

    for result in [
        reprice(&kit, &actor, own.id(), foreign).await,
        mark(&kit, &actor, own.id(), foreign).await,
    ] {
        assert!(matches!(result, Err(UseCaseError::NotFound("quote"))));
    }
    assert!(kit.store.actions().is_empty());
}

#[tokio::test]
async fn the_right_comes_before_the_version_and_the_version_before_the_status() {
    let kit = Kit::new();
    let (joao, task_id) = kit.own_task();
    let mut request = kit.new_request_of(task_id, 1);
    request.cancel(Some("Não precisa"), Utc::now()).unwrap();
    kit.seed(&request);
    let stale = Some(request.version() + 1);
    let actor = kit.user(joao, &[]);

    assert!(matches!(
        quote(&kit, &kit.member(&[]), request.id(), stale).await,
        Err(UseCaseError::Forbidden("quote:create"))
    ));
    assert!(matches!(
        quote(&kit, &actor, request.id(), stale).await,
        Err(UseCaseError::Repository(RepositoryError::Conflict(_)))
    ));
    assert_eq!(
        rule_code(quote(&kit, &actor, request.id(), None).await),
        "purchase_request_canceled"
    );
}

#[tokio::test]
async fn the_general_list_shows_prices_by_quote_read_alone() {
    let kit = Kit::new();
    let (joao, task_id) = kit.own_task();
    kit.quoted_of(task_id, 1);
    let actor = kit.user(joao, &["purchase_request:read"]);

    let general = list(&kit, &actor, None).await.unwrap();
    let of_task = list(&kit, &actor, Some(task_id)).await.unwrap();

    assert!(!general.labels.shows_prices(&general.data[0]));
    assert_eq!(
        general.labels.task(task_id).unwrap().title(),
        Some("Cotação das câmeras")
    );
    assert!(of_task.labels.shows_prices(&of_task.data[0]));
}

#[tokio::test]
async fn prices_are_decided_per_request() {
    let kit = Kit::new();
    let (joao, task_id) = kit.own_task();
    let other_task = kit.tasks.task(kit.company_id, "Trocar a lona");
    let (own, _) = kit.quoted_of(task_id, 1);
    let (other, _) = kit.quoted_of(other_task, 2);
    let (loose, _) = kit.quoted();

    let labels = super::labels(
        &kit.ports,
        &kit.user(joao, &["purchase_request:read"]),
        &[&own, &other, &loose],
    )
    .await
    .unwrap();

    assert!(labels.shows_prices(&own));
    assert!(!labels.shows_prices(&other));
    assert!(!labels.shows_prices(&loose));
    assert!(labels.task(task_id).unwrap().title().is_some());
    let hidden = labels.task(other_task).unwrap();
    assert_eq!((hidden.number(), hidden.title()), (2, None));
}

#[tokio::test]
async fn a_read_connection_of_a_responsible_reads_with_prices_and_writes_nothing() {
    let kit = Kit::new();
    let (joao, task_id) = kit.own_task();
    let (request, [a, _]) = kit.quoted_of(task_id, 1);
    let read = scope(&["purchase_request:read", "quote:read", "task:read"]);
    let actor = kit.assistant(joao, &[], read);

    let refused = refusals(&kit, &actor, task_id, request.id(), a).await;

    let mut expected = OPENED.map(Some);
    expected[0] = None;
    expected[1] = None;
    assert_eq!(refused, expected);
    let shown = get(&kit, &actor, request.id()).await.unwrap();
    assert!(shown.labels.shows_prices(&shown.data));
    assert!(shown.labels.task(task_id).unwrap().title().is_some());
    assert!(kit.store.actions().is_empty());
}

#[tokio::test]
async fn a_scope_without_quote_read_reads_the_task_requests_without_prices() {
    let kit = Kit::new();
    let (joao, task_id) = kit.own_task();
    let (request, _) = kit.quoted_of(task_id, 1);
    let actor = kit.assistant(joao, &[], scope(&["purchase_request:read"]));

    let read = get(&kit, &actor, request.id()).await.unwrap();
    let listed = list(&kit, &actor, Some(task_id)).await.unwrap();

    assert!(!read.labels.shows_prices(&read.data));
    assert_eq!(read.labels.task(task_id).unwrap().title(), None);
    assert!(!listed.labels.shows_prices(&listed.data[0]));
}

#[tokio::test]
async fn a_first_quote_needs_both_permissions_in_the_scope() {
    let kit = Kit::new();
    let (joao, task_id) = kit.own_task();
    let actor = kit.assistant(
        joao,
        &["purchase_request:create"],
        scope(&["purchase_request:create", "task:read"]),
    );

    assert!(matches!(
        register(&kit, &actor, Some(task_id), Some(first_quote())).await,
        Err(UseCaseError::Forbidden("quote:create"))
    ));
    assert!(register(&kit, &actor, Some(task_id), None).await.is_ok());
}

#[tokio::test]
async fn a_scope_without_task_read_links_nothing_by_the_right() {
    let kit = Kit::new();
    let (joao, task_id) = kit.own_task();
    let actor = kit.assistant(joao, &[], scope(&["purchase_request:create"]));

    assert!(matches!(
        register(&kit, &actor, Some(task_id), None).await,
        Err(UseCaseError::Forbidden("task:read"))
    ));
}

#[tokio::test]
async fn a_connection_that_follows_the_member_does_what_the_responsible_does() {
    let kit = Kit::new();
    let (joao, task_id) = kit.own_task();
    let (request, [a, _]) = kit.quoted_of(task_id, 1);
    let actor = kit.assistant(joao, &[], AssistantReach::Member);

    assert_eq!(
        refusals(&kit, &actor, task_id, request.id(), a).await,
        [None; 7]
    );
}

#[tokio::test]
async fn linking_needs_a_task_the_caller_can_open() {
    let kit = Kit::new();
    let (_, task_id) = kit.own_task();
    let foreign = kit.tasks.task(Uuid::now_v7(), "De outra companhia");
    let blind = kit.member(&["purchase_request:create"]);
    let reader = kit.member(&["purchase_request:create", "task:read"]);

    for id in [task_id, foreign, Uuid::now_v7()] {
        assert!(matches!(
            register(&kit, &blind, Some(id), None).await,
            Err(UseCaseError::Forbidden("task:read"))
        ));
    }
    for id in [foreign, Uuid::now_v7()] {
        assert!(matches!(
            register(&kit, &reader, Some(id), None).await,
            Err(UseCaseError::NotFound("task"))
        ));
    }
    assert!(kit.store.actions().is_empty());
    let linked = register(&kit, &reader, Some(task_id), None).await.unwrap();
    assert_eq!(linked.data.task_id(), Some(task_id));
}

#[tokio::test]
async fn by_the_right_alone_a_task_takes_twenty_requests_canceled_ones_included() {
    let kit = Kit::new();
    let (joao, task_id) = kit.own_task();
    for sequence in 1..=18 {
        kit.seed(&kit.new_request_of(task_id, sequence));
    }
    let mut canceled = kit.new_request_of(task_id, 19);
    canceled.cancel(Some("Não precisa"), Utc::now()).unwrap();
    kit.seed(&canceled);
    let actor = kit.user(joao, &[]);

    let twentieth = register(&kit, &actor, Some(task_id), None).await.unwrap();
    let refused = register(&kit, &actor, Some(task_id), Some(first_quote())).await;
    let with_permission = register(
        &kit,
        &kit.user(joao, &["purchase_request:create"]),
        Some(task_id),
        None,
    )
    .await
    .unwrap();

    assert_eq!(
        twentieth.data.number().to_string(),
        format!("020/{}", year())
    );
    assert_eq!(rule_code(refused), "task_request_limit");
    assert_eq!(with_permission.data.number().sequence(), 21);
}

#[tokio::test]
async fn by_the_right_alone_a_request_takes_thirty_quotes() {
    let kit = Kit::new();
    let (joao, task_id) = kit.own_task();
    let mut request = kit.new_request_of(task_id, 1);
    for store in 1..=29 {
        request
            .add_quote(Quote::new(Some(&format!("Loja {store}")), 1_000, 0, Utc::now()).unwrap())
            .unwrap();
    }
    kit.seed(&request);
    let actor = kit.user(joao, &[]);

    let thirtieth = quote(&kit, &actor, request.id(), None).await.unwrap();
    let refused = quote(&kit, &actor, request.id(), None).await;
    let with_permission = quote(&kit, &kit.user(joao, &["quote:create"]), request.id(), None)
        .await
        .unwrap();

    assert_eq!(thirtieth.quotes().len(), 30);
    assert_eq!(rule_code(refused), "request_quote_limit");
    assert_eq!(with_permission.quotes().len(), 31);
}

#[tokio::test]
async fn choosing_and_buying_on_a_request_of_a_task_need_the_version() {
    let kit = Kit::new();
    let (_, task_id) = kit.own_task();
    let (request, [a, _]) = kit.quoted_of(task_id, 1);
    let id = request.id();
    let buyer = kit.member(&["quote:update"]);
    let stale = Some(request.version() + 1);

    for result in [
        choose(&kit, &buyer, id, a, None).await,
        buy(&kit, &buyer, id, a, None).await,
    ] {
        assert!(matches!(
            result,
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "version",
                ..
            }))
        ));
    }
    for result in [
        choose(&kit, &buyer, id, a, stale).await,
        buy(&kit, &buyer, id, a, stale).await,
    ] {
        assert!(matches!(
            result,
            Err(UseCaseError::Repository(RepositoryError::Conflict(_)))
        ));
    }
    assert!(matches!(
        buy(&kit, &kit.member(&[]), id, a, None).await,
        Err(UseCaseError::Forbidden("quote:update"))
    ));
    assert!(kit.store.actions().is_empty());
    assert!(
        buy(&kit, &buyer, id, a, Some(request.version()))
            .await
            .is_ok()
    );
}

#[tokio::test]
async fn a_first_quote_without_quote_create_counts_against_the_limit() {
    let kit = Kit::new();
    let (joao, task_id) = kit.own_task();
    for sequence in 1..=20 {
        kit.seed(&kit.new_request_of(task_id, sequence));
    }
    let actor = kit.user(joao, &["purchase_request:create"]);

    let refused = register(&kit, &actor, Some(task_id), Some(first_quote())).await;

    assert_eq!(rule_code(refused), "task_request_limit");
}

#[tokio::test]
async fn a_responsible_with_quote_read_still_reads_the_title() {
    let kit = Kit::new();
    let (joao, task_id) = kit.own_task();
    let (request, _) = kit.quoted_of(task_id, 1);
    let actor = kit.user(joao, &["purchase_request:read", "quote:read"]);

    let read = get(&kit, &actor, request.id()).await.unwrap();

    assert!(read.labels.task(task_id).unwrap().title().is_some());
}
