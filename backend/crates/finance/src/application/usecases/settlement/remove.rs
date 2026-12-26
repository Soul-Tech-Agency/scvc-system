use serde_json::json;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::settlement_json;
use crate::application::repositories::traits::credit_card_repository::CreditCardLock;
use crate::application::repositories::traits::unit_of_work::{Changes, Stored};
use crate::application::usecases::barter::reverse_offset;
use crate::application::usecases::card::{bill_touches, credit_lock};
use crate::application::usecases::period_lock;
use crate::application::usecases::{Labels, Repositories, rule};
use crate::enterprise::entities::credit_card::{CardEntry, CreditCard};
use crate::enterprise::entities::settlement::{Settlement, settlement_intercompany};
use crate::enterprise::value_objects::calendar::format_date;
use crate::enterprise::value_objects::offset_purpose::OffsetPurpose;

pub const OFFSET_REASON_REQUIRED: &str =
    "Esta baixa é um Não cobrado: estorne pela conta, com o motivo do estorno.";

pub struct RemoveSettlementRequest {
    pub id: Uuid,
}

pub struct RemoveSettlementResponse {
    pub data: Settlement,
    pub labels: Labels,
}

pub struct RemoveSettlementUseCase {
    repositories: Repositories,
}

impl RemoveSettlementUseCase {
    pub fn new(repositories: Repositories) -> Self {
        Self { repositories }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RemoveSettlementRequest,
    ) -> Result<RemoveSettlementResponse, UseCaseError> {
        actor.require("settlement:delete")?;

        let stored = self
            .repositories
            .settlements
            .find(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("settlement"))?;
        if stored.intercompany_payment_id().is_some() {
            return Err(UseCaseError::Domain(settlement_intercompany()));
        }
        if let Some(offset_id) = stored.offset_id() {
            let mut labels = Labels::default();
            for offset in self
                .repositories
                .settlements
                .offsets(actor.company_id(), &[offset_id])
                .await?
            {
                if offset.purpose() != OffsetPurpose::Barter {
                    return Err(rule("offset_reason_required", OFFSET_REASON_REQUIRED));
                }
                labels.offsets.insert(offset.id(), offset);
            }
            let mut changes = Changes::default();
            let titles = reverse_offset(&self.repositories, actor, offset_id, &mut changes).await?;
            changes
                .titles
                .extend(titles.into_iter().map(Stored::Changed));
            let mut settlement = stored;
            settlement.remove();
            period_lock::commit(&self.repositories, changes).await?;
            return Ok(RemoveSettlementResponse {
                data: settlement,
                labels,
            });
        }
        let mut title = self
            .repositories
            .titles
            .find_any(actor.company_id(), stored.title_id())
            .await?
            .ok_or(UseCaseError::NotFound("title"))?;
        let stored = self
            .repositories
            .settlements
            .find(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("settlement"))?;
        title.unsettle(stored.installment_number(), stored.amount())?;
        let transaction = self
            .repositories
            .transactions
            .of_settlement(actor.company_id(), stored.id())
            .await?;
        let mut settlement = stored.clone();
        settlement.remove();
        let entry = match &transaction {
            Some(transaction) => self.entry_of(actor, transaction.id()).await?,
            None => None,
        };

        let action = ActionPerformed::new(
            actor,
            "finance.settlement.remove",
            "settlement",
            settlement.id(),
        )
        .before(settlement_json(&stored))
        .after(json!({
            "settlement": settlement_json(&settlement),
            "transaction_id": transaction.as_ref().map(|transaction| transaction.id()),
        }))
        .subject_ids(title.partner_id());
        let mut changes = Changes::audited(action);
        changes.titles.push(Stored::Changed(title));
        changes
            .settlements
            .push(Stored::Changed(settlement.clone()));
        if let Some(mut transaction) = transaction {
            transaction.remove();
            changes.transactions.push(Stored::Changed(transaction));
        }
        if let Some((lock, card, mut entry)) = entry {
            changes.periods.extend(bill_touches(&card, &entry));
            changes.credit.locks.push(lock);
            entry.reverse();
            changes.credit.entries.push(Stored::Changed(entry));
        }
        period_lock::commit(&self.repositories, changes).await?;

        Ok(RemoveSettlementResponse {
            data: settlement,
            labels: Labels::default(),
        })
    }

