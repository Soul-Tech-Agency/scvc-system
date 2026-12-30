//! The payment of a purchase, sale, withdrawal or fixation is only reversed with the proof that the
//! money came back (user, 2026-12-29: CVR-30, CVR-P2, CON-27, BAL-30, FIS-09).
use shared_kernel::{Actor, DomainError, UseCaseError};
use uuid::Uuid;

use super::commercial::payment_month;
use super::{Repositories, brl, period_lock, rule};
use crate::application::repositories::traits::document_repository::{
    DocumentView, RefundFile, RefundProof, TargetInfo,
};
use crate::application::repositories::traits::unit_of_work::{Changes, Stored};
use crate::enterprise::entities::document::LinkTarget;
use crate::enterprise::entities::settlement::Settlement;
use crate::enterprise::value_objects::doc_type::DocType;
use crate::enterprise::value_objects::title_origin::TitleOrigin;

/// On only after the release that receives the proof, and the screen that sends it, are live.
pub const REFUND_PROOF_ACTIVE: bool = false;

/// Money that entered or left an account for one of the four operations. An offset moved none.
pub fn asks_proof(origin: TitleOrigin, settlement: &Settlement) -> bool {
    settlement.offset_id().is_none()
        && matches!(
            origin,
            TitleOrigin::Purchase(_)
                | TitleOrigin::Sale(_)
                | TitleOrigin::SaleAllocation(_)
                | TitleOrigin::Withdrawal(_)
                | TitleOrigin::Fixation(_)
        )
}

/// The proofs of the settlement, or the refusal that asks for one. `there` names the company of
/// the bill, for who reverses from the company of the account. An amount other than the
/// payment's is only a warning: the person confirms it.
pub fn require(
    proof: RefundProof,
    there: Option<&str>,
    paid: i64,
    confirmed: bool,
) -> Result<Vec<RefundFile>, UseCaseError> {
    match (proof, there) {
        (RefundProof::Attached(files), _) => {
            let proved: Option<i64> = files.iter().map(|file| file.amount).sum();
            match proved.filter(|proved| *proved != paid && !confirmed) {
                Some(proved) => Err(UseCaseError::Conflict {
                    code: "refund_proof_amount_differs",
                    message: format!(
                        "O comprovante da devolução é de {}, e o valor devolvido é de {}. Se está certo, confirme de novo.",
                        brl(proved),
                        brl(paid)
                    ),
                }),
                None => Ok(files),
            }
        }
        (RefundProof::OfThePayment, _) => Err(proof_of_the_payment()),
        (RefundProof::Missing, None) => Err(rule(
            "refund_proof_required",
            "Anexe o comprovante de que o dinheiro foi devolvido.",
        )),
        (RefundProof::Missing, Some(company)) => Err(UseCaseError::Domain(DomainError::Rule {
            code: "refund_proof_required",
            message: format!(
                "Falta o comprovante de que o dinheiro foi devolvido. Anexe o comprovante na baixa, na companhia {company}, antes de estornar."
            ),
        })),
    }
}

pub fn proof_of_the_payment() -> UseCaseError {
    rule(
        "refund_proof_is_payment_proof",
        "Este arquivo já é o comprovante do pagamento. Anexe o comprovante da devolução do dinheiro.",
    )
}

/// The file of a refund's proof doesn't prove the payment either.
pub fn proof_of_the_refund() -> UseCaseError {
    rule(
        "payment_proof_is_refund_proof",
        "Este arquivo já é o comprovante da devolução desta baixa. Anexe o comprovante do pagamento.",
    )
}

