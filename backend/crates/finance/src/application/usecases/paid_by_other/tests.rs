use chrono::Duration;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::register::{
    PaidByOther, RegisterPaidByOtherRequest, RegisterPaidByOtherResponse,
    RegisterPaidByOtherUseCase,
};
use super::undo::{UndoPaidByOtherRequest, UndoPaidByOtherUseCase};
use crate::application::usecases::fixtures::{Kit, assert_text_is_absent, date, member, owner};
use crate::application::usecases::settlement::remove::{
    RemoveSettlementRequest, RemoveSettlementUseCase,
};
use crate::application::usecases::title::InstallmentInput;
use crate::application::usecases::title::register::{RegisterTitleRequest, RegisterTitleUseCase};
use crate::enterprise::entities::category::{Category, CategoryRecord};
use crate::enterprise::entities::person_card_label::PersonCardLabel;
use crate::enterprise::entities::title::{InstallmentDraft, Title, TitleDraft};
use crate::enterprise::value_objects::calendar::today;
use crate::enterprise::value_objects::category_kind::CategoryKind;
use crate::enterprise::value_objects::title_kind::TitleKind;
use crate::enterprise::value_objects::title_origin::TitleOrigin;

const PERMISSIONS: [&str; 2] = ["settlement:create", "settlement:delete"];

fn label(kit: &Kit, company_id: Uuid) -> Uuid {
    let label = PersonCardLabel::new(company_id, "Cartão da Pessoa Exemplo").unwrap();
    let id = label.id();
    kit.store
        .seed(|state| state.person_card_labels.push(label.clone()));
    id
}

fn payable(kit: &Kit) -> Title {
    kit.manual_title(TitleKind::Payable, "2026-01-10", 9_000)
}

fn with_label(title: &Title, label_id: Uuid) -> RegisterPaidByOtherRequest {
    RegisterPaidByOtherRequest {
        title_id: title.id(),
        version: None,
        installment_number: 1,
        paid_on: date("2026-01-10"),
        reimburse: false,
        label_id: Some(label_id),
        partner_id: None,
        retry: None,
    }
}

fn to_pay_back(title: &Title, partner_id: Uuid) -> RegisterPaidByOtherRequest {
    RegisterPaidByOtherRequest {
        reimburse: true,
        label_id: None,
        partner_id: Some(partner_id),
        ..with_label(title, partner_id)
    }
}

async fn register(
    kit: &Kit,
    actor: &Actor,
    request: RegisterPaidByOtherRequest,
) -> Result<RegisterPaidByOtherResponse, UseCaseError> {
    RegisterPaidByOtherUseCase::new(kit.repositories.clone(), kit.ports.clone())
        .offering_credit()
        .handle(actor, request)
        .await
}

async fn undo(kit: &Kit, actor: &Actor, title: &Title) -> Result<(), UseCaseError> {
    UndoPaidByOtherUseCase::new(kit.repositories.clone())
        .handle(
            actor,
            UndoPaidByOtherRequest {
                title_id: title.id(),
                installment_number: 1,
            },
        )
        .await
}

fn stored(kit: &Kit, title: &Title) -> Title {
    kit.store
        .titles()
        .into_iter()
        .find(|stored| stored.id() == title.id())
        .unwrap()
}

#[track_caller]
fn refused<T>(result: Result<T, UseCaseError>, code: &str) {
    let error = result.err().expect("the request was accepted");
    assert!(format!("{error:?}").contains(code), "{error:?}");
}

#[tokio::test]
async fn a_bill_to_pay_back_to_someone_is_not_a_repeated_bill_of_that_person() {
    let kit = Kit::new();
    let title = payable(&kit);
    assert_ne!(title.partner_id(), Some(kit.buyer));
    register(&kit, &kit.owner(), to_pay_back(&title, kit.buyer))
        .await
        .unwrap();

    RegisterTitleUseCase::new(kit.repositories.clone(), kit.ports.clone())
        .handle(
            &kit.owner(),
            RegisterTitleRequest {
                kind: "payable".to_string(),
                partner_id: Some(kit.buyer),
                description: "Outra conta".to_string(),
                category_id: kit.expense().id(),
                installments: vec![InstallmentInput {
                    due_on: date("2026-01-10"),
                    amount: 9_000,
                }],
                planting_id: None,
                machine_id: None,
                retry: None,
                purchase_request_id: None,
                purchase_request_version: None,
                confirm_duplicate: false,
            },
        )
        .await
        .unwrap();
}

