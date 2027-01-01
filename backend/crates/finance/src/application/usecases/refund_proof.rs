//! The payment of a purchase, sale, withdrawal or fixation is only reversed with the proof that the
//! money came back (user, 2026-12-29: CVR-30, CVR-P2, CON-27, BAL-30, FIS-09).
use shared_kernel::{Actor, DomainError, UseCaseError};
use uuid::Uuid;

use super::commercial::payment_month;
use super::{Repositories, brl, invalid, period_lock, rule};
use crate::application::repositories::traits::document_repository::{
    DocumentView, RefundFile, RefundProof, TargetInfo,
};
use crate::application::repositories::traits::unit_of_work::{Changes, Stored};
use crate::enterprise::entities::document::LinkTarget;
use crate::enterprise::entities::settlement::{Settlement, explained_reversal, reversal_reason};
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
            "Anexe o comprovante de que o dinheiro foi devolvido. Se a baixa foi digitada por engano e nenhum dinheiro saiu nem entrou, ou se o pagamento existe e foi lançado com dado errado, marque essa opção e escreva o motivo.",
        )),
        (RefundProof::Missing, Some(company)) => Err(UseCaseError::Domain(DomainError::Rule {
            code: "refund_proof_required",
            message: format!(
                "Falta o comprovante de que o dinheiro foi devolvido. Anexe o comprovante na baixa, na companhia {company}, antes de estornar. Se a baixa foi digitada por engano e nenhum dinheiro saiu nem entrou, ou se o pagamento existe e foi lançado com dado errado, marque essa opção e escreva o motivo."
            ),
        })),
    }
}

/// Only one of the two can be true of the same payment.
pub fn refuse_two_statements(no_money_moved: bool, wrong_data: bool) -> Result<(), UseCaseError> {
    if no_money_moved && wrong_data {
        return Err(invalid(
            "wrong_data",
            "Escolha só uma opção: ou nenhum dinheiro saiu nem entrou, ou o pagamento existe e foi lançado com dado errado. Nada foi estornado.",
        ));
    }
    Ok(())
}

