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
use crate::application::ports::ticket_directory::TicketInfo;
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

pub(crate) struct FreightChanges {
    pub(crate) carrier_id: Option<Uuid>,
    pub(crate) terms: Option<String>,
    pub(crate) company_pays: Option<bool>,
    pub(crate) payment: Option<Option<PaymentFields>>,
    pub(crate) informed_value: Option<Option<i64>>,
}

pub(crate) async fn resolve(
    ports: &FinancePorts,
    company_id: Uuid,
    ticket_id: Option<Uuid>,
    fields: FreightFields,
) -> Result<FreightDraft, UseCaseError> {
    let terms = FreightTerms::parse(&fields.terms)?;
    let ticket = ticket_of(ports, company_id, ticket_id).await?;
    let company_pays = company_pays_for(ticket.as_ref(), terms, fields.company_pays)?;
    let carrier_id = fields
        .carrier_id
        .or_else(|| ticket.as_ref().and_then(|t| t.carrier_id))
        .ok_or_else(|| DomainError::invalid("carrier_id", "Informe a transportadora."))?;
    carrier_exists(ports, company_id, carrier_id).await?;
    let payment = fields
        .payment
        .map(|payment| payment_of(payment, ticket.as_ref()))
        .transpose()?;
    required_payment(company_pays, payment.as_ref())?;
    Ok(FreightDraft {
        ticket_id,
        carrier_id,
        terms,
        company_pays,
        payment,
        informed_value: fields.informed_value,
    })
}

pub(crate) async fn merge(
    ports: &FinancePorts,
    company_id: Uuid,
    freight: &Freight,
    changes: FreightChanges,
) -> Result<FreightDraft, UseCaseError> {
    let terms = match changes.terms {
        Some(terms) => FreightTerms::parse(&terms)?,
        None => freight.terms(),
    };
    let ticket = ticket_of(ports, company_id, freight.ticket_id()).await?;
    let company_pays = company_pays_for(
        ticket.as_ref(),
        terms,
        changes.company_pays.or(Some(freight.company_pays())),
    )?;
    let carrier_id = match changes.carrier_id {
        Some(carrier_id) => {
            carrier_exists(ports, company_id, carrier_id).await?;
            carrier_id
        }
        None => freight.carrier_id(),
    };
    let payment = match changes.payment {
        Some(Some(payment)) => Some(payment_of(payment, ticket.as_ref())?),
        Some(None) => None,
        None => freight.payment().filter(|_| company_pays).cloned(),
    };
    required_payment(company_pays, payment.as_ref())?;
    let informed_value = match changes.informed_value {
        Some(value) => value,
        None => freight.informed_value().filter(|_| !company_pays),
    };
    Ok(FreightDraft {
        ticket_id: freight.ticket_id(),
        carrier_id,
        terms,
        company_pays,
        payment,
        informed_value,
    })
}

async fn ticket_of(
    ports: &FinancePorts,
    company_id: Uuid,
    ticket_id: Option<Uuid>,
) -> Result<Option<TicketInfo>, UseCaseError> {
    let Some(id) = ticket_id else {
        return Ok(None);
    };
    ports
        .tickets
        .find(company_id, &[id])
        .await?
        .into_iter()
        .find(|t| t.id == id)
        .map(Some)
        .ok_or(UseCaseError::NotFound("ticket"))
}

fn company_pays_for(
    ticket: Option<&TicketInfo>,
    terms: FreightTerms,
    chosen: Option<bool>,
) -> Result<bool, DomainError> {
    match ticket {
        Some(ticket) => Ok(matches!(
            (ticket.direction.as_str(), terms),
            ("outbound", FreightTerms::Cif) | ("inbound", FreightTerms::Fob)
        )),
        None => chosen.ok_or_else(|| {
            DomainError::invalid("company_pays", "Informe se a empresa paga o frete.")
        }),
    }
}

async fn carrier_exists(
    ports: &FinancePorts,
    company_id: Uuid,
    carrier_id: Uuid,
) -> Result<(), UseCaseError> {
    if !ports.partners.exists(company_id, carrier_id).await? {
        return Err(UseCaseError::NotFound("partner"));
    }
    Ok(())
}

fn payment_of(
    payment: PaymentFields,
    ticket: Option<&TicketInfo>,
) -> Result<FreightPayment, DomainError> {
    let method = FreightMethod::parse(&payment.method)?;
    let measure = match (method, payment.measure, ticket) {
        (FreightMethod::PerTon, None, Some(ticket)) => {
            Some(Decimal::new(i64::from(ticket.net_weight_kg), 3))
        }
        (_, measure, _) => measure,
    };
    FreightPayment::new(method, payment.rate, measure, payment.due_on)
}

fn required_payment(
    company_pays: bool,
    payment: Option<&FreightPayment>,
) -> Result<(), DomainError> {
    if company_pays && payment.is_none() {
        return Err(DomainError::invalid(
            "payment",
            "Informe como o frete é pago.",
        ));
    }
    Ok(())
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
