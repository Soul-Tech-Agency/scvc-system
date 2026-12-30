use chrono::{NaiveDate, Utc};
use shared_kernel::{Actor, UseCaseError};

use super::token::PreviewKey;
use super::{NotChargedInput, check, claims, issued_on, require_owner};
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
    pub preview_token: Option<String>,
}

pub struct PreviewNotChargedResponse {
    pub data: NotChargedPreview,
}

pub struct PreviewNotChargedUseCase {
    repositories: Repositories,
    ports: Ports,
    key: PreviewKey,
}

impl PreviewNotChargedUseCase {
    pub fn new(repositories: Repositories, ports: Ports, key: PreviewKey) -> Self {
        Self {
            repositories,
            ports,
            key,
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
        let preview_token = match actor.caller().assistant_connection_id() {
            Some(_) => None,
            None => Some(
                self.key
                    .sign_now(&claims(actor, user_id, &checked, &request), Utc::now()),
            ),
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
        let partner_name = match checked.title.partner_id() {
            Some(partner_id) => self
                .ports
                .partners
                .names(actor.company_id(), &[partner_id])
                .await?
                .remove(&partner_id),
            None => None,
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
                preview_token,
                title: checked.title,
            },
        })
    }
}
