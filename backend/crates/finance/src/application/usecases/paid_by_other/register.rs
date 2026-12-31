use chrono::NaiveDate;
use serde_json::json;
use shared_kernel::events::ActionPerformed;
use shared_kernel::idempotency::{Attempt, Outcome, RequestKey, once};
use shared_kernel::{Actor, RepositoryError, UseCaseError};
use uuid::Uuid;

use super::title_of;
use crate::application::repositories::traits::paid_by_other_repository::{
    LABEL_GONE, LabelUse, ReimbursementChange,
};
use crate::application::repositories::traits::unit_of_work::{Changes, Stored};
use crate::application::usecases::card::{CREDIT_CARDS_OFFERED, credit_not_offered};
use crate::application::usecases::reversal::{BILL_UNDONE, owes_nothing_more};
use crate::application::usecases::title::check_version;
use crate::application::usecases::{
    Ports, Repositories, attempt_of, invalid, period_lock, record_removed, require_partner, rule,
};
use crate::enterprise::entities::offset::{Offset, PaidByOtherDraft};
use crate::enterprise::entities::title::Title;
use crate::enterprise::value_objects::calendar::today;
use crate::enterprise::value_objects::period_touch::PeriodTouch;

pub struct RegisterPaidByOtherRequest {
    pub title_id: Uuid,
    pub version: Option<i64>,
    pub installment_number: i16,
    pub paid_on: NaiveDate,
    pub reimburse: bool,
    pub label_id: Option<Uuid>,
    pub partner_id: Option<Uuid>,
    pub retry: Option<RequestKey>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PaidByOther {
    /// Not paid back: `amount`, all that was open, is settled.
    Label { label_id: Uuid, amount: i64 },
    /// Paid back: what is open is now owed to the partner.
    Reimbursement { partner_id: Uuid },
}

pub struct RegisterPaidByOtherResponse {
    /// The offset's id, or the reimbursement's.
    pub id: Uuid,
    pub data: PaidByOther,
    /// An earlier request with the same key saved it; this one saved nothing.
    pub replayed: bool,
}

pub struct RegisterPaidByOtherUseCase {
    repositories: Repositories,
    ports: Ports,
    offered: bool,
}

impl RegisterPaidByOtherUseCase {
    pub fn new(repositories: Repositories, ports: Ports) -> Self {
        Self {
            repositories,
            ports,
            offered: CREDIT_CARDS_OFFERED,
        }
    }

    #[cfg(test)]
    pub fn offering_credit(mut self) -> Self {
        self.offered = true;
        self
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RegisterPaidByOtherRequest,
    ) -> Result<RegisterPaidByOtherResponse, UseCaseError> {
        actor.require("settlement:create")?;
        if !request.reimburse && !self.offered {
            return Err(credit_not_offered());
        }
        let attempt = attempt_of(actor, request.retry.as_ref())?;
        let found = title_of(&self.repositories, actor, request.title_id).await?;
        let outcome = once(
            attempt.as_ref(),
            |attempt| self.repositories.write_idempotency.find(attempt),
            self.save(actor, &request, found, attempt.as_ref()),
        )
        .await?;
        match outcome {
            Outcome::Saved((id, data)) => Ok(RegisterPaidByOtherResponse {
                id,
                data,
                replayed: false,
            }),
            Outcome::Replayed(id) => Ok(RegisterPaidByOtherResponse {
                id,
                data: self.saved(actor, &request, id).await?,
                replayed: true,
            }),
        }
    }

    async fn saved(
        &self,
        actor: &Actor,
        request: &RegisterPaidByOtherRequest,
        id: Uuid,
    ) -> Result<PaidByOther, UseCaseError> {
        if let Some(label_id) = request.label_id {
            let offset = self
                .repositories
                .settlements
                .offset(actor.company_id(), id)
                .await?
                .ok_or_else(record_removed)?;
            return Ok(PaidByOther::Label {
                label_id,
                amount: offset.amount(),
            });
        }
        let (title, _) = title_of(&self.repositories, actor, request.title_id).await?;
        title
            .installments()
            .iter()
            .filter_map(|installment| installment.reimbursement())
            .find(|owed| owed.id == id)
            .map(|owed| PaidByOther::Reimbursement {
                partner_id: owed.partner_id,
            })
            .ok_or_else(record_removed)
    }

