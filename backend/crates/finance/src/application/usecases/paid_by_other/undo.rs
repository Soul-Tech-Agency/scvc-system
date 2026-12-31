use serde_json::json;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::title_of;
use crate::application::repositories::traits::paid_by_other_repository::ReimbursementChange;
use crate::application::repositories::traits::unit_of_work::{Changes, Stored};
use crate::application::usecases::payment_load::PaidLoad;
use crate::application::usecases::reversal::retire_undone;
use crate::application::usecases::{Repositories, period_lock, rule};
use crate::enterprise::entities::settlement::Settlement;
use crate::enterprise::value_objects::offset_purpose::OffsetPurpose;
use crate::enterprise::value_objects::period_touch::PeriodTouch;

pub struct UndoPaidByOtherRequest {
    pub title_id: Uuid,
    pub installment_number: i16,
}

pub struct UndoPaidByOtherUseCase {
    repositories: Repositories,
}

impl UndoPaidByOtherUseCase {
    pub fn new(repositories: Repositories) -> Self {
        Self { repositories }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: UndoPaidByOtherRequest,
    ) -> Result<(), UseCaseError> {
        actor.require("settlement:delete")?;
        let company_id = actor.company_id();
        let number = request.installment_number;
        let (mut title, audit_readers) =
            title_of(&self.repositories, actor, request.title_id).await?;
        let live: Vec<Settlement> = self
            .repositories
            .settlements
            .of_title(company_id, title.id())
            .await?
            .into_iter()
            .filter(|settlement| settlement.installment_number() == number)
            .collect();
        let owed = title
            .installments()
            .iter()
            .find(|installment| installment.number() == number)
            .and_then(|installment| installment.reimbursement())
            .copied();

        let mut changes = Changes::default();
        let mut subjects: Vec<Uuid> = title.partner_id().into_iter().collect();
        let (paid_on, before) = if let Some(owed) = owed {
            if live
                .iter()
                .any(|settlement| settlement.created_at() > owed.created_at)
            {
                return Err(rule(
                    "reimbursement_has_payment",
                    "Esta parcela já teve pagamento ou encontro de contas depois do reembolso marcado. Estorne antes.",
                ));
            }
            title.undo_reimbursement(number)?;
            changes
                .paid_by_other
                .reimbursements
                .push(ReimbursementChange::Undone {
                    company_id,
                    id: owed.id,
                });
            subjects.push(owed.partner_id);
            (
                owed.paid_on,
                json!({
                    "installment_number": number,
                    "reimburse": true,
                    "reimbursement_id": owed.id,
                    "partner_id": owed.partner_id,
                    "paid_on": owed.paid_on,
                }),
            )
        } else {
            let offset_ids: Vec<Uuid> = live.iter().filter_map(Settlement::offset_id).collect();
            let mut offset = self
                .repositories
                .settlements
                .offsets(company_id, &offset_ids)
                .await?
                .into_iter()
                .find(|offset| offset.purpose() == OffsetPurpose::PaidByOther)
                .ok_or(UseCaseError::NotFound("paid_by_other"))?;
            let undone_by = actor.caller().require_user()?;
            for mut settlement in live
                .into_iter()
                .filter(|settlement| settlement.offset_id() == Some(offset.id()))
            {
                title.unsettle(number, settlement.amount())?;
                settlement.remove("A marca de pago com cartão de outra pessoa foi desfeita.");
                changes.settlements.push(Stored::Changed(settlement));
            }
            let before = json!({
                "installment_number": number,
                "reimburse": false,
                "offset_id": offset.id(),
                "amount": offset.amount(),
                "paid_on": offset.settled_on(),
            });
            let paid_on = offset.settled_on();
            offset.undo_paid_by_other(undone_by);
            changes.offsets.push(Stored::Changed(offset));
            (paid_on, before)
        };
        changes.actions.push(
            ActionPerformed::new(
                actor,
                "finance.title.paid_by_other_undo",
                "title",
                title.id(),
            )
            .before(before)
            .read_permission(audit_readers)
            .subject_ids(subjects),
        );
        changes
            .periods
            .push(PeriodTouch::month(company_id, paid_on));
        changes.titles.push(Stored::Changed(title));
        retire_undone(
            &self.repositories,
            actor,
            PaidLoad::Named(None),
            &mut changes,
        )
        .await?;
        period_lock::commit(&self.repositories, changes).await?;
        Ok(())
    }
}
