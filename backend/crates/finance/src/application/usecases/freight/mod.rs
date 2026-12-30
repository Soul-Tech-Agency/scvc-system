pub mod get;
pub mod list;
pub mod register;
pub mod remove;
pub mod update;

use chrono::NaiveDate;
use rust_decimal::Decimal;
use serde_json::json;
use shared_kernel::value_objects::capped_money;
use shared_kernel::{DomainError, UseCaseError};
use uuid::Uuid;

use crate::application::ports::ticket_directory::TicketInfo;
use crate::application::usecases::commercial::{GeneratedTitle, generated};
use crate::application::usecases::{LabelIds, Ports, Repositories, invalid, rule};
use crate::enterprise::entities::freight::{Freight, FreightPayment, measure_of_weight};
use crate::enterprise::entities::title::{InstallmentDraft, Title};
use crate::enterprise::value_objects::calendar::{date_of, format_date};
use crate::enterprise::value_objects::freight_method::FreightMethod;
use crate::enterprise::value_objects::title_kind::TitleKind;
use crate::enterprise::value_objects::title_origin::TitleOrigin;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PaymentInput {
    pub method: String,
    pub rate: i64,
    pub measure: Option<Decimal>,
    pub due_on: NaiveDate,
}

impl PaymentInput {
    pub fn payment(&self, ticket: Option<&TicketInfo>) -> Result<FreightPayment, DomainError> {
        let method = self.method.parse::<FreightMethod>()?;
        let measure = match (method, self.measure, ticket) {
            (FreightMethod::PerTon, None, Some(ticket)) => {
                Some(measure_of_weight(ticket.net_weight_kg))
            }
            (_, measure, _) => measure,
        };
        FreightPayment::new(
            method,
            capped_money("payment.rate", self.rate)?,
            measure,
            self.due_on,
        )
    }
}

pub async fn find_ticket(
    ports: &Ports,
    company_id: Uuid,
    ticket_id: Uuid,
) -> Result<TicketInfo, UseCaseError> {
    ports
        .tickets
        .find(company_id, &[ticket_id])
        .await?
        .into_iter()
        .find(|ticket| ticket.id == ticket_id)
        .ok_or(UseCaseError::NotFound("ticket"))
}

pub fn freight_title(freight: &Freight, category_id: Uuid) -> Result<Option<Title>, DomainError> {
    let Some(payment) = freight.payment() else {
        return Ok(None);
    };
    Ok(Some(generated(GeneratedTitle {
        company_id: freight.company_id(),
        kind: TitleKind::Payable,
        partner_id: freight.carrier_id(),
        description: &format!("Frete em {}", format_date(date_of(freight.created_at()))),
        category_id,
        origin: TitleOrigin::Freight(freight.id()),
        installments: vec![InstallmentDraft {
            due_on: payment.due_on(),
            amount: payment.value(),
        }],
    })?))
}

/// The freight of an input purchase is in the cost its items entered the stock with.
pub async fn refuse_purchase_freight(
    repositories: &Repositories,
    freight: &Freight,
) -> Result<(), UseCaseError> {
    if repositories
        .input_purchases
        .has_freight(freight.company_id(), freight.id())
        .await?
    {
        return Err(rule(
            "freight_of_input_purchase",
            "Este frete já entrou no custo de uma compra de insumos e não muda mais. Se faltou algum valor, lance uma despesa ligada ao talhão. Se a compra está errada, estorne a compra.",
        ));
    }
    Ok(())
}

pub fn company_pays_required() -> UseCaseError {
    invalid("company_pays", "Informe se a companhia paga o frete.")
}

pub fn freight_json(freight: &Freight) -> serde_json::Value {
    json!({
        "id": freight.id(),
        "company_id": freight.company_id(),
        "ticket_id": freight.ticket_id(),
        "carrier_id": freight.carrier_id(),
        "terms": freight.terms().as_str(),
        "company_pays": freight.company_pays(),
        "payment": freight.payment().map(|payment| json!({
            "method": payment.method().as_str(),
            "rate": payment.rate(),
            "measure": payment.measure().map(|measure| measure.to_string()),
            "value": payment.value(),
            "due_on": payment.due_on(),
        })),
        "informed_value": freight.informed_value(),
        "created_at": freight.created_at(),
        "deleted_at": freight.deleted_at(),
    })
}

pub fn label_ids<'a>(freights: impl Iterator<Item = &'a Freight>) -> LabelIds {
    let mut ids = LabelIds::default();
    for freight in freights {
        ids.partners.push(freight.carrier_id());
        ids.tickets.extend(freight.ticket_id());
        ids.titles.push(TitleOrigin::Freight(freight.id()));
    }
    ids
}