/// The reason of a reversal. Where the person states that no money moved, or that the payment exists
/// and was typed with wrong data, it is all there is instead of the proof, so it is never short.
pub fn reason_of_reversal(input: &str, stated: bool) -> Result<String, DomainError> {
    if stated {
        explained_reversal(input)
    } else {
        reversal_reason(input)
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
    use crate::application::usecases::fixtures::{Kit, date, owner};
    use crate::application::usecases::settlement::register::{
        RegisterSettlementRequest, RegisterSettlementUseCase,
    };
    use crate::application::usecases::settlement::remove::{
        RemoveSettlementRequest, RemoveSettlementUseCase,
    };
    use crate::enterprise::entities::account::Account;
    use crate::enterprise::entities::title::{InstallmentDraft, Title, TitleDraft};
    use crate::enterprise::value_objects::title_kind::TitleKind;

    const MISTAKE: &str = "Digitei na venda errada.";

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

    fn is_invalid(result: &Result<(), UseCaseError>, expected: &str) -> bool {
        matches!(result, Err(UseCaseError::Domain(DomainError::Invalid { field, .. })) if *field == expected)
    }

    async fn typed_by_mistake(
        kit: &Kit,
        actor: &Actor,
        settlement: &Settlement,
        reason: &str,
    ) -> Result<(), UseCaseError> {
        RemoveSettlementUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .asking_refund_proof()
            .stating_no_money_moved(true)
            .handle(
                actor,
                RemoveSettlementRequest {
                    id: settlement.id(),
                    reason: reason.to_string(),
                },
            )
            .await
            .map(|_| ())
    }

    #[tokio::test]
    async fn a_payment_typed_by_mistake_is_reversed_with_the_reason_and_no_proof() {
        let kit = Kit::new();
        let (_, settlement) = paid(&kit, TitleOrigin::Sale(Uuid::now_v7())).await;

        typed_by_mistake(&kit, &kit.owner(), &settlement, MISTAKE)
            .await
            .unwrap();

        let saved = kit.store.state().settlements[0].clone();
        assert!(saved.is_removed() && saved.no_money_moved());
        assert_eq!(saved.reversal_reason(), Some(MISTAKE));
        assert!(kit.store.state().transactions[0].is_removed());
        let actions = kit.store.actions();
        let reversal = actions
            .iter()
            .find(|action| action.action == "finance.settlement.remove")
            .unwrap();
        let after = reversal.after.as_ref().unwrap();
        assert_eq!(after["no_money_moved"], true);
        assert_eq!(after["reversal_reason"], MISTAKE);
        assert!(
            reversal
                .personal_fields
                .contains(&"/reversal_reason".to_string())
        );
    }

    async fn typed_with_wrong_data(
        kit: &Kit,
        actor: &Actor,
        settlement: &Settlement,
        reason: &str,
    ) -> Result<(), UseCaseError> {
        RemoveSettlementUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .asking_refund_proof()
            .stating_wrong_data(true)
            .handle(
                actor,
                RemoveSettlementRequest {
                    id: settlement.id(),
                    reason: reason.to_string(),
                },
            )
            .await
            .map(|_| ())
    }

    #[tokio::test]
    async fn a_payment_typed_with_wrong_data_is_reversed_with_the_reason_and_has_its_own_action() {
        let kit = Kit::new();
        let (_, settlement) = paid(&kit, TitleOrigin::Sale(Uuid::now_v7())).await;
        let clerk = kit.member(&["settlement:delete"]);

        let short = typed_with_wrong_data(&kit, &clerk, &settlement, "engano").await;
        assert!(is_invalid(&short, "reason"), "{short:?}");
        typed_with_wrong_data(&kit, &clerk, &settlement, "O valor era outro.")
            .await
            .unwrap();

        let saved = kit.store.state().settlements[0].clone();
        assert!(saved.is_removed() && !saved.no_money_moved());
        let actions = kit.store.actions();
        let reversal = actions
            .iter()
            .find(|action| action.action == "finance.settlement.remove_wrong_data")
            .unwrap();
        let after = reversal.after.as_ref().unwrap();
        assert_eq!(after["wrong_data"], true);
        assert_eq!(after["reversal_reason"], "O valor era outro.");
        assert_eq!(reversal.personal_fields, ["/reversal_reason"]);
    }

    #[tokio::test]
    async fn wrong_data_passes_no_key_no_permission_no_company_and_no_closed_month() {
        let kit = Kit::new();
        let (account, settlement) = paid(&kit, TitleOrigin::Sale(Uuid::now_v7())).await;
        let key = Actor::integration(
            None,
            Uuid::now_v7(),
            kit.company_id,
            ["settlement:delete".to_string()].into(),
        );
        let clerk = kit.member(&["settlement:create"]);
        let stranger = owner(Uuid::now_v7());

        let key = typed_with_wrong_data(&kit, &key, &settlement, MISTAKE).await;
        let clerk = typed_with_wrong_data(&kit, &clerk, &settlement, MISTAKE).await;
        let stranger = typed_with_wrong_data(&kit, &stranger, &settlement, MISTAKE).await;
        kit.store
            .close_period(kit.company_id, account.id(), date("2026-04-01"));
        let closed = typed_with_wrong_data(&kit, &kit.owner(), &settlement, MISTAKE).await;

        assert!(matches!(key, Err(UseCaseError::Forbidden("user"))));
        assert!(matches!(
            clerk,
            Err(UseCaseError::Forbidden("settlement:delete"))
        ));
        assert!(matches!(
            stranger,
            Err(UseCaseError::NotFound("settlement"))
        ));
        assert!(matches!(closed, Err(UseCaseError::PeriodClosed { .. })));
        assert!(!kit.store.state().settlements[0].is_removed());
    }

    #[tokio::test]
    async fn wrong_data_goes_with_no_other_statement_no_credit_and_no_offset() {
        let kit = Kit::new();
        let (_, settlement) = paid(&kit, TitleOrigin::Sale(Uuid::now_v7())).await;
        let offset = Settlement::offset(
            kit.company_id,
            Uuid::now_v7(),
            Uuid::now_v7(),
            1,
            1_000,
            date("2026-04-10"),
        )
        .unwrap();
        kit.store
            .seed(|state| state.settlements.push(offset.clone()));

        for (id, no_money, credit) in [
            (settlement.id(), true, false),
            (settlement.id(), false, true),
            (offset.id(), false, false),
        ] {
            let result = RemoveSettlementUseCase::new(kit.repositories.clone(), kit.ports.clone())
                .stating_wrong_data(true)
                .stating_no_money_moved(no_money)
                .keeping_as_credit(credit)
                .handle(
                    &kit.owner(),
                    RemoveSettlementRequest {
                        id,
                        reason: MISTAKE.to_string(),
                    },
                )
                .await
                .map(|_| ());
            assert!(is_invalid(&result, "wrong_data"), "{result:?}");
        }
        assert!(
            kit.store
                .state()
                .settlements
                .iter()
                .all(|settlement| !settlement.is_removed())
        );
    }

    #[tokio::test]
    async fn a_reversal_that_states_nothing_is_not_marked_as_a_mistake() {
        let kit = Kit::new();
        let (_, settlement) = paid(&kit, TitleOrigin::Manual).await;

        reverse(&kit, &kit.owner(), &settlement, true)
            .await
            .unwrap();

        assert!(!kit.store.state().settlements[0].no_money_moved());
        let actions = kit.store.actions();
        let after = actions.last().unwrap().after.as_ref().unwrap();
        assert!(after.get("no_money_moved").is_none(), "{after}");
    }

    #[tokio::test]
    async fn the_statement_takes_a_reason_of_10_characters() {
        let kit = Kit::new();
        let (_, settlement) = paid(&kit, TitleOrigin::Sale(Uuid::now_v7())).await;
        let commits = kit.store.commits();

        for reason in ["", "engano", "  engano!  "] {
            let result = typed_by_mistake(&kit, &kit.owner(), &settlement, reason).await;
            assert!(is_invalid(&result, "reason"), "{result:?}");
        }

        assert_eq!(kit.store.commits(), commits);
        assert!(!kit.store.state().settlements[0].is_removed());
    }

    #[tokio::test]
    async fn only_a_person_states_that_no_money_moved() {
        let kit = Kit::new();
        let (_, settlement) = paid(&kit, TitleOrigin::Sale(Uuid::now_v7())).await;
        let key = Actor::integration(
            None,
            Uuid::now_v7(),
            kit.company_id,
            ["settlement:delete".to_string()].into(),
        );

        let result = typed_by_mistake(&kit, &key, &settlement, MISTAKE).await;

        assert!(
            matches!(result, Err(UseCaseError::Forbidden("user"))),
            "{result:?}"
        );
        assert!(!kit.store.state().settlements[0].is_removed());
    }

    #[tokio::test]
    async fn the_statement_passes_no_closed_month_no_permission_and_no_company() {
        let kit = Kit::new();
        let (account, settlement) = paid(&kit, TitleOrigin::Sale(Uuid::now_v7())).await;
        kit.store
            .close_period(kit.company_id, account.id(), date("2026-04-01"));

        let closed = typed_by_mistake(&kit, &kit.owner(), &settlement, MISTAKE).await;
        let clerk = kit.member(&["settlement:create"]);
        let clerk = typed_by_mistake(&kit, &clerk, &settlement, MISTAKE).await;
        let stranger = owner(Uuid::now_v7());
        let stranger = typed_by_mistake(&kit, &stranger, &settlement, MISTAKE).await;

        assert!(
            matches!(closed, Err(UseCaseError::PeriodClosed { .. })),
            "{closed:?}"
        );
        assert!(matches!(
            clerk,
            Err(UseCaseError::Forbidden("settlement:delete"))
        ));
        assert!(matches!(
            stranger,
            Err(UseCaseError::NotFound("settlement"))
        ));
        assert!(!kit.store.state().settlements[0].is_removed());
    }

    #[tokio::test]
    async fn money_that_never_came_leaves_no_credit() {
        let kit = Kit::new();
        let (_, settlement) = paid(&kit, TitleOrigin::Sale(Uuid::now_v7())).await;

        let result = RemoveSettlementUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .keeping_as_credit(true)
            .stating_no_money_moved(true)
            .handle(
                &kit.owner(),
                RemoveSettlementRequest {
                    id: settlement.id(),
                    reason: MISTAKE.to_string(),
                },
            )
            .await
            .map(|_| ());

        assert!(is_invalid(&result, "no_money_moved"), "{result:?}");
        assert!(!kit.store.state().settlements[0].is_removed());
        assert!(kit.store.state().partner_credits.is_empty());
    }

    #[tokio::test]
    async fn an_offset_moved_no_money_and_takes_no_statement() {
        let kit = Kit::new();
        let offset = Settlement::offset(
            kit.company_id,
            Uuid::now_v7(),
            Uuid::now_v7(),
            1,
            1_000,
            date("2026-04-10"),
        )
        .unwrap();
        kit.store
            .seed(|state| state.settlements.push(offset.clone()));

        let result = typed_by_mistake(&kit, &kit.owner(), &offset, MISTAKE).await;

        assert!(is_invalid(&result, "no_money_moved"), "{result:?}");
        assert!(!kit.store.state().settlements[0].is_removed());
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