    async fn save(
        &self,
        actor: &Actor,
        request: &RegisterPaidByOtherRequest,
        (mut title, audit_readers): (Title, &str),
        attempt: Option<&Attempt>,
    ) -> Result<(Uuid, PaidByOther), UseCaseError> {
        if request.paid_on > today() {
            return Err(invalid("paid_on", "A data não pode ser depois de hoje."));
        }
        let company_id = actor.company_id();
        let mut after = json!({
            "installment_number": request.installment_number,
            "paid_on": request.paid_on,
            "reimburse": request.reimburse,
        });
        check_version(&title, request.version)?;
        if owes_nothing_more(&self.repositories, &title).await? {
            return Err(rule("installment_settled", BILL_UNDONE));
        }
        let mut changes = Changes::default();
        let (id, data, subjects, personal) = match (
            request.reimburse,
            request.label_id,
            request.partner_id,
        ) {
            (false, Some(label_id), None) => {
                let created_by = actor.caller().require_user()?;
                let label = self
                    .repositories
                    .paid_by_other
                    .find_any(company_id, label_id)
                    .await?
                    .filter(|label| !label.is_removed())
                    .ok_or(UseCaseError::NotFound("card_label"))?;
                let planned = Offset::pay_by_other(
                    PaidByOtherDraft {
                        installment_number: request.installment_number,
                        paid_on: request.paid_on,
                        created_by,
                    },
                    &mut title,
                )?;
                let (id, amount) = (planned.offset.id(), planned.offset.amount());
                after["offset_id"] = json!(id);
                after["amount"] = json!(amount);
                after["label_id"] = json!(label_id);
                after["label_name"] = json!(label.name());
                changes.paid_by_other.used.push(LabelUse {
                    offset_id: id,
                    company_id,
                    label_id,
                });
                changes.offsets.push(Stored::New(planned.offset));
                changes
                    .settlements
                    .extend(planned.settlements.into_iter().map(Stored::New));
                (
                    id,
                    PaidByOther::Label { label_id, amount },
                    title.partner_id().into_iter().collect::<Vec<_>>(),
                    vec!["/label_name"],
                )
            }
            (true, None, Some(partner_id)) => {
                require_partner(&self.ports, company_id, partner_id).await?;
                let owed =
                    title.reimburse(request.installment_number, partner_id, request.paid_on)?;
                after["reimbursement_id"] = json!(owed.id);
                after["partner_id"] = json!(partner_id);
                changes
                    .paid_by_other
                    .reimbursements
                    .push(ReimbursementChange::Marked {
                        company_id,
                        title_id: title.id(),
                        installment_number: request.installment_number,
                        reimbursement: owed,
                    });
                (
                    owed.id,
                    PaidByOther::Reimbursement { partner_id },
                    title.partner_id().into_iter().chain([partner_id]).collect(),
                    Vec::new(),
                )
            }
            (false, _, _) => {
                return Err(invalid(
                    "label_id",
                    "Escolha o cartão de outra pessoa. Se a companhia vai devolver o valor, informe a quem.",
                ));
            }
            (true, _, _) => {
                return Err(invalid(
                    "partner_id",
                    "Informe a quem a companhia vai devolver o valor, sem escolher um cartão.",
                ));
            }
        };
        changes.actions.push(
            ActionPerformed::new(actor, "finance.title.paid_by_other", "title", title.id())
                .after(after)
                .personal_fields(personal)
                .read_permission(audit_readers)
                .subject_ids(subjects),
        );
        changes.idempotency = attempt.map(|attempt| (attempt.clone(), id));
        changes
            .periods
            .push(PeriodTouch::month(company_id, request.paid_on));
        changes.titles.push(Stored::Changed(title));
        period_lock::commit(&self.repositories, changes)
            .await
            .map_err(|error| match &error {
                UseCaseError::Repository(RepositoryError::Conflict(code)) if code == LABEL_GONE => {
                    UseCaseError::NotFound("card_label")
                }
                _ => error,
            })?;
        Ok((id, data))
    }
}
