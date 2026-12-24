pub mod company;
#[cfg(test)]
pub(crate) mod fixtures;
pub mod purchase_request;
pub mod quote;
pub mod settings;

use std::collections::HashMap;
use std::sync::Arc;

use chrono::{NaiveDate, Utc};
use serde_json::{Value, json};
use shared_kernel::{Actor, CallerKind, RepositoryError, UseCaseError};
use uuid::Uuid;

use crate::application::ports::company_directory::CompanyDirectory;
use crate::application::ports::member_directory::MemberDirectory;
use crate::application::ports::product_catalog::ProductCatalog;
use crate::application::repositories::traits::purchase_request_repository::PurchaseRequestRepository;
use crate::application::repositories::traits::settings_repository::SettingsRepository;
use crate::enterprise::entities::purchase_request::{PRODUCT_IS_GRAIN, PurchaseRequest, rule};
use crate::enterprise::value_objects::calendar::date_of;

#[derive(Clone)]
pub struct Repositories {
    pub requests: Arc<dyn PurchaseRequestRepository>,
    pub settings: Arc<dyn SettingsRepository>,
}

#[derive(Clone)]
pub struct Ports {
    pub products: Arc<dyn ProductCatalog>,
    pub members: Arc<dyn MemberDirectory>,
    pub companies: Arc<dyn CompanyDirectory>,
}

#[derive(Debug, Clone, Default)]
pub struct Labels {
    products: HashMap<Uuid, String>,
    users: HashMap<Uuid, String>,
    prices: bool,
}

impl Labels {
    pub fn product(&self, id: Uuid) -> Option<&str> {
        self.products.get(&id).map(String::as_str)
    }

    pub fn user(&self, id: Uuid) -> Option<&str> {
        self.users.get(&id).map(String::as_str)
    }

    pub fn shows_prices(&self) -> bool {
        self.prices
    }
}

pub fn today() -> NaiveDate {
    date_of(Utc::now())
}

pub fn require_system(actor: &Actor) -> Result<(), UseCaseError> {
    match actor.caller().kind() {
        CallerKind::System => Ok(()),
        _ => Err(UseCaseError::Forbidden("system")),
    }
}

pub async fn find_request(
    repositories: &Repositories,
    actor: &Actor,
    id: Uuid,
) -> Result<PurchaseRequest, UseCaseError> {
    repositories
        .requests
        .find(actor.company_id(), id)
        .await?
        .ok_or(UseCaseError::NotFound("purchase_request"))
}

pub async fn find_for_change(
    repositories: &Repositories,
    actor: &Actor,
    id: Uuid,
    version: Option<i64>,
) -> Result<PurchaseRequest, UseCaseError> {
    let request = find_request(repositories, actor, id).await?;
    if version.is_some_and(|version| version != request.version()) {
        return Err(RepositoryError::Conflict("procurement.purchase_requests".to_string()).into());
    }
    Ok(request)
}

pub async fn find_for_quoting(
    repositories: &Repositories,
    actor: &Actor,
    permission: &'static str,
    id: Uuid,
    version: Option<i64>,
) -> Result<PurchaseRequest, UseCaseError> {
    actor.require(permission)?;
    find_for_change(repositories, actor, id, version).await
}

pub fn quote_known(request: &PurchaseRequest, quote_id: Option<Uuid>) -> Result<(), UseCaseError> {
    match quote_id {
        Some(id) if request.quote(id).is_none() => Err(UseCaseError::NotFound("quote")),
        _ => Ok(()),
    }
}

pub async fn check_product(
    ports: &Ports,
    company_id: Uuid,
    product_id: Uuid,
) -> Result<(), UseCaseError> {
    let product = ports
        .products
        .find(company_id, &[product_id])
        .await?
        .into_iter()
        .find(|product| product.id == product_id)
        .ok_or(UseCaseError::NotFound("product"))?;
    if product.is_grain() {
        return Err(rule(PRODUCT_IS_GRAIN).into());
    }
    Ok(())
}

