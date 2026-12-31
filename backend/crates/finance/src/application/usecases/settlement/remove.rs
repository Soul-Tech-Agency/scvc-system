use serde_json::json;
use shared_kernel::events::ActionPerformed;
use shared_kernel::value_objects::PAYROLL_READ;
use shared_kernel::{Actor, DomainError, UseCaseError};
use uuid::Uuid;

use super::settlement_json;
use crate::application::repositories::traits::document_repository::RefundProof;
use crate::application::repositories::traits::unit_of_work::{Changes, HeldRefundProof, Stored};
use crate::application::usecases::barter::reverse_offset;
use crate::application::usecases::card::{bill_touches, purchase_to_undo};
use crate::application::usecases::commercial::payment_month;
use crate::application::usecases::contract_advance::settlement_of_advance;
use crate::application::usecases::intercompany::settlement_of_refund;
use crate::application::usecases::not_charged::reverse::offset_is_intercompany;
use crate::application::usecases::paid_by_other::{
    check_reversal, may_be_payroll, settlement_paid_by_other,
};
use crate::application::usecases::partner_credit::{
    CUSTOMER_CREDIT_ACTIVE, require_keeper, settlement_of_credit, unavailable,
};
use crate::application::usecases::payment_load::{PaidLoad, undone_load_waits};
use crate::application::usecases::period_lock;
use crate::application::usecases::refund_proof::{
    self, REFUND_PROOF_ACTIVE, asks_proof, reason_of_reversal, refuse_two_statements,
};
use crate::application::usecases::reversal::{retire_undone, waits_only_for_its_payments};
use crate::application::usecases::{Labels, Ports, Repositories, invalid, refuse_hidden_pay, rule};
use crate::enterprise::entities::offset::reversal_is_final;
use crate::enterprise::entities::partner_credit::{PartnerCredit, not_allowed};
use crate::enterprise::entities::settlement::{Settlement, settlement_intercompany};
use crate::enterprise::value_objects::offset_purpose::OffsetPurpose;
use crate::enterprise::value_objects::period_touch::PeriodTouch;
use crate::enterprise::value_objects::title_origin::TitleOrigin;

pub const OFFSET_REASON_REQUIRED: &str =
    "Esta baixa é um Não cobrado: estorne pela conta, com o motivo do estorno.";

pub const CORRECTION_OF_UNDONE: &str = "A operação desta conta foi desfeita, então a baixa não pode ser corrigida: depois do estorno a conta não aceitaria outra. Nada foi estornado.";

pub const CORRECTION_OF_UNDONE_LOAD: &str = "Uma carga desta conta foi desfeita e só sai da conta quando uma baixa for estornada. Use Estornar, escolha a carga se for perguntado, e depois registre a baixa certa. Se a carga também estiver em outra conta a receber, estorne nas duas antes de registrar de novo. Nada foi estornado.";

pub const CORRECTION_OF_BROKER_PAYMENT: &str = "O corretor já recebeu a comissão de uma carga que foi desfeita. Sem esta baixa, a conta dele diminui e não aceita o mesmo valor de novo. Se a carga vai ser lançada de novo, lance antes e corrija depois. Se não, use Estornar e registre só o que ainda falta pagar. Nada foi estornado.";

pub const CORRECTION_OF_BROKER_DEBIT: &str = "O pagamento desta comissão foi estornado. Sem esta baixa, a conta do corretor diminui e não aceita o mesmo valor de novo. Use Estornar e registre só o que ainda falta receber. Nada foi estornado.";

pub const RELOAD_TO_REVERSE: &str = "A operação desta conta foi desfeita. Recarregue a página e estorne a baixa de novo. Nada foi estornado.";

pub const NO_MONEY_NO_CREDIT: &str = "Se nenhum dinheiro entrou, não há crédito do cliente para guardar. Escolha uma opção ou a outra. Nada foi estornado.";

pub const NO_MONEY_IN_OFFSET: &str = "Esta baixa não passou por nenhuma conta do caixa. Estorne sem marcar que foi digitada por engano, só com o motivo. Nada foi estornado.";