#[tokio::test]
async fn a_label_settles_all_that_is_open_and_undoing_opens_it_again() {
    let kit = Kit::new();
    let owner = kit.owner();
    let title = payable(&kit);
    let label_id = label(&kit, kit.company_id);

    let saved = register(&kit, &owner, with_label(&title, label_id))
        .await
        .unwrap();

    assert_eq!(
        saved.data,
        PaidByOther::Label {
            label_id,
            amount: 9_000
        }
    );
    assert_eq!(stored(&kit, &title).open_amount(), 0);
    refused(
        register(&kit, &owner, with_label(&title, label_id)).await,
        "installment_settled",
    );

    undo(&kit, &owner, &title).await.unwrap();

    assert_eq!(stored(&kit, &title).open_amount(), 9_000);
    assert!(matches!(
        undo(&kit, &owner, &title).await,
        Err(UseCaseError::NotFound("paid_by_other"))
    ));
    for action in kit.store.actions() {
        assert_text_is_absent(&action, &["Conta manual"]);
    }
}

#[tokio::test]
async fn a_reimbursement_settles_nothing_and_changes_only_who_is_owed() {
    let kit = Kit::new();
    let owner = kit.owner();
    let title = payable(&kit);

    let saved = register(&kit, &owner, to_pay_back(&title, kit.producer))
        .await
        .unwrap();

    assert_eq!(
        saved.data,
        PaidByOther::Reimbursement {
            partner_id: kit.producer
        }
    );
    let marked = stored(&kit, &title);
    assert_eq!(marked.open_amount(), 9_000);
    assert_eq!(marked.partner_id(), Some(kit.supplier));
    assert_eq!(
        marked.installments()[0].reimbursement().unwrap().partner_id,
        kit.producer
    );
    let label_id = label(&kit, kit.company_id);
    refused(
        register(&kit, &owner, with_label(&title, label_id)).await,
        "title_has_settlements",
    );

    undo(&kit, &owner, &title).await.unwrap();

    assert!(!stored(&kit, &title).is_reimbursed());
}

#[tokio::test]
async fn asks_whose_card_or_who_to_pay_back_and_never_both() {
    let kit = Kit::new();
    let owner = kit.owner();
    let title = payable(&kit);
    let label_id = label(&kit, kit.company_id);
    let none = RegisterPaidByOtherRequest {
        label_id: None,
        ..with_label(&title, label_id)
    };
    let label_with_person = RegisterPaidByOtherRequest {
        partner_id: Some(kit.producer),
        ..with_label(&title, label_id)
    };
    let nobody = RegisterPaidByOtherRequest {
        partner_id: None,
        ..to_pay_back(&title, kit.producer)
    };
    let person_with_label = RegisterPaidByOtherRequest {
        label_id: Some(label_id),
        ..to_pay_back(&title, kit.producer)
    };

    refused(register(&kit, &owner, none).await, "label_id");
    refused(register(&kit, &owner, label_with_person).await, "label_id");
    refused(register(&kit, &owner, nobody).await, "partner_id");
    refused(
        register(&kit, &owner, person_with_label).await,
        "partner_id",
    );
    assert!(kit.store.actions().is_empty());
}

#[tokio::test]
async fn refuses_a_receivable_a_future_date_and_a_stale_version() {
    let kit = Kit::new();
    let owner = kit.owner();
    let label_id = label(&kit, kit.company_id);
    let receivable = kit.manual_title(TitleKind::Receivable, "2026-01-10", 9_000);
    refused(
        register(&kit, &owner, with_label(&receivable, label_id)).await,
        "paid_by_other_title",
    );

    let title = payable(&kit);
    let tomorrow = RegisterPaidByOtherRequest {
        paid_on: today() + Duration::days(1),
        ..with_label(&title, label_id)
    };
    refused(register(&kit, &owner, tomorrow).await, "paid_on");
    let stale = RegisterPaidByOtherRequest {
        version: Some(title.version() + 1),
        ..with_label(&title, label_id)
    };
    refused(register(&kit, &owner, stale).await, "Conflict");
}

#[tokio::test]
async fn a_closed_month_refuses_both_and_their_undoing() {
    let kit = Kit::new();
    let owner = kit.owner();
    let label_id = label(&kit, kit.company_id);
    let paid = payable(&kit);
    let owed = payable(&kit);
    let open = payable(&kit);
    register(&kit, &owner, with_label(&paid, label_id))
        .await
        .unwrap();
    register(&kit, &owner, to_pay_back(&owed, kit.producer))
        .await
        .unwrap();

    kit.store.close_month(kit.company_id, date("2026-01-01"));

    refused(
        register(&kit, &owner, with_label(&open, label_id)).await,
        "PeriodClosed",
    );
    refused(
        register(&kit, &owner, to_pay_back(&open, kit.producer)).await,
        "PeriodClosed",
    );
    refused(undo(&kit, &owner, &paid).await, "PeriodClosed");
    refused(undo(&kit, &owner, &owed).await, "PeriodClosed");
}

