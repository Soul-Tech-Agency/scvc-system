pub(crate) mod get;
pub(crate) mod list;
pub(crate) mod register;
pub(crate) mod remove;
pub(crate) mod update;

use chrono::{DateTime, NaiveDate, Utc};
use rust_decimal::Decimal;
use shared_kernel::{DomainError, UseCaseError};
use uuid::Uuid;

use super::{Generated, generated_title};
use crate::FinancePorts;
use crate::application::repositories::TitleChange;
use crate::enterprise::entities::{Freight, FreightDraft, FreightPayment, Title};
use crate::enterprise::value_objects::{
    FreightMethod, FreightTerms, TitleKind, TitleOrigin, brasilia,
};

pub(crate) struct PaymentFields {
    pub(crate) method: String,
    pub(crate) rate: i64,
    pub(crate) measure: Option<Decimal>,
    pub(crate) due_on: NaiveDate,
}

pub(crate) struct FreightFields {
    pub(crate) carrier_id: Option<Uuid>,
    pub(crate) terms: String,
    pub(crate) company_pays: Option<bool>,
    pub(crate) payment: Option<PaymentFields>,
    pub(crate) informed_value: Option<i64>,
}

pub(crate) async fn resolve(
    ports: &FinancePorts,
    company_id: Uuid,
    ticket_id: Option<Uuid>,
    fields: FreightFields,
) -> Result<FreightDraft, UseCaseError> {
    let terms = FreightTerms::parse(&fields.terms)?;
    let ticket = match ticket_id {
        Some(id) => Some(
            ports
                .tickets
                .find(company_id, &[id])
                .await?
                .into_iter()
                .find(|t| t.id == id)
                .ok_or(UseCaseError::NotFound("ticket"))?,
        ),
        None => None,
    };
    let company_pays = match &ticket {
        Some(ticket) => matches!(
            (ticket.direction.as_str(), terms),
            ("outbound", FreightTerms::Cif) | ("inbound", FreightTerms::Fob)
        ),
        None => fields.company_pays.ok_or_else(|| {
            DomainError::invalid("company_pays", "Informe se a empresa paga o frete.")
        })?,
    };
    let carrier_id = fields
        .carrier_id
        .or_else(|| ticket.as_ref().and_then(|t| t.carrier_id))
        .ok_or_else(|| DomainError::invalid("carrier_id", "Informe a transportadora."))?;
    if !ports.partners.exists(company_id, carrier_id).await? {
        return Err(UseCaseError::NotFound("partner"));
    }
    let payment = match fields.payment {
        Some(payment) => {
            let method = FreightMethod::parse(&payment.method)?;
            let measure = match (method, payment.measure, &ticket) {
                (FreightMethod::PerTon, None, Some(ticket)) => {
                    Some(Decimal::new(i64::from(ticket.net_weight_kg), 3))
                }
                (_, measure, _) => measure,
            };
            Some(FreightPayment::new(
                method,
                payment.rate,
                measure,
                payment.due_on,
            )?)
        }
        None => None,
    };
    if company_pays && payment.is_none() {
        return Err(DomainError::invalid("payment", "Informe como o frete é pago.").into());
    }
    Ok(FreightDraft {
        ticket_id,
        carrier_id,
        terms,
        company_pays,
        payment,
        informed_value: fields.informed_value,
    })
}

pub(crate) fn payable(
    freight: &Freight,
    category_id: Uuid,
    now: DateTime<Utc>,
) -> Result<Option<Title>, DomainError> {
    let Some(payment) = freight.payment() else {
        return Ok(None);
    };
    generated_title(
        Generated {
            company_id: freight.company_id(),
            kind: TitleKind::Payable,
            partner_id: freight.carrier_id(),
            description: format!(
                "Frete em {}",
                brasilia::format(brasilia::date_of(freight.created_at()))
            ),
            category_id,
            origin: TitleOrigin::Freight(freight.id()),
            installments: vec![(payment.due_on(), payment.value())],
        },
        now,
    )
    .map(Some)
}

pub(crate) fn payable_changes(
    freight: &Freight,
    existing: Option<Title>,
    category_id: Uuid,
    now: DateTime<Utc>,
) -> Result<Vec<TitleChange>, DomainError> {
    match (existing, freight.payment()) {
        (None, None) => Ok(Vec::new()),
        (None, Some(_)) => Ok(payable(freight, category_id, now)?
            .map(TitleChange::Insert)
            .into_iter()
            .collect()),
        (Some(mut title), None) => {
            title.discard(now)?;
            Ok(vec![TitleChange::Remove(title)])
        }
        (Some(mut title), Some(payment)) if title.partner_id() == freight.carrier_id() => {
            title.revalue(vec![(payment.due_on(), payment.value())])?;
            Ok(vec![TitleChange::Update(title)])
        }
        (Some(mut title), Some(_)) => {
            title.discard(now)?;
            let mut changes = vec![TitleChange::Remove(title)];
            changes.extend(payable(freight, category_id, now)?.map(TitleChange::Insert));
            Ok(changes)
        }
    }
}