pub const WRONG_DATA_NO_CREDIT: &str = "Se a baixa foi lançada com dado errado, não há crédito do cliente para guardar. Escolha uma opção ou a outra. Nada foi estornado.";

pub const WRONG_DATA_IN_OFFSET: &str = "Esta baixa não passou por nenhuma conta do caixa. Estorne sem marcar que foi lançada com dado errado, só com o motivo. Nada foi estornado.";

pub struct RemoveSettlementRequest {
    pub id: Uuid,
    pub reason: String,
}

pub struct RemoveSettlementResponse {
    pub data: Settlement,
    pub labels: Labels,
}

pub struct RemoveSettlementUseCase {
    repositories: Repositories,
    ports: Ports,
    refund_proof: bool,
    refund_amount_confirmed: bool,
    no_money_moved: bool,
    wrong_data: bool,
    keep_as_credit: bool,
    credit_active: bool,
    to_correct: Option<bool>,
    load: Option<Uuid>,
}

impl RemoveSettlementUseCase {
    pub fn new(repositories: Repositories, ports: Ports) -> Self {
        Self {
            repositories,
            ports,
            refund_proof: REFUND_PROOF_ACTIVE,
            refund_amount_confirmed: false,
            no_money_moved: false,
            wrong_data: false,
            keep_as_credit: false,
            credit_active: CUSTOMER_CREDIT_ACTIVE,
            to_correct: None,
            load: None,
        }
    }

    /// The person saw that the proof's amount is not the payment's and reverses anyway.
    pub fn confirming_refund_amount(mut self, confirmed: bool) -> Self {
        self.refund_amount_confirmed = confirmed;
        self
    }

    /// The person states that the payment was typed by mistake: no money left or entered, so there
    /// is no proof to ask for. An integration key can't state it.
    pub fn stating_no_money_moved(mut self, stated: bool) -> Self {
        self.no_money_moved = stated;
        self
    }

    /// The payment exists and was typed with something wrong, so there is no return to prove. The
    /// owners are told by the bell, which reads the action's own name.
    pub fn stating_wrong_data(mut self, stated: bool) -> Self {
        self.wrong_data = stated;
        self
    }

    /// The money doesn't go back: it stays in the account, as the customer's credit.
    pub fn keeping_as_credit(mut self, keep: bool) -> Self {
        self.keep_as_credit = keep;
        self
    }

    /// Whether another payment comes next, on the same bill ("Corrigir"). The bill of an undone
    /// operation needs the answer; any other one does without it.
    pub fn stating_correction(mut self, to_correct: Option<bool>) -> Self {
        self.to_correct = to_correct;
        self
    }

    /// The load the payment was for, on a fixation's bill more than one load shares.
    pub fn of_load(mut self, sale_id: Option<Uuid>) -> Self {
        self.load = sale_id;
        self
    }

