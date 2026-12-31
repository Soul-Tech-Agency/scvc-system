use chrono::Datelike;

use super::origin_guard::testing::not_charge;
use crate::application::usecases::category::report::{
    CategoryReportRequest, CategoryReportUseCase,
};
use crate::application::usecases::expense_report::{ExpenseReportRequest, ExpenseReportUseCase};
use crate::application::usecases::fixtures::Kit;
use crate::enterprise::entities::settlement::{Settlement, SettlementDraft};
use crate::enterprise::entities::title::Title;
use crate::enterprise::value_objects::calendar::today;
use crate::enterprise::value_objects::title_kind::TitleKind;

fn month() -> (chrono::NaiveDate, chrono::NaiveDate) {
    let today = today();
    let from = today.with_day(1).unwrap();
    let to = (from + chrono::Months::new(1)).pred_opt().unwrap();
    (from, to)
}

fn pay_with_money(kit: &Kit, title: &Title, amount: i64) {
    let account = kit.account("Caixa", 0);
    let settlement = Settlement::new(SettlementDraft {
        company_id: kit.company_id,
        title_id: title.id(),
        installment_number: 1,
        account_id: account.id(),
        amount,
        interest: 0,
        discount: 0,
        settled_on: today(),
    })
    .unwrap();
    let stored = kit
        .store
        .titles()
        .into_iter()
        .find(|stored| stored.id() == title.id())
        .unwrap();
    kit.pay(&stored, amount);
    kit.store
        .seed(|state| state.settlements.push(settlement.clone()));
}

#[tokio::test]
async fn the_category_report_shows_a_not_charged_apart_and_never_inside_done() {
    let kit = Kit::new();
    let title = kit.manual_title(TitleKind::Receivable, "2026-12-31", 1_000);
    not_charge(&kit, &title, 400).await;
    pay_with_money(&kit, &title, 300);
    let (from, to) = month();

    let report = CategoryReportUseCase::new(kit.repositories.clone())
        .handle(&kit.owner(), CategoryReportRequest { from, to })
        .await
        .unwrap();

    let line = report
        .data
        .iter()
        .find(|line| line.category.id() == title.category_id())
        .unwrap();
    assert_eq!((line.done, line.not_charged), (300, 400));
}

#[tokio::test]
async fn the_category_report_shows_a_creditor_forgiveness_apart() {
    let kit = Kit::new();
    let title = kit.manual_title(TitleKind::Payable, "2026-12-31", 1_000);
    not_charge(&kit, &title, 1_000).await;
    let (from, to) = month();

    let report = CategoryReportUseCase::new(kit.repositories.clone())
        .handle(&kit.owner(), CategoryReportRequest { from, to })
        .await
        .unwrap();

    let line = report
        .data
        .iter()
        .find(|line| line.category.id() == title.category_id())
        .unwrap();
    assert_eq!((line.done, line.not_charged), (0, 1_000));
}

#[tokio::test]
async fn the_expense_report_never_counts_a_creditor_forgiveness_as_paid() {
    let kit = Kit::new();
    let title = kit.manual_title(TitleKind::Payable, "2026-12-31", 1_000);
    not_charge(&kit, &title, 400).await;
    pay_with_money(&kit, &title, 300);
    let (from, to) = month();

    let report = ExpenseReportUseCase::new(kit.repositories.clone(), kit.ports.clone())
        .handle_on(&kit.owner(), ExpenseReportRequest { from, to }, today())
        .await
        .unwrap();

    let line = report
        .categories
        .iter()
        .find(|line| line.category_id == title.category_id())
        .unwrap();
    assert_eq!(line.amounts.paid, 300);
    assert_eq!(line.amounts.offset_paid, 0);
}

#[tokio::test]
async fn the_assistant_never_gets_can_not_charge() {
    use crate::application::usecases::title::get::{GetTitleRequest, GetTitleUseCase};

    let kit = Kit::new();
    let title = kit.manual_title(TitleKind::Receivable, "2026-12-31", 1_000);
    let id = title.id();
    let get = |actor: shared_kernel::Actor| {
        let kit = &kit;
        async move {
            GetTitleUseCase::new(kit.repositories.clone(), kit.ports.clone())
                .handle(&actor, GetTitleRequest { id })
                .await
                .unwrap()
                .can_not_charge
        }
    };

    assert!(get(kit.owner()).await);
    assert!(!get(kit.owner().with_assistant_connection(uuid::Uuid::now_v7())).await);
}