pub async fn labels(
    ports: &Ports,
    actor: &Actor,
    requests: &[&PurchaseRequest],
) -> Result<Labels, UseCaseError> {
    let prices = actor.has("quote:read");
    let mut product_ids: Vec<Uuid> = requests
        .iter()
        .filter_map(|request| request.product_id())
        .collect();
    product_ids.sort();
    product_ids.dedup();
    let products = if product_ids.is_empty() {
        HashMap::new()
    } else {
        ports
            .products
            .find(actor.company_id(), &product_ids)
            .await?
            .into_iter()
            .map(|product| (product.id, product.name))
            .collect()
    };
    let mut user_ids: Vec<Uuid> = if prices {
        requests
            .iter()
            .flat_map(|request| {
                request
                    .choice()
                    .and_then(|choice| choice.chosen_by())
                    .into_iter()
                    .chain(request.approval().map(|approval| approval.decided_by()))
                    .chain(request.mark().and_then(|mark| mark.marked_by()))
            })
            .collect()
    } else {
        Vec::new()
    };
    user_ids.sort();
    user_ids.dedup();
    let users = if user_ids.is_empty() {
        HashMap::new()
    } else {
        ports.members.names(&user_ids).await?
    };
    Ok(Labels {
        products,
        users,
        prices,
    })
}

pub fn request_json(request: &PurchaseRequest) -> Value {
    json!({
        "id": request.id(),
        "number": request.number().to_string(),
        "requested_on": request.requested_on(),
        "item": request.item(),
        "product_id": request.product_id(),
        "quantity": request.quantity().value().to_string(),
        "unit": request.unit().as_str(),
        "requested_by": request.requested_by(),
        "notes": request.notes(),
        "status": request.status().as_str(),
        "quotes": request.quotes().iter().map(|quote| json!({
            "id": quote.id(),
            "store_name": quote.store_name(),
            "product_unit_price": quote.product_unit_price(),
            "service_unit_price": quote.service_unit_price(),
            "link": quote.link(),
            "model": quote.model(),
            "quantity": quote.quantity().map(|quantity| quantity.value().to_string()),
            "freight": quote.freight(),
            "notes": quote.notes(),
        })).collect::<Vec<_>>(),
        "mark": request.mark().map(|mark| json!({
            "quote_id": mark.quote_id(),
            "reason": mark.reason(),
            "marked_by": mark.marked_by(),
            "marked_at": mark.marked_at(),
        })),
        "choice": request.choice().map(|choice| json!({
            "quote_id": choice.quote_id(),
            "store_name": choice.store_name(),
            "amount": choice.amount(),
            "reason": choice.reason(),
            "chosen_by": choice.chosen_by(),
            "chosen_at": choice.chosen_at(),
        })),
        "approval": request.approval().map(|approval| json!({
            "decision": approval.decision().as_str(),
            "quote_id": approval.quote_id(),
            "store_name": approval.store_name(),
            "amount": approval.amount(),
            "note": approval.note(),
            "decided_by": approval.decided_by(),
            "decided_at": approval.decided_at(),
        })),
        "bought": request.bought().map(|bought| json!({
            "bought_on": bought.bought_on(),
            "bought_by": bought.bought_by(),
        })),
        "cancellation": request.cancellation().map(|cancellation| json!({
            "reason": cancellation.reason(),
            "canceled_at": cancellation.canceled_at(),
        })),
        "expense": request.expense().map(|expense| json!({
            "origin": expense.origin().as_str(),
            "origin_id": expense.origin_id(),
            "amount": expense.amount(),
            "recorded": expense.recorded(),
            "changed_at": expense.changed_at(),
        })),
    })
}