    fn paid_load(&self) -> PaidLoad {
        match self.to_correct {
            Some(true) => PaidLoad::Unasked,
            _ => PaidLoad::Named(self.load),
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RemoveSettlementRequest,
    ) -> Result<RemoveSettlementResponse, UseCaseError> {
        actor.require("settlement:delete")?;
        let creditor = if self.keep_as_credit {
            let user_id = require_keeper(actor)?;
            if !self.credit_active {
                return Err(unavailable());
            }
            Some(user_id)
        } else {
            None
        };
        let stated = self.no_money_moved || self.wrong_data;
        if stated {
            actor.caller().require_user()?;
        }
        refuse_two_statements(self.no_money_moved, self.wrong_data)?;
        let reason = reason_of_reversal(&request.reason, stated)?;
        if self.no_money_moved && creditor.is_some() {
            return Err(invalid("no_money_moved", NO_MONEY_NO_CREDIT));
        }
        if self.wrong_data && creditor.is_some() {
            return Err(invalid("wrong_data", WRONG_DATA_NO_CREDIT));
        }
        refuse_hidden_pay(&self.repositories, actor, request.id, "settlement").await?;

        let stored = self
            .repositories
            .settlements
            .find(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("settlement"))?;
        if stored.intercompany_payment_id().is_some() {
            return Err(UseCaseError::Domain(settlement_intercompany()));
        }
        if self.no_money_moved && stored.offset_id().is_some() {
            return Err(invalid("no_money_moved", NO_MONEY_IN_OFFSET));
        }
        if self.wrong_data && stored.offset_id().is_some() {
            return Err(invalid("wrong_data", WRONG_DATA_IN_OFFSET));
        }
        if creditor.is_some() && stored.account_id().is_none() {
            return Err(not_allowed().into());
        }
        if let Some(offset_id) = stored.offset_id() {
            let mut labels = Labels::default();
            for offset in self
                .repositories
                .settlements
                .offsets(actor.company_id(), &[offset_id])
                .await?
            {
                if offset.purpose() == OffsetPurpose::PaidByOther {
                    return Err(settlement_paid_by_other());
                }
                if offset.purpose() == OffsetPurpose::IntercompanyRefund {
                    return Err(settlement_of_refund());
                }
                if offset.purpose() == OffsetPurpose::IntercompanyNotCharged {
                    return Err(offset_is_intercompany());
                }
                if offset.purpose() == OffsetPurpose::CreditUse {
                    return Err(settlement_of_credit());
                }
                if offset.purpose() == OffsetPurpose::ContractAdvance {
                    return Err(settlement_of_advance());
                }
                if offset.is_reversal() {
                    return Err(reversal_is_final().into());
                }
                if offset.purpose() != OffsetPurpose::Barter {
                    return Err(rule("offset_reason_required", OFFSET_REASON_REQUIRED));
                }
                labels.offsets.insert(offset.id(), offset);
            }
            let mut changes = Changes::default();
            let titles = reverse_offset(
                &self.repositories,
                &self.ports,
                actor,
                offset_id,
                &reason,
                &mut changes,
            )
            .await?;
            changes
                .titles
                .extend(titles.into_iter().map(Stored::Changed));
            retire_undone(&self.repositories, actor, self.paid_load(), &mut changes).await?;
            let mut settlement = stored;
            settlement.remove(&reason);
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
        check_reversal(&self.repositories, &self.ports, actor, &title, &stored).await?;
        if self.to_correct != Some(false)
            && waits_only_for_its_payments(&self.repositories, &title).await?
        {
            return Err(match self.to_correct {
                Some(_) => rule("correction_of_undone_operation", CORRECTION_OF_UNDONE),
                None => UseCaseError::Domain(DomainError::Invalid {
                    field: "to_correct",
                    message: RELOAD_TO_REVERSE.to_string(),
                }),
            });
        }
        if self.to_correct == Some(true)
            && let Some(every_load) = undone_load_waits(&self.repositories, &title).await?
        {
            return Err(rule(
                "correction_of_undone_operation",
                if every_load {
                    CORRECTION_OF_UNDONE
                } else {
                    CORRECTION_OF_UNDONE_LOAD
                },
            ));
        }
        title.unsettle(stored.installment_number(), stored.amount())?;
        let transaction = self
            .repositories
            .transactions
            .of_settlement(actor.company_id(), stored.id())
            .await?;
        let mut settlement = stored.clone();
        settlement.remove(&reason);
        if self.no_money_moved {
            settlement.state_no_money_moved();
        }
        let entry = match &transaction {
            Some(transaction) => {
                purchase_to_undo(&self.repositories, actor.company_id(), transaction.id()).await?
            }
            None => None,
        };

        let credit = match creditor {
            Some(_) if transaction.is_none() || entry.is_some() => {
                return Err(not_allowed().into());
            }
            Some(user_id) => Some(PartnerCredit::keep(&title, &stored, user_id)?),
            None => None,
        };
        let (kept, transaction) = match credit {
            Some(_) => (transaction, None),
            None => (None, transaction),
        };

        let proof = if self.refund_proof
            && credit.is_none()
            && !stated
            && asks_proof(title.origin(), &stored)
        {
            Some(
                self.repositories
                    .documents
                    .refund_proof(actor.company_id(), stored.id())
                    .await?,
            )
        } else {
            None
        };
        let mut after = json!({
            "settlement": settlement_json(&settlement),
            "transaction_id": transaction.as_ref().map(|transaction| transaction.id()),
            "reversal_reason": reason,
        });
        if self.no_money_moved {
            after["no_money_moved"] = json!(true);
        }
        if self.wrong_data {
            after["wrong_data"] = json!(true);
        }
        if let Some(RefundProof::Attached(files)) = &proof {
            let ids: Vec<Uuid> = files.iter().map(|file| file.document_id).collect();
            after["refund_document_ids"] = json!(ids);
        }
        if let Some(credit) = &credit {
            after["customer_credit"] = json!({
                "id": credit.id,
                "partner_id": credit.partner_id,
                "amount": credit.amount,
            });
        }
        let action = ActionPerformed::new(
            actor,
            if self.wrong_data {
                "finance.settlement.remove_wrong_data"
            } else {
                "finance.settlement.remove"
            },
            "settlement",
            settlement.id(),
        )
        .before(settlement_json(&stored))
        .after(after)
        .personal_fields(["/reversal_reason"])
        .read_permission(
            if may_be_payroll(&self.repositories, actor, &title).await? {
                PAYROLL_READ
            } else {
                "title:read"
            },
        )
        .subject_ids(title.partner_id());
        let mut changes = Changes::audited(action);
        changes
            .periods
            .extend(payment_month(&title, stored.settled_on()));
        changes.periods.extend(kept.map(|transaction| {
            PeriodTouch::account(
                transaction.company_id(),
                transaction.account_id(),
                transaction.occurred_on(),
            )
        }));
        changes.partner_credits.extend(credit);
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
        retire_undone(&self.repositories, actor, self.paid_load(), &mut changes).await?;
        if self.to_correct == Some(true)
            && let Some(message) = broker_bill_shrank(&changes, &stored)
        {
            return Err(rule("correction_of_undone_operation", message));
        }
        if let Some(proof) = proof {
            period_lock::check(&self.repositories, &changes).await?;
            let files =
                refund_proof::require(proof, None, stored.net(), self.refund_amount_confirmed)?;
            changes.refund_proofs.push(HeldRefundProof {
                company_id: actor.company_id(),
                settlement_id: settlement.id(),
                files,
            });
        }
        period_lock::commit(&self.repositories, changes).await?;

        Ok(RemoveSettlementResponse {
            data: settlement,
            labels: Labels::default(),
        })
    }
}

/// What to say when the reversal leaves a broker's bill, or the one of a debit of his, that doesn't
/// accept the same payment again.
fn broker_bill_shrank(changes: &Changes, settlement: &Settlement) -> Option<&'static str> {
    let title = changes
        .titles
        .iter()
        .map(Stored::entity)
        .find(|title| title.id() == settlement.title_id())?;
    let accepts = !title.is_removed()
        && title.installments().iter().any(|installment| {
            installment.number() == settlement.installment_number()
                && installment.open() >= settlement.amount()
        });
    match title.origin() {
        TitleOrigin::Brokerage(_) if !accepts => Some(CORRECTION_OF_BROKER_PAYMENT),
        TitleOrigin::BrokerDebit(_) if !accepts => Some(CORRECTION_OF_BROKER_DEBIT),
        _ => None,
    }
}

#[cfg(test)]
impl RemoveSettlementUseCase {
    /// Lets the tests ask for the proof while a release has it off.
    pub fn asking_refund_proof(mut self) -> Self {
        self.refund_proof = true;
        self
    }