/// What a proof of a refund is attached to: live payments of the four operations, in open months,
/// or a payment whose money stayed as the customer's credit, for when it is given back.
pub async fn check_targets(
    repositories: &Repositories,
    actor: &Actor,
    doc_type: DocType,
    targets: &[TargetInfo],
) -> Result<(), UseCaseError> {
    actor.require("settlement:delete")?;
    let company_id = actor.company_id();
    for target in targets {
        let LinkTarget::Settlement(id) = target.target else {
            return Err(not_asked());
        };
        if target.settlement_reversed && target.credited && doc_type == DocType::Comprovante {
            continue;
        }
        let settlement = repositories
            .settlements
            .find(company_id, id)
            .await?
            .ok_or(UseCaseError::NotFound("settlement"))?;
        let title = repositories
            .titles
            .find_any(company_id, settlement.title_id())
            .await?
            .ok_or(UseCaseError::NotFound("title"))?;
        if doc_type != DocType::Comprovante || !asks_proof(title.origin(), &settlement) {
            return Err(not_asked());
        }
        let mut touched = Changes::default();
        touched
            .periods
            .extend(payment_month(&title, settlement.settled_on()));
        touched.transactions.extend(
            repositories
                .transactions
                .of_settlement(company_id, settlement.id())
                .await?
                .map(Stored::Changed),
        );
        period_lock::check(repositories, &touched).await?;
    }
    Ok(())
}

fn not_asked() -> UseCaseError {
    rule(
        "refund_proof_not_asked",
        "O comprovante da devolução é só para a baixa de uma compra, venda, retirada ou fixação.",
    )
}

