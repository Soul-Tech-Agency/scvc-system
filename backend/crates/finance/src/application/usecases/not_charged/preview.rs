use std::collections::HashMap;

use chrono::{NaiveDate, Utc};
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::commission::{BrokerPayable, LiveCommission, confirmed_debits};
use super::token::PreviewKey;
use super::{NotChargedInput, check, claims, issued_on, require_owner};
use crate::application::usecases::broker_debit::BROKER_DEBIT_ACTIVE;
use crate::application::usecases::{Ports, Repositories};
use crate::enterprise::entities::title::Title;
use crate::enterprise::value_objects::offset_purpose::OffsetPurpose;

pub type PreviewNotChargedRequest = NotChargedInput;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClosedInstallment {
    pub number: i16,
    pub due_on: NaiveDate,
    pub open_amount: i64,
    pub closes: i64,
}

#[derive(Debug, Clone)]
pub struct NotChargedPreview {
    pub title: Title,
    pub issued_on: NaiveDate,
    pub partner_name: Option<String>,
    pub purpose: OffsetPurpose,
    pub amount: i64,
    pub open_after: i64,
    pub installments: Vec<ClosedInstallment>,
    pub settled_on: NaiveDate,
    pub reason: String,
    pub commission: PreviewedCommission,
    pub preview_token: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PreviewedCommission {
    /// Each live commission of the bill, with its broker's name.
    pub commissions: Vec<(LiveCommission, Option<String>)>,
    pub payable: Option<BrokerPayable>,
    pub broker_debit_proposed: Option<i64>,
    /// Registering also makes that debit a receivable due today.
    pub broker_debit_confirms: bool,
}

pub struct PreviewNotChargedResponse {
    pub data: NotChargedPreview,
}

pub struct PreviewNotChargedUseCase {
    repositories: Repositories,
    ports: Ports,
    key: PreviewKey,
    confirms_debits: bool,
}

impl PreviewNotChargedUseCase {
    pub fn new(repositories: Repositories, ports: Ports, key: PreviewKey) -> Self {
        Self {
            repositories,
            ports,
            key,
            confirms_debits: BROKER_DEBIT_ACTIVE,
        }
    }

    /// AC-5: writes nothing. The assistant may ask it for its member (A12.4), but gets no token.
    pub async fn handle(
        &self,
        actor: &Actor,
        request: PreviewNotChargedRequest,
    ) -> Result<PreviewNotChargedResponse, UseCaseError> {
        let user_id = require_owner(actor)?;
        let checked = check(&self.repositories, actor, user_id, &request).await?;
        let confirmed = confirmed_debits(
            &self.ports,
            actor.company_id(),
            &checked.commission.books,
            self.confirms_debits,
        )
        .await?;
        let broker_debit_confirms = !confirmed.is_empty();
        let preview_token = match actor.caller().assistant_connection_id() {
            Some(_) => None,
            None => Some(self.key.sign_now(
                &claims(actor, user_id, &checked, &request, &confirmed),
                Utc::now(),
            )),
        };
        let installments = checked
            .planned
            .settlements
            .iter()
            .filter_map(|settlement| {
                checked
                    .title
                    .installments()
                    .iter()
                    .find(|installment| installment.number() == settlement.installment_number())
                    .map(|installment| ClosedInstallment {
                        number: installment.number(),
                        due_on: installment.due_on(),
                        open_amount: installment.open(),
                        closes: settlement.amount(),
                    })
            })
            .collect();
        let mut partner_ids: Vec<Uuid> = checked
            .title
            .partner_id()
            .into_iter()
            .chain(
                checked
                    .commission
                    .commissions
                    .iter()
                    .map(|commission| commission.broker_id),
            )
            .collect();
        partner_ids.sort();
        partner_ids.dedup();
        let names = if partner_ids.is_empty() {
            HashMap::new()
        } else {
            self.ports
                .partners
                .names(actor.company_id(), &partner_ids)
                .await?
        };
        let partner_name = checked
            .title
            .partner_id()
            .and_then(|id| names.get(&id).cloned());
        let commission = PreviewedCommission {
            commissions: checked
                .commission
                .commissions
                .into_iter()
                .map(|commission| {
                    let name = names.get(&commission.broker_id).cloned();
                    (commission, name)
                })
                .collect(),
            payable: checked.commission.payable,
            broker_debit_proposed: checked.commission.broker_debit_proposed,
            broker_debit_confirms,
        };
        Ok(PreviewNotChargedResponse {
            data: NotChargedPreview {
                issued_on: issued_on(&checked.title),
                partner_name,
                purpose: checked.planned.offset.purpose(),
                amount: request.amount,
                open_after: checked.after.open_amount(),
                installments,
                settled_on: request.settled_on,
                reason: checked.reason.into_string(),
                commission,
                preview_token,
                title: checked.title,
            },
        })
    }
}

#[cfg(test)]
impl PreviewNotChargedUseCase {
    /// Lets the tests confirm the broker's debit while a release has it off.
    pub fn confirming_debits(mut self) -> Self {
        self.confirms_debits = true;
        self
    }
}
