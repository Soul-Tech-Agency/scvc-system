use shared_kernel::events::{EventEnvelope, PurchaseRequestExpenseChanged};
use shared_kernel::{Actor, RepositoryError, UseCaseError};
use uuid::Uuid;

use crate::application::ports::purchase_request_directory::PurchaseRequestInfo;
use crate::application::repositories::traits::unit_of_work::PURCHASE_REQUEST_HAS_EXPENSE;
use crate::application::usecases::{Ports, Repositories, invalid, rule};
use crate::enterprise::entities::category::Category;
use crate::enterprise::entities::input_purchase::InputPurchase;
use crate::enterprise::entities::title::Title;
use crate::enterprise::value_objects::title_origin::TitleOrigin;

const PAYROLL_REFUSED: &str =
    "Uma conta da folha de pagamento não pode ser a despesa de um pedido de compra.";

pub fn refuse_payroll(
    field: &'static str,
    purchase_request_id: Option<Uuid>,
    category: &Category,
) -> Result<(), UseCaseError> {
    if purchase_request_id.is_some() && category.is_payroll() {
        return Err(invalid(field, PAYROLL_REFUSED));
    }
    Ok(())
}

pub async fn named_by(
    repositories: &Repositories,
    title: &Title,
) -> Result<Option<Uuid>, UseCaseError> {
    let TitleOrigin::InputPurchase(id) = title.origin() else {
        return Ok(title.purchase_request_id());
    };
    Ok(repositories
        .input_purchases
        .find(title.company_id(), id)
        .await?
        .and_then(|purchase| purchase.purchase_request_id()))
}

pub async fn require_bought(
    ports: &Ports,
    company_id: Uuid,
    purchase_request_id: Option<Uuid>,
    purchase_request_version: Option<i64>,
) -> Result<Option<PurchaseRequestInfo>, UseCaseError> {
    let Some(id) = purchase_request_id else {
        return Ok(None);
    };
    let request = ports
        .purchase_requests
        .find(company_id, &[id])
        .await?
        .into_iter()
        .find(|request| request.id == id)
        .ok_or(UseCaseError::NotFound("purchase_request"))?;
    if !request.is_bought() {
        return Err(rule(
            "purchase_request_not_bought",
            &format!("O pedido {} ainda não foi comprado.", request.number),
        ));
    }
    if purchase_request_version.is_some_and(|version| version != request.version) {
        return Err(rule(
            "purchase_request_changed",
            "Atualize o pedido e tente de novo.",
        ));
    }
    Ok(Some(request))
}

pub fn has_expense_refusal(
    request: Option<&PurchaseRequestInfo>,
    error: UseCaseError,
) -> UseCaseError {
    match (request, &error) {
        (Some(request), UseCaseError::Repository(RepositoryError::Conflict(code)))
            if code == PURCHASE_REQUEST_HAS_EXPENSE =>
        {
            rule(
                "purchase_request_has_expense",
                &format!("O pedido {} já tem despesa lançada.", request.number),
            )
        }
        _ => error,
    }
}

pub fn input_purchase_changed(
    actor: &Actor,
    purchase: &InputPurchase,
    recorded: bool,
) -> Option<EventEnvelope> {
    changed(
        actor,
        purchase.purchase_request_id()?,
        "input_purchase",
        (purchase.id(), purchase.total()),
        recorded,
    )
}

pub fn title_changed(actor: &Actor, title: &Title, recorded: bool) -> Option<EventEnvelope> {
    changed(
        actor,
        title.purchase_request_id()?,
        "title",
        (title.id(), title.amount()),
        recorded,
    )
}

fn changed(
    actor: &Actor,
    purchase_request_id: Uuid,
    origin: &str,
    (origin_id, amount): (Uuid, i64),
    recorded: bool,
) -> Option<EventEnvelope> {
    Some(EventEnvelope::new(
        actor,
        &PurchaseRequestExpenseChanged {
            company_id: actor.company_id(),
            purchase_request_id,
            origin: origin.to_string(),
            origin_id,
            amount,
            recorded,
        },
    ))
}
