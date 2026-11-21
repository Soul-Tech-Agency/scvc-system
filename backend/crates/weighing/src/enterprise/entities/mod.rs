pub(crate) mod alias;
pub(crate) mod scale;
pub(crate) mod ticket;

pub(crate) use alias::{DiscountAlias, ParticipantAlias, ProductAlias};
pub(crate) use scale::Scale;
pub(crate) use ticket::{
    Discount, DiscountCode, Participant, ParticipantCode, ParticipantLink, ProductCode,
    StockDecision, StockLinks, StockRequest, StockResult, Ticket, TicketDraft, TicketFields,
    TicketProduct, TicketStock,
};

use chrono::{DateTime, SubsecRound, Utc};
use shared_kernel::DomainError;

pub(crate) fn micros(at: DateTime<Utc>) -> DateTime<Utc> {
    at.trunc_subsecs(6)
}

pub(crate) fn required(field: &'static str, value: &str) -> Result<String, DomainError> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return Err(DomainError::invalid(field, "Campo obrigatório."));
    }
    Ok(trimmed.to_string())
}