    /// As a release that has the customer's credit off.
    pub fn without_credit(mut self) -> Self {
        self.credit_active = false;
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::fixtures::{Kit, assert_text_is_absent, date, sacks};
    use crate::application::usecases::settlement::register::{
        RegisterSettlementRequest, RegisterSettlementUseCase,
    };
    use crate::enterprise::entities::category::{Category, CategoryRecord};
    use crate::enterprise::entities::input_purchase::{
        InputPurchase, InputPurchaseDraft, InputPurchaseItem,
    };
    use crate::enterprise::entities::purchase::{Purchase, PurchaseDraft};
    use crate::enterprise::entities::title::{InstallmentDraft, Title, TitleDraft};
    use crate::enterprise::value_objects::category_kind::CategoryKind;
    use crate::enterprise::value_objects::installment_status::InstallmentStatus;
    use crate::enterprise::value_objects::reversal_reason::ReversalReason;
    use crate::enterprise::value_objects::title_kind::TitleKind;

    fn asks_to_reload(result: Result<(), UseCaseError>) {
        match result {
            Err(UseCaseError::Domain(DomainError::Invalid { field, message })) => {
                assert_eq!((field, message.as_str()), ("to_correct", RELOAD_TO_REVERSE));
            }
            other => panic!("expected the request to state to_correct, got {other:?}"),
        }
    }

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

        let removed = RemoveSettlementUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                &kit.member(&["settlement:delete"]),
                RemoveSettlementRequest {
                    id: settlement.id(),
                    reason: "Lançada em duplicidade.".to_string(),
                },
            )
            .await
            .unwrap()
            .data;