fn personal_paths(request: &PurchaseRequest) -> Vec<String> {
    let mut paths = vec!["/item".to_string(), "/requested_by".to_string()];
    if request.notes().is_some() {
        paths.push("/notes".to_string());
    }
    for (index, quote) in request.quotes().iter().enumerate() {
        paths.push(format!("/quotes/{index}/store_name"));
        for (field, value) in [
            ("link", quote.link()),
            ("model", quote.model()),
            ("notes", quote.notes()),
        ] {
            if value.is_some() {
                paths.push(format!("/quotes/{index}/{field}"));
            }
        }
    }
    if request.mark().is_some_and(|mark| mark.reason().is_some()) {
        paths.push("/mark/reason".to_string());
    }
    if let Some(choice) = request.choice() {
        paths.push("/choice/store_name".to_string());
        if choice.reason().is_some() {
            paths.push("/choice/reason".to_string());
        }
    }
    if let Some(approval) = request.approval() {
        paths.push("/approval/store_name".to_string());
        if approval.note().is_some() {
            paths.push("/approval/note".to_string());
        }
    }
    if request.bought().is_some() {
        paths.push("/bought/bought_by".to_string());
    }
    if request.cancellation().is_some() {
        paths.push("/cancellation/reason".to_string());
    }
    paths
}

