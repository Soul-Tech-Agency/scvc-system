use shared_kernel::events::ActionPerformed;
use shared_kernel::{Caller, DomainError, RepositoryError, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::traits::unit_of_work::{Changes, Stored};
use crate::application::usecases::fixtures::Kit;
use crate::application::usecases::not_charged::reverse::{
    ReverseOffsetRequest, ReverseOffsetUseCase,
};
use crate::application::usecases::settlement::remove::{
    RemoveSettlementRequest, RemoveSettlementUseCase,
};
use crate::application::usecases::settlement::update::{
    UpdateSettlementRequest, UpdateSettlementUseCase,
};
use crate::enterprise::entities::offset::{Offset, ReversalDraft};
use crate::enterprise::entities::settlement::Settlement;
use crate::enterprise::entities::title::{InstallmentDraft, Title, TitleDraft};
use crate::enterprise::value_objects::calendar::today;
use crate::enterprise::value_objects::reversal_reason::ReversalReason;
use crate::enterprise::value_objects::title_kind::TitleKind;
use crate::enterprise::value_objects::title_origin::TitleOrigin;

fn receivable(kit: &Kit, origin: TitleOrigin) -> Title {
    Title::new(TitleDraft {
        company_id: kit.company_id,
        kind: TitleKind::Receivable,
        partner_id: Some(kit.buyer),
        description: "Venda de soja",
        category_id: kit.income().id(),
        origin,
        installments: vec![InstallmentDraft {
            due_on: today(),
            amount: 900,
        }],
    })
    .unwrap()
}

fn reversed(kit: &Kit) -> (Title, Offset, Vec<Settlement>) {
    let mut title = receivable(kit, TitleOrigin::Sale(Uuid::now_v7()));
    let planned = title
        .reverse(ReversalDraft {
            settled_on: today(),
            reason: ReversalReason::SaleCanceled,
            month_closed: false,
            created_by: None,
            sale_id: None,
            amount: None,
            due_on: None,
        })
        .unwrap();
    kit.store.seed(|state| {
        state.titles.push(title.clone());
        state.offsets.push(planned.offset.clone());
        state
            .settlements
            .extend(planned.settlements.iter().cloned());
    });
    (title, planned.offset, planned.settlements)
}

fn final_refusal<T: std::fmt::Debug>(result: Result<T, UseCaseError>) {
    assert!(
        matches!(
            result,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "reversal_is_final",
                ..
            }))
        ),
        "{result:?}"
    );
}

#[tokio::test]
async fn removing_a_reversals_settlement_is_refused_as_final() {
    let kit = Kit::new();
    let (_, _, settlements) = reversed(&kit);
    let commits = kit.store.commits();

    let result = RemoveSettlementUseCase::new(kit.repositories.clone(), kit.ports.clone())
        .handle(
            &kit.owner(),
            RemoveSettlementRequest {
                id: settlements[0].id(),
                reason: "Lançada em duplicidade.".to_string(),
            },
        )
        .await
        .map(|_| ());

    final_refusal(result);
    assert_eq!(kit.store.commits(), commits);
}

#[tokio::test]
async fn correcting_a_reversals_settlement_is_refused_as_final() {
    let kit = Kit::new();
    let (title, _, settlements) = reversed(&kit);

    let result = UpdateSettlementUseCase::new(kit.repositories.clone(), kit.ports.clone())
        .handle(
            &kit.owner(),
            UpdateSettlementRequest {
                id: settlements[0].id(),
                version: Some(title.version()),
                account_id: None,
                card_id: None,
                amount: Some(100),
                interest: None,
                discount: None,
                settled_on: None,
            },
        )
        .await
        .map(|_| ());

    final_refusal(result);
}

#[tokio::test]
async fn reversing_a_reversal_offset_is_refused_as_final() {
    let kit = Kit::new();
    let (title, offset, _) = reversed(&kit);

    let result = ReverseOffsetUseCase::new(kit.repositories.clone(), kit.ports.clone())
        .handle(
            &kit.owner(),
            ReverseOffsetRequest {
                id: offset.id(),
                reason: "Estorno lançado por engano".to_string(),
                version: title.version(),
            },
        )
        .await
        .map(|_| ());

    final_refusal(result);
}

fn audited() -> Changes {
    Changes::audited(ActionPerformed::new(
        &Caller::system(None),
        "finance.test",
        "test",
        Uuid::now_v7(),
    ))
}

#[tokio::test]
async fn a_reversed_title_leaves_its_origin_free_for_one_active_title() {
    let kit = Kit::new();
    let (reversed_title, _, _) = reversed(&kit);
    let reissue = receivable(&kit, reversed_title.origin());
    let mut changes = audited();
    changes.titles.push(Stored::New(reissue));
    kit.repositories.unit_of_work.commit(changes).await.unwrap();

    let mut changes = audited();
    changes
        .titles
        .push(Stored::New(receivable(&kit, reversed_title.origin())));
    let error = kit
        .repositories
        .unit_of_work
        .commit(changes)
        .await
        .unwrap_err();

    assert!(
        matches!(&error, RepositoryError::Conflict(name) if name == "finance.titles_origin_active_key"),
        "{error:?}"
    );
}