/// The proof a reversal or a live return of a credit was made on stays as it was. One attached to a
/// payment kept as a credit and not used yet may still be a wrong file.
pub fn refuse_kept(view: &DocumentView, link_id: Option<Uuid>) -> Result<(), UseCaseError> {
    let kept = view.document.is_refund()
        && view
            .visible_links()
            .any(|link| link.proves_refund && link_id.is_none_or(|id| link.link.id == id));
    if kept {
        return Err(rule(
            "refund_proof_kept",
            "Este é o comprovante da devolução de uma baixa estornada. Ele não pode ser desvinculado, trocado nem alterado.",
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::fixtures::{Kit, date};
    use crate::application::usecases::settlement::register::{
        RegisterSettlementRequest, RegisterSettlementUseCase,
    };
    use crate::application::usecases::settlement::remove::{
        RemoveSettlementRequest, RemoveSettlementUseCase,
    };
    use crate::enterprise::entities::account::Account;
    use crate::enterprise::entities::title::{InstallmentDraft, Title, TitleDraft};
    use crate::enterprise::value_objects::title_kind::TitleKind;

    async fn paid(kit: &Kit, origin: TitleOrigin) -> (Account, Settlement) {
        let account = kit.account("Caixa", 0);
        let title = Title::new(TitleDraft {
            company_id: kit.company_id,
            kind: TitleKind::Receivable,
            partner_id: Some(kit.buyer),
            description: "Venda de soja",
            category_id: kit.income().id(),
            origin,
            installments: vec![InstallmentDraft {
                due_on: date("2026-04-10"),
                amount: 1_000,
            }],
        })
        .unwrap();
        kit.store_title(&title);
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
        (account, settlement)
    }

    async fn reverse(
        kit: &Kit,
        actor: &Actor,
        settlement: &Settlement,
        asking: bool,
    ) -> Result<(), UseCaseError> {
        let mut usecase = RemoveSettlementUseCase::new(kit.repositories.clone(), kit.ports.clone());
        if asking {
            usecase = usecase.asking_refund_proof();
        }
        usecase
            .handle(
                actor,
                RemoveSettlementRequest {
                    id: settlement.id(),
                    reason: "Venda desfeita.".to_string(),
                },
            )
            .await
            .map(|_| ())
    }

    fn is_rule(result: &Result<(), UseCaseError>, expected: &str) -> bool {
        matches!(result, Err(UseCaseError::Domain(DomainError::Rule { code, .. })) if *code == expected)
    }

    #[tokio::test]
    async fn refuses_the_reversal_of_a_payment_of_the_four_operations_without_the_proof() {
        for origin in [
            TitleOrigin::Sale(Uuid::now_v7()),
            TitleOrigin::SaleAllocation(Uuid::now_v7()),
            TitleOrigin::Withdrawal(Uuid::now_v7()),
            TitleOrigin::Fixation(Uuid::now_v7()),
        ] {
            let kit = Kit::new();
            let (_, settlement) = paid(&kit, origin).await;
            let commits = kit.store.commits();

            let result = reverse(&kit, &kit.owner(), &settlement, true).await;

            assert!(is_rule(&result, "refund_proof_required"), "{result:?}");
            assert_eq!(kit.store.commits(), commits);
            assert!(!kit.store.state().settlements[0].is_removed());
        }
    }

    #[tokio::test]
    async fn asks_nothing_of_a_manual_bill() {
        let kit = Kit::new();
        let (_, settlement) = paid(&kit, TitleOrigin::Manual).await;

        reverse(&kit, &kit.owner(), &settlement, true)
            .await
            .unwrap();
    }

    #[tokio::test]
    async fn asks_nothing_while_the_rule_is_off() {
        let kit = Kit::new();
        let (_, settlement) = paid(&kit, TitleOrigin::Sale(Uuid::now_v7())).await;

        reverse(&kit, &kit.owner(), &settlement, REFUND_PROOF_ACTIVE)
            .await
            .unwrap();
    }

    #[tokio::test]
    async fn a_closed_month_is_refused_before_the_missing_proof() {
        let kit = Kit::new();
        let (account, settlement) = paid(&kit, TitleOrigin::Sale(Uuid::now_v7())).await;
        kit.store
            .close_period(kit.company_id, account.id(), date("2026-04-01"));

        let result = reverse(&kit, &kit.owner(), &settlement, true).await;

        assert!(
            matches!(result, Err(UseCaseError::PeriodClosed { .. })),
            "{result:?}"
        );
    }

    #[tokio::test]
    async fn the_permission_is_refused_before_the_missing_proof() {
        let kit = Kit::new();
        let (_, settlement) = paid(&kit, TitleOrigin::Sale(Uuid::now_v7())).await;

        let result = reverse(&kit, &kit.member(&["settlement:create"]), &settlement, true).await;

        assert!(matches!(result, Err(UseCaseError::Forbidden(_))));
    }

    #[test]
    fn the_company_of_the_account_is_told_where_the_proof_goes() {
        let Err(UseCaseError::Domain(DomainError::Rule { code, message })) = require(
            RefundProof::Missing,
            Some("Cerealista Pioneiro"),
            1_000,
            false,
        ) else {
            panic!("a missing proof was accepted");
        };
        assert_eq!(code, "refund_proof_required");
        assert!(message.contains("na companhia Cerealista Pioneiro"));
    }

    fn file(amount: Option<i64>) -> RefundFile {
        RefundFile {
            document_id: Uuid::now_v7(),
            sha256: "a".repeat(64),
            amount,
        }
    }

    #[test]
    fn an_amount_other_than_the_payment_asks_to_confirm() {
        let differs = RefundProof::Attached(vec![file(Some(900))]);
        let Err(UseCaseError::Conflict { code, message }) =
            require(differs.clone(), None, 1_000, false)
        else {
            panic!("another amount passed with no warning");
        };
        assert_eq!(code, "refund_proof_amount_differs");
        assert!(message.contains(&brl(900)) && message.contains(&brl(1_000)));
        assert!(require(differs, None, 1_000, true).is_ok());
    }

    #[test]
    fn the_amounts_of_several_proofs_are_added_and_one_unknown_warns_of_nothing() {
        for files in [
            vec![file(Some(1_000))],
            vec![file(Some(400)), file(Some(600))],
            vec![file(Some(400)), file(None)],
            vec![file(None)],
        ] {
            assert!(require(RefundProof::Attached(files), None, 1_000, false).is_ok());
        }
    }
}