pub fn personal_fields(states: &[&PurchaseRequest]) -> Vec<String> {
    let mut paths: Vec<String> = states
        .iter()
        .flat_map(|request| personal_paths(request))
        .collect();
    paths.sort();
    paths.dedup();
    paths
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::fixtures::Kit;

    #[tokio::test]
    async fn the_personal_fields_cover_every_typed_text_present() {
        let kit = Kit::new();
        let request = kit.bought_with_reason().await;

        let paths = personal_fields(&[&request]);

        assert_eq!(
            paths,
            [
                "/bought/bought_by",
                "/choice/reason",
                "/choice/store_name",
                "/item",
                "/notes",
                "/quotes/0/store_name",
                "/quotes/1/store_name",
                "/quotes/2/store_name",
                "/requested_by",
            ]
        );
        let json = request_json(&request);
        for path in paths {
            assert!(json.pointer(&path).is_some_and(Value::is_string), "{path}");
        }
    }

    #[tokio::test]
    async fn a_caller_without_quote_read_gets_no_prices() {
        let kit = Kit::new();
        let request = kit.bought_with_reason().await;

        let hidden = labels(
            &kit.ports,
            &kit.member(&["purchase_request:read"]),
            &[&request],
        )
        .await
        .unwrap();
        let shown = labels(&kit.ports, &kit.owner(), &[&request]).await.unwrap();

        assert!(!hidden.shows_prices());
        assert!(shown.shows_prices());
    }

    #[tokio::test]
    async fn every_change_is_audited_with_its_action_entity_before_after_and_personal_fields() {
        use crate::application::usecases::purchase_request::approve::{
            ApprovePurchaseRequestRequest, ApprovePurchaseRequestUseCase,
        };
        use crate::application::usecases::purchase_request::buy::{
            BuyPurchaseRequestRequest, BuyPurchaseRequestUseCase,
        };
        use crate::application::usecases::purchase_request::cancel::{
            CancelPurchaseRequestRequest, CancelPurchaseRequestUseCase,
        };
        use crate::application::usecases::purchase_request::choose::{
            ChoosePurchaseRequestRequest, ChoosePurchaseRequestUseCase,
        };
        use crate::application::usecases::purchase_request::register::{
            RegisterPurchaseRequestRequest, RegisterPurchaseRequestUseCase,
        };
        use crate::application::usecases::purchase_request::undo_buy::{
            UndoBuyRequest, UndoBuyUseCase,
        };
        use crate::application::usecases::purchase_request::undo_choice::{
            UndoChoiceRequest, UndoChoiceUseCase,
        };
        use crate::application::usecases::purchase_request::update::{
            UpdatePurchaseRequestRequest, UpdatePurchaseRequestUseCase,
        };
        use crate::application::usecases::quote::register::{
            RegisterQuoteRequest, RegisterQuoteUseCase,
        };
        use crate::application::usecases::quote::remove::{RemoveQuoteRequest, RemoveQuoteUseCase};
        use crate::application::usecases::quote::update::{UpdateQuoteRequest, UpdateQuoteUseCase};
        use crate::application::usecases::settings::update::{
            UpdateSettingsRequest, UpdateSettingsUseCase,
        };

        let kit = Kit::new();
        let ana = Uuid::now_v7();
        kit.members.approver(kit.company_id, kit.owner_id);
        kit.members.approver(kit.company_id, ana);
        let owner = kit.owner();
        let buyer = kit.user(ana, &["quote:update"]);
        let repositories = || kit.repositories.clone();
        let ports = || kit.ports.clone();

        let registered = RegisterPurchaseRequestUseCase::new(repositories(), ports())
            .handle(
                &owner,
                RegisterPurchaseRequestRequest {
                    requested_on: None,
                    item: Some("Cimento CP-II 50 kg".to_string()),
                    product_id: None,
                    quantity: Some(rust_decimal::Decimal::from(10)),
                    unit: Some("bag".to_string()),
                    requested_by: Some("Zé (oficina)".to_string()),
                    notes: Some("Para a obra".to_string()),
                    quote: None,
                },
            )
            .await
            .unwrap()
            .data;
        let id = registered.id();
        let quote = |store: &str, price: i64| RegisterQuoteRequest {
            request_id: id,
            version: None,
            store_name: Some(store.to_string()),
            product_unit_price: price,
            service_unit_price: 0,
            details: Default::default(),
        };
        let register_quote = RegisterQuoteUseCase::new(repositories(), ports());
        register_quote
            .handle(&owner, quote("Loja A", 3_800))
            .await
            .unwrap();
        let quoted = register_quote
            .handle(&owner, quote("Loja B", 4_100))
            .await
            .unwrap()
            .data;
        let (a, b) = (quoted.quotes()[0].id(), quoted.quotes()[1].id());
        UpdateQuoteUseCase::new(repositories(), ports())
            .handle(
                &owner,
                UpdateQuoteRequest {
                    request_id: id,
                    quote_id: b,
                    version: None,
                    store_name: None,
                    product_unit_price: Some(4_000),
                    service_unit_price: None,
                    link: None,
                    model: None,
                    quantity: None,
                    freight: None,
                    notes: None,
                },
            )
            .await
            .unwrap();
        RemoveQuoteUseCase::new(repositories(), ports())
            .handle(
                &owner,
                RemoveQuoteRequest {
                    request_id: id,
                    quote_id: b,
                    version: None,
                },
            )
            .await
            .unwrap();
        UpdateSettingsUseCase::new(repositories())
            .handle(
                &owner,
                UpdateSettingsRequest {
                    approval_required: Some(true),
                },
            )
            .await
            .unwrap();
        UpdatePurchaseRequestUseCase::new(repositories(), ports())
            .handle(
                &owner,
                UpdatePurchaseRequestRequest {
                    id,
                    version: None,
                    requested_on: None,
                    item: None,
                    product_id: None,
                    quantity: None,
                    unit: None,
                    requested_by: Some("Marquinho".to_string()),
                    notes: None,
                    bought_on: None,
                    bought_by: None,
                },
            )
            .await
            .unwrap();
        let choose = ChoosePurchaseRequestUseCase::new(repositories(), ports());
        let choice = || ChoosePurchaseRequestRequest {
            id,
            version: None,
            quote_id: Some(a),
            store_name: None,
            amount: None,
            reason: None,
        };
        choose.handle(&buyer, choice()).await.unwrap();
        UndoChoiceUseCase::new(repositories(), ports())
            .handle(&buyer, UndoChoiceRequest { id, version: None })
            .await
            .unwrap();
        choose.handle(&buyer, choice()).await.unwrap();
        ApprovePurchaseRequestUseCase::new(repositories(), ports())
            .handle(
                &owner,
                ApprovePurchaseRequestRequest {
                    id,
                    version: None,
                    note: Some("Pode comprar".to_string()),
                },
            )
            .await
            .unwrap();
        BuyPurchaseRequestUseCase::new(repositories(), ports())
            .handle(
                &buyer,
                BuyPurchaseRequestRequest {
                    id,
                    version: None,
                    quote_id: None,
                    store_name: None,
                    amount: None,
                    reason: None,
                    bought_on: None,
                    bought_by: Some("Ana".to_string()),
                },
            )
            .await
            .unwrap();
        UndoBuyUseCase::new(repositories(), ports())
            .handle(&buyer, UndoBuyRequest { id, version: None })
            .await
            .unwrap();
        CancelPurchaseRequestUseCase::new(repositories(), ports())
            .handle(
                &owner,
                CancelPurchaseRequestRequest {
                    id,
                    version: None,
                    reason: Some("Não precisa mais".to_string()),
                },
            )
            .await
            .unwrap();

        let actions = kit.store.actions();
        let names: Vec<&str> = actions
            .iter()
            .map(|action| action.action.as_str())
            .collect();
        assert_eq!(
            names,
            [
                "procurement.purchase_request.register",
                "procurement.quote.register",
                "procurement.quote.register",
                "procurement.quote.update",
                "procurement.quote.remove",
                "procurement.settings.update",
                "procurement.purchase_request.update",
                "procurement.purchase_request.choose",
                "procurement.purchase_request.undo_choice",
                "procurement.purchase_request.choose",
                "procurement.purchase_request.approve",
                "procurement.purchase_request.buy",
                "procurement.purchase_request.undo_buy",
                "procurement.purchase_request.cancel",
            ]
        );
        for action in &actions {
            assert_eq!(action.company_id, Some(kit.company_id), "{}", action.action);
            assert!(action.subject_ids.is_empty(), "{}", action.action);
            assert!(action.after.is_some(), "{}", action.action);
            assert_eq!(
                action.before.is_none(),
                action.action == "procurement.purchase_request.register",
                "{}",
                action.action
            );
            let (entity, entity_id) = match action.action.split('.').nth(1).unwrap() {
                "quote" => ("quote", None),
                "settings" => ("settings", Some(kit.company_id)),
                _ => ("purchase_request", Some(id)),
            };
            assert_eq!(action.entity, entity, "{}", action.action);
            if let Some(entity_id) = entity_id {
                assert_eq!(action.entity_id, entity_id, "{}", action.action);
            }
            for path in &action.personal_fields {
                let found = [action.before.as_ref(), action.after.as_ref()]
                    .into_iter()
                    .flatten()
                    .any(|state| state.pointer(path).is_some_and(Value::is_string));
                assert!(found, "{}: {path}", action.action);
            }
        }
        assert!(actions[0].personal_fields.contains(&"/notes".to_string()));
        assert!(
            actions[1]
                .personal_fields
                .contains(&"/quotes/0/store_name".to_string())
        );
        assert!(
            actions[10]
                .personal_fields
                .contains(&"/approval/note".to_string())
        );
        assert!(
            actions[11]
                .personal_fields
                .contains(&"/bought/bought_by".to_string())
        );
        assert!(
            actions[13]
                .personal_fields
                .contains(&"/cancellation/reason".to_string())
        );
        assert_eq!(actions[5].entity_id, kit.company_id);
        assert_eq!(
            actions[5].before.as_ref().unwrap()["approval_required"],
            false
        );
        assert_eq!(
            actions[5].after.as_ref().unwrap()["approval_required"],
            true
        );
        assert!(actions[5].personal_fields.is_empty());

        let events = kit.store.events();
        let types: Vec<&str> = events
            .iter()
            .map(|event| event.event_type.as_str())
            .collect();
        assert_eq!(
            types,
            [
                "PurchaseApprovalRequested",
                "PurchaseApprovalRequested",
                "PurchaseApprovalDecided",
            ]
        );
    }
}