        let state = kit.store.state();
        assert!(removed.is_removed());
        assert_eq!(
            state.settlements[0].reversal_reason(),
            Some("Lançada em duplicidade.")
        );
        assert_eq!(state.titles[0].status(), InstallmentStatus::Open);
        assert!(state.transactions[0].is_removed());
        assert_eq!(state.titles[0].version(), 2);
    }

    #[tokio::test]
    async fn the_last_payment_reversed_retires_the_bill_of_an_operation_undone_while_paid() {
        let kit = Kit::new();
        let account = kit.account("Caixa", 0);
        let withdrawal = kit.withdrawal(100, "2026-03-10T15:00:00Z");
        let title = Title::new(TitleDraft {
            company_id: kit.company_id,
            kind: TitleKind::Receivable,
            partner_id: Some(kit.producer),
            description: "Retirada de Soja",
            category_id: kit.income().id(),
            origin: TitleOrigin::Withdrawal(withdrawal.id()),
            installments: vec![InstallmentDraft {
                due_on: date("2026-03-10"),
                amount: 1_000,
            }],
        })
        .unwrap();
        kit.store_title(&title);
        let mut settlements = Vec::new();
        for amount in [400, 600] {
            settlements.push(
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
                            amount,
                            interest: 0,
                            discount: 0,
                            settled_on: date("2026-04-10"),
                        },
                    )
                    .await
                    .unwrap()
                    .data,
            );
        }
        kit.store.seed(|state| state.withdrawals[0].undo(true));
        let remove = async |id: Uuid| {
            RemoveSettlementUseCase::new(kit.repositories.clone(), kit.ports.clone())
                .stating_correction(Some(false))
                .handle(
                    &kit.owner(),
                    RemoveSettlementRequest {
                        id,
                        reason: "Lançada em duplicidade.".to_string(),
                    },
                )
                .await
                .unwrap();
        };

        remove(settlements[0].id()).await;
        let half = kit.store.live_titles()[0].clone();
        assert!(!half.is_reversed());
        assert_eq!(half.settled(), 600);

        remove(settlements[1].id()).await;
        let state = kit.store.state();
        assert!(state.titles[0].is_reversed());
        assert_eq!(state.titles[0].open_amount(), 0);
        assert_eq!(
            state.offsets[0].reason_code(),
            Some(ReversalReason::WithdrawalUndone)
        );
        drop(state);
        assert_eq!(
            kit.store.action_names().last().map(String::as_str),
            Some("finance.title.reverse")
        );
    }

    #[tokio::test]
    async fn the_last_payment_of_a_freight_retires_it_only_when_its_purchase_was_undone() {
        for undone in [true, false] {
            let kit = Kit::new();
            let account = kit.account("Caixa", 0);
            let freight = kit.freight(true);
            let mut purchase = InputPurchase::new(InputPurchaseDraft {
                company_id: kit.company_id,
                supplier_id: kit.supplier,
                invoice_number: None,
                purchased_on: date("2026-03-10"),
                category_id: kit.expense().id(),
                items: vec![InputPurchaseItem::new(kit.diesel.id, 1, 600_000).unwrap()],
            })
            .unwrap();
            purchase.add_freight(80_000).unwrap();
            purchase.link_freight(freight.id());
            if undone {
                purchase.undo(false);
            }
            kit.store
                .seed(|state| state.input_purchases.push(purchase.clone()));
            let payment =
                RegisterSettlementUseCase::new(kit.repositories.clone(), kit.ports.clone())
                    .handle(
                        &kit.owner(),
                        RegisterSettlementRequest {
                            card_id: None,
                            installments: None,
                            retry: None,
                            title_id: kit.store.live_titles()[0].id(),
                            version: None,
                            installment_number: 1,
                            account_id: account.id(),
                            amount: 80_000,
                            interest: 0,
                            discount: 0,
                            settled_on: date("2026-04-10"),
                        },
                    )
                    .await
                    .unwrap()
                    .data;

            RemoveSettlementUseCase::new(kit.repositories.clone(), kit.ports.clone())
                .stating_correction(Some(false))
                .handle(
                    &kit.owner(),
                    RemoveSettlementRequest {
                        id: payment.id(),
                        reason: "Lançada em duplicidade.".to_string(),
                    },
                )
                .await
                .unwrap();

            let state = kit.store.state();
            assert_eq!(state.titles[0].is_reversed(), undone);
            assert_eq!(state.freights[0].is_removed(), undone);
            let reasons: Vec<_> = state
                .offsets
                .iter()
                .map(|offset| offset.reason_code())
                .collect();
            let expected: &[_] = if undone {
                &[Some(ReversalReason::FreightUndone)]
            } else {
                &[]
            };
            assert_eq!(reasons, expected);
        }
    }

    #[tokio::test]
    async fn requires_settlement_delete_and_a_settlement_of_the_company() {
        let kit = Kit::new();
        let usecase = RemoveSettlementUseCase::new(kit.repositories.clone(), kit.ports.clone());

        assert!(matches!(
            usecase
                .handle(
                    &kit.member(&["settlement:create"]),
                    RemoveSettlementRequest {
                        id: Uuid::now_v7(),
                        reason: "Lançada em duplicidade.".to_string()
                    }
                )
                .await,
            Err(UseCaseError::Forbidden("settlement:delete"))
        ));
        assert!(matches!(
            usecase
                .handle(
                    &kit.owner(),
                    RemoveSettlementRequest {
                        id: Uuid::now_v7(),
                        reason: "Lançada em duplicidade.".to_string()
                    }
                )
                .await,
            Err(UseCaseError::NotFound("settlement"))
        ));
    }

    #[tokio::test]
    async fn a_reversal_without_a_reason_is_refused_after_the_permission() {
        let kit = Kit::new();
        let usecase = RemoveSettlementUseCase::new(kit.repositories.clone(), kit.ports.clone());
        let blank = || RemoveSettlementRequest {
            id: Uuid::now_v7(),
            reason: "  ".to_string(),
        };

        assert!(matches!(
            usecase
                .handle(&kit.member(&["settlement:create"]), blank())
                .await,
            Err(UseCaseError::Forbidden("settlement:delete"))
        ));
        assert!(matches!(
            usecase.handle(&kit.owner(), blank()).await,
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "reason",
                ..
            }))
        ));
        assert_eq!(kit.store.commits(), 0);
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

        RemoveSettlementUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                &kit.owner(),
                RemoveSettlementRequest {
                    id: settlement.id(),
                    reason: "Lançada em duplicidade.".to_string(),
                },
            )
            .await
            .unwrap();

        let actions = kit.store.actions();
        let action = actions
            .iter()
            .find(|action| action.action == "finance.settlement.remove")
            .unwrap();
        assert_eq!(action.personal_fields, ["/reversal_reason"]);
        assert_eq!(
            action.after.as_ref().unwrap()["reversal_reason"],
            "Lançada em duplicidade."
        );
        assert_eq!(action.subject_ids, [kit.buyer]);
        assert_text_is_absent(action, &["Conta manual"]);
    }

    #[tokio::test]
    async fn the_reason_of_the_estorno_is_read_by_who_reads_the_bill() {
        for (is_payroll, readers) in [(false, "title:read"), (true, "payroll:read")] {
            let kit = Kit::new();
            let account = kit.account("Caixa", 0);
            let title = kit.manual_title(TitleKind::Payable, "2026-04-10", 1_000);
            kit.store.seed(|state| {
                state
                    .categories
                    .retain(|category| category.id() != title.category_id());
                state.categories.push(
                    Category::restore(CategoryRecord {
                        id: title.category_id(),
                        company_id: kit.company_id,
                        name: "Categoria Exemplo".to_string(),
                        kind: CategoryKind::Expense,
                        system_key: None,
                        is_payroll,
                        created_at: title.created_at(),
                        deleted_at: None,
                    })
                    .unwrap(),
                );
            });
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

            RemoveSettlementUseCase::new(kit.repositories.clone(), kit.ports.clone())
                .handle(
                    &kit.owner(),
                    RemoveSettlementRequest {
                        id: settlement.id(),
                        reason: "Lançada em duplicidade.".to_string(),
                    },
                )
                .await
                .unwrap();

            let action = kit.store.actions().pop().unwrap();
            assert_eq!(action.action, "finance.settlement.remove");
            assert_eq!(action.read_permission.as_deref(), Some(readers));
        }
    }

    #[tokio::test]
    async fn a_payment_of_an_undone_operation_is_never_reversed_to_be_corrected() {
        for (bought, undone) in [(true, true), (false, true), (true, false), (false, false)] {
            let kit = Kit::new();
            let account = kit.account("Caixa", 0);
            let purchase = Purchase::new(PurchaseDraft {
                company_id: kit.company_id,
                producer_id: kit.producer,
                product_id: kit.soybean.id,
                quantity: sacks(10),
                purchased_on: date("2026-03-10"),
                purchased_at: None,
                harvest_id: Some(kit.harvest.id),
            })
            .unwrap();
            let sale = kit.sale(kit.buyer, 10, "2026-03-10T15:00:00Z");
            let (kind, partner_id, origin) = if bought {
                (
                    TitleKind::Payable,
                    kit.producer,
                    TitleOrigin::Purchase(purchase.id()),
                )
            } else {
                (
                    TitleKind::Receivable,
                    kit.buyer,
                    TitleOrigin::Sale(sale.id()),
                )
            };
            let title = Title::new(TitleDraft {
                company_id: kit.company_id,
                kind,
                partner_id: Some(partner_id),
                description: "Soja",
                category_id: kit.income().id(),
                origin,
                installments: vec![InstallmentDraft {
                    due_on: date("2026-03-10"),
                    amount: 10_000,
                }],
            })
            .unwrap();
            kit.store_title(&title);
            let payment =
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
                            amount: 4_000,
                            interest: 0,
                            discount: 0,
                            settled_on: date("2026-04-10"),
                        },
                    )
                    .await
                    .unwrap()
                    .data;
            kit.store.seed(|state| {
                state.purchases.push(purchase);
                if undone {
                    state.purchases[0].undo(true, None);
                    state.sales[0].undo(true);
                }
            });
            let commits = kit.store.commits();
            let reverse = async |to_correct| {
                RemoveSettlementUseCase::new(kit.repositories.clone(), kit.ports.clone())
                    .stating_correction(to_correct)
                    .handle(
                        &kit.owner(),
                        RemoveSettlementRequest {
                            id: payment.id(),
                            reason: "Conta errada.".to_string(),
                        },
                    )
                    .await
                    .map(|_| ())
            };

            if undone {
                asks_to_reload(reverse(None).await);
            }
            let corrected = reverse(Some(true)).await;

            if undone {
                assert!(
                    matches!(
                        corrected,
                        Err(UseCaseError::Domain(DomainError::Rule {
                            code: "correction_of_undone_operation",
                            ..
                        }))
                    ),
                    "{corrected:?}"
                );
                assert_eq!(kit.store.commits(), commits);
                assert!(!kit.store.state().settlements[0].is_removed());
                assert!(!kit.store.state().transactions[0].is_removed());
                reverse(Some(false)).await.unwrap();
            } else {
                corrected.unwrap();
            }
            let stored = kit.store.titles()[0].clone();
            assert_eq!(stored.is_reversed(), undone);
            assert_eq!(stored.open_amount(), if undone { 0 } else { 10_000 });
        }
    }

    #[tokio::test]
    async fn each_payment_of_an_undone_input_purchase_and_its_freight_must_say_what_comes_next() {
        let kit = Kit::new();
        let account = kit.account("Caixa", 0);
        let freight = kit.freight(true);
        let mut purchase = InputPurchase::new(InputPurchaseDraft {
            company_id: kit.company_id,
            supplier_id: kit.supplier,
            invoice_number: None,
            purchased_on: date("2026-03-10"),
            category_id: kit.expense().id(),
            items: vec![InputPurchaseItem::new(kit.diesel.id, 1, 80_000).unwrap()],
        })
        .unwrap();
        purchase.add_freight(80_000).unwrap();
        purchase.link_freight(freight.id());
        purchase.undo(true);
        let of_freight = kit.store.live_titles()[0].clone();
        let of_purchase = Title::new(TitleDraft {
            company_id: kit.company_id,
            kind: TitleKind::Payable,
            partner_id: Some(kit.supplier),
            description: "Diesel",
            category_id: kit.expense().id(),
            origin: TitleOrigin::InputPurchase(purchase.id()),
            installments: vec![InstallmentDraft {
                due_on: date("2026-04-10"),
                amount: 80_000,
            }],
        })
        .unwrap();
        kit.store_title(&of_purchase);
        let mut payments = Vec::new();
        for title in [&of_freight, &of_purchase] {
            for amount in [30_000, 50_000] {
                payments.push(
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
                                amount,
                                interest: 0,
                                discount: 0,
                                settled_on: date("2026-04-10"),
                            },
                        )
                        .await
                        .unwrap()
                        .data,
                );
            }
        }
        kit.store
            .seed(|state| state.input_purchases.push(purchase.clone()));
        let commits = kit.store.commits();
        let reverse = async |payment: &Settlement, to_correct| {
            RemoveSettlementUseCase::new(kit.repositories.clone(), kit.ports.clone())
                .stating_correction(to_correct)
                .handle(
                    &kit.owner(),
                    RemoveSettlementRequest {
                        id: payment.id(),
                        reason: "Conta errada.".to_string(),
                    },
                )
                .await
                .map(|_| ())
        };

        for payment in &payments {
            asks_to_reload(reverse(payment, None).await);
            assert!(matches!(
                reverse(payment, Some(true)).await,
                Err(UseCaseError::Domain(DomainError::Rule {
                    code: "correction_of_undone_operation",
                    ..
                }))
            ));
        }
        assert_eq!(kit.store.commits(), commits);

        for (at, payment) in payments.iter().enumerate() {
            reverse(payment, Some(false)).await.unwrap();
            let titles = kit.store.titles();
            let bill = titles
                .iter()
                .find(|title| title.id() == payment.title_id())
                .unwrap();
            assert_eq!(bill.is_reversed(), at % 2 == 1);
        }
    }
}
