use chrono::NaiveDate;
use serde_json::json;
use shared_kernel::events::ActionPerformed;
use shared_kernel::value_objects::capped_money;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{CUSTOMER_CREDIT_ACTIVE, check_left, credit_of, require_person, unavailable};
use crate::application::repositories::traits::document_repository::{RefundFile, RefundProof};
use crate::application::repositories::traits::settlement_repository::PartnerCreditLine;
use crate::application::repositories::traits::unit_of_work::{Changes, HeldRefundProof, Stored};
use crate::application::usecases::transaction::transaction_json;
use crate::application::usecases::{Repositories, invalid, period_lock, refund_proof};
use crate::enterprise::entities::partner_credit::{CreditMoveTarget, PartnerCreditMove};
use crate::enterprise::entities::transaction::{Transaction, TransactionDraft};
use crate::enterprise::value_objects::calendar::format_date;
use crate::enterprise::value_objects::cash_direction::CashDirection;
use crate::enterprise::value_objects::transaction_origin::TransactionOrigin;

const PROOF: &str = "refund_document_id";

pub struct ReturnCreditRequest {
    pub credit_id: Uuid,
    pub account_id: Uuid,
    pub amount: i64,
    pub returned_on: NaiveDate,
    /// The proof of this return, chosen by the person among the ones attached to the payment.
    pub refund_document_id: Uuid,
    /// The person saw that the proof's amount is not the returned one and goes on anyway.
    pub amount_confirmed: bool,
}

/// Gives the customer's money back: it leaves an account of the company, always with the proof,
/// attached beforehand to the payment the credit was kept from.
pub struct ReturnCreditUseCase {
    repositories: Repositories,
    active: bool,
}

impl ReturnCreditUseCase {
    pub fn new(repositories: Repositories) -> Self {
        Self {
            repositories,
            active: CUSTOMER_CREDIT_ACTIVE,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ReturnCreditRequest,
    ) -> Result<PartnerCreditMove, UseCaseError> {
        let user_id = require_person(actor, "settlement:delete")?;
        if !self.active {
            return Err(unavailable());
        }
        capped_money("amount", request.amount)?;
        let company_id = actor.company_id();
        let line = credit_of(&self.repositories, actor, request.credit_id).await?;
        let account = self
            .repositories
            .accounts
            .find(company_id, request.account_id)
            .await?
            .ok_or(UseCaseError::NotFound("account"))?;
        account.check_date(request.returned_on, "returned_on")?;
        if request.returned_on < line.settled_on {
            return Err(invalid(
                "returned_on",
                &format!(
                    "O dinheiro entrou em {}. A devolução não pode ser antes disso.",
                    format_date(line.settled_on)
                ),
            ));
        }
        let id = Uuid::now_v7();
        let transaction = Transaction::new(TransactionDraft {
            company_id,
            account_id: account.id(),
            direction: CashDirection::Out,
            amount: request.amount,
            occurred_on: request.returned_on,
            description: &line.title_description,
            origin: TransactionOrigin::CreditReturn(id),
        })?;
        check_left(&line, request.amount)?;
        let mut changes = Changes::default();
        changes.transactions.push(Stored::New(transaction.clone()));
        period_lock::check(&self.repositories, &changes).await?;

        let settlement_id = line
            .credit
            .settlement_id
            .ok_or(UseCaseError::NotFound("customer_credit"))?;
        let (held, proof) = self
            .chosen_proof(company_id, settlement_id, &line, request.refund_document_id)
            .await?;
        let files = refund_proof::require(proof, None, request.amount, request.amount_confirmed)?;
        let document_ids: Vec<Uuid> = files.iter().map(|file| file.document_id).collect();
        changes.refund_proofs.push(HeldRefundProof {
            company_id,
            settlement_id,
            files: held,
        });
        let entry = PartnerCreditMove {
            id,
            company_id,
            credit_id: line.credit.id,
            target: CreditMoveTarget::Return {
                transaction_id: transaction.id(),
                document_ids: document_ids.clone(),
            },
            amount: request.amount,
            moved_on: request.returned_on,
            created_by: user_id,
            created_at: shared_kernel::now(),
            undone: None,
        };
        let action = ActionPerformed::new(
            actor,
            "finance.partner_credit.return",
            "partner_credit",
            line.credit.id,
        )
        .after(json!({
            "move_id": entry.id,
            "transaction": transaction_json(&transaction),
            "refund_document_ids": document_ids,
            "balance_before": line.balance(),
            "balance_after": line.balance() - entry.amount,
        }))
        .personal_fields(["/transaction/description"])
        .read_permission("transaction:read")
        .subject_ids([line.credit.partner_id]);
        changes.actions.push(action);
        changes
            .partner_credit_moves
            .push(Stored::New(entry.clone()));
        period_lock::commit(&self.repositories, changes).await?;
        Ok(entry)
    }

    /// Every proof attached to the payment, to hold in the commit, and the chosen one, which no
    /// live return may have used. The proof of an undone return is free, and only a person takes it.
    async fn chosen_proof(
        &self,
        company_id: Uuid,
        settlement_id: Uuid,
        line: &PartnerCreditLine,
        document_id: Uuid,
    ) -> Result<(Vec<RefundFile>, RefundProof), UseCaseError> {
        let proof = self
            .repositories
            .documents
            .refund_proof(company_id, settlement_id)
            .await?;
        let RefundProof::Attached(files) = proof else {
            return Ok((Vec::new(), proof));
        };
        let chosen = files
            .iter()
            .find(|file| file.document_id == document_id)
            .cloned()
            .ok_or_else(|| {
                invalid(
                    PROOF,
                    "Escolha um comprovante da devolução anexado a este recebimento.",
                )
            })?;
        let used = line
            .moves
            .iter()
            .any(|used| used.entry.is_live() && used.entry.document_ids().contains(&document_id));
        if used {
            return Err(invalid(
                PROOF,
                "Este comprovante já é de outra devolução. Escolha ou anexe outro.",
            ));
        }
        Ok((files, RefundProof::Attached(vec![chosen])))
    }
}

#[cfg(test)]
impl ReturnCreditUseCase {
    /// Lets the tests return a credit while a release has it off.
    pub fn allowing_credit(mut self) -> Self {
        self.active = true;
        self
    }
}