#[tokio::test]
async fn a_patch_without_title_read_answers_no_reason_and_no_names() {
    use crate::application::usecases::title::update::{UpdateTitleRequest, UpdateTitleUseCase};

    let kit = Kit::new();
    let title = kit.manual_title(TitleKind::Receivable, "2026-12-31", 1_000);
    not_charge(&kit, &title, 400).await;
    let id = title.id();
    let patch = |actor: shared_kernel::Actor, description: &str| {
        let kit = &kit;
        let description = description.to_string();
        async move {
            UpdateTitleUseCase::new(kit.repositories.clone(), kit.ports.clone())
                .handle(
                    &actor,
                    UpdateTitleRequest {
                        id,
                        version: None,
                        description: Some(description),
                        category_id: None,
                        installments: None,
                        planting_id: None,
                        machine_id: None,
                        partner_id: None,
                    },
                )
                .await
                .unwrap()
                .labels
        }
    };

    let blind = patch(kit.member(&["title:update"]), "Outra descrição").await;
    assert!(blind.not_charged_of(title.id()).is_empty());
    assert_eq!(blind.not_charged_share(title.id(), None), 400);

    let reader = patch(kit.member(&["title:update", "title:read"]), "Mais uma").await;
    assert_eq!(reader.not_charged_of(title.id()).len(), 1);
}

#[tokio::test]
async fn the_list_loads_only_the_amounts() {
    use crate::application::usecases::title::list::{ListTitlesRequest, ListTitlesUseCase};

    let kit = Kit::new();
    let title = kit.manual_title(TitleKind::Receivable, "2026-12-31", 1_000);
    not_charge(&kit, &title, 400).await;

    let listed = ListTitlesUseCase::new(kit.repositories.clone(), kit.ports.clone())
        .handle(&kit.owner(), ListTitlesRequest::default())
        .await
        .unwrap();

    assert!(listed.labels.not_charged_of(title.id()).is_empty());
    assert_eq!(listed.labels.not_charged_share(title.id(), None), 400);
}

fn payable_in(
    kit: &Kit,
    category: &crate::enterprise::entities::category::Category,
    origin: crate::enterprise::value_objects::title_origin::TitleOrigin,
) -> Title {
    use crate::enterprise::entities::title::{InstallmentDraft, TitleDraft};

    let title = Title::new(TitleDraft {
        company_id: kit.company_id,
        kind: TitleKind::Payable,
        partner_id: Some(kit.supplier),
        description: "Guia",
        category_id: category.id(),
        origin,
        installments: vec![InstallmentDraft {
            due_on: today() + chrono::Duration::days(10),
            amount: 1_000,
        }],
    })
    .unwrap();
    kit.store_title(&title);
    title
}

async fn refusal_code(kit: &Kit, title: &Title) -> &'static str {
    use super::NotChargedInput;
    use super::preview::PreviewNotChargedUseCase;
    use super::token::PreviewKey;

    match PreviewNotChargedUseCase::new(
        kit.repositories.clone(),
        kit.ports.clone(),
        PreviewKey::new(&[5u8; 32]).unwrap(),
    )
    .handle(
        &kit.owner(),
        NotChargedInput {
            title_id: title.id(),
            amount: 1_000,
            settled_on: today(),
            reason: "Combinado com o dono: não será cobrado.".to_string(),
            version: title.version(),
            reverse_commission: false,
        },
    )
    .await
    {
        Err(shared_kernel::UseCaseError::Domain(shared_kernel::DomainError::Rule {
            code, ..
        })) => code,
        other => panic!("expected a refusal, got {:?}", other.map(|_| ())),
    }
}

async fn can(kit: &Kit, title: &Title) -> bool {
    use crate::application::usecases::title::get::{GetTitleRequest, GetTitleUseCase};

    GetTitleUseCase::new(kit.repositories.clone(), kit.ports.clone())
        .handle(&kit.owner(), GetTitleRequest { id: title.id() })
        .await
        .unwrap()
        .can_not_charge
}

#[tokio::test]
async fn a_manual_payable_in_the_withheld_taxes_category_is_never_forgiven() {
    use crate::enterprise::value_objects::system_category::SystemCategory;
    use crate::enterprise::value_objects::title_origin::TitleOrigin;

    let kit = Kit::new();
    let taxes = kit.category("Impostos retidos");
    assert_eq!(taxes.system_key(), Some(SystemCategory::WithheldTax));
    let title = payable_in(&kit, &taxes, TitleOrigin::Manual);

    assert_eq!(
        refusal_code(&kit, &title).await,
        "not_charged_origin_excluded"
    );
    assert!(!can(&kit, &title).await);
}

#[tokio::test]
async fn a_monthly_withholding_guide_is_still_never_forgiven() {
    use crate::enterprise::value_objects::title_origin::TitleOrigin;

    let kit = Kit::new();
    let title = payable_in(
        &kit,
        &kit.expense(),
        TitleOrigin::MonthlyWithholding(uuid::Uuid::now_v7()),
    );

    assert_eq!(
        refusal_code(&kit, &title).await,
        "not_charged_origin_excluded"
    );
    assert!(!can(&kit, &title).await);
}