#[tokio::test]
async fn each_route_asks_its_permission_and_a_label_needs_a_user() {
    let kit = Kit::new();
    let title = payable(&kit);
    let label_id = label(&kit, kit.company_id);

    let without = kit.member(&["settlement:delete"]);
    assert!(matches!(
        register(&kit, &without, with_label(&title, label_id)).await,
        Err(UseCaseError::Forbidden("settlement:create"))
    ));
    let without = kit.member(&["settlement:create"]);
    assert!(matches!(
        undo(&kit, &without, &title).await,
        Err(UseCaseError::Forbidden("settlement:delete"))
    ));
    assert!(matches!(
        register(&kit, &kit.system(), with_label(&title, label_id)).await,
        Err(UseCaseError::Forbidden("user"))
    ));
}

#[tokio::test]
async fn a_payroll_title_does_not_exist_for_who_has_no_payroll() {
    let kit = Kit::new();
    let title = payable(&kit);
    kit.store.seed(|state| {
        state
            .categories
            .retain(|category| category.id() != title.category_id());
        state.categories.push(
            Category::restore(CategoryRecord {
                id: title.category_id(),
                company_id: kit.company_id,
                name: "Folha".to_string(),
                kind: CategoryKind::Expense,
                system_key: None,
                is_payroll: true,
                created_at: title.created_at(),
                deleted_at: None,
            })
            .unwrap(),
        );
    });
    let label_id = label(&kit, kit.company_id);
    let restricted = kit.member(&PERMISSIONS);

    assert!(matches!(
        register(&kit, &restricted, with_label(&title, label_id)).await,
        Err(UseCaseError::NotFound("title"))
    ));
    assert!(matches!(
        undo(&kit, &restricted, &title).await,
        Err(UseCaseError::NotFound("title"))
    ));
    let allowed = kit.member(&["settlement:create", "payroll:read"]);
    register(&kit, &allowed, with_label(&title, label_id))
        .await
        .unwrap();
    assert_eq!(
        kit.store.actions()[0].read_permission.as_deref(),
        Some("payroll:read")
    );
}

#[tokio::test]
async fn another_company_finds_neither_the_title_nor_the_label_nor_the_partner() {
    let kit = Kit::new();
    let title = payable(&kit);
    let elsewhere = Uuid::now_v7();
    let foreign_label = label(&kit, elsewhere);
    let label_id = label(&kit, kit.company_id);

    for actor in [owner(elsewhere), member(elsewhere, &PERMISSIONS)] {
        assert!(matches!(
            register(&kit, &actor, with_label(&title, label_id)).await,
            Err(UseCaseError::NotFound("title"))
        ));
        assert!(matches!(
            undo(&kit, &actor, &title).await,
            Err(UseCaseError::NotFound("title"))
        ));
    }
    let owner = kit.owner();
    assert!(matches!(
        register(&kit, &owner, with_label(&title, foreign_label)).await,
        Err(UseCaseError::NotFound("card_label"))
    ));
    assert!(matches!(
        register(&kit, &owner, to_pay_back(&title, Uuid::now_v7())).await,
        Err(UseCaseError::NotFound(_))
    ));
}

#[tokio::test]
async fn the_settlement_is_undone_only_by_the_title() {
    let kit = Kit::new();
    let owner = kit.owner();
    let title = payable(&kit);
    let label_id = label(&kit, kit.company_id);
    register(&kit, &owner, with_label(&title, label_id))
        .await
        .unwrap();
    let settlement = kit.store.state().settlements[0].id();

    let removed = RemoveSettlementUseCase::new(kit.repositories.clone(), kit.ports.clone())
        .handle(
            &owner,
            RemoveSettlementRequest {
                id: settlement,
                reason: "Lançada em duplicidade.".to_string(),
            },
        )
        .await;

    refused(removed.map(|_| ()), "settlement_paid_by_other");
}

#[tokio::test]
async fn a_tax_guide_is_never_marked_to_pay_back_to_someone() {
    let kit = Kit::new();
    let guide = Title::new(TitleDraft {
        company_id: kit.company_id,
        kind: TitleKind::Payable,
        partner_id: Some(kit.supplier),
        description: "Funrural retido em 11/2026",
        category_id: kit.expense().id(),
        origin: TitleOrigin::MonthlyWithholding(Uuid::now_v7()),
        installments: vec![InstallmentDraft {
            due_on: date("2026-12-18"),
            amount: 48_900,
        }],
    })
    .unwrap();
    kit.store_title(&guide);

    refused(
        register(&kit, &kit.owner(), to_pay_back(&guide, kit.buyer)).await,
        "reimbursement_origin_excluded",
    );

    assert!(!stored(&kit, &guide).is_reimbursed());
}