    /// The entry a purchase with a credit card left on its bills, none of them with a payment.
    async fn entry_of(
        &self,
        actor: &Actor,
        transaction_id: Uuid,
    ) -> Result<Option<(CreditCardLock, CreditCard, CardEntry)>, UseCaseError> {
        let Some(entry) = self
            .repositories
            .credit_cards
            .entry_of(actor.company_id(), transaction_id)
            .await?
        else {
            return Ok(None);
        };
        if let Some(paid) = self
            .repositories
            .credit_cards
            .figures(actor.company_id(), entry.card_id)
            .await?
            .iter()
            .find(|figures| {
                figures.paid > 0
                    && entry
                        .installments
                        .iter()
                        .any(|part| part.month == figures.bill.month)
            })
        {
            return Err(rule(
                "card_bill_has_payment",
                &format!(
                    "A fatura que vence em {} já tem pagamento. Estorne o pagamento da fatura antes.",
                    format_date(paid.bill.due_on)
                ),
            ));
        }
        let view = self
            .repositories
            .cards
            .find(actor.company_id(), entry.card_id)
            .await?
            .ok_or(UseCaseError::NotFound("card"))?;
        let lock = credit_lock(&view);
        let credit = view.credit.ok_or(UseCaseError::NotFound("card"))?;
        Ok(Some((lock, credit.card, entry)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::fixtures::{Kit, assert_text_is_absent, date};
    use crate::application::usecases::settlement::register::{
        RegisterSettlementRequest, RegisterSettlementUseCase,
    };
    use crate::enterprise::value_objects::installment_status::InstallmentStatus;
    use crate::enterprise::value_objects::title_kind::TitleKind;

    #[tokio::test]
    async fn the_estorno_reopens_the_installment_and_removes_the_transaction() {
        let kit = Kit::new();
        let account = kit.account("Caixa", 0);
        let title = kit.manual_title(TitleKind::Payable, "2026-04-10", 1_000);
        let settlement =
            RegisterSettlementUseCase::new(kit.repositories.clone(), kit.ports.clone())
                .handle(
                    &kit.owner(),
                    RegisterSettlementRequest {
                        card_id: None,
                        installments: None,
                        retry: None,
                        title_id: title.id(),
                        version: None,
                        installment_number: 1,
                        account_id: account.id(),
                        amount: 1_000,
                        interest: 0,
                        discount: 0,
                        settled_on: date("2026-04-10"),
                    },
                )
                .await
                .unwrap()
                .data;

        let removed = RemoveSettlementUseCase::new(kit.repositories.clone())
            .handle(
                &kit.member(&["settlement:delete"]),
                RemoveSettlementRequest {
                    id: settlement.id(),
                },
            )
            .await
            .unwrap()
            .data;

        let state = kit.store.state();
        assert!(removed.is_removed());
        assert_eq!(state.titles[0].status(), InstallmentStatus::Open);
        assert!(state.transactions[0].is_removed());
        assert_eq!(state.titles[0].version(), 2);
    }

    #[tokio::test]
    async fn requires_settlement_delete_and_a_settlement_of_the_company() {
        let kit = Kit::new();
        let usecase = RemoveSettlementUseCase::new(kit.repositories.clone());

        assert!(matches!(
            usecase
                .handle(
                    &kit.member(&["settlement:create"]),
                    RemoveSettlementRequest { id: Uuid::now_v7() }
                )
                .await,
            Err(UseCaseError::Forbidden("settlement:delete"))
        ));
        assert!(matches!(
            usecase
                .handle(&kit.owner(), RemoveSettlementRequest { id: Uuid::now_v7() })
                .await,
            Err(UseCaseError::NotFound("settlement"))
        ));
    }

    #[tokio::test]
    async fn the_audit_of_the_estorno_names_the_partner_of_the_title_and_copies_no_text() {
        let kit = Kit::new();
        let account = kit.account("Caixa", 0);
        let title = kit.manual_title(TitleKind::Receivable, "2026-04-10", 1_000);
        let settlement =
            RegisterSettlementUseCase::new(kit.repositories.clone(), kit.ports.clone())
                .handle(
                    &kit.owner(),
                    RegisterSettlementRequest {
                        card_id: None,
                        installments: None,
                        retry: None,
                        title_id: title.id(),
                        version: None,
                        installment_number: 1,
                        account_id: account.id(),
                        amount: 1_000,
                        interest: 0,
                        discount: 0,
                        settled_on: date("2026-04-10"),
                    },
                )
                .await
                .unwrap()
                .data;

        RemoveSettlementUseCase::new(kit.repositories.clone())
            .handle(
                &kit.owner(),
                RemoveSettlementRequest {
                    id: settlement.id(),
                },
            )
            .await
            .unwrap();

        let actions = kit.store.actions();
        let action = actions
            .iter()
            .find(|action| action.action == "finance.settlement.remove")
            .unwrap();
        assert!(action.personal_fields.is_empty());
        assert_eq!(action.subject_ids, [kit.buyer]);
        assert_text_is_absent(action, &["Conta manual"]);
    }
}
